// Project files over HTTP and projects over the WebSocket (US-070, US-071,
// US-073; ADR-0037).

use crate::common;

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::time::Duration;

use common::{temp_dir, temp_path};
use dmx_studio::engine::{self, Engine, Running};
use dmx_studio::output::Output;
use dmx_studio::projects::{self, Folder, Outputs};
use dmx_studio::store::ProjectStore;
use dmx_studio::web::{Assets, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

fn gala_file() -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/projects/v1-gala.dmxstudio.json"),
    )
    .expect("test data")
}

struct Server {
    web: WebServer,
    folder: Folder,
    _engine: Running,
}

/// A server with the projects "Gala" (from the sample file) and "Rehearsal".
fn start() -> Server {
    let mut store =
        ProjectStore::open(&temp_path("web").with_extension("db")).expect("show file opens");
    let gala = projects::from_file(&gala_file()).expect("sample file reads");
    store
        .import(gala, Outputs::FromFile, None)
        .expect("Gala imported");
    store.create("Rehearsal").expect("Rehearsal created");
    let folder = Folder::new(temp_dir("web-folder"));
    let running = engine::spawn(Engine::new(), Output::new().unwrap());
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let web = WebServer::start_with_projects(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
        store,
        folder.clone(),
    )
    .expect("server starts");
    Server {
        web,
        folder,
        _engine: running,
    }
}

/// Status code, headers (lower case) and body of an HTTP request.
fn request(
    addr: SocketAddr,
    method: &str,
    path: &str,
    origin: Option<&str>,
    extra_headers: &str,
    body: &[u8],
) -> (u16, String, Vec<u8>) {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let origin = origin.map_or(String::new(), |o| format!("Origin: {o}\r\n"));
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\n{origin}{extra_headers}Connection: close\r\n\r\n"
    )
    .unwrap();
    // The server may refuse before reading the body; that is not an error here.
    let _ = stream.write_all(body);
    let mut response = Vec::new();
    let _ = stream.read_to_end(&mut response);
    let split = response
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("end of headers");
    let head = String::from_utf8_lossy(&response[..split]).to_lowercase();
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .expect("status code");
    (status, head, response[split + 4..].to_vec())
}

fn upload(server: &Server, origin: Option<&str>, body: &[u8]) -> u16 {
    let length = format!(
        "Content-Type: application/json\r\nContent-Length: {}\r\n",
        body.len()
    );
    let addr = server.web.local_addr();
    request(addr, "POST", "/api/projects/files", origin, &length, body).0
}

fn own_origin(server: &Server) -> String {
    format!("http://{}", server.web.local_addr())
}

fn folder_files(server: &Server) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(server.folder.root())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    names
}

// --- Download and upload (ADR-0037) ---

// @req US-070, FR-150
#[test]
fn a_project_downloads_as_a_file_named_after_it() {
    let server = start();

    let (status, head, body) = request(
        server.web.local_addr(),
        "GET",
        "/api/projects/Gala/file",
        Some(&own_origin(&server)),
        "",
        b"",
    );

    assert_eq!(status, 200);
    assert!(head.contains("content-disposition: attachment"), "{head}");
    assert!(head.contains("gala.dmxstudio.json"), "{head}");
    let file: Value = serde_json::from_slice(&body).expect("JSON");
    assert_eq!(file["format"], json!(projects::FORMAT));
    assert_eq!(file["name"], json!("Gala"));
}

// @req US-070, NFR-028
#[test]
fn a_foreign_web_page_cannot_download_a_project() {
    let server = start();

    let (status, _, _) = request(
        server.web.local_addr(),
        "GET",
        "/api/projects/Gala/file",
        Some("http://evil.example"),
        "",
        b"",
    );

    assert_eq!(status, 403);
}

// @req US-071, FR-151
#[test]
fn an_upload_lands_in_the_project_folder() {
    let server = start();

    let status = upload(&server, Some(&own_origin(&server)), &gala_file());

    assert!((200..300).contains(&status), "status {status}");
    assert_eq!(folder_files(&server), vec!["Gala.dmxstudio.json"]);
}

// @req US-071, NFR-028
#[test]
fn a_foreign_web_page_cannot_upload_a_project() {
    let server = start();

    let status = upload(&server, Some("http://evil.example"), &gala_file());

    assert_eq!(status, 403);
    assert!(folder_files(&server).is_empty());
}

// @req US-071, NFR-011
#[test]
fn an_upload_larger_than_50_mb_is_refused_without_reading_it() {
    let server = start();
    let header = format!(
        "Content-Type: application/json\r\nContent-Length: {}\r\n",
        projects::MAX_FILE_BYTES + 1
    );

    let (status, _, _) = request(
        server.web.local_addr(),
        "POST",
        "/api/projects/files",
        Some(&own_origin(&server)),
        &header,
        b"{",
    );

    assert_eq!(status, 413);
    assert!(folder_files(&server).is_empty());
}

// @req US-071, NFR-026
#[test]
fn an_upload_named_like_a_path_stays_in_the_project_folder() {
    let server = start();
    let mut file: Value = serde_json::from_slice(&gala_file()).unwrap();
    file["name"] = json!("../../escape");

    let status = upload(
        &server,
        Some(&own_origin(&server)),
        file.to_string().as_bytes(),
    );

    assert!((200..300).contains(&status), "status {status}");
    assert_eq!(folder_files(&server).len(), 1);
    assert!(
        !server
            .folder
            .root()
            .parent()
            .unwrap()
            .join("escape.dmxstudio.json")
            .exists()
    );
}

// --- Projects over the WebSocket ---

async fn connect(server: &Server) -> Socket {
    let addr = server.web.local_addr();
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

/// Waits for a message for which `wanted` holds; `None` after 2 seconds.
async fn wait_for(socket: &mut Socket, wanted: impl Fn(&Value) -> bool) -> Option<Value> {
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let Some(Ok(Message::Text(text))) = socket.next().await else {
                return None;
            };
            let value: Value = serde_json::from_str(&text).unwrap();
            if wanted(&value) {
                return Some(value);
            }
        }
    })
    .await
    .ok()
    .flatten()
}

fn lists(value: &Value, name: &str, stored: bool) -> bool {
    value["type"] == "Projects"
        && value["projects"].as_array().is_some_and(|rows| {
            rows.iter()
                .any(|r| r["name"] == name && r["stored"] == stored)
        })
}

// @req US-071, FR-152
#[tokio::test(flavor = "multi_thread")]
async fn a_device_gets_the_project_list_with_new_files_of_the_folder() {
    let server = start();
    let mut device = connect(&server).await;
    std::fs::write(
        server.folder.root().join("Concert.dmxstudio.json"),
        gala_file(),
    )
    .unwrap();

    send(&mut device, json!({ "type": "ListProjects" })).await;

    let list = wait_for(&mut device, |v| lists(v, "Concert", false)).await;
    assert!(list.is_some(), "no list with the file Concert");
    let list = list.unwrap();
    assert!(lists(&list, "Gala", true));
    assert!(lists(&list, "Rehearsal", true));
}

// @req US-071, FR-153
#[tokio::test(flavor = "multi_thread")]
async fn importing_a_file_of_the_folder_adds_the_project_on_every_device() {
    let server = start();
    let mut first = connect(&server).await;
    let mut second = connect(&server).await;
    let mut file: Value = serde_json::from_slice(&gala_file()).unwrap();
    file["name"] = json!("Concert");
    std::fs::write(
        server.folder.root().join("Concert.dmxstudio.json"),
        file.to_string(),
    )
    .unwrap();

    send(
        &mut first,
        json!({ "type": "ImportProject", "file_name": "Concert.dmxstudio.json",
                "outputs": "FromFile", "on_clash": null }),
    )
    .await;

    assert!(
        wait_for(&mut first, |v| lists(v, "Concert", true))
            .await
            .is_some()
    );
    assert!(
        wait_for(&mut second, |v| lists(v, "Concert", true))
            .await
            .is_some()
    );
}

// @req US-073, FR-160
#[tokio::test(flavor = "multi_thread")]
async fn a_switch_shows_the_other_project_on_every_device() {
    let server = start();
    let mut first = connect(&server).await;
    let mut second = connect(&server).await;

    send(
        &mut first,
        json!({ "type": "SwitchProject", "name": "Rehearsal" }),
    )
    .await;

    let shows_rehearsal = |v: &Value| v["type"] == "State" && v["state"]["project"] == "Rehearsal";
    assert!(wait_for(&mut first, shows_rehearsal).await.is_some());
    assert!(wait_for(&mut second, shows_rehearsal).await.is_some());
}

// @req US-073, FR-165
#[tokio::test(flavor = "multi_thread")]
async fn the_switch_fade_time_is_set_for_every_device() {
    let server = start();
    let mut first = connect(&server).await;
    let mut second = connect(&server).await;

    send(&mut first, json!({ "type": "SetSwitchFade", "fade_ms": 0 })).await;

    let zero = |v: &Value| v["type"] == "Projects" && v["switch_fade_ms"] == 0;
    assert!(wait_for(&mut first, zero).await.is_some());
    assert!(wait_for(&mut second, zero).await.is_some());
}

// --- Fixture library over the WebSocket (ADR-0045) ---

fn found_names(value: &Value) -> Vec<String> {
    value["found"]["types"]
        .as_array()
        .map(|types| {
            types
                .iter()
                .filter_map(|t| t["key"]["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

// @req US-080, FR-171
#[tokio::test(flavor = "multi_thread")]
async fn a_library_search_is_answered_to_the_asking_device_only() {
    let server = start();
    let mut asking = connect(&server).await;
    let mut other = connect(&server).await;

    let name = dmx_studio::library::builtin().remove(0).name.to_lowercase();

    send(
        &mut asking,
        json!({ "type": "SearchLibrary", "text": name.to_uppercase() }),
    )
    .await;

    let answer = wait_for(&mut asking, |v| v["type"] == "LibraryList").await;
    let names = found_names(&answer.expect("no answer"));
    assert!(
        names.iter().any(|n| n.to_lowercase() == name),
        "'{name}' not found: {names:?}"
    );
    assert!(
        wait_for(&mut other, |v| v["type"] == "LibraryList")
            .await
            .is_none(),
        "another device got the answer"
    );
}

// @req US-080, FR-172
#[tokio::test(flavor = "multi_thread")]
async fn a_manufacturer_of_the_library_is_answered_with_its_types() {
    let server = start();
    let mut device = connect(&server).await;
    let manufacturer = dmx_studio::library::builtin()
        .into_iter()
        .find(|t| !t.manufacturer.is_empty())
        .expect("a built-in type with a manufacturer")
        .manufacturer;

    send(
        &mut device,
        json!({ "type": "LibraryManufacturer", "name": manufacturer }),
    )
    .await;

    let answer = wait_for(&mut device, |v| v["type"] == "LibraryList").await;
    let answer = answer.expect("no answer");
    let types = answer["found"]["types"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert!(!types.is_empty(), "nothing listed");
    assert!(
        types
            .iter()
            .all(|t| t["key"]["manufacturer"] == manufacturer.as_str())
    );
}

// @req US-081, FR-174
#[tokio::test(flavor = "multi_thread")]
async fn opening_a_fixture_type_sends_it_whole_to_the_asking_device() {
    let server = start();
    let mut device = connect(&server).await;
    let wanted = dmx_studio::library::builtin().remove(0);

    send(
        &mut device,
        json!({ "type": "OpenFixtureType", "key": wanted.key() }),
    )
    .await;

    let answer = wait_for(&mut device, |v| v["type"] == "OpenedFixtureType").await;
    let answer = answer.expect("no answer");
    assert_eq!(answer["fixture_type"], json!(wanted));
}

// @req US-080, NFR-030
#[tokio::test(flavor = "multi_thread")]
async fn the_state_carries_only_the_fixture_types_of_the_project() {
    let server = start();
    let mut device = connect(&server).await;

    send(
        &mut device,
        json!({ "type": "SwitchProject", "name": "Rehearsal" }),
    )
    .await;

    let state = wait_for(&mut device, |v| {
        v["type"] == "State" && v["state"]["project"] == "Rehearsal"
    })
    .await
    .expect("no state of Rehearsal");
    assert_eq!(
        state["state"]["fixture_types"],
        json!([]),
        "the state lists types that Rehearsal does not hold"
    );
}
