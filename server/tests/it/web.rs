// Delivering the client to a browser (US-001).

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;

use dmx_studio::engine::{self, Engine, Running};
use dmx_studio::output::Output;
use dmx_studio::web::{Assets, WebServer};

/// Status code, headers (lower case) and body of a GET request.
fn get(addr: SocketAddr, path: &str) -> (u16, String, Vec<u8>) {
    let mut stream = TcpStream::connect(addr).expect("connect");
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"
    )
    .expect("send request");
    let mut response = Vec::new();
    stream.read_to_end(&mut response).expect("read response");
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

/// The paths of the scripts and style sheets an HTML page refers to.
fn referenced_files(html: &str) -> Vec<String> {
    ["src=\"", "href=\""]
        .iter()
        .flat_map(|attr| html.split(attr).skip(1))
        .filter_map(|rest| rest.split('"').next())
        .filter(|path| path.starts_with('/'))
        .map(str::to_string)
        .collect()
}

/// A web server with the test client and an engine without output routes.
fn start() -> (WebServer, Running) {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let running = engine::spawn(Engine::new(), Output::new().unwrap());
    let server = WebServer::start(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
    )
    .expect("server starts");
    (server, running)
}

// @req FR-008
#[test]
fn the_server_address_delivers_the_start_page() {
    let (server, _running) = start();

    let (status, head, body) = get(server.local_addr(), "/");

    assert_eq!(status, 200);
    assert!(head.contains("content-type: text/html"), "{head}");
    assert!(String::from_utf8_lossy(&body).contains("<title>dmx-studio test client</title>"));
}

// @req FR-008
#[test]
fn every_file_the_start_page_refers_to_is_delivered() {
    let (server, _running) = start();
    let (_, _, body) = get(server.local_addr(), "/");
    let files = referenced_files(&String::from_utf8_lossy(&body));
    assert!(!files.is_empty(), "the test page refers to files");

    for file in files {
        let (status, head, _) = get(server.local_addr(), &file);
        assert_eq!(status, 200, "{file}");
        let expected = if file.ends_with(".js") {
            "text/javascript"
        } else {
            "text/css"
        };
        assert!(head.contains(expected), "{file}: {head}");
    }
}

// @req FR-008
#[test]
fn an_unknown_path_is_not_found() {
    let (server, _running) = start();

    let (status, _, _) = get(server.local_addr(), "/no-such-file.js");

    assert_eq!(status, 404);
}
