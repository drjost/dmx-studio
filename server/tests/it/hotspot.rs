// Reaching the server at any venue through its own Wi-Fi (US-056), protected
// by a password of its own on each device (US-711).

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use dmx_studio::engine::{self, Engine};
use dmx_studio::hotspot::{
    self, HotspotSettings, PASSWORD_LENGTH, SSID, WAIT, generate_password, nmcli_args, should_open,
};
use dmx_studio::output::Output;
use dmx_studio::projects::Folder;
use dmx_studio::store::ProjectStore;
use dmx_studio::web::{Assets, Parts, WebServer};

use crate::common::{temp_dir, temp_path};

fn arg_after(args: &[String], key: &str) -> Option<String> {
    args.iter()
        .position(|a| a == key)
        .and_then(|i| args.get(i + 1).cloned())
}

/// A source of random bytes that counts up from `first`.
fn bytes(first: u8) -> impl Read {
    let bytes: Vec<u8> = (0..64).map(|i| first.wrapping_add(i)).collect();
    std::io::Cursor::new(bytes)
}

fn new_store() -> (ProjectStore, PathBuf) {
    let path = temp_path("hotspot").with_extension("db");
    (ProjectStore::open(&path).unwrap(), path)
}

/// A file system root of a Raspberry Pi with Wi-Fi and a boot partition.
fn pi(boot: &str) -> PathBuf {
    let root = temp_dir("pi");
    std::fs::create_dir_all(root.join("sys/class/net/wlan0/wireless")).unwrap();
    std::fs::create_dir_all(root.join("sys/class/net/eth0")).unwrap();
    std::fs::create_dir_all(root.join(boot)).unwrap();
    std::fs::write(root.join(boot).join("config.txt"), "").unwrap();
    root
}

// @req US-056, FR-138
#[test]
fn the_hotspot_opens_only_when_no_network_is_found_two_minutes_after_start() {
    assert_eq!(WAIT, Duration::from_secs(120));
    assert!(should_open(false, WAIT), "no network after 2 minutes");
    assert!(
        !should_open(false, WAIT - Duration::from_secs(1)),
        "too early"
    );
    assert!(!should_open(true, WAIT), "a network was found");
}

// @req US-056, US-711, FR-138, FR-1318
#[test]
fn the_hotspot_is_named_dmx_studio_and_protected_by_wpa2_with_the_device_password() {
    let (mut store, _) = new_store();
    let settings = store.hotspot_or_generate(&mut bytes(0)).unwrap();

    let args = nmcli_args(&settings);

    assert_eq!(arg_after(&args, "ssid").as_deref(), Some(SSID));
    assert_eq!(
        arg_after(&args, "wifi-sec.key-mgmt").as_deref(),
        Some("wpa-psk")
    );
    assert_eq!(
        arg_after(&args, "wifi-sec.psk").as_deref(),
        Some(settings.password())
    );
    assert_ne!(settings.password(), "dmx-studio");
}

// @req US-711, FR-1318
#[test]
fn a_generated_password_has_twelve_characters_without_look_alikes() {
    assert_eq!(PASSWORD_LENGTH, 12);
    let mut all = String::new();
    for first in (0..=255).step_by(12) {
        let password = generate_password(&mut bytes(first)).unwrap();
        assert_eq!(password.len(), PASSWORD_LENGTH, "{password}");
        all += &password;
    }
    for c in all.chars() {
        assert!(c.is_ascii_lowercase() || c.is_ascii_digit(), "{c}");
        assert!(!"0o1l".contains(c), "{c} looks like another character");
    }
    assert!(generate_password(&mut std::io::empty()).is_err());
}

// @req US-711, FR-1318
#[test]
fn each_device_gets_its_own_password_and_keeps_it_over_a_restart() {
    let (mut first, path) = new_store();
    let (mut second, _) = new_store();
    assert_eq!(first.hotspot(), None);

    let one = first.hotspot_or_generate(&mut bytes(3)).unwrap();
    let other = second.hotspot_or_generate(&mut bytes(90)).unwrap();
    drop(first);
    let mut restarted = ProjectStore::open(&path).unwrap();

    assert_ne!(one, other);
    assert_eq!(restarted.hotspot(), Some(one.clone()));
    assert_eq!(restarted.hotspot_or_generate(&mut bytes(200)).unwrap(), one);
}

// @req US-056, US-711, FR-1318
#[test]
fn a_password_the_operator_set_protects_the_hotspot_instead() {
    let (mut store, _) = new_store();
    let mut settings = store.hotspot_or_generate(&mut bytes(0)).unwrap();

    settings.set_password("venue-2027").unwrap();
    store.set_hotspot(&settings).unwrap();

    let stored = store.hotspot_or_generate(&mut bytes(0)).unwrap();
    assert_eq!(
        arg_after(&nmcli_args(&stored), "wifi-sec.psk").as_deref(),
        Some("venue-2027")
    );
}

// @req US-056, FR-1318
#[test]
fn a_password_shorter_than_eight_characters_is_rejected_and_the_old_one_stays() {
    let mut settings = HotspotSettings::new("venue-2027").unwrap();

    let error = settings.set_password("short").unwrap_err();

    assert!(
        error.0.contains('8'),
        "message names the minimum length: {error}"
    );
    assert_eq!(settings.password(), "venue-2027");
}

/// Every file below `folder`.
fn files(folder: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(folder)
        .unwrap()
        .flat_map(|entry| {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files(&path)
            } else {
                vec![path]
            }
        })
        .collect()
}

// @req US-875, FR-1319, FR-1550
#[test]
fn a_device_with_wifi_prints_its_password_at_start_and_writes_no_file_outside_its_data() {
    for boot in ["boot/firmware", "boot"] {
        let root = pi(boot);
        let (mut store, _) = new_store();

        let line = hotspot::at_start(&mut store, &root, &mut bytes(7))
            .unwrap()
            .expect("a line for the console");

        let password = store.hotspot().unwrap().password().to_string();
        assert!(line.contains(&password), "{line}");
        assert_eq!(files(&root), [root.join(boot).join("config.txt")]);
    }
}

// @req FR-1318, FR-1319
#[test]
fn a_computer_without_wifi_gets_no_password_and_prints_none() {
    let (mut store, _) = new_store();

    let line = hotspot::at_start(&mut store, &temp_dir("no-wifi"), &mut bytes(7)).unwrap();

    assert_eq!(line, None);
    assert_eq!(store.hotspot(), None);
}

/// A store whose device saved `password`, as an older version or Settings did.
fn saved(password: &str) -> (ProjectStore, PathBuf) {
    let (mut store, path) = new_store();
    store
        .set_hotspot(&HotspotSettings::new(password).unwrap())
        .unwrap();
    (store, path)
}

// @req US-875, FR-1551
#[test]
fn the_old_default_password_is_replaced_at_start_and_the_new_one_stays() {
    let root = pi("boot");
    let (mut store, path) = saved("dmx-studio");

    let line = hotspot::at_start(&mut store, &root, &mut bytes(7))
        .unwrap()
        .expect("a line for the console");
    drop(store);
    let mut restarted = ProjectStore::open(&path).unwrap();

    let password = restarted.hotspot().expect("kept").password().to_string();
    assert_ne!(password, "dmx-studio");
    assert_eq!(password.len(), PASSWORD_LENGTH);
    assert!(line.contains(&password), "{line}");
    let again = restarted.hotspot_or_generate(&mut bytes(200)).unwrap();
    assert_eq!(again.password(), password);
}

// @req US-875, FR-1551
#[test]
fn a_saved_old_default_counts_as_not_set_before_it_is_replaced() {
    let (mut store, _) = saved("dmx-studio");

    assert_eq!(store.hotspot(), None);
    let settings = store.hotspot_or_generate(&mut bytes(0)).unwrap();
    assert_ne!(settings.password(), "dmx-studio");
    assert_eq!(store.hotspot(), Some(settings));
}

// @req US-875, FR-1551
#[test]
fn a_password_the_operator_set_stays_at_start() {
    let (mut store, _) = saved("stage-42");

    hotspot::at_start(&mut store, &pi("boot"), &mut bytes(7)).unwrap();

    assert_eq!(store.hotspot().unwrap().password(), "stage-42");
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
    response.split_once("\r\n\r\n").expect("body").1.to_string()
}

// @req US-711, FR-1319
#[test]
fn the_server_tells_settings_the_current_password() {
    let (mut store, _) = new_store();
    let password = store
        .hotspot_or_generate(&mut bytes(11))
        .unwrap()
        .password()
        .to_string();
    let running = engine::spawn(Engine::new(), Output::new().unwrap());
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let server = WebServer::start_with_projects(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
        store,
        Folder::new(temp_dir("hotspot-folder")),
    )
    .expect("server starts");

    let answer: serde_json::Value =
        serde_json::from_str(&get(server.local_addr(), "/api/hotspot")).expect("JSON");

    assert_eq!(answer["password"], password.as_str());
}

// @req US-880, FR-1578
#[test]
fn network_manager_counts_as_available_only_if_its_check_exits_with_0() {
    assert!(!hotspot::network_manager_available("no-such-nmcli"));
    // Cargo knows no command `networking`: it runs and does not exit with 0.
    assert!(!hotspot::network_manager_available(env!("CARGO")));
    #[cfg(unix)]
    assert!(hotspot::network_manager_available("true"));
}

// @req US-880, FR-1578, FR-1319
#[test]
fn without_network_manager_the_console_says_so_and_shows_no_password() {
    let line = Some("Wi-Fi hotspot 'dmx-studio', password: abc".to_string());

    assert_eq!(hotspot::console_line(true, line.clone()), line);
    assert_eq!(hotspot::console_line(true, None), None);
    for password_line in [line, None] {
        assert_eq!(
            hotspot::console_line(false, password_line).as_deref(),
            Some("Fallback Wi-Fi not available: NetworkManager not found")
        );
    }
}

// @req US-880, FR-1578
#[test]
fn the_server_tells_settings_whether_the_fallback_wifi_is_available() {
    for unavailable in [false, true] {
        let (mut store, _) = new_store();
        let password = store
            .hotspot_or_generate(&mut bytes(11))
            .unwrap()
            .password()
            .to_string();
        let running = engine::spawn(Engine::new(), Output::new().unwrap());
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
        let server = WebServer::start_with(
            "127.0.0.1:0".parse().unwrap(),
            Assets::Dir(assets),
            running.handle(),
            Parts {
                projects: Some((store, Folder::new(temp_dir("hotspot-folder")))),
                hotspot_unavailable: unavailable,
                ..Parts::default()
            },
        )
        .expect("server starts");

        let answer: serde_json::Value =
            serde_json::from_str(&get(server.local_addr(), "/api/hotspot")).expect("JSON");

        assert_eq!(answer["available"], !unavailable);
        assert_eq!(answer["password"], password.as_str(), "still shown");
    }
}
