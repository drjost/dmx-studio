// The server runs out of sight, without screen, keyboard or mouse (US-023).

use crate::common;

use std::net::TcpListener;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use common::temp_dir;
use dmx_studio::network::NetworkSettings;
use dmx_studio::store::ProjectStore;
use futures_util::StreamExt;
use serde_json::Value;
use tokio_tungstenite::tungstenite::Message;

/// Stops the server when the test ends, also when it fails.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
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

// @req US-023, FR-049, FR-045
#[tokio::test]
async fn the_server_starts_and_is_configured_from_a_browser_without_screen_keyboard_or_mouse() {
    let folder = temp_dir("headless");
    let show_file = folder.join("show.db");
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    // DMX leaves only through the loopback interface, so that the test sends
    // nothing into the network of this computer.
    ProjectStore::open(&show_file)
        .unwrap()
        .set_network(&NetworkSettings {
            web_port: port,
            output_address: Some("127.0.0.1".into()),
        })
        .unwrap();
    // A name of its own, so that the test never answers for a real server.
    ProjectStore::open(&show_file)
        .unwrap()
        .set_host_name(&format!("dmx-studio-test-{}", std::process::id()))
        .unwrap();
    let client = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let _server = Running(
        Command::new(env!("CARGO_BIN_EXE_dmx-studio"))
            .arg("--show")
            .arg(&show_file)
            .current_dir(&folder)
            .env("DMX_STUDIO_CLIENT", &client)
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );

    let end = Instant::now() + Duration::from_secs(20);
    while !index_served(port).await {
        assert!(Instant::now() < end, "no user interface on port {port}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    let url = format!("ws://127.0.0.1:{port}/ws");
    let (mut socket, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    let mut seen = Vec::new();
    let end = Instant::now() + Duration::from_secs(5);
    while !(seen.contains(&"State".to_string()) && seen.contains(&"Network".to_string())) {
        assert!(Instant::now() < end, "messages so far: {seen:?}");
        let message = tokio::time::timeout(Duration::from_secs(5), socket.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        if let Message::Text(text) = message {
            let value: Value = serde_json::from_str(&text).unwrap();
            if value["type"] == "Network" {
                assert_eq!(value["status"]["settings"]["web_port"], port);
            }
            seen.push(value["type"].as_str().unwrap().to_string());
        }
    }
}
