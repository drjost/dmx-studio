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

// @req US-712, FR-1314
#[test]
fn the_licence_and_the_manifests_name_mit_and_the_copyright_holder() {
    assert!(repository_file("LICENSE").contains("Copyright (c) 2026 drjost\n"));
    let cargo = repository_file("server/Cargo.toml");
    assert!(cargo.contains("\nlicense = \"MIT\"\n"));
    assert!(cargo.contains("\nrepository = \"https://github.com/drjost/dmx-studio\"\n"));
    assert!(repository_file("client/package.json").contains("\"license\": \"MIT\""));
}

/// The text with its line breaks as spaces.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

// @req US-712, FR-1315
#[test]
fn the_readme_credits_the_trademarks() {
    let readme = repository_file("README.adoc");

    let section = readme.split("\n== Trademarks\n").nth(1).expect("section");
    let section = flat(section.split("\n== ").next().unwrap());
    for expected in [
        "Art-Net™ Designed by and Copyright Artistic Licence Holdings Ltd",
        "ANSI E1.31",
        "ESTA",
        "GDTF",
        "QLC+",
        "DMXControl",
        "Open Fixture Library",
        "trademarks of their owners",
        "not affiliated with or endorsed by",
    ] {
        assert!(section.contains(expected), "no '{expected}'");
    }
}

// @req US-712, FR-1316
#[test]
fn the_readme_describes_fixture_libraries_as_imports() {
    let readme = flat(&repository_file("README.adoc"));

    assert!(!readme.contains("built in from Open Fixture Library"));
    for expected in ["you import", "never goes into git or a release", "--out"] {
        assert!(readme.contains(expected), "no '{expected}'");
    }
}

// @req US-712, FR-1317
#[test]
fn the_architecture_credits_arc42() {
    let architecture = repository_file("docs/architecture.adoc");
    let opening = flat(architecture.split("\n== ").next().unwrap());

    for expected in [
        "Gernot Starke",
        "Peter Hruschka",
        "https://arc42.org",
        "https://creativecommons.org/licenses/by-sa/4.0/",
        "Only its section headings are used",
        "original and licensed under the repository's MIT licence",
    ] {
        assert!(opening.contains(expected), "no '{expected}'");
    }
}

// @req US-712, FR-1308
#[test]
fn the_dependency_review_allows_only_the_listed_licences() {
    let ci = repository_file(".github/workflows/ci.yml");

    assert!(!ci.contains("deny-licenses"));
    let allowed: Vec<&str> = ci
        .lines()
        .find_map(|line| line.trim().strip_prefix("allow-licenses: "))
        .expect("an allow list")
        .split(", ")
        .collect();
    assert_eq!(
        allowed,
        [
            "MIT",
            "Apache-2.0",
            "Apache-2.0 WITH LLVM-exception",
            "BSD-2-Clause",
            "BSD-3-Clause",
            "ISC",
            "0BSD",
            "Zlib",
            "Unicode-3.0",
            "BSL-1.0",
            "Unlicense",
            "CC0-1.0",
            "MIT-0",
            "BlueOak-1.0.0",
            "MPL-2.0",
        ]
    );
    // The action only warns about a licence it cannot tell.
    assert!(ci.contains("invalid-license-changes"));
}
