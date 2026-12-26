// Several devices operating one show (US-004).

use crate::common;

use std::time::{Duration, Instant};

use common::{drain, node, receive_art_dmx};
use dmx_studio::engine::{self, Engine, Running};
use dmx_studio::output::{Output, Route};
use dmx_studio::web::{Assets, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{Error, Message};

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

fn start(output: Output) -> (WebServer, Running) {
    let running = engine::spawn(Engine::new(), output);
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let server = WebServer::start(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
    )
    .unwrap();
    (server, running)
}

/// Connects like a browser on a page that the server delivered.
async fn connect(server: &WebServer) -> Socket {
    let addr = server.local_addr();
    let mut request = format!("ws://{addr}/ws").into_client_request().unwrap();
    request
        .headers_mut()
        .insert("Origin", format!("http://{addr}").parse().unwrap());
    tokio_tungstenite::connect_async(request)
        .await
        .expect("connected")
        .0
}

async fn next_state(socket: &mut Socket) -> Value {
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if let Message::Text(text) = socket.next().await.expect("open").expect("message") {
                let value: Value = serde_json::from_str(&text).unwrap();
                if value["type"] == "State" {
                    return value["state"].clone();
                }
            }
        }
    })
    .await
    .expect("state in time")
}

async fn send(socket: &mut Socket, message: Value) {
    socket
        .send(Message::Text(message.to_string().into()))
        .await
        .unwrap();
}

async fn add_dimmer(socket: &mut Socket) -> Value {
    send(
        socket,
        json!({"type": "AddFixture", "name": "D", "type_name": "Generic dimmer",
               "mode": "1 channel", "universe": 1, "address": 1}),
    )
    .await;
    loop {
        let state = next_state(socket).await;
        if let Some(fixture) = state["fixtures"].get(0) {
            return fixture["id"].clone();
        }
    }
}

// @req US-004, FR-009
#[tokio::test(flavor = "multi_thread")]
async fn a_change_on_one_device_appears_on_the_other() {
    let (server, running) = start(Output::new().unwrap());
    let mut a = connect(&server).await;
    let mut b = connect(&server).await;
    next_state(&mut b).await;

    let id = add_dimmer(&mut a).await;
    send(
        &mut a,
        json!({"type": "Set", "fixtures": [id], "attribute": "Intensity", "level": 70.0}),
    )
    .await;

    let shown = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let state = next_state(&mut b).await;
            if state["fixtures"][0]["levels"]["Intensity"] == 70.0 {
                return true;
            }
        }
    })
    .await;
    assert_eq!(shown, Ok(true));
    running.stop();
}

// @req US-004, FR-010
#[tokio::test(flavor = "multi_thread")]
async fn the_output_continues_after_the_last_device_disconnects() {
    let (node_socket, target) = node();
    let mut output = Output::new().unwrap();
    output.assign(
        1,
        Route::ArtNet {
            target,
            port_address: 0,
        },
    );
    let (server, running) = start(output);
    let mut socket = connect(&server).await;
    let id = add_dimmer(&mut socket).await;
    send(
        &mut socket,
        json!({"type": "Set", "fixtures": [id], "attribute": "Intensity", "level": 100.0}),
    )
    .await;
    next_state(&mut socket).await;

    socket.close(None).await.unwrap();
    drop(socket);
    tokio::time::sleep(Duration::from_millis(300)).await;

    let values = tokio::task::spawn_blocking(move || {
        drain(&node_socket);
        let start = Instant::now();
        let mut values = Vec::new();
        while start.elapsed() < Duration::from_millis(500) {
            if let Some((_, data)) = receive_art_dmx(&node_socket) {
                values.push(data[0]);
            }
        }
        values
    })
    .await
    .unwrap();
    assert!(values.len() >= 15, "{} packets in 500 ms", values.len());
    assert!(values.iter().all(|&v| v == 255), "{values:?}");
    running.stop();
}

// @req US-004, NFR-004
#[tokio::test(flavor = "multi_thread")]
async fn five_devices_show_a_change_within_200_ms_in_95_percent_of_cases() {
    let (server, running) = start(Output::new().unwrap());
    let mut devices = Vec::new();
    for _ in 0..5 {
        devices.push(connect(&server).await);
    }
    let id = add_dimmer(&mut devices[0]).await;
    for device in devices.iter_mut().skip(1) {
        loop {
            if next_state(device).await["fixtures"].get(0).is_some() {
                break;
            }
        }
    }

    let mut latencies = Vec::new();
    for sample in 0..20 {
        let level = f64::from(sample % 2) * 100.0;
        let sent = Instant::now();
        send(
            &mut devices[0],
            json!({"type": "Set", "fixtures": [id], "attribute": "Intensity", "level": level}),
        )
        .await;
        for device in devices.iter_mut() {
            loop {
                let state = next_state(device).await;
                if state["fixtures"][0]["levels"]["Intensity"] == level {
                    break;
                }
            }
        }
        latencies.push(sent.elapsed());
    }
    running.stop();

    latencies.sort();
    let p95 = latencies[latencies.len() * 95 / 100 - 1];
    assert!(p95 <= Duration::from_millis(200), "95th percentile {p95:?}");
}

async fn handshake(server: &WebServer, host: &str, origin: Option<&str>) -> Result<(), Error> {
    let addr = server.local_addr();
    let mut request = format!("ws://{addr}/ws").into_client_request().unwrap();
    request.headers_mut().insert("Host", host.parse().unwrap());
    if let Some(origin) = origin {
        request
            .headers_mut()
            .insert("Origin", origin.parse().unwrap());
    }
    tokio_tungstenite::connect_async(request).await.map(|_| ())
}

fn rejected(result: Result<(), Error>) -> bool {
    matches!(result, Err(Error::Http(response)) if response.status() == 403)
}

// @req US-004, NFR-010
#[tokio::test(flavor = "multi_thread")]
async fn a_page_from_another_website_cannot_connect() {
    let (server, running) = start(Output::new().unwrap());
    let host = server.local_addr().to_string();

    let result = handshake(&server, &host, Some("http://evil.example")).await;

    assert!(rejected(result));
    running.stop();
}

// @req US-004, NFR-010
#[tokio::test(flavor = "multi_thread")]
async fn a_host_name_that_is_not_configured_is_rejected() {
    let (server, running) = start(Output::new().unwrap());
    let port = server.local_addr().port();
    let host = format!("rebind.example:{port}");

    let result = handshake(&server, &host, Some(&format!("http://{host}"))).await;

    assert!(rejected(result));
    running.stop();
}

// @req US-004, NFR-010
#[tokio::test(flavor = "multi_thread")]
async fn pages_delivered_under_an_address_or_a_local_name_can_connect() {
    let (server, running) = start(Output::new().unwrap());
    let port = server.local_addr().port();

    for host in [
        format!("127.0.0.1:{port}"),
        format!("localhost:{port}"),
        format!("dmx-studio.local:{port}"),
    ] {
        let result = handshake(&server, &host, Some(&format!("http://{host}"))).await;
        assert!(result.is_ok(), "{host}: {result:?}");
    }
    running.stop();
}
