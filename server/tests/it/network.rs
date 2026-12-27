// Network settings of the server changed from a device, without locking the
// operator out (US-022). Nothing here changes the network configuration of
// this computer: the addresses come from a fake system and every port and
// address is one of the loopback network.

use crate::common;

use std::net::{Ipv4Addr, SocketAddr, TcpListener, UdpSocket};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{parse_art_dmx, temp_dir, temp_path};
use dmx_studio::engine::{self, Engine, Running};
use dmx_studio::mdns::HostName;
use dmx_studio::network::{NetworkSettings, System};
use dmx_studio::output::Output;
use dmx_studio::projects::Folder;
use dmx_studio::store::ProjectStore;
use dmx_studio::web::{Assets, NetworkOptions, Parts, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// The addresses of a computer with two network interfaces, both in the
/// loopback network.
struct TwoInterfaces;

impl System for TwoInterfaces {
    fn local_addresses(&self) -> Vec<Ipv4Addr> {
        vec![Ipv4Addr::new(127, 0, 0, 1), Ipv4Addr::new(127, 0, 0, 2)]
    }
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

struct Server {
    web: WebServer,
    running: Running,
    port: u16,
}

/// Starts a server on a free port. Another test can take the chosen port
/// before the server binds it, so a taken port is tried again with a new one.
fn start_with(trial: Duration, projects: impl Fn() -> Option<(ProjectStore, Folder)>) -> Server {
    let running = engine::spawn(Engine::new(), Output::new().unwrap());
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let mut attempts = 0;
    loop {
        let port = free_port();
        let started = WebServer::start_with(
            SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
            Assets::Dir(assets.clone()),
            running.handle(),
            Parts {
                projects: projects(),
                network: Some(NetworkOptions {
                    settings: NetworkSettings {
                        web_port: port,
                        output_address: None,
                    },
                    trial,
                    system: Arc::new(TwoInterfaces),
                    host_name: Some(HostName::new("dmx-studio")),
                }),
                ..Parts::default()
            },
        );
        match started {
            Ok(web) => return Server { web, running, port },
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && attempts < 10 => attempts += 1,
            Err(e) => panic!("server did not start: {e}"),
        }
    }
}

fn start(trial: Duration) -> Server {
    start_with(trial, || None)
}

async fn connect(port: u16) -> Socket {
    try_connect(port).await.expect("connects")
}

async fn try_connect(port: u16) -> Option<Socket> {
    let url = format!("ws://127.0.0.1:{port}/ws");
    tokio_tungstenite::connect_async(url)
        .await
        .ok()
        .map(|(s, _)| s)
}

async fn next_message(socket: &mut Socket) -> Value {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                return serde_json::from_str(&text).unwrap();
            }
        }
    })
    .await
    .expect("message in time")
}

/// Waits for a network status that fulfils `check`.
async fn network_where(socket: &mut Socket, check: impl Fn(&Value) -> bool) -> Value {
    loop {
        let message = next_message(socket).await;
        if message["type"] == "Network" && check(&message["status"]) {
            return message["status"].clone();
        }
    }
}

async fn error_of(socket: &mut Socket) -> String {
    loop {
        let message = next_message(socket).await;
        if message["type"] == "Error" {
            return message["message"].as_str().unwrap().to_string();
        }
    }
}

async fn send(socket: &mut Socket, message: Value) {
    socket
        .send(Message::Text(message.to_string().into()))
        .await
        .unwrap();
}

async fn set_network(socket: &mut Socket, web_port: u16, output_address: Option<&str>) {
    send(
        socket,
        json!({"type": "SetNetwork", "settings": {"web_port": web_port, "output_address": output_address}}),
    )
    .await;
}

async fn index_served(port: u16) -> bool {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let Ok(mut stream) = tokio::net::TcpStream::connect(("127.0.0.1", port)).await else {
        return false;
    };
    let request = format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    if stream.write_all(request.as_bytes()).await.is_err() {
        return false;
    }
    let mut answer = String::new();
    let _ = stream.read_to_string(&mut answer).await;
    answer.starts_with("HTTP/1.1 200")
}

// ------------------------------------------------------- US-022: the web port

// @req US-022, FR-045
#[tokio::test]
async fn every_device_learns_the_new_web_port_and_the_user_interface_is_served_there() {
    let server = start(Duration::from_secs(5));
    let mut phone = connect(server.port).await;
    let mut laptop = connect(server.port).await;
    let status = network_where(&mut phone, |_| true).await;
    assert_eq!(status["settings"]["web_port"], server.port);
    assert_eq!(status["addresses"], json!(["127.0.0.1", "127.0.0.2"]));

    let new_port = free_port();
    set_network(&mut phone, new_port, None).await;
    for device in [&mut phone, &mut laptop] {
        let status = network_where(device, |s| s["trial"].is_object()).await;
        assert_eq!(status["settings"]["web_port"], new_port);
        assert_eq!(status["trial"]["previous"]["web_port"], server.port);
        let left = status["trial"]["revert_in_ms"].as_u64().unwrap();
        assert!(left > 0 && left <= 5000, "{left} ms");
    }
    assert!(
        index_served(new_port).await,
        "user interface on the new port"
    );
}

// @req US-022, FR-045, FR-046
#[tokio::test]
async fn a_device_that_connects_through_the_new_web_port_keeps_the_new_settings() {
    let trial = Duration::from_millis(500);
    let server = start(trial);
    let mut phone = connect(server.port).await;
    let new_port = free_port();
    set_network(&mut phone, new_port, None).await;
    network_where(&mut phone, |s| s["trial"].is_object()).await;

    let mut moved = connect(new_port).await;
    let status = network_where(&mut moved, |_| true).await;
    assert!(status["trial"].is_null(), "{status}");
    assert_eq!(status["settings"]["web_port"], new_port);
    network_where(&mut phone, |s| s["trial"].is_null()).await;

    tokio::time::sleep(trial * 2).await;
    assert!(index_served(new_port).await, "the new port stays");
    assert!(
        try_connect(server.port).await.is_none(),
        "the old port is closed"
    );
    let _ = server.web.local_addr();
}

// @req US-022, FR-046
#[tokio::test]
async fn without_a_device_on_the_new_web_port_the_previous_settings_return() {
    let trial = Duration::from_millis(400);
    let server = start(trial);
    let mut phone = connect(server.port).await;
    let new_port = free_port();
    let changed = Instant::now();
    set_network(&mut phone, new_port, None).await;
    network_where(&mut phone, |s| s["trial"].is_object()).await;

    let status = network_where(&mut phone, |s| s["reverted"] == true).await;
    assert!(changed.elapsed() >= trial, "{:?}", changed.elapsed());
    assert!(status["trial"].is_null());
    assert_eq!(status["settings"]["web_port"], server.port);
    assert!(
        try_connect(new_port).await.is_none(),
        "the new port is closed"
    );
    assert!(index_served(server.port).await, "the old port still serves");
}

// @req FR-046
#[test]
fn the_previous_settings_return_after_60_seconds() {
    assert_eq!(dmx_studio::network::TRIAL, Duration::from_secs(60));
    assert_eq!(NetworkOptions::default().trial, Duration::from_secs(60));
}

// @req US-022, FR-045
#[tokio::test]
async fn invalid_settings_are_refused_and_nothing_changes() {
    let server = start(Duration::from_secs(5));
    let mut phone = connect(server.port).await;
    network_where(&mut phone, |_| true).await;

    set_network(&mut phone, 0, None).await;
    assert!(error_of(&mut phone).await.contains("web port"));

    set_network(&mut phone, server.port, Some("192.0.2.7")).await;
    assert!(error_of(&mut phone).await.contains("192.0.2.7"));

    set_network(&mut phone, server.port, Some("stage")).await;
    assert!(error_of(&mut phone).await.contains("stage"));

    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let taken_port = taken.local_addr().unwrap().port();
    set_network(&mut phone, taken_port, None).await;
    assert!(error_of(&mut phone).await.contains(&taken_port.to_string()));

    // No change was tried: a valid one is still accepted.
    let new_port = free_port();
    set_network(&mut phone, new_port, None).await;
    let status = network_where(&mut phone, |s| s["trial"].is_object()).await;
    assert_eq!(status["trial"]["previous"]["web_port"], server.port);
}

// @req US-022, FR-045
#[tokio::test]
async fn a_second_change_waits_until_the_first_is_kept_or_returned() {
    let server = start(Duration::from_secs(5));
    let mut phone = connect(server.port).await;
    set_network(&mut phone, free_port(), None).await;
    network_where(&mut phone, |s| s["trial"].is_object()).await;
    set_network(&mut phone, free_port(), None).await;
    assert!(error_of(&mut phone).await.contains("still being tried"));
}

// --------------------------------------------- US-022: the output interface

/// A node on 127.0.0.1 that tells from which address the DMX comes.
fn node() -> (UdpSocket, SocketAddr) {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    socket
        .set_read_timeout(Some(Duration::from_millis(200)))
        .unwrap();
    let addr = socket.local_addr().unwrap();
    (socket, addr)
}

/// Waits up to 2 seconds for DMX from `source`.
fn dmx_from(socket: &UdpSocket, source: Ipv4Addr) -> bool {
    let end = Instant::now() + Duration::from_secs(2);
    let mut buffer = [0u8; 1024];
    while Instant::now() < end {
        if let Ok((length, from)) = socket.recv_from(&mut buffer)
            && parse_art_dmx(&buffer[..length]).is_some()
            && from.ip() == source
        {
            return true;
        }
    }
    false
}

async fn route_to(socket: &mut Socket, node: SocketAddr) {
    send(
        socket,
        json!({"type": "Assign", "universe": 1, "route": {"protocol": "ArtNet", "target": node.to_string(), "port_address": 0}}),
    )
    .await;
}

// @req US-022, FR-045
#[tokio::test]
async fn dmx_leaves_through_the_chosen_interface() {
    let server = start(Duration::from_secs(5));
    let (node, node_addr) = node();
    let mut phone = connect(server.port).await;
    route_to(&mut phone, node_addr).await;
    assert!(dmx_from(&node, Ipv4Addr::new(127, 0, 0, 1)));

    set_network(&mut phone, server.port, Some("127.0.0.2")).await;
    let status = network_where(&mut phone, |s| s["trial"].is_object()).await;
    assert_eq!(status["settings"]["output_address"], "127.0.0.2");
    assert!(dmx_from(&node, Ipv4Addr::new(127, 0, 0, 2)));
    drop(server.running);
}

// @req US-022, FR-046
#[tokio::test]
async fn the_previous_interface_returns_without_a_device_in_time() {
    let server = start(Duration::from_millis(400));
    let (node, node_addr) = node();
    let mut phone = connect(server.port).await;
    route_to(&mut phone, node_addr).await;
    set_network(&mut phone, server.port, Some("127.0.0.2")).await;
    network_where(&mut phone, |s| s["trial"].is_object()).await;
    assert!(dmx_from(&node, Ipv4Addr::new(127, 0, 0, 2)));

    let status = network_where(&mut phone, |s| s["reverted"] == true).await;
    assert!(status["settings"]["output_address"].is_null());
    common::drain(&node);
    assert!(dmx_from(&node, Ipv4Addr::new(127, 0, 0, 1)));
}

// @req US-022, FR-045
#[tokio::test]
async fn kept_settings_are_stored_in_the_show_file() {
    let path = temp_path("network").with_extension("db");
    let store = ProjectStore::open(&path).unwrap();
    assert_eq!(store.network(), NetworkSettings::default());
    drop(store);
    let folder = Folder::new(temp_dir("network-folder"));
    let server = start_with(Duration::from_secs(5), || {
        Some((ProjectStore::open(&path).unwrap(), folder.clone()))
    });
    let mut phone = connect(server.port).await;
    let new_port = free_port();
    set_network(&mut phone, new_port, Some("127.0.0.2")).await;
    network_where(&mut phone, |s| s["trial"].is_object()).await;
    let mut moved = connect(new_port).await;
    network_where(&mut moved, |s| s["trial"].is_null()).await;

    let end = Instant::now() + Duration::from_secs(2);
    loop {
        let kept = ProjectStore::open(&path).unwrap().network();
        if kept.web_port == new_port {
            assert_eq!(kept.output_address.as_deref(), Some("127.0.0.2"));
            break;
        }
        assert!(Instant::now() < end, "not stored: {kept:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

// ------------------------------------------------- US-023: the host name

// @req US-023, FR-050
#[tokio::test]
async fn the_host_name_is_shown_changed_on_one_device_and_kept_in_the_show_file() {
    let path = temp_path("host-name").with_extension("db");
    let store = ProjectStore::open(&path).unwrap();
    assert_eq!(store.host_name(), "dmx-studio");
    drop(store);
    let folder = Folder::new(temp_dir("host-name-folder"));
    let server = start_with(Duration::from_secs(5), || {
        Some((ProjectStore::open(&path).unwrap(), folder.clone()))
    });
    let mut phone = connect(server.port).await;
    let mut laptop = connect(server.port).await;
    let status = network_where(&mut phone, |_| true).await;
    assert_eq!(status["host_name"], "dmx-studio");

    send(
        &mut phone,
        json!({"type": "SetHostName", "name": "Stage-Left.local"}),
    )
    .await;
    for device in [&mut phone, &mut laptop] {
        network_where(device, |s| s["host_name"] == "stage-left").await;
    }
    let end = Instant::now() + Duration::from_secs(2);
    while ProjectStore::open(&path).unwrap().host_name() != "stage-left" {
        assert!(Instant::now() < end, "host name not stored");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

// @req US-023, FR-050
#[tokio::test]
async fn an_invalid_host_name_is_refused() {
    let server = start(Duration::from_secs(5));
    let mut phone = connect(server.port).await;
    network_where(&mut phone, |_| true).await;
    for name in ["", "stage left", "-stage", "über"] {
        send(&mut phone, json!({"type": "SetHostName", "name": name})).await;
        assert!(error_of(&mut phone).await.contains("host name"), "{name}");
    }
}
