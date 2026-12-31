// Output settings from any device (US-021).

use crate::common;

use std::net::UdpSocket;
use std::time::{Duration, Instant};

use common::{drain, node, parse_art_dmx, receive_art_dmx, receive_sacn};
use dmx_studio::engine::{self, Engine, Running};
use dmx_studio::output::Output;
use dmx_studio::web::{Assets, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

fn start() -> (WebServer, Running) {
    let running = engine::spawn(Engine::new(), Output::new().unwrap());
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
    let url = format!("ws://{}/ws", server.local_addr());
    tokio_tungstenite::connect_async(url).await.unwrap().0
}

async fn next_message(socket: &mut Socket) -> Value {
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                return serde_json::from_str(&text).unwrap();
            }
        }
    })
    .await
    .expect("message in time")
}

/// Waits for a state that fulfils `check`.
async fn state_where(socket: &mut Socket, check: impl Fn(&Value) -> bool) -> Value {
    loop {
        let message = next_message(socket).await;
        if message["type"] == "State" && check(&message["state"]) {
            return message["state"].clone();
        }
    }
}

async fn send(socket: &mut Socket, message: Value) {
    socket
        .send(Message::Text(message.to_string().into()))
        .await
        .unwrap();
}

fn route_of(state: &Value, universe: u64) -> Value {
    state["universes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["universe"] == universe)
        .map(|u| u["route"].clone())
        .unwrap_or(Value::Null)
}

async fn add_full_dimmer(socket: &mut Socket, universe: u16) {
    send(
        socket,
        json!({"type": "AddFixture", "name": "D", "type_name": "Generic dimmer",
               "mode": "1 channel", "universe": universe, "address": 1}),
    )
    .await;
    let state = state_where(socket, |s| !s["fixtures"].as_array().unwrap().is_empty()).await;
    let id = state["fixtures"][0]["id"].clone();
    send(
        socket,
        json!({"type": "Set", "fixtures": [id], "attribute": "Intensity", "level": 100.0}),
    )
    .await;
}

// @req US-021, FR-044
#[tokio::test(flavor = "multi_thread")]
async fn a_universe_assigned_to_art_net_is_sent_to_the_target() {
    let (server, running) = start();
    let (node_socket, target) = node();
    let mut device = connect(&server).await;
    add_full_dimmer(&mut device, 1).await;

    send(
        &mut device,
        json!({"type": "Assign", "universe": 1,
               "route": {"protocol": "ArtNet", "target": target.to_string(), "port_address": 0}}),
    )
    .await;

    let state = state_where(&mut device, |s| !route_of(s, 1).is_null()).await;
    assert_eq!(route_of(&state, 1)["target"], target.to_string());
    let value = tokio::task::spawn_blocking(move || receive_art_dmx(&node_socket))
        .await
        .unwrap()
        .expect("ArtDmx at the target");
    assert_eq!(value.1[0], 255);
    running.stop();
}

/// Whether an ArtDmx packet of `port_address` waits at the non-blocking
/// `socket`; takes every waiting packet.
fn art_dmx_waits(socket: &UdpSocket, port_address: u16) -> bool {
    let mut buffer = [0u8; 1024];
    let mut found = false;
    while let Ok((length, _)) = socket.recv_from(&mut buffer) {
        found |= parse_art_dmx(&buffer[..length]).is_some_and(|(p, _)| p == port_address);
    }
    found
}

// @req US-021, FR-044
#[tokio::test(flavor = "multi_thread")]
async fn a_universe_changed_to_sacn_is_no_longer_sent_as_art_net() {
    // Numbers no other test uses: a server of another test can still send to
    // a port that was freed and given to a node of this one.
    const PORT_ADDRESS: u16 = 0x2b17;
    const SACN_UNIVERSE: u16 = 4711;
    // Many times the 25 ms between two frames.
    const SILENCE: Duration = Duration::from_millis(500);
    const SILENT_FRAMES: u32 = 20;

    let (server, running) = start();
    let (art_net_node, art_net_target) = node();
    let (sacn_node, sacn_target) = node();
    art_net_node.set_nonblocking(true).unwrap();
    let mut device = connect(&server).await;
    add_full_dimmer(&mut device, 2).await;
    send(
        &mut device,
        json!({"type": "Assign", "universe": 2,
               "route": {"protocol": "ArtNet", "target": art_net_target.to_string(),
                         "port_address": PORT_ADDRESS}}),
    )
    .await;
    state_where(&mut device, |s| route_of(s, 2)["protocol"] == "ArtNet").await;
    let end = Instant::now() + Duration::from_secs(10);
    while !art_dmx_waits(&art_net_node, PORT_ADDRESS) {
        assert!(Instant::now() < end, "Art-Net before the change");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    send(
        &mut device,
        json!({"type": "Assign", "universe": 2,
               "route": {"protocol": "Sacn", "universe": SACN_UNIVERSE, "priority": 100,
                         "target": sacn_target.to_string()}}),
    )
    .await;
    state_where(&mut device, |s| route_of(s, 2)["protocol"] == "Sacn").await;

    // Frames on their way may still arrive. From then on the server has to
    // send sACN for a while without any Art-Net in between.
    tokio::task::spawn_blocking(move || {
        let end = Instant::now() + Duration::from_secs(10);
        let mut since = Instant::now();
        let mut frames = 0;
        drain(&sacn_node);
        while frames < SILENT_FRAMES || since.elapsed() < SILENCE {
            assert!(
                Instant::now() < end,
                "Art-Net still sent or no sACN after the change: {frames} quiet frames"
            );
            let sacn = receive_sacn(&sacn_node);
            if art_dmx_waits(&art_net_node, PORT_ADDRESS) {
                // Old frames of sACN must not count for the next silence.
                drain(&sacn_node);
                since = Instant::now();
                frames = 0;
            } else if let Some((universe, priority, data)) = sacn
                && universe == SACN_UNIVERSE
            {
                assert_eq!((priority, data[0]), (100, 255));
                frames += 1;
            }
        }
    })
    .await
    .unwrap();
    running.stop();
}

// @req US-021, FR-048
#[tokio::test(flavor = "multi_thread")]
async fn the_other_device_shows_a_changed_setting() {
    let (server, running) = start();
    let mut a = connect(&server).await;
    let mut b = connect(&server).await;

    send(
        &mut a,
        json!({"type": "Assign", "universe": 3,
               "route": {"protocol": "Sacn", "universe": 7, "priority": 90, "target": null}}),
    )
    .await;

    let state = state_where(&mut b, |s| !route_of(s, 3).is_null()).await;
    assert_eq!(
        route_of(&state, 3),
        json!({"protocol": "Sacn", "universe": 7, "priority": 90, "target": null})
    );
    running.stop();
}

// @req US-021, FR-047
#[tokio::test(flavor = "multi_thread")]
async fn invalid_settings_are_rejected_and_named() {
    let (server, running) = start();
    let mut device = connect(&server).await;

    let invalid = [
        (
            json!({"protocol": "ArtNet", "target": "192.168.1.300", "port_address": 0}),
            "192.168.1.300",
        ),
        (
            json!({"protocol": "ArtNet", "target": "10.0.0.1:70000", "port_address": 0}),
            "10.0.0.1:70000",
        ),
        (
            json!({"protocol": "ArtNet", "target": "10.0.0.1", "port_address": 40000}),
            "40000",
        ),
        (
            json!({"protocol": "Sacn", "universe": 0, "priority": 100, "target": null}),
            "0",
        ),
        (
            json!({"protocol": "Sacn", "universe": 64000, "priority": 100, "target": null}),
            "64000",
        ),
        (
            json!({"protocol": "Sacn", "universe": 1, "priority": 201, "target": null}),
            "201",
        ),
    ];
    for (route, named) in invalid {
        send(
            &mut device,
            json!({"type": "Assign", "universe": 1, "route": route}),
        )
        .await;
        let message = loop {
            let message = next_message(&mut device).await;
            if message["type"] == "Error" {
                break message;
            }
            assert!(route_of(&message["state"], 1).is_null(), "output unchanged");
        };
        assert!(
            message["message"].as_str().unwrap().contains(named),
            "{named}: {message}"
        );
    }
    running.stop();
}
