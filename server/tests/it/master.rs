// Choosing the master device (US-031, ADR-0025).

use crate::common;

use std::path::Path;
use std::time::Duration;

use common::temp_dir;
use dmx_studio::engine::{self, Engine, Running};
use dmx_studio::output::Output;
use dmx_studio::projects::Folder;
use dmx_studio::store::ProjectStore;
use dmx_studio::web::{Assets, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

fn assets() -> Assets {
    Assets::Dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client"))
}

fn start() -> (WebServer, Running) {
    let running = engine::spawn(Engine::new(), Output::new().unwrap());
    let server =
        WebServer::start("127.0.0.1:0".parse().unwrap(), assets(), running.handle()).unwrap();
    (server, running)
}

/// Starts a server that keeps its settings in `show_file`.
fn start_with_store(show_file: &Path) -> (WebServer, Running) {
    let running = engine::spawn(Engine::new(), Output::new().unwrap());
    let store = ProjectStore::open(show_file).unwrap();
    let folder = Folder::new(show_file.parent().unwrap().join("projects"));
    let server = WebServer::start_with_projects(
        "127.0.0.1:0".parse().unwrap(),
        assets(),
        running.handle(),
        store,
        folder,
    )
    .unwrap();
    (server, running)
}

async fn send(socket: &mut Socket, message: Value) {
    socket
        .send(Message::Text(message.to_string().into()))
        .await
        .unwrap();
}

/// Connects like a browser and names the device by its device ID.
async fn device(server: &WebServer, device_id: &str) -> Socket {
    let addr = server.local_addr();
    let mut request = format!("ws://{addr}/ws").into_client_request().unwrap();
    request
        .headers_mut()
        .insert("Origin", format!("http://{addr}").parse().unwrap());
    let mut socket = tokio_tungstenite::connect_async(request).await.unwrap().0;
    send(
        &mut socket,
        json!({"type": "Hello", "device_id": device_id}),
    )
    .await;
    socket
}

/// The next master status within `wait`, skipping other messages.
async fn master_within(socket: &mut Socket, wait: Duration) -> Option<Value> {
    tokio::time::timeout(wait, async {
        loop {
            let Some(Ok(message)) = socket.next().await else {
                return None;
            };
            if let Message::Text(text) = message {
                let value: Value = serde_json::from_str(&text).unwrap();
                if value["type"] == "Master" {
                    return Some(value);
                }
            }
        }
    })
    .await
    .ok()
    .flatten()
}

/// Whether the device is the master device, after its next master status.
async fn is_master(socket: &mut Socket) -> bool {
    let status = master_within(socket, Duration::from_secs(3))
        .await
        .expect("a master status in time");
    status["master"].as_bool().expect("master is a flag")
}

/// Waits until the device shows that its master role is `wanted`.
async fn master_becomes(socket: &mut Socket, wanted: bool) -> bool {
    tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(status) = master_within(socket, Duration::from_secs(3)).await {
            if status["master"] == wanted {
                return true;
            }
        }
        false
    })
    .await
    .unwrap_or(false)
}

/// The last master status the device shows once no new one has arrived for
/// a while; `last` is the status it showed before.
async fn settled_master(socket: &mut Socket, mut last: bool) -> bool {
    while let Some(status) = master_within(socket, Duration::from_millis(800)).await {
        last = status["master"].as_bool().expect("master is a flag");
    }
    last
}

// @req US-031, FR-072, FR-073
#[tokio::test(flavor = "multi_thread")]
async fn the_first_device_becomes_the_master_device_and_the_next_does_not() {
    let (server, running) = start();

    let mut phone = device(&server, "phone").await;
    assert!(
        is_master(&mut phone).await,
        "the phone is the master device"
    );

    let mut tablet = device(&server, "tablet").await;
    assert!(!is_master(&mut tablet).await, "the tablet is not");
    running.stop();
}

// @req US-031, FR-074, FR-073
#[tokio::test(flavor = "multi_thread")]
async fn another_device_takes_over_the_master_role_and_the_previous_one_shows_the_loss() {
    let (server, running) = start();
    let mut phone = device(&server, "phone").await;
    assert!(is_master(&mut phone).await);
    let mut tablet = device(&server, "tablet").await;
    assert!(!is_master(&mut tablet).await);

    send(&mut tablet, json!({"type": "TakeMaster"})).await;

    assert!(
        master_becomes(&mut tablet, true).await,
        "the tablet is master"
    );
    assert!(master_becomes(&mut phone, false).await, "the phone lost it");
    running.stop();
}

// @req US-031, FR-074
#[tokio::test(flavor = "multi_thread")]
async fn two_devices_taking_over_at_the_same_time_end_with_exactly_one_master_device() {
    let (server, running) = start();
    let mut laptop = device(&server, "laptop").await;
    assert!(is_master(&mut laptop).await);
    let mut phone = device(&server, "phone").await;
    let mut tablet = device(&server, "tablet").await;
    let phone_before = is_master(&mut phone).await;
    let tablet_before = is_master(&mut tablet).await;

    let take = json!({"type": "TakeMaster"});
    let (a, b) = tokio::join!(
        phone.send(Message::Text(take.to_string().into())),
        tablet.send(Message::Text(take.to_string().into())),
    );
    a.unwrap();
    b.unwrap();

    let phone_master = settled_master(&mut phone, phone_before).await;
    let tablet_master = settled_master(&mut tablet, tablet_before).await;
    let laptop_master = settled_master(&mut laptop, true).await;
    assert!(
        phone_master != tablet_master,
        "phone {phone_master}, tablet {tablet_master}"
    );
    assert!(!laptop_master, "the laptop lost the role");
    running.stop();
}

// @req US-031, FR-079
#[tokio::test(flavor = "multi_thread")]
async fn the_master_device_is_recognised_when_it_reconnects() {
    let (server, running) = start();
    let mut phone = device(&server, "phone").await;
    assert!(is_master(&mut phone).await);
    let mut tablet = device(&server, "tablet").await;
    assert!(!is_master(&mut tablet).await);

    phone.close(None).await.unwrap();
    drop(phone);
    let mut phone = device(&server, "phone").await;

    assert!(is_master(&mut phone).await, "the phone is master again");
    running.stop();
}

// @req US-031, FR-079
#[tokio::test(flavor = "multi_thread")]
async fn the_master_device_is_kept_over_a_restart_of_the_server() {
    let folder = temp_dir("master-restart");
    let show_file = folder.join("show.db");
    {
        let (server, running) = start_with_store(&show_file);
        let mut phone = device(&server, "phone").await;
        assert!(is_master(&mut phone).await);
        let mut tablet = device(&server, "tablet").await;
        assert!(!is_master(&mut tablet).await);
        send(&mut tablet, json!({"type": "TakeMaster"})).await;
        assert!(master_becomes(&mut tablet, true).await);
        let _ = phone.close(None).await;
        let _ = tablet.close(None).await;
        drop(server);
        running.stop();
    }

    let (server, running) = start_with_store(&show_file);
    let mut phone = device(&server, "phone").await;
    assert!(!is_master(&mut phone).await, "the phone connects first");
    let mut stranger = device(&server, "new-id").await;
    assert!(!is_master(&mut stranger).await, "a new device ID");
    let mut tablet = device(&server, "tablet").await;
    assert!(is_master(&mut tablet).await, "the tablet is still master");
    running.stop();
    let _ = std::fs::remove_dir_all(folder);
}

// @req FR-079
#[test]
fn the_show_file_keeps_the_device_id_of_the_master_device() {
    let folder = temp_dir("master-store");
    let show_file = folder.join("show.db");
    {
        let mut store = ProjectStore::open(&show_file).unwrap();
        assert_eq!(store.master_device(), None);
        store.set_master_device("tablet").unwrap();
    }

    let store = ProjectStore::open(&show_file).unwrap();

    assert_eq!(store.master_device().as_deref(), Some("tablet"));
    drop(store);
    let _ = std::fs::remove_dir_all(folder);
}
