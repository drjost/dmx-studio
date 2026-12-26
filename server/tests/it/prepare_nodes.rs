// Storing the fallback look in the DMX nodes (US-033).

use crate::common;

use std::net::UdpSocket;
use std::path::Path;
use std::time::{Duration, Instant};

use common::{drain, fixture_type, node, receive_art_dmx};
use dmx_studio::engine::{self, Attribute, Engine, Percent, Running};
use dmx_studio::output::{Output, Route};
use dmx_studio::web::{Assets, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// A dimmer on universe 1 and one on universe 2, both at full; the scene
/// "Work light" has them at 80 % and 60 %. Channel 5 of universe 2 is set
/// directly to full.
fn show() -> Engine {
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    let a = engine.add_fixture("A", &dimmer, "Standard", 1, 1).unwrap();
    let b = engine.add_fixture("B", &dimmer, "Standard", 2, 1).unwrap();
    engine.set(&[a], Attribute::Intensity, Percent(80.0));
    engine.set(&[b], Attribute::Intensity, Percent(60.0));
    engine
        .save_scene("Work light", &[a, b], Duration::ZERO)
        .unwrap();
    engine.set(&[a, b], Attribute::Intensity, Percent(100.0));
    engine.set_channel(2, 5, 255).unwrap();
    engine
}

// @req US-033, FR-081
#[test]
fn preparing_the_nodes_needs_a_fallback_look() {
    let mut engine = show();

    let error = engine
        .set_preparing_nodes(true)
        .expect_err("no fallback look is chosen");

    assert!(
        error.0.contains("fallback look has to be chosen first"),
        "{error}"
    );
    assert!(!engine.preparing_nodes());
}

// @req US-033, FR-081
#[test]
fn while_the_nodes_are_prepared_the_fallback_look_is_sent_whatever_else_is_active() {
    let mut engine = show();
    engine.set_fallback(Some("Work light")).unwrap();
    engine.set_blackout(true);

    engine.set_preparing_nodes(true).unwrap();

    assert!(engine.preparing_nodes());
    let frame = engine.frame();
    assert_eq!(frame.universe(1)[0], Percent(80.0).to_dmx());
    assert_eq!(frame.universe(2)[0], Percent(60.0).to_dmx());
    assert_eq!(frame.universe(2)[4], 0, "not part of the fallback look");

    engine.set_preparing_nodes(false).unwrap();
    engine.set_blackout(false);

    assert!(!engine.preparing_nodes());
    let frame = engine.frame();
    assert_eq!(frame.universe(1)[0], 255);
    assert_eq!(frame.universe(2)[4], 255);
}

// @req US-033, FR-081
#[test]
fn while_the_nodes_are_prepared_a_universe_without_fixtures_of_the_fallback_look_is_zero() {
    let mut engine = show();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    let c = engine.add_fixture("C", &dimmer, "Standard", 3, 1).unwrap();
    engine.set(&[c], Attribute::Intensity, Percent(100.0));
    engine.set_channel(3, 9, 200).unwrap();
    engine.set_fallback(Some("Work light")).unwrap();
    assert_eq!(engine.frame().universe(3)[0], 255);

    engine.set_preparing_nodes(true).unwrap();

    let frame = engine.frame();
    assert!(
        frame.universe(3).iter().all(|&value| value == 0),
        "zero on every channel of universe 3"
    );
    assert_eq!(frame.universe(1)[0], Percent(80.0).to_dmx());
}

fn start(engine: Engine, output: Output) -> (WebServer, Running) {
    let running = engine::spawn(engine, output);
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let server = WebServer::start(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
    )
    .unwrap();
    (server, running)
}

async fn connect(server: &WebServer) -> Socket {
    let addr = server.local_addr();
    let mut request = format!("ws://{addr}/ws").into_client_request().unwrap();
    request
        .headers_mut()
        .insert("Origin", format!("http://{addr}").parse().unwrap());
    tokio_tungstenite::connect_async(request).await.unwrap().0
}

async fn send(socket: &mut Socket, message: Value) {
    socket
        .send(Message::Text(message.to_string().into()))
        .await
        .unwrap();
}

/// The first message within 3 seconds that fulfils `check`.
async fn message_where(socket: &mut Socket, check: impl Fn(&Value) -> bool) -> Option<Value> {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let Some(Ok(message)) = socket.next().await else {
                return None;
            };
            if let Message::Text(text) = message {
                let value: Value = serde_json::from_str(&text).unwrap();
                if check(&value) {
                    return Some(value);
                }
            }
        }
    })
    .await
    .ok()
    .flatten()
}

/// Whether the node receives, within 2 seconds, a packet for each of the
/// Port-Addresses 0 and 1 (universes 1 and 2) that fulfils `check`.
async fn node_shows(
    node: UdpSocket,
    check: impl Fn(u16, &[u8]) -> bool + Send + 'static,
) -> (UdpSocket, bool) {
    tokio::task::spawn_blocking(move || {
        drain(&node);
        let end = Instant::now() + Duration::from_secs(2);
        let mut seen = [false, false];
        while Instant::now() < end && seen != [true, true] {
            if let Some((port_address, data)) = receive_art_dmx(&node)
                && port_address < 2
                && check(port_address, &data)
            {
                seen[usize::from(port_address)] = true;
            }
        }
        (node, seen == [true, true])
    })
    .await
    .unwrap()
}

// @req US-033, FR-081
#[tokio::test(flavor = "multi_thread")]
async fn the_nodes_receive_the_fallback_look_while_they_are_prepared_and_the_show_afterwards() {
    let (node_socket, target) = node();
    let mut output = Output::new().unwrap();
    for (universe, port_address) in [(1, 0), (2, 1)] {
        output.assign(
            universe,
            Route::ArtNet {
                target,
                port_address,
            },
        );
    }
    let mut engine = show();
    engine.set_fallback(Some("Work light")).unwrap();
    let (server, running) = start(engine, output);
    let mut laptop = connect(&server).await;
    send(&mut laptop, json!({"type": "SetBlackout", "active": true})).await;

    send(&mut laptop, json!({"type": "PrepareNodes", "active": true})).await;

    assert!(
        message_where(&mut laptop, |m| m["type"] == "State"
            && m["state"]["preparing_nodes"] == true)
        .await
        .is_some(),
        "every device shows the preparation"
    );
    let (node_socket, fallback) =
        node_shows(node_socket, |port_address, data| match port_address {
            0 => data[0] == Percent(80.0).to_dmx(),
            _ => data[0] == Percent(60.0).to_dmx() && data[4] == 0,
        })
        .await;
    assert!(fallback, "the fallback look on universes 1 and 2");

    send(
        &mut laptop,
        json!({"type": "PrepareNodes", "active": false}),
    )
    .await;
    send(&mut laptop, json!({"type": "SetBlackout", "active": false})).await;

    let (_, show) = node_shows(node_socket, |port_address, data| match port_address {
        0 => data[0] == 255,
        _ => data[0] == 255 && data[4] == 255,
    })
    .await;
    assert!(show, "the values of the show again");
    running.stop();
}

// @req US-033, FR-081
#[tokio::test(flavor = "multi_thread")]
async fn without_a_fallback_look_the_device_is_told_to_choose_one_first() {
    let (server, running) = start(show(), Output::new().unwrap());
    let mut laptop = connect(&server).await;

    send(&mut laptop, json!({"type": "PrepareNodes", "active": true})).await;

    let error = message_where(&mut laptop, |m| m["type"] == "Error")
        .await
        .expect("an error");
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("fallback look has to be chosen first"),
        "{error}"
    );
    running.stop();
}
