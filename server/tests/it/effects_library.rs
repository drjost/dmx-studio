// The shared effect library of the server (ADR-0113): a definition stored from
// one show is copied into another, also after a restart. And the test run of
// the editor follows a definition that is renamed.

use crate::common;

use std::path::Path;
use std::time::Duration;

use common::{temp_dir, temp_path};
use dmx_studio::engine::{self, Engine};
use dmx_studio::output::Output;
use dmx_studio::projects::Folder;
use dmx_studio::store::ProjectStore;
use dmx_studio::web::{Assets, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// The next message of one of these types.
async fn next(socket: &mut Socket, kinds: &[&str]) -> Value {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                let value: Value = serde_json::from_str(&text).unwrap();
                if kinds.iter().any(|k| value["type"] == *k) {
                    return value;
                }
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("no message of {kinds:?}"))
}

async fn send(socket: &mut Socket, message: Value) {
    socket
        .send(Message::Text(message.to_string().into()))
        .await
        .unwrap();
}

/// The next state in which `ok` holds.
async fn state_where(socket: &mut Socket, ok: impl Fn(&Value) -> bool) -> Value {
    loop {
        let value = next(socket, &["State", "Error"]).await;
        assert_ne!(value["type"], "Error", "{value}");
        if ok(&value["state"]) {
            return value["state"].clone();
        }
    }
}

struct Server {
    _web: WebServer,
    _engine: engine::Running,
}

async fn start(store: &Path) -> (Server, Socket) {
    let running = engine::spawn(Engine::new(), Output::new().unwrap());
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let web = WebServer::start_with_projects(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
        ProjectStore::open(store).unwrap(),
        Folder::new(temp_dir("effect-library-folder")),
    )
    .unwrap();
    let url = format!("ws://{}/ws", web.local_addr());
    let socket = tokio_tungstenite::connect_async(&url).await.unwrap().0;
    (
        Server {
            _web: web,
            _engine: running,
        },
        socket,
    )
}

fn definitions(state: &Value) -> Vec<String> {
    state["effects"]["definitions"]
        .as_array()
        .map(|d| {
            d.iter()
                .map(|d| d["name"].as_str().unwrap().into())
                .collect()
        })
        .unwrap_or_default()
}

// @req FR-821
#[tokio::test(flavor = "multi_thread")]
async fn every_show_copies_a_definition_from_the_library() {
    let store = temp_path("effect-library").with_extension("db");
    let (server, mut socket) = start(&store).await;
    send(
        &mut socket,
        json!({"type": "NewEffectDefinition", "name": "Chase"}),
    )
    .await;
    state_where(&mut socket, |s| definitions(s) == ["Chase"]).await;

    send(
        &mut socket,
        json!({"type": "SaveEffectToLibrary", "name": "Chase"}),
    )
    .await;
    let library = next(&mut socket, &["EffectLibrary", "Error"]).await;
    assert_eq!(library["names"], json!(["Chase"]), "{library}");

    send(
        &mut socket,
        json!({"type": "CreateProject", "name": "Other"}),
    )
    .await;
    send(
        &mut socket,
        json!({"type": "SwitchProject", "name": "Other"}),
    )
    .await;
    state_where(&mut socket, |s| {
        s["project"] == "Other" && definitions(s).is_empty()
    })
    .await;
    send(
        &mut socket,
        json!({"type": "CopyEffectFromLibrary", "name": "Chase", "to": "Chase"}),
    )
    .await;
    state_where(&mut socket, |s| definitions(s) == ["Chase"]).await;

    // A definition of the show is never overwritten; another name is free.
    send(
        &mut socket,
        json!({"type": "CopyEffectFromLibrary", "name": "Chase", "to": "Chase"}),
    )
    .await;
    let refused = next(&mut socket, &["Error"]).await;
    assert!(refused["message"].as_str().unwrap().contains("Chase"));
    send(
        &mut socket,
        json!({"type": "CopyEffectFromLibrary", "name": "Chase", "to": "Chase 2"}),
    )
    .await;
    state_where(&mut socket, |s| definitions(s) == ["Chase", "Chase 2"]).await;

    for message in [
        json!({"type": "SaveEffectToLibrary", "name": "Missing"}),
        json!({"type": "CopyEffectFromLibrary", "name": "Missing", "to": "New"}),
    ] {
        send(&mut socket, message).await;
        let refused = next(&mut socket, &["Error"]).await;
        assert!(refused["message"].as_str().unwrap().contains("Missing"));
    }

    // A library edit changes no show until it is copied again.
    drop(socket);
    drop(server);
    let (_server, mut socket) = start(&store).await;
    send(&mut socket, json!({"type": "ListEffectLibrary"})).await;
    let library = next(&mut socket, &["EffectLibrary", "Error"]).await;
    assert_eq!(library["names"], json!(["Chase"]), "{library}");
}

// @req FR-999
#[tokio::test(flavor = "multi_thread")]
async fn the_test_run_follows_a_renamed_definition_and_tells_of_a_deleted_one() {
    let store = temp_path("effect-preview").with_extension("db");
    let (_server, mut socket) = start(&store).await;
    send(
        &mut socket,
        json!({"type": "NewEffectDefinition", "name": "Old"}),
    )
    .await;
    state_where(&mut socket, |s| definitions(s) == ["Old"]).await;
    send(
        &mut socket,
        json!({"type": "WatchEffect", "preview": {"definition": "Old", "inputs": {"Value": 9.0}}}),
    )
    .await;
    assert_eq!(
        next(&mut socket, &["EffectPreview"]).await["report"]["definition"],
        "Old"
    );

    send(
        &mut socket,
        json!({"type": "RenameEffectDefinition", "from": "Old", "to": "New"}),
    )
    .await;
    let moved = next(&mut socket, &["EffectPreviewMoved"]).await;
    assert_eq!(
        (&moved["from"], &moved["to"]),
        (&json!("Old"), &json!("New"))
    );
    // The run goes on under the new name with the same slider values.
    let report = next(&mut socket, &["EffectPreview"]).await["report"].clone();
    assert_eq!(report["definition"], "New");
    assert_eq!(report["values"][0][0], 9.0);

    send(
        &mut socket,
        json!({"type": "DeleteEffectDefinition", "name": "New", "confirmed": true}),
    )
    .await;
    let gone = next(&mut socket, &["EffectPreviewMoved"]).await;
    assert_eq!((&gone["from"], &gone["to"]), (&json!("New"), &Value::Null));
}

// @req FR-845
#[tokio::test(flavor = "multi_thread")]
async fn a_deleted_library_definition_is_gone_and_the_shows_keep_their_copies() {
    let store = temp_path("effect-library-delete").with_extension("db");
    let (server, mut socket) = start(&store).await;
    for name in ["Chase", "Glow"] {
        send(
            &mut socket,
            json!({"type": "NewEffectDefinition", "name": name}),
        )
        .await;
        state_where(&mut socket, |s| definitions(s).iter().any(|d| d == name)).await;
        send(
            &mut socket,
            json!({"type": "SaveEffectToLibrary", "name": name}),
        )
        .await;
        next(&mut socket, &["EffectLibrary"]).await;
    }

    // Without the confirmation of the operator nothing is removed.
    send(
        &mut socket,
        json!({"type": "DeleteEffectFromLibrary", "name": "Chase", "confirmed": false}),
    )
    .await;
    next(&mut socket, &["Error"]).await;
    send(
        &mut socket,
        json!({"type": "DeleteEffectFromLibrary", "name": "Chase", "confirmed": true}),
    )
    .await;
    let library = next(&mut socket, &["EffectLibrary", "Error"]).await;
    assert_eq!(library["names"], json!(["Glow"]), "{library}");

    // The show still has its definition.
    send(
        &mut socket,
        json!({"type": "RenameEffectDefinition", "from": "Chase", "to": "Kept"}),
    )
    .await;
    state_where(&mut socket, |s| definitions(s) == ["Kept", "Glow"]).await;

    send(
        &mut socket,
        json!({"type": "DeleteEffectFromLibrary", "name": "Chase", "confirmed": true}),
    )
    .await;
    let refused = next(&mut socket, &["Error"]).await;
    assert!(refused["message"].as_str().unwrap().contains("Chase"));

    drop(socket);
    drop(server);
    let (_server, mut socket) = start(&store).await;
    send(&mut socket, json!({"type": "ListEffectLibrary"})).await;
    let library = next(&mut socket, &["EffectLibrary", "Error"]).await;
    assert_eq!(library["names"], json!(["Glow"]), "{library}");
}
