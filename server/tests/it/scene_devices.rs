// Scenes operated from several devices (US-006, US-007).

use crate::common;

use std::time::{Duration, Instant};

use common::{drain, fixture_type, node, receive_art_dmx};
use dmx_studio::engine::{self, Attribute, Engine, FixtureId, Percent, Running};
use dmx_studio::output::{Output, Route};
use dmx_studio::web::{Assets, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// A dimmer at universe 1, address 1, at full intensity.
fn engine_with_full_dimmer() -> (Engine, FixtureId) {
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    let id = engine.add_fixture("D", &dimmer, "Standard", 1, 1).unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(100.0));
    (engine, id)
}

pub(crate) fn start(engine: Engine, output: Output) -> (WebServer, Running) {
    let running = engine::spawn(engine, output);
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let server = WebServer::start(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
    )
    .unwrap();
    (server, running)
}

pub(crate) async fn connect(server: &WebServer) -> Socket {
    let addr = server.local_addr();
    let mut request = format!("ws://{addr}/ws").into_client_request().unwrap();
    request
        .headers_mut()
        .insert("Origin", format!("http://{addr}").parse().unwrap());
    tokio_tungstenite::connect_async(request).await.unwrap().0
}

pub(crate) async fn send(socket: &mut Socket, message: Value) {
    socket
        .send(Message::Text(message.to_string().into()))
        .await
        .unwrap();
}

/// Waits until a state arrives whose scene names equal `names`.
async fn scene_names_become(socket: &mut Socket, names: &[&str]) -> bool {
    let wanted: Vec<Value> = names.iter().map(|n| json!(n)).collect();
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let Some(Ok(Message::Text(text))) = socket.next().await else {
                return false;
            };
            let value: Value = serde_json::from_str(&text).unwrap();
            if value["type"] != "State" {
                continue;
            }
            let shown: Vec<Value> = value["state"]["scenes"]
                .as_array()
                .map(|scenes| scenes.iter().map(|s| s["name"].clone()).collect())
                .unwrap_or_default();
            if shown == wanted {
                return true;
            }
        }
    })
    .await
    .unwrap_or(false)
}

// @req US-006, FR-015, FR-1147
#[tokio::test(flavor = "multi_thread")]
async fn every_device_shows_the_changed_list_of_scenes() {
    let (engine, id) = engine_with_full_dimmer();
    let (server, running) = start(engine, Output::new().unwrap());
    let mut a = connect(&server).await;
    let mut b = connect(&server).await;

    send(
        &mut a,
        json!({"type": "SaveScene", "name": "Ballad", "fixtures": [id.0], "fade_ms": 0}),
    )
    .await;
    assert!(scene_names_become(&mut b, &["Ballad"]).await, "saved");

    send(
        &mut a,
        json!({"type": "RenameScene", "from": "Ballad", "to": "Finale"}),
    )
    .await;
    assert!(scene_names_become(&mut b, &["Finale"]).await, "renamed");

    send(&mut a, json!({"type": "DeleteScene", "name": "Finale"})).await;
    assert!(scene_names_become(&mut b, &[]).await, "deleted");
    running.stop();
}

// @req US-007, FR-013
#[tokio::test(flavor = "multi_thread")]
async fn a_scene_recalled_on_a_device_changes_the_output() {
    let (node_socket, target) = node();
    let mut output = Output::new().unwrap();
    output.assign(
        1,
        Route::ArtNet {
            target,
            port_address: 0,
        },
    );
    let (engine, id) = engine_with_full_dimmer();
    let (server, running) = start(engine, output);
    let mut socket = connect(&server).await;
    send(
        &mut socket,
        json!({"type": "SaveScene", "name": "Full", "fixtures": [id.0], "fade_ms": 0}),
    )
    .await;
    assert!(scene_names_become(&mut socket, &["Full"]).await);
    send(
        &mut socket,
        json!({"type": "Set", "fixtures": [id.0], "attribute": "Intensity", "level": 0.0}),
    )
    .await;

    send(&mut socket, json!({"type": "RecallScene", "name": "Full"})).await;

    let full = tokio::task::spawn_blocking(move || {
        drain(&node_socket);
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(1) {
            if let Some((_, data)) = receive_art_dmx(&node_socket)
                && data[0] == 255
            {
                return true;
            }
        }
        false
    })
    .await
    .unwrap();
    assert!(full, "channel 1 reaches 255 within 1 s");
    running.stop();
}
