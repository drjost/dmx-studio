// A browser operating the show over the WebSocket connection (US-001).

use crate::common;

use std::time::Duration;

use common::{node, receive_art_dmx};
use dmx_studio::engine::{self, Engine};
use dmx_studio::output::{Output, Route};
use dmx_studio::web::{Assets, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn connect(server: &WebServer) -> Socket {
    let addr = server.local_addr();
    let (socket, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/ws"))
        .await
        .expect("WebSocket connection");
    socket
}

/// The next message of the given type, skipping others.
async fn next_of_type(socket: &mut Socket, kind: &str) -> Value {
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let message = socket.next().await.expect("open").expect("message");
            if let Message::Text(text) = message {
                let value: Value = serde_json::from_str(&text).expect("JSON");
                if value["type"] == kind {
                    return value;
                }
            }
        }
    })
    .await
    .expect("message in time")
}

async fn send(socket: &mut Socket, message: Value) {
    socket
        .send(Message::Text(message.to_string().into()))
        .await
        .expect("send");
}

// @req US-001, FR-001, FR-004, FR-006, FR-008, FR-064
#[tokio::test(flavor = "multi_thread")]
async fn a_browser_adds_a_fixture_and_sets_it_to_full_intensity() {
    let (node_socket, target) = node();
    let mut output = Output::new().unwrap();
    output.assign(
        1,
        Route::ArtNet {
            target,
            port_address: 0,
        },
    );
    let running = engine::spawn(Engine::new(), output);
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let server = WebServer::start(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
    )
    .unwrap();
    let mut socket = connect(&server).await;

    // The State carries only the project's fixture types (ADR-0045), so
    // the browser finds the type in the library.
    send(
        &mut socket,
        json!({"type": "SearchLibrary", "text": "generic dimmer"}),
    )
    .await;
    let answer = next_of_type(&mut socket, "LibraryList").await;
    let key = answer["found"]["types"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["key"].clone())
        .find(|k| k["name"] == "Generic dimmer")
        .unwrap_or_else(|| panic!("Generic dimmer not found: {answer}"));

    send(
        &mut socket,
        json!({"type": "AddFixture", "name": "Front left", "type_name": "Generic dimmer",
               "key": key, "mode": "1 channel", "universe": 1, "address": 10}),
    )
    .await;
    let state = next_of_type(&mut socket, "State").await;
    let fixture = &state["state"]["fixtures"][0];
    assert_eq!(fixture["name"], "Front left");
    let id = fixture["id"].clone();

    send(
        &mut socket,
        json!({"type": "Set", "fixtures": [id], "attribute": "Intensity", "level": 100.0}),
    )
    .await;
    let state = next_of_type(&mut socket, "State").await;
    assert_eq!(state["state"]["fixtures"][0]["levels"]["Intensity"], 100.0);

    let arrived = tokio::task::spawn_blocking(move || {
        for _ in 0..20 {
            if let Some((_, data)) = receive_art_dmx(&node_socket)
                && data[9] == 255
            {
                return true;
            }
        }
        false
    })
    .await
    .unwrap();
    assert!(arrived, "channel 10 reaches 255 on the node");
    running.stop();
}

// @req FR-001
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_command_is_answered_with_its_reason() {
    let running = engine::spawn(Engine::new(), Output::new().unwrap());
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let server = WebServer::start(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
    )
    .unwrap();
    let mut socket = connect(&server).await;

    send(
        &mut socket,
        json!({"type": "AddFixture", "name": "X", "type_name": "No such type",
               "mode": "1 channel", "universe": 1, "address": 1}),
    )
    .await;

    let error = next_of_type(&mut socket, "Error").await;
    assert!(
        error["message"].as_str().unwrap().contains("No such type"),
        "{error}"
    );
    running.stop();
}
