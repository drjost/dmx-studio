// The server runs out of sight, without screen, keyboard or mouse (US-023).

use crate::common;

use std::fs::File;
use std::net::TcpListener;
use std::path::Path;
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

/// A server that does not start fails the test after this many attempts.
const ATTEMPTS: u32 = 4;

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

/// Starts the server program in `folder`, to be served on `port`.
fn start_program(folder: &Path, port: u16) -> Running {
    let show_file = folder.join("show.db");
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
    let client = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    Running(
        Command::new(env!("CARGO_BIN_EXE_dmx-studio"))
            .arg("--show")
            .arg(&show_file)
            .current_dir(folder)
            .env("DMX_STUDIO_CLIENT", &client)
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .stdin(Stdio::null())
            .stdout(File::create(folder.join("stdout.txt")).unwrap())
            .stderr(File::create(folder.join("stderr.txt")).unwrap())
            .spawn()
            .unwrap(),
    )
}

/// The port the server says it serves, once it has said so.
fn announced_port(folder: &Path) -> Option<String> {
    let output = std::fs::read_to_string(folder.join("stdout.txt")).ok()?;
    let (complete, _) = output.rsplit_once('\n')?;
    complete
        .lines()
        .find_map(|line| line.strip_prefix("user interface: http://localhost:"))
        .map(|port| port.trim().to_string())
}

/// Waits until `server` serves the user interface on `port`, or says why it
/// does not.
async fn served(server: &mut Running, folder: &Path, port: u16) -> Result<(), String> {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        match announced_port(folder) {
            // It gives way to the default port when its own is taken
            // (FR-046) and keeps running.
            Some(other) if other != port.to_string() => {
                return Err(format!("it serves port {other} instead of {port}"));
            }
            // Only now is the answer known to be of this server.
            Some(_) => {
                let page = tokio::time::timeout(Duration::from_secs(2), index_served(port));
                if page.await == Ok(true) {
                    return Ok(());
                }
            }
            None => {}
        }
        if let Some(status) = server.0.try_wait().unwrap() {
            return Err(format!("it ended: {status}"));
        }
        if Instant::now() >= end {
            return Err(format!("no user interface on port {port}"));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// A running server and the port it serves. The port is free when chosen but
/// another test can take it before the server does, so a lost port is tried
/// again with another one.
async fn start_server() -> (Running, u16) {
    let mut failures = Vec::new();
    for attempt in 1..=ATTEMPTS {
        let folder = temp_dir("headless");
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let mut server = start_program(&folder, port);
        match served(&mut server, &folder, port).await {
            Ok(()) => return (server, port),
            Err(reason) => {
                drop(server);
                let errors = std::fs::read_to_string(folder.join("stderr.txt")).unwrap_or_default();
                failures.push(format!("attempt {attempt}: {reason}; stderr: {errors:?}"));
            }
        }
    }
    panic!("the server does not start:\n{}", failures.join("\n"));
}

// @req US-023, FR-049, FR-045
#[tokio::test]
async fn the_server_starts_and_is_configured_from_a_browser_without_screen_keyboard_or_mouse() {
    let (_server, port) = start_server().await;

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
