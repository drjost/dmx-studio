// Checking and setting single channels (US-028).

use crate::common;

use std::time::Duration;

use common::{fixture_type, node, receive_art_dmx};
use dmx_studio::engine::{self, Attribute, Engine, Percent};
use dmx_studio::output::{Output, Route};
use dmx_studio::web::{Assets, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn next_state(socket: &mut Socket) -> Value {
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                let value: Value = serde_json::from_str(&text).unwrap();
                if value["type"] == "State" {
                    return value["state"].clone();
                }
            }
        }
    })
    .await
    .unwrap()
}

fn engine_with_full_dimmer_at_10() -> Engine {
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    let id = engine.add_fixture("D", &dimmer, "Standard", 1, 10).unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(100.0));
    engine
}

// @req US-028, FR-339
#[test]
fn a_channel_set_directly_is_output() {
    let mut engine = engine_with_full_dimmer_at_10();

    engine.set_channel(1, 20, 128).unwrap();

    let universe = engine.frame().universe(1);
    assert_eq!(universe[19], 128, "channel 20");
    assert_eq!(universe[9], 255, "channel 10 unchanged");
}

// @req FR-339
#[test]
fn a_channel_can_be_set_in_a_universe_without_fixtures() {
    let mut engine = Engine::new();

    engine.set_channel(3, 1, 7).unwrap();

    assert_eq!(engine.frame().universe(3)[0], 7);
    assert_eq!(engine.frame().universes(), vec![3]);
}

// @req US-028, FR-339, FR-067
#[test]
fn a_released_channel_returns_to_the_fixture_value() {
    let mut engine = engine_with_full_dimmer_at_10();
    engine.set_channel(1, 10, 50).unwrap();
    assert_eq!(engine.frame().universe(1)[9], 50);

    engine.release_channel(1, 10).unwrap();

    assert_eq!(engine.frame().universe(1)[9], 255);
}

// @req US-028, US-119, FR-339, FR-371
#[test]
fn a_later_change_of_the_fixture_does_not_take_a_channel_set_by_hand_back() {
    let mut engine = engine_with_full_dimmer_at_10();
    let id = engine.fixtures()[0].id;
    engine.set_channel(1, 10, 50).unwrap();

    engine.set(&[id], Attribute::Intensity, Percent(20.0));

    assert_eq!(engine.frame().universe(1)[9], 50);
}

// @req FR-339, FR-067
#[test]
fn channels_outside_the_universe_are_rejected() {
    let mut engine = Engine::new();

    for (universe, channel) in [(1, 0), (1, 513), (0, 1)] {
        let error = engine.set_channel(universe, channel, 1).unwrap_err();
        assert!(error.0.contains(&channel.to_string()), "{error:?}");
        assert!(engine.release_channel(universe, channel).is_err());
    }
}

// @req US-028, FR-065, FR-339, FR-067
#[tokio::test(flavor = "multi_thread")]
async fn a_device_sees_every_channel_and_sets_one() {
    let (node_socket, target) = node();
    let mut output = Output::new().unwrap();
    output.assign(
        1,
        Route::ArtNet {
            target,
            port_address: 0,
        },
    );
    let running = engine::spawn(engine_with_full_dimmer_at_10(), output);
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let server = WebServer::start(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
    )
    .unwrap();
    let url = format!("ws://{}/ws", server.local_addr());
    let mut socket = tokio_tungstenite::connect_async(url).await.unwrap().0;

    let state = next_state(&mut socket).await;
    let values = state["universes"][0]["values"].as_array().unwrap().clone();
    assert_eq!(values.len(), 512);
    assert_eq!(values[9], 255);
    assert!(values.iter().enumerate().all(|(i, v)| i == 9 || v == 0));

    socket
        .send(Message::Text(
            json!({"type": "SetChannel", "universe": 1, "channel": 20, "value": 128})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    let state = next_state(&mut socket).await;
    assert_eq!(state["universes"][0]["values"][19], 128);
    assert_eq!(state["universes"][0]["set_channels"], json!([20]));
    let probe = node_socket.try_clone().unwrap();
    let sent = tokio::task::spawn_blocking(move || {
        (0..20).any(|_| receive_art_dmx(&probe).is_some_and(|(_, d)| d[19] == 128))
    })
    .await
    .unwrap();
    assert!(sent, "Art-Net carries 128 on channel 20");

    socket
        .send(Message::Text(
            json!({"type": "ReleaseChannel", "universe": 1, "channel": 20})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    let state = next_state(&mut socket).await;
    assert_eq!(state["universes"][0]["values"][19], 0);
    assert_eq!(state["universes"][0]["set_channels"], json!([]));

    let arrived = tokio::task::spawn_blocking(move || {
        (0..20)
            .any(|_| receive_art_dmx(&node_socket).is_some_and(|(_, d)| d[19] == 0 && d[9] == 255))
    })
    .await
    .unwrap();
    assert!(arrived);
    running.stop();
}
