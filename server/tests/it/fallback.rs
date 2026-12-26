// Choosing the fallback look (US-029).

use crate::common;

use std::time::Duration;

use common::fixture_type;
use dmx_studio::engine::{self, Attribute, Engine, FixtureId, Percent, Running};
use dmx_studio::output::Output;
use dmx_studio::web::{Assets, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// A dimmer with the scenes "Work light" (80 %) and "House" (40 %).
fn show_with_two_scenes() -> (Engine, FixtureId) {
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    let id = engine.add_fixture("D", &dimmer, "Standard", 1, 1).unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(80.0));
    engine
        .save_scene("Work light", &[id], Duration::ZERO)
        .unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(40.0));
    engine.save_scene("House", &[id], Duration::ZERO).unwrap();
    (engine, id)
}

// @req US-029, FR-069
#[test]
fn a_chosen_scene_is_the_fallback_look() {
    let (mut engine, _) = show_with_two_scenes();

    engine.set_fallback(Some("Work light")).unwrap();

    assert_eq!(engine.fallback(), Some("Work light"));
}

// @req US-029, FR-069
#[test]
fn choosing_another_scene_replaces_the_fallback_look() {
    let (mut engine, _) = show_with_two_scenes();
    engine.set_fallback(Some("Work light")).unwrap();

    engine.set_fallback(Some("House")).unwrap();

    assert_eq!(engine.fallback(), Some("House"));
    assert!(engine.scenes().iter().any(|s| s.name == "Work light"));
}

// @req FR-069
#[test]
fn an_unknown_scene_cannot_be_the_fallback_look() {
    let (mut engine, _) = show_with_two_scenes();

    let error = engine.set_fallback(Some("Party")).unwrap_err();

    assert!(error.0.contains("Party"), "{error}");
    assert_eq!(engine.fallback(), None);
}

// @req FR-069
#[test]
fn the_fallback_look_can_be_cleared() {
    let (mut engine, _) = show_with_two_scenes();
    engine.set_fallback(Some("Work light")).unwrap();

    engine.set_fallback(None).unwrap();

    assert_eq!(engine.fallback(), None);
}

// @req FR-069
#[test]
fn a_renamed_fallback_scene_stays_the_fallback_look() {
    let (mut engine, _) = show_with_two_scenes();
    engine.set_fallback(Some("Work light")).unwrap();

    engine.rename_scene("Work light", "Safety").unwrap();

    assert_eq!(engine.fallback(), Some("Safety"));
}

// @req US-029, FR-084
#[test]
fn deleting_the_fallback_scene_leaves_no_fallback_look() {
    let (mut engine, _) = show_with_two_scenes();
    engine.set_fallback(Some("Work light")).unwrap();

    engine.delete_scene("Work light").unwrap();

    assert_eq!(engine.fallback(), None);
}

fn start(engine: Engine) -> (WebServer, Running) {
    let running = engine::spawn(engine, Output::new().unwrap());
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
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

/// Waits until a state arrives whose fallback look is `wanted`.
async fn fallback_becomes(socket: &mut Socket, wanted: Value) -> bool {
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let Some(Ok(Message::Text(text))) = socket.next().await else {
                return false;
            };
            let value: Value = serde_json::from_str(&text).unwrap();
            if value["type"] == "State" && value["state"]["fallback"] == wanted {
                return true;
            }
        }
    })
    .await
    .unwrap_or(false)
}

// @req US-029, FR-069, FR-084
#[tokio::test(flavor = "multi_thread")]
async fn every_device_shows_the_fallback_look_and_its_deletion() {
    let (engine, _) = show_with_two_scenes();
    let (server, running) = start(engine);
    let mut a = connect(&server).await;
    let mut b = connect(&server).await;

    send(
        &mut a,
        json!({"type": "SetFallback", "scene": "Work light"}),
    )
    .await;
    assert!(
        fallback_becomes(&mut b, json!("Work light")).await,
        "chosen"
    );

    send(&mut a, json!({"type": "DeleteScene", "name": "Work light"})).await;
    assert!(fallback_becomes(&mut b, Value::Null).await, "deleted");
    running.stop();
}
