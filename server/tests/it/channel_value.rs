// The fader behaviour Channel value: one plain value per channel, shared by
// every fader on it, that mixes like any source (FR-721, FR-722); and the
// linked flag of a control (FR-717).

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
                assert_ne!(value["type"], "Error", "{value}");
            }
        }
    })
    .await
    .unwrap()
}

async fn send(socket: &mut Socket, message: Value) -> Value {
    socket
        .send(Message::Text(message.to_string().into()))
        .await
        .unwrap();
    next_state(socket).await
}

async fn started() -> (Socket, WebServer, engine::Running) {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity, Attribute::Red]);
    let a = engine.add_fixture("A", &par, "Standard", 1, 1).unwrap();
    engine.save_group("Front", &[a]).unwrap();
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
    (socket, server, running)
}

fn set(target: &Value, level: f32) -> Value {
    json!({"type": "SetChannelValue", "target": target, "level": level})
}

// @req FR-721, FR-722
#[tokio::test(flavor = "multi_thread")]
async fn a_fixture_channel_value_is_shared_plain_and_reported() {
    let (mut socket, server, running) = started().await;
    let red = json!({"type": "Channel", "universe": 1, "channel": 2});
    let state = send(&mut socket, set(&red, 40.0)).await;
    assert_eq!(state["universes"][0]["values"][1], 102);
    assert_eq!(
        state["universes"][0]["set_channels"],
        json!([]),
        "not by hand"
    );
    assert_eq!(
        state["channel_values"],
        json!([{"target": red, "level": 40.0}])
    );

    // Another source changes later and wins: the mark is at the output value.
    let state = send(
        &mut socket,
        json!({"type": "SetChannel", "universe": 1, "channel": 2, "value": 255, "source": "Full"}),
    )
    .await;
    assert_eq!(state["channel_values"][0]["level"], 40.0);
    assert_eq!(state["channel_values"][0]["output"], 100.0);

    // Moved again, the channel value wins by being the latest (FR-1040).
    let state = send(&mut socket, set(&red, 20.0)).await;
    assert_eq!(state["universes"][0]["values"][1], 51);
    assert_eq!(state["channel_values"].as_array().unwrap().len(), 1);
    assert!(state["channel_values"][0].get("output").is_none());

    drop(server);
    running.stop();
}

// @req FR-721, FR-722
#[tokio::test(flavor = "multi_thread")]
async fn a_group_channel_value_competes_like_any_source() {
    let (mut socket, server, running) = started().await;
    let dim = json!({"type": "GroupChannel", "group": "Front", "channel": "Intensity"});
    let state = send(&mut socket, set(&dim, 40.0)).await;
    assert_eq!(state["universes"][0]["values"][0], 102);
    assert!(state.get("group_hand").is_none(), "not by hand");

    // Intensity: the highest value wins (FR-1037).
    let state = send(
        &mut socket,
        json!({"type": "SetChannel", "universe": 1, "channel": 1, "value": 255, "source": "Full"}),
    )
    .await;
    assert_eq!(state["universes"][0]["values"][0], 255);
    assert_eq!(state["channel_values"][0]["output"], 100.0);

    let state = send(
        &mut socket,
        json!({"type": "RenameGroup", "from": "Front", "to": "Back"}),
    )
    .await;
    assert_eq!(state["channel_values"][0]["target"]["group"], "Back");

    drop(server);
    running.stop();
}

// @req FR-717
#[tokio::test(flavor = "multi_thread")]
async fn placements_of_a_linked_control_are_kept_in_the_layout() {
    let (mut socket, server, running) = started().await;
    let control = |x: u8, linked: bool| {
        let mut c = json!({"name": "Fader 1", "kind": "Fader", "x": x, "y": 1, "w": 1, "h": 3});
        if linked {
            c["linked"] = json!(true);
        }
        c
    };
    let layout = json!({"name": "Desk", "columns": 8, "rows": 6, "pages": [
        {"name": "One", "controls": [control(1, true)]},
        {"name": "Two", "controls": [control(2, true), control(3, false)]},
    ]});
    let state = send(&mut socket, json!({"type": "SetLayout", "layout": layout})).await;
    let pages = &state["layouts"][0]["pages"];
    assert_eq!(pages[0]["controls"][0]["linked"], true);
    assert_eq!(pages[1]["controls"][0]["linked"], true);
    assert!(pages[1]["controls"][1].get("linked").is_none());

    drop(server);
    running.stop();
}

// @req FR-717
#[test]
fn a_project_file_keeps_linked_placements_and_older_files_load() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../examples/demo-venue.dmxstudio.json");
    let mut file: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let older = serde_json::to_vec(&file).unwrap();
    assert!(dmx_studio::projects::from_file(&older).is_ok());

    let control = file
        .pointer_mut("/layouts/0/pages/0/controls/0")
        .expect("a control");
    control["linked"] = json!(true);
    let bytes = serde_json::to_vec(&file).unwrap();
    let project = dmx_studio::projects::from_file(&bytes).unwrap();
    assert!(project.layouts[0].pages[0].controls[0].linked);
    let saved: Value =
        serde_json::from_slice(&dmx_studio::projects::to_file(&project).unwrap()).unwrap();
    assert_eq!(
        saved.pointer("/layouts/0/pages/0/controls/0/linked"),
        Some(&json!(true))
    );
}
