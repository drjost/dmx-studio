// The last position of a fader or knob is kept and shown on every device, also
// after a device leaves the page and returns (FR-1228, FR-009); a control on a
// raw channel is not a value set by hand (FR-420, FR-371).

use crate::common;

use std::time::Duration;

use common::fixture_type;
use dmx_studio::engine::{self, Attribute, Engine};
use dmx_studio::output::Output;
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

async fn send(socket: &mut Socket, message: Value) {
    socket
        .send(Message::Text(message.to_string().into()))
        .await
        .unwrap();
}

// @req FR-1588, FR-009
#[tokio::test(flavor = "multi_thread")]
async fn the_position_of_a_fader_is_reported_to_every_device() {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity]);
    engine.add_fixture("Par", &par, "Standard", 1, 1).unwrap();
    let running = engine::spawn(engine, Output::new().unwrap());
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let server = WebServer::start(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
    )
    .unwrap();
    let url = format!("ws://{}/ws", server.local_addr());
    let mut socket = tokio_tungstenite::connect_async(&url).await.unwrap().0;
    let state = next_state(&mut socket).await;
    assert!(state.get("control_levels").is_none(), "no position yet");

    send(
        &mut socket,
        json!({"type": "SetControlLevel", "control": "Wash fader", "level": 37.0}),
    )
    .await;
    let state = next_state(&mut socket).await;
    assert_eq!(
        state["control_levels"],
        json!([{"control": "Wash fader", "level": 37.0}])
    );

    // A device that comes back, or another device, gets the position at once.
    drop(socket);
    let mut other = tokio_tungstenite::connect_async(&url).await.unwrap().0;
    let state = next_state(&mut other).await;
    assert_eq!(state["control_levels"][0]["level"], 37.0);

    drop(server);
    running.stop();
}

// @req FR-420, FR-371
#[tokio::test(flavor = "multi_thread")]
async fn a_channel_message_with_a_source_is_not_set_by_hand() {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity]);
    engine.add_fixture("Par", &par, "Standard", 1, 1).unwrap();
    let running = engine::spawn(engine, Output::new().unwrap());
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let server = WebServer::start(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
    )
    .unwrap();
    let url = format!("ws://{}/ws", server.local_addr());
    let mut socket = tokio_tungstenite::connect_async(&url).await.unwrap().0;
    next_state(&mut socket).await;

    send(
        &mut socket,
        json!({"type": "SetChannel", "universe": 1, "channel": 1, "value": 128, "source": "Dim"}),
    )
    .await;
    let state = next_state(&mut socket).await;
    assert_eq!(state["universes"][0]["values"][0], 128);
    assert_eq!(state["universes"][0]["set_channels"], json!([]));

    send(
        &mut socket,
        json!({"type": "ReleaseChannel", "universe": 1, "channel": 1, "source": "Dim"}),
    )
    .await;
    let state = next_state(&mut socket).await;
    assert_eq!(state["universes"][0]["values"][0], 0);

    drop(server);
    running.stop();
}
