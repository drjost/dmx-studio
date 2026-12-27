// What is passed on with the program: the third-party notices (US-709).

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;

use dmx_studio::engine::{self, Engine};
use dmx_studio::licences::THIRD_PARTY_NOTICES;
use dmx_studio::output::Output;
use dmx_studio::web::{Assets, WebServer};

/// The text of a file of the repository, with `\n` line ends.
pub fn repository_file(path: &str) -> String {
    let path = repository().join(path);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        .replace("\r\n", "\n")
}

pub fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the server folder is in the repository")
        .to_path_buf()
}

// @req US-709, FR-1304
#[test]
fn the_notices_list_the_components_of_the_program_with_their_licence_texts() {
    let notices = repository_file("THIRD_PARTY_LICENSES.txt");

    for expected in [
        "axum ",
        "matchit ",
        "Redistribution and use in source and binary forms",
        "svelte ",
        "Inter",
        "SIL OPEN FONT LICENSE",
        "The Inter Project Authors",
        "SQLite",
        "public domain",
    ] {
        assert!(notices.contains(expected), "no '{expected}' in the notices");
    }
}

// @req US-709, FR-1305, FR-1306, FR-1307
#[test]
fn the_notices_tool_passes_its_own_tests() {
    let python = if cfg!(windows) { "python" } else { "python3" };

    let output = Command::new(python)
        .args(["-m", "unittest", "discover", "-s", "tools/tests", "-p"])
        .arg("test_third_party_licences.py")
        .current_dir(repository())
        .output()
        .expect("Python runs");

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

// @req US-709, FR-1303, FR-1307
#[test]
fn ci_and_the_release_check_the_notices_and_the_release_packs_them() {
    let release = repository_file(".github/workflows/release.yml");
    let ci = repository_file(".github/workflows/ci.yml");
    let check = "tools/third_party_licences.py --check";

    assert!(ci.contains(check), "CI does not check the notices");
    assert!(release.contains(check), "the release does not check them");
    let packs: Vec<&str> = release
        .lines()
        .filter(|line| line.contains("7z a ") || line.contains("tar -czf"))
        .collect();
    assert_eq!(packs.len(), 2);
    for line in packs {
        assert!(line.contains("THIRD_PARTY_LICENSES.txt"), "{line}");
    }
}

fn get(addr: SocketAddr, path: &str) -> String {
    let mut stream = TcpStream::connect(addr).expect("connect");
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"
    )
    .expect("send request");
    let mut response = String::new();
    stream.read_to_string(&mut response).expect("read response");
    assert!(response.starts_with("HTTP/1.1 200"), "{response:.200}");
    response
        .split_once("\r\n\r\n")
        .expect("end of headers")
        .1
        .to_string()
}

// @req US-709, FR-1309
#[test]
fn the_server_gives_its_version_and_the_built_in_notices() {
    let running = engine::spawn(Engine::new(), Output::new().unwrap());
    let server = WebServer::start(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Embedded,
        running.handle(),
    )
    .expect("server starts");

    let about: serde_json::Value =
        serde_json::from_str(&get(server.local_addr(), "/api/about")).expect("JSON");

    assert_eq!(about["version"], dmx_studio::VERSION);
    assert_eq!(about["notices"], THIRD_PARTY_NOTICES);
    assert_eq!(
        THIRD_PARTY_NOTICES.replace("\r\n", "\n"),
        repository_file("THIRD_PARTY_LICENSES.txt")
    );
}
