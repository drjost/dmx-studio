// Devices create, change and remove definitions and instances, and every
// device shows them.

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

/// The next state or error message.
async fn answer(socket: &mut Socket) -> Value {
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                let value: Value = serde_json::from_str(&text).unwrap();
                if value["type"] == "State" || value["type"] == "Error" {
                    return value;
                }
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
    answer(socket).await
}

// @req FR-800, FR-960, FR-963, FR-965, FR-815, FR-808, FR-971, FR-972, FR-974
#[tokio::test(flavor = "multi_thread")]
async fn devices_edit_definitions_and_instances() {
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
    answer(&mut socket).await;

    let state = send(
        &mut socket,
        json!({"type": "NewEffectDefinition", "name": "Level"}),
    )
    .await;
    assert_eq!(state["state"]["effects"]["definitions"][0]["name"], "Level");
    let mut definition = state["state"]["effects"]["definitions"][0].clone();
    definition["inputs"][0]["default"] = json!(255.0);
    send(
        &mut socket,
        json!({"type": "SetEffectDefinition", "definition": definition}),
    )
    .await;
    let instance = json!({
        "name": "Glow", "definition": "Level",
        "targets": [{"type": "Group", "group": "Front"}],
        "channels": {"Value": [{"channels": [{"to": "Attribute", "attribute": "Red"}]}]}
    });
    send(
        &mut socket,
        json!({"type": "SetEffectInstance", "instance": instance}),
    )
    .await;
    let state = send(&mut socket, json!({"type": "StartEffect", "name": "Glow"})).await;
    assert_eq!(state["state"]["running_effects"], json!(["Glow"]));
    let state = send(
        &mut socket,
        json!({"type": "RenameEffectDefinition", "from": "Level", "to": "Full"}),
    )
    .await;
    assert_eq!(
        state["state"]["effects"]["instances"][0]["definition"],
        "Full"
    );
    assert_eq!(state["state"]["universes"][0]["values"][1], 255);
    for message in [
        json!({"type": "SetEffectTarget", "name": "Glow",
            "target": {"type": "Fixture", "fixture": a.0}, "on": false}),
        json!({"type": "SetEffectTarget", "name": "Glow",
            "target": {"type": "Fixture", "fixture": a.0}, "on": true}),
        json!({"type": "SetEffectChannels", "name": "Glow", "output": "Value",
            "target": {"type": "Fixture", "fixture": a.0},
            "channels": [{"to": "Attribute", "attribute": "Intensity"}]}),
        json!({"type": "MoveEffectFixture", "name": "Glow", "fixture": a.0, "to": 0}),
        json!({"type": "SortEffectByStage", "name": "Glow"}),
        json!({"type": "SetEffectDirection", "name": "Glow", "direction": "Mirror"}),
        json!({"type": "SetEffectEachTarget", "name": "Glow", "on": true}),
    ] {
        let state = send(&mut socket, message.clone()).await;
        assert_eq!(state["type"], "State", "{message}");
    }
    let refused = send(
        &mut socket,
        json!({"type": "MoveEffectGroup", "name": "Glow", "group": "Front",
            "other": {"type": "Fixture", "fixture": a.0}, "after": true}),
    )
    .await;
    assert_eq!(refused["type"], "Error");
    // Every device gets the Direction and whether it applies (FR-972).
    let state = send(
        &mut socket,
        json!({"type": "SetEffectDirection", "name": "Glow", "direction": "CentreOut"}),
    )
    .await;
    let found = &state["state"]["effects"]["instances"][0];
    assert_eq!(found["direction"], "CentreOut");
    assert_eq!(found["each_target"], true);
    assert!(state["state"]["per_fixture_outputs"].is_null());
    let state = send(&mut socket, json!({"type": "StopEffect", "name": "Glow"})).await;
    assert!(state["state"]["running_effects"].is_null());
    send(
        &mut socket,
        json!({"type": "CopyEffectDefinition", "from": "Full", "to": "Two"}),
    )
    .await;
    let error = send(
        &mut socket,
        json!({"type": "RemoveEffectLane", "definition": "Two", "lane": "Value", "confirmed": false}),
    )
    .await;
    assert_eq!(error["type"], "Error");
    send(
        &mut socket,
        json!({"type": "RemoveEffectInstance", "name": "Glow"}),
    )
    .await;
    let state = send(
        &mut socket,
        json!({"type": "DeleteEffectDefinition", "name": "Two", "confirmed": false}),
    )
    .await;
    assert_eq!(
        state["state"]["effects"]["definitions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    drop(server);
    running.stop();
}
