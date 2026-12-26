// The example show examples/demo-venue.dmxstudio.json: it opens without loss,
// and the ignored test below builds it again through the real server.

use crate::common;

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use common::{temp_dir, temp_path};
use dmx_studio::engine::{self, Engine};
use dmx_studio::output::Output;
use dmx_studio::projects::{self, Folder, Project};
use dmx_studio::store::ProjectStore;
use dmx_studio::web::{Assets, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

const EXAMPLE: &str = "../examples/demo-venue.dmxstudio.json";

fn example_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(EXAMPLE)
}

// @req FR-150, FR-153
#[test]
fn the_example_show_opens_without_loss() {
    let bytes = std::fs::read(example_path()).expect("the example show exists");

    let project = projects::from_file(&bytes).expect("the example show reads");

    assert_eq!(project.name, "Demo Venue");
    assert_eq!(project.fixtures.len(), 24, "fixtures");
    assert_eq!(project.scenes.len(), 5, "scenes");
    assert_eq!(project.groups.len(), 5, "groups");
    assert_eq!(project.layouts.len(), 1, "layouts");
    let pages: Vec<&str> = project.layouts[0]
        .pages
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(pages, ["Main", "Effects"]);
    assert_eq!(project.fixture_types.len(), 7, "fixture types");
    assert_eq!(project.show_tempo, 120.0);
    let chain = &project.session.chains["Front PARs"];
    assert_eq!(chain.devices.len(), 3, "devices of Front PARs");
    assert_eq!(chain.macros.len(), 1, "macros of Front PARs");
    assert!(chain.devices.iter().any(|d| !d.modulations.is_empty()));
    // Every group keeps its members and nothing refers to a missing fixture.
    let ids: Vec<_> = project.fixtures.iter().map(|f| f.id).collect();
    for group in &project.groups {
        assert!(group.fixtures.iter().all(|f| ids.contains(f)), "{group:?}");
    }
    // It survives the store and a second round trip as it is.
    let again = projects::from_file(&projects::to_file(&project).unwrap()).unwrap();
    assert_eq!(again, project);
    let mut store = ProjectStore::open(&temp_path("demo-store").with_extension("db")).unwrap();
    let name = store
        .import(project.clone(), projects::Outputs::FromFile, None)
        .expect("imports");
    assert_eq!(store.load(&name).unwrap(), Project { name, ..project });
}

// --- Building the example through the real server ---

const STROBE_FILE: &str = r#"{
  "name": "Strobe 2",
  "categories": ["Strobe"],
  "meta": { "authors": ["dmx-studio"], "createDate": "2026-12-24", "lastModifyDate": "2026-12-24" },
  "availableChannels": {
    "Dimmer": { "capability": { "type": "Intensity" } },
    "Strobe rate": {
      "capability": { "type": "ShutterStrobe", "shutterEffect": "Strobe", "speedStart": "1Hz", "speedEnd": "20Hz" }
    }
  },
  "modes": [{ "name": "2 channel", "channels": ["Dimmer", "Strobe rate"] }]
}"#;

fn sample(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data/fixtures")
            .join(name),
    )
    .expect("sample fixture file")
}

fn post(addr: SocketAddr, path: &str, body: &[u8]) -> (u16, String) {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    write!(
        stream,
        "POST {path} HTTP/1.1\r\nHost: {addr}\r\nOrigin: http://{addr}\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .unwrap();
    let _ = stream.write_all(body);
    let mut response = Vec::new();
    let _ = stream.read_to_end(&mut response);
    let text = String::from_utf8_lossy(&response).to_string();
    let (head, body) = text.split_once("\r\n\r\n").expect("end of headers");
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap();
    (status, body.to_string())
}

fn get(addr: SocketAddr, path: &str) -> Vec<u8> {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: {addr}\r\nOrigin: http://{addr}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut response = Vec::new();
    let _ = stream.read_to_end(&mut response);
    let split = response.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&response[..split]).to_string();
    assert!(head.contains(" 200 "), "{head}");
    response[split + 4..].to_vec()
}

/// A device that drives the server over the WebSocket.
struct Device {
    socket: Socket,
    state: Value,
}

impl Device {
    async fn connect(addr: SocketAddr) -> Device {
        let mut request = format!("ws://{addr}/ws").into_client_request().unwrap();
        request
            .headers_mut()
            .insert("Origin", format!("http://{addr}").parse().unwrap());
        let socket = tokio_tungstenite::connect_async(request).await.unwrap().0;
        let mut device = Device {
            socket,
            state: Value::Null,
        };
        device
            .send(json!({ "type": "Hello", "device_id": "demo-builder" }))
            .await;
        device.send(json!({ "type": "TakeMaster" })).await;
        device
    }

    /// Reads what the server sends until it has been quiet for a moment.
    async fn settle(&mut self) {
        loop {
            let next = tokio::time::timeout(Duration::from_millis(120), self.socket.next()).await;
            let Ok(Some(Ok(Message::Text(text)))) = next else {
                return;
            };
            let value: Value = serde_json::from_str(&text).unwrap();
            match value["type"].as_str() {
                Some("State") => self.state = value["state"].clone(),
                Some("LibraryList") => println!("LIB {}", value["found"]),
                Some("Error") => panic!("the server refused: {}", value["message"]),
                _ => {}
            }
        }
    }

    async fn send(&mut self, message: Value) {
        self.socket
            .send(Message::Text(message.to_string().into()))
            .await
            .unwrap();
        self.settle().await;
    }

    /// The id of the fixture with this name.
    fn id(&self, name: &str) -> u64 {
        self.state["fixtures"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["name"] == name)
            .and_then(|f| f["id"].as_u64())
            .unwrap_or_else(|| panic!("no fixture {name}"))
    }

    fn ids(&self, names: &[String]) -> Vec<u64> {
        names.iter().map(|n| self.id(n)).collect()
    }

    async fn group(&mut self, group: &str, attribute: &str, level: f64) {
        self.send(
            json!({ "type": "SetGroup", "group": group, "attribute": attribute, "level": level }),
        )
        .await;
    }

    async fn fixtures(&mut self, ids: &[u64], attribute: &str, level: f64) {
        self.send(
            json!({ "type": "Set", "fixtures": ids, "attribute": attribute, "level": level }),
        )
        .await;
    }

    /// Red, green, blue and white of a group, and its intensity.
    async fn colour(&mut self, group: &str, intensity: f64, rgbw: [f64; 4]) {
        self.group(group, "Intensity", intensity).await;
        for (attribute, level) in ["Red", "Green", "Blue", "White"].into_iter().zip(rgbw) {
            self.group(group, attribute, level).await;
        }
    }

    async fn save_scene(&mut self, name: &str, fade_ms: u64) {
        let all: Vec<u64> = self.state["fixtures"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["id"].as_u64().unwrap())
            .collect();
        self.send(
            json!({ "type": "SaveScene", "name": name, "fixtures": all, "fade_ms": fade_ms }),
        )
        .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "builds examples/demo-venue.dmxstudio.json; run with DMX_DEMO_OUT=<file>"]
async fn build_the_example_show() {
    let out = std::env::var("DMX_DEMO_OUT").expect("DMX_DEMO_OUT names the file to write");
    let store = ProjectStore::open(&temp_path("demo-build").with_extension("db")).unwrap();
    let folder = Folder::new(temp_dir("demo-build-folder"));
    let running = engine::spawn(Engine::new(), Output::new().unwrap());
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let web = WebServer::start_with_projects(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
        store,
        folder,
    )
    .expect("server starts");
    let addr = web.local_addr();
    for (name, body) in [
        ("spot-60.json", sample("spot-60.json")),
        ("beam-7.xml", sample("beam-7.xml")),
        ("strobe-2.json", STROBE_FILE.as_bytes().to_vec()),
        ("par-12.qxf", sample("par-12.qxf")),
    ] {
        let (status, body) = post(addr, &format!("/api/library/files/{name}"), &body);
        assert_eq!(status, 201, "{name}: {body}");
    }
    let mut d = Device::connect(addr).await;
    d.send(json!({ "type": "CreateProject", "name": "Demo Venue" }))
        .await;
    d.send(json!({ "type": "SwitchProject", "name": "Demo Venue" }))
        .await;
    if std::env::var("DMX_DEMO_SCOUT").is_ok() {
        d.send(json!({ "type": "SearchLibrary", "text": "" })).await;
        return;
    }
    build(&mut d).await;
    let bytes = get(addr, "/api/projects/Demo%20Venue/file");
    std::fs::write(out, bytes).unwrap();
}

fn names(prefix: &str, count: usize) -> Vec<String> {
    (1..=count).map(|n| format!("{prefix} {n}")).collect()
}

fn secs(s: f64) -> Value {
    json!({ "secs": s.trunc() as u64, "nanos": ((s.fract()) * 1e9) as u64 })
}

#[allow(clippy::too_many_arguments)]
fn animation(
    name: &str,
    target: &str,
    pattern: Value,
    size: f64,
    cycle: f64,
    offset: f64,
    spread: &str,
    layer: &str,
) -> Value {
    json!({
        "name": name, "target": { "Group": target }, "pattern": pattern, "size": size,
        "cycle": secs(cycle), "offset": offset, "spread": spread, "layer": layer,
        "fade_in": secs(1.0), "fade_out": secs(1.0),
    })
}

/// A control: its kind and place, and the rest of its settings.
fn ctl(name: &str, kind: &str, (x, y, w, h): (u8, u8, u8, u8), rest: Value) -> Value {
    let mut control = json!({ "name": name, "kind": kind, "x": x, "y": y, "w": w, "h": h });
    for (key, value) in rest.as_object().unwrap() {
        control[key] = value.clone();
    }
    control
}

fn group(name: &str) -> Value {
    json!({ "type": "Group", "name": name })
}

fn rgb(red: f64, green: f64, blue: f64) -> Value {
    json!({ "red": red, "green": green, "blue": blue })
}

async fn build(d: &mut Device) {
    // --- Patch: 24 fixtures on 2 universes ---
    let par = json!({ "manufacturer": "Generic", "name": "LED PAR RGBW", "version": null, "changed": false });
    let bar = json!({ "manufacturer": "Generic", "name": "Wash zoom", "version": null, "changed": false });
    let dimmer = json!({ "manufacturer": "Generic", "name": "Dimmer 16 bit", "version": null, "changed": false });
    let spot = json!({ "manufacturer": "", "name": "Spot 60", "version": null, "changed": false });
    let beam = json!({ "manufacturer": "Example Lights", "name": "Beam 7", "version": null, "changed": false });
    let strobe =
        json!({ "manufacturer": "", "name": "Strobe 2", "version": null, "changed": false });
    let par12 = json!({ "manufacturer": "Example Lights", "name": "Par 12 & Gobo", "version": null, "changed": false });
    let fixture = |name: String,
                   type_name: &str,
                   key: &Value,
                   mode: &str,
                   universe: u32,
                   address: u32| {
        json!({ "name": name, "type_name": type_name, "mode": mode, "universe": universe, "address": address, "key": key })
    };
    let pars: Vec<Value> = names("PAR", 8)
        .into_iter()
        .enumerate()
        .map(|(i, n)| fixture(n, "LED PAR RGBW", &par, "5ch", 1, 1 + 5 * i as u32))
        .collect();
    let bars: Vec<Value> = names("Bar", 4)
        .into_iter()
        .enumerate()
        .map(|(i, n)| fixture(n, "Wash zoom", &bar, "6ch", 1, 41 + 6 * i as u32))
        .collect();
    let washes: Vec<Value> = ["Fresnel L", "Fresnel R"]
        .iter()
        .enumerate()
        .map(|(i, n)| {
            fixture(
                n.to_string(),
                "Dimmer 16 bit",
                &dimmer,
                "2ch",
                1,
                65 + 2 * i as u32,
            )
        })
        .collect();
    let strobes: Vec<Value> = names("Strobe", 2)
        .into_iter()
        .enumerate()
        .map(|(i, n)| fixture(n, "Strobe 2", &strobe, "2 channel", 1, 69 + 2 * i as u32))
        .collect();
    let others: Vec<Value> = ["Par 12 left", "Par 12 right"]
        .iter()
        .enumerate()
        .map(|(i, n)| {
            fixture(
                n.to_string(),
                "Par 12 & Gobo",
                &par12,
                "8 Channel",
                1,
                73 + 8 * i as u32,
            )
        })
        .collect();
    let mut movers: Vec<Value> = names("Spot", 3)
        .into_iter()
        .enumerate()
        .map(|(i, n)| fixture(n, "Spot 60", &spot, "9-channel", 2, 1 + 9 * i as u32))
        .collect();
    movers.extend(
        names("Beam", 3)
            .into_iter()
            .enumerate()
            .map(|(i, n)| fixture(n, "Beam 7", &beam, "9 channel", 2, 28 + 9 * i as u32)),
    );
    for (list, group) in [
        (&pars, Some("Front PARs")),
        (&movers, Some("Movers")),
        (&bars, Some("Back bars")),
        (&washes, Some("Stage wash")),
        (&strobes, Some("Strobes")),
        (&others, None),
    ] {
        d.send(json!({ "type": "AddFixtures", "fixtures": list, "group": group }))
            .await;
    }
    let pars_n = names("PAR", 8);
    let bars_n = names("Bar", 4);
    let movers_n: Vec<String> = names("Spot", 3)
        .into_iter()
        .chain(names("Beam", 3))
        .collect();
    let washes_n = vec!["Fresnel L".to_string(), "Fresnel R".to_string()];
    let strobes_n = names("Strobe", 2);
    let mover_ids = d.ids(&movers_n);
    let par_ids = d.ids(&pars_n);
    let strobe_ids = d.ids(&strobes_n);
    assert_eq!(d.state["fixtures"].as_array().unwrap().len(), 24);

    // Stage plan: the fixtures where they would hang.
    let rows = [
        (&pars_n, 0.88, 0.1, 0.8),
        (&bars_n, 0.1, 0.15, 0.7),
        (&movers_n, 0.3, 0.1, 0.8),
        (&washes_n, 0.55, 0.3, 0.7),
        (&strobes_n, 0.2, 0.02, 0.96),
        (
            &vec!["Par 12 left".to_string(), "Par 12 right".to_string()],
            0.65,
            0.05,
            0.9,
        ),
    ];
    for (list, y, from, to) in rows {
        for (i, name) in list.iter().enumerate() {
            let x = if list.len() == 1 {
                0.5
            } else {
                from + (to - from) * i as f64 / (list.len() - 1) as f64
            };
            let fixture = d.id(name);
            d.send(json!({ "type": "SetPlacement", "placement": { "fixture": fixture, "x": x, "y": y } })).await;
        }
    }

    // --- Group channels and masters ---
    d.send(json!({ "type": "CreateGroupChannel", "group": "Front PARs", "name": "Warmth" }))
        .await;
    let routes: Vec<Value> = par_ids
        .iter()
        .map(|id| json!({ "fixture": id, "attribute": "White", "scale": 80, "invert": false }))
        .collect();
    for route in routes {
        d.send(json!({ "type": "SetChannelRoute", "group": "Front PARs", "channel": "Warmth", "route": route })).await;
    }
    d.send(
        json!({ "type": "SetProcessing", "group": "Front PARs", "channel": "Intensity",
        "processing": { "limit": 100, "curve": "SCurve", "strength": 40, "smooth_ms": 150 } }),
    )
    .await;
    d.send(json!({ "type": "SetGroupMaster", "group": "Stage wash", "level": 85 }))
        .await;

    // --- Palettes ---
    d.send(json!({ "type": "SavePalette", "name": "Venue", "colours": [
        { "name": "Warm", "colour": rgb(100.0, 58.0, 18.0) },
        { "name": "Red", "colour": rgb(100.0, 0.0, 0.0) },
        { "name": "Magenta", "colour": rgb(100.0, 0.0, 70.0) },
        { "name": "Blue", "colour": rgb(0.0, 12.0, 100.0) },
        { "name": "Cyan", "colour": rgb(0.0, 85.0, 100.0) },
        { "name": "Lime", "colour": rgb(55.0, 100.0, 0.0) },
    ] }))
    .await;

    // --- Positions of the movers ---
    let spread: Vec<f64> = vec![20.0, 35.0, 50.0, 50.0, 65.0, 80.0];
    for (id, pan) in mover_ids.iter().zip(&spread) {
        d.fixtures(&[*id], "Pan", *pan).await;
        d.fixtures(&[*id], "Tilt", 40.0).await;
    }

    // --- Scenes ---
    // Walk-in: warm house light, movers low.
    d.send(json!({ "type": "ApplyPaletteColourToGroup", "group": "Front PARs", "palette": "Venue", "colour": "Warm" })).await;
    d.group("Front PARs", "Intensity", 45.0).await;
    d.colour("Back bars", 30.0, [100.0, 55.0, 15.0, 35.0]).await;
    d.group("Stage wash", "Intensity", 60.0).await;
    d.group("Movers", "Intensity", 15.0).await;
    d.group("Strobes", "Intensity", 0.0).await;
    d.group("Strobes", "Raw:2", 0.0).await;
    d.fixtures(
        &d.ids(&["Par 12 left".into(), "Par 12 right".into()]),
        "Intensity",
        30.0,
    )
    .await;
    d.save_scene("Walk-in", 3000).await;
    // Warm stage.
    d.colour("Front PARs", 85.0, [100.0, 55.0, 10.0, 40.0])
        .await;
    d.colour("Back bars", 65.0, [100.0, 50.0, 8.0, 30.0]).await;
    d.group("Stage wash", "Intensity", 90.0).await;
    d.group("Movers", "Intensity", 70.0).await;
    for (id, pan) in mover_ids.iter().zip([30.0, 40.0, 48.0, 52.0, 60.0, 70.0]) {
        d.fixtures(&[*id], "Pan", pan).await;
        d.fixtures(&[*id], "Tilt", 55.0).await;
    }
    d.save_scene("Warm stage", 2000).await;
    // Blue mood.
    d.colour("Front PARs", 70.0, [0.0, 10.0, 100.0, 0.0]).await;
    d.colour("Back bars", 80.0, [10.0, 20.0, 100.0, 0.0]).await;
    d.group("Stage wash", "Intensity", 20.0).await;
    d.group("Movers", "Intensity", 55.0).await;
    d.group("Movers", "Blue", 100.0).await;
    d.save_scene("Blue mood", 4000).await;
    // Party.
    d.colour("Front PARs", 100.0, [100.0, 0.0, 70.0, 0.0]).await;
    d.colour("Back bars", 100.0, [0.0, 85.0, 100.0, 0.0]).await;
    d.group("Stage wash", "Intensity", 40.0).await;
    d.group("Movers", "Intensity", 100.0).await;
    d.group("Movers", "Red", 100.0).await;
    d.group("Movers", "Blue", 30.0).await;
    for (id, tilt) in mover_ids.iter().zip([70.0, 60.0, 80.0, 80.0, 60.0, 70.0]) {
        d.fixtures(&[*id], "Tilt", tilt).await;
    }
    d.group("Strobes", "Intensity", 100.0).await;
    d.group("Strobes", "Raw:2", 35.0).await;
    d.save_scene("Party", 500).await;
    // Blackout.
    for group in ["Front PARs", "Back bars", "Stage wash", "Movers", "Strobes"] {
        d.group(group, "Intensity", 0.0).await;
    }
    d.fixtures(
        &d.ids(&["Par 12 left".into(), "Par 12 right".into()]),
        "Intensity",
        0.0,
    )
    .await;
    d.group("Strobes", "Raw:2", 0.0).await;
    d.save_scene("Blackout", 1500).await;
    d.send(
        json!({ "type": "SetSceneTiming", "scene": "Blue mood", "timing": {
        "intensity": { "delay": secs(0.0), "fade": secs(3.0) },
        "colour": { "delay": secs(1.0), "fade": secs(5.0) },
        "position": null, "beam": null, "curve": "SCurve", "no_move_in_black": false } }),
    )
    .await;
    d.send(
        json!({ "type": "SetSceneTiming", "scene": "Party", "timing": {
        "intensity": null, "colour": null, "position": null, "beam": null,
        "curve": "Linear", "no_move_in_black": true } }),
    )
    .await;

    // --- Animations ---
    let chase = animation(
        "PAR chase",
        "Front PARs",
        json!({ "type": "Shape", "shape": "Sine", "attribute": "Intensity" }),
        60.0,
        2.0,
        0.125,
        "Forward",
        "Relative",
    );
    let wave = animation(
        "Bar colour wave",
        "Back bars",
        json!({ "type": "Steps", "transition": 0.6, "steps": [
        { "Palette": { "palette": "Venue", "colour": "Red" } },
        { "Palette": { "palette": "Venue", "colour": "Magenta" } },
        { "Palette": { "palette": "Venue", "colour": "Blue" } },
        { "Palette": { "palette": "Venue", "colour": "Cyan" } },
    ] }),
        100.0,
        8.0,
        0.25,
        "CentreOut",
        "Absolute",
    );
    let circle = animation(
        "Mover circle",
        "Movers",
        json!({ "type": "Movement", "shape": "Circle" }),
        35.0,
        8.0,
        0.1667,
        "Mirrored",
        "Relative",
    );
    let pulse = animation(
        "Wash pulse",
        "Stage wash",
        json!({ "type": "Shape", "shape": "Triangle", "attribute": "Intensity" }),
        40.0,
        4.0,
        0.5,
        "Mirrored",
        "Relative",
    );
    for (scene, anim) in [
        ("Warm stage", &pulse),
        ("Blue mood", &wave),
        ("Party", &chase),
        ("Party", &circle),
    ] {
        d.send(json!({ "type": "AddSceneAnimation", "scene": scene, "animation": anim }))
            .await;
    }

    // --- Session: tempo, quantise, clips and stop marks ---
    d.send(json!({ "type": "SetShowTempo", "bpm": 120.0, "beat_one": false }))
        .await;
    d.send(json!({ "type": "SetQuantise", "quantise": "Bar" }))
        .await;
    d.send(json!({ "type": "AddColumn", "name": "Effects" }))
        .await;
    let clip = |length: u32, animations: Vec<&Value>| json!({ "type": "Clip", "length_beats": length, "animations": animations });
    let stop = json!({ "type": "Stop" });
    for (scene, column, cell) in [
        ("Party", "Front PARs", clip(8, vec![&chase])),
        ("Party", "Movers", clip(16, vec![&circle])),
        ("Party", "Back bars", clip(16, vec![&wave])),
        ("Blue mood", "Back bars", clip(0, vec![&wave])),
        ("Warm stage", "Stage wash", clip(0, vec![&pulse])),
        ("Party", "Effects", clip(32, vec![&chase, &wave, &circle])),
        ("Blackout", "Front PARs", stop.clone()),
        ("Blackout", "Movers", stop.clone()),
        ("Blackout", "Back bars", stop.clone()),
        ("Blackout", "Stage wash", stop.clone()),
        ("Blackout", "Strobes", stop.clone()),
        ("Blackout", "Effects", stop.clone()),
    ] {
        d.send(json!({ "type": "SetClip", "scene": scene, "column": column, "cell": cell }))
            .await;
    }

    // --- Device chains of two Session columns, with a modulation and a macro ---
    let device = |name: &str,
                  kind: Value,
                  acts_on: Value,
                  speed: Value,
                  depth: f64,
                  spread: f64| {
        json!({ "id": 0, "name": name, "on": true, "kind": kind, "acts_on": acts_on, "layer": "Relative",
            "speed": speed, "depth": depth, "spread": spread, "order": "Forward", "amount": 50, "rate": 4,
            "on_time": 50, "glide_ms": 500, "limit": 100, "curve": "SCurve", "strength": 100,
            "fade_in_ms": 0, "fade_out_ms": 0, "modulations": [] })
    };
    let intensity = json!([{ "type": "GroupChannel", "channel": "Intensity" }]);
    for (column, device) in [
        (
            "Front PARs",
            device(
                "Breathe",
                json!({ "type": "Animation", "shape": "Sine", "steps": 0 }),
                intensity.clone(),
                json!({ "Beats": 4.0 }),
                30.0,
                60.0,
            ),
        ),
        (
            "Front PARs",
            device(
                "Drift",
                json!({ "type": "Animation", "shape": "Triangle", "steps": 0 }),
                json!([]),
                json!({ "Seconds": 12.0 }),
                100.0,
                0.0,
            ),
        ),
        ("Front PARs", {
            let mut cap = device(
                "Cap",
                json!({ "type": "Effect", "effect": "Limit" }),
                intensity.clone(),
                json!({ "Beats": 2.0 }),
                50.0,
                0.0,
            );
            cap["limit"] = json!(90);
            cap
        }),
        (
            "Movers",
            device(
                "Sweep",
                json!({ "type": "Movement", "figure": "Circle" }),
                json!([{ "type": "Group" }]),
                json!({ "Beats": 8.0 }),
                35.0,
                40.0,
            ),
        ),
    ] {
        d.send(json!({ "type": "AddDevice", "column": column, "device": device, "at": null }))
            .await;
    }
    let chain_ids: Vec<u64> = d.state["session"]["chains"]["Front PARs"]["devices"]
        .as_array()
        .expect("the chain of Front PARs")
        .iter()
        .map(|x| x["id"].as_u64().unwrap())
        .collect();
    assert_eq!(chain_ids.len(), 3);
    d.send(
        json!({ "type": "SetModulation", "column": "Front PARs", "source": chain_ids[1],
        "target": chain_ids[0], "param": "Depth", "amount": 40.0 }),
    )
    .await;
    d.send(json!({ "type": "AddMacro", "column": "Front PARs", "name": "Energy" }))
        .await;
    for (param, low, high) in [("Depth", 10.0, 70.0), ("Speed", 0.5, 4.0)] {
        d.send(
            json!({ "type": "MapMacro", "column": "Front PARs", "name": "Energy", "remove": false,
            "mapping": { "device": chain_ids[0], "param": param, "low": low, "high": high } }),
        )
        .await;
    }
    d.send(json!({ "type": "SetMacro", "column": "Front PARs", "name": "Energy", "value": 40.0 }))
        .await;

    // --- Control pages ---
    let anim_link = |a: &Value| json!({ "type": "Animation", "name": a["name"], "animation": a });
    let own_colours: Vec<Value> = [
        ("Red", rgb(100.0, 0.0, 0.0)),
        ("Amber", rgb(100.0, 60.0, 0.0)),
        ("Green", rgb(0.0, 100.0, 10.0)),
        ("Blue", rgb(0.0, 15.0, 100.0)),
        ("Magenta", rgb(100.0, 0.0, 70.0)),
        ("White", rgb(100.0, 100.0, 100.0)),
    ]
    .into_iter()
    .map(|(n, c)| json!({ "name": n, "colour": c }))
    .collect();
    let positions = |pans: [f64; 6], tilt: f64| -> Vec<Value> {
        mover_ids
            .iter()
            .zip(pans)
            .map(|(id, pan)| json!({ "fixture": id, "pan": pan, "tilt": tilt }))
            .collect()
    };
    let main = vec![
        ctl(
            "Front PARs",
            "Fader",
            (1, 1, 1, 3),
            json!({ "label": "Front PARs", "colour": "Amber", "behaviour": "Level", "targets": [group("Front PARs")] }),
        ),
        ctl(
            "Back bars",
            "Fader",
            (2, 1, 1, 3),
            json!({ "label": "Back bars", "colour": "Blue", "behaviour": "Level", "targets": [group("Back bars")],
            "shape": { "low": 0, "high": 100, "curve": "SCurve", "strength": 50, "fan": 0 } }),
        ),
        ctl(
            "Movers",
            "Fader",
            (3, 1, 1, 3),
            json!({ "label": "Movers", "colour": "Purple", "behaviour": "Level", "targets": [group("Movers")] }),
        ),
        ctl(
            "Stage wash",
            "Fader",
            (4, 1, 1, 3),
            json!({ "label": "Wash", "colour": "Teal", "behaviour": "Level", "targets": [group("Stage wash")] }),
        ),
        ctl(
            "Wash and PARs",
            "Fader",
            (5, 1, 1, 3),
            json!({ "label": "Wash + PARs", "colour": "Pink", "behaviour": "Level",
            "targets": [group("Stage wash"), group("Front PARs")],
            "shape": { "low": 10, "high": 90, "invert": false, "curve": "Square", "strength": 40, "fan": 0 },
            "sends": [{ "target": "group:Front PARs", "amount": 50 }] }),
        ),
        ctl(
            "White fan",
            "Fader",
            (6, 1, 1, 3),
            json!({ "label": "White fan", "colour": "Grey", "behaviour": "Attribute", "attribute": "White",
            "targets": [group("Front PARs")],
            "shape": { "low": 0, "high": 100, "curve": "Linear", "strength": 0, "fan": 60 } }),
        ),
        ctl(
            "Movers XY",
            "PositionPad",
            (7, 1, 2, 3),
            json!({ "label": "Movers", "colour": "Purple", "targets": [group("Movers")] }),
        ),
        ctl(
            "Colours",
            "ColourRow",
            (1, 4, 4, 1),
            json!({ "label": "Colours", "targets": [group("Front PARs"), group("Back bars")], "colours": own_colours }),
        ),
        ctl(
            "Zoom",
            "Knob",
            (5, 4, 1, 1),
            json!({ "label": "Zoom", "behaviour": "Attribute", "attribute": "Zoom", "targets": [group("Movers")] }),
        ),
        ctl(
            "Flash PARs",
            "Button",
            (6, 4, 1, 1),
            json!({ "label": "Flash PARs", "colour": "Amber", "behaviour": "Flash",
            "targets": [{ "type": "Flash", "target": { "type": "Fixtures", "fixtures": par_ids } }] }),
        ),
        ctl(
            "RGBW mixer",
            "ColourMixer",
            (7, 4, 2, 2),
            json!({ "label": "Mixer", "mixer": "Rgbw", "targets": [group("Front PARs")] }),
        ),
        ctl(
            "Positions",
            "Positions",
            (1, 5, 4, 1),
            json!({ "label": "Positions", "move_ms": 1500, "targets": [group("Movers")], "presets": [
            { "name": "Fan out", "positions": positions([15.0, 30.0, 45.0, 55.0, 70.0, 85.0], 45.0) },
            { "name": "Centre", "positions": positions([50.0; 6], 50.0) },
            { "name": "Crowd", "positions": positions([30.0, 40.0, 50.0, 50.0, 60.0, 70.0], 75.0) },
            { "name": "Sky", "positions": positions([20.0, 35.0, 50.0, 50.0, 65.0, 80.0], 95.0) },
        ] }),
        ),
        ctl(
            "Flash strobes",
            "Button",
            (5, 5, 1, 1),
            json!({ "label": "Strobes", "colour": "Pink", "behaviour": "Flash",
            "targets": [{ "type": "Flash", "target": { "type": "Fixtures", "fixtures": strobe_ids } }] }),
        ),
        ctl(
            "Blackout",
            "Button",
            (6, 5, 1, 1),
            json!({ "label": "Blackout", "colour": "Grey", "targets": [{ "type": "Blackout" }] }),
        ),
        ctl(
            "Scene Walk-in",
            "Button",
            (1, 6, 1, 1),
            json!({ "label": "Walk-in", "colour": "Amber", "behaviour": "Go", "targets": [{ "type": "Scene", "name": "Walk-in" }] }),
        ),
        ctl(
            "Scene Warm stage",
            "Button",
            (2, 6, 1, 1),
            json!({ "label": "Warm stage", "colour": "Amber", "behaviour": "Go", "targets": [{ "type": "Scene", "name": "Warm stage" }] }),
        ),
        ctl(
            "Scene Blue mood",
            "Button",
            (3, 6, 1, 1),
            json!({ "label": "Blue mood", "colour": "Blue", "behaviour": "Go", "targets": [{ "type": "Scene", "name": "Blue mood" }] }),
        ),
        ctl(
            "Scene Party",
            "Button",
            (4, 6, 1, 1),
            json!({ "label": "Party", "colour": "Pink", "behaviour": "Go", "targets": [{ "type": "Scene", "name": "Party" }] }),
        ),
        ctl(
            "Scene Blackout",
            "Button",
            (5, 6, 1, 1),
            json!({ "label": "Blackout", "colour": "Grey", "behaviour": "Go", "targets": [{ "type": "Scene", "name": "Blackout" }] }),
        ),
        ctl(
            "Next scene",
            "Button",
            (6, 6, 1, 1),
            json!({ "label": "Next", "colour": "Teal", "targets": [{ "type": "Function", "function": "NextScene" }] }),
        ),
        ctl(
            "Title",
            "Label",
            (7, 6, 2, 1),
            json!({ "label": "Demo Venue" }),
        ),
    ];
    let effects = vec![
        ctl(
            "PAR chase",
            "Button",
            (1, 1, 2, 2),
            json!({ "label": "PAR chase", "colour": "Amber", "behaviour": "Toggle", "targets": [anim_link(&chase)] }),
        ),
        ctl(
            "Colour wave",
            "Button",
            (3, 1, 2, 2),
            json!({ "label": "Colour wave", "colour": "Blue", "behaviour": "Toggle", "targets": [anim_link(&wave)] }),
        ),
        ctl(
            "Mover circle",
            "Button",
            (5, 1, 2, 2),
            json!({ "label": "Mover circle", "colour": "Purple", "behaviour": "Toggle", "targets": [anim_link(&circle)] }),
        ),
        ctl(
            "Wash pulse",
            "Button",
            (7, 1, 2, 2),
            json!({ "label": "Wash pulse", "colour": "Teal", "behaviour": "Toggle", "targets": [anim_link(&pulse)] }),
        ),
        ctl(
            "Speed",
            "Knob",
            (1, 3, 1, 1),
            json!({ "label": "Speed", "behaviour": "Speed", "targets": [anim_link(&chase), anim_link(&wave), anim_link(&circle), anim_link(&pulse)] }),
        ),
        ctl(
            "Size",
            "Knob",
            (2, 3, 1, 1),
            json!({ "label": "Size", "behaviour": "Size", "targets": [anim_link(&chase), anim_link(&wave), anim_link(&circle), anim_link(&pulse)] }),
        ),
        ctl(
            "Crossfader",
            "Crossfader",
            (3, 3, 4, 1),
            json!({ "label": "Scenes", "targets": [{ "type": "Crossfader", "number": 1 }] }),
        ),
        ctl(
            "Stop all",
            "Button",
            (7, 3, 1, 1),
            json!({ "label": "Stop all", "colour": "Grey", "targets": [{ "type": "Function", "function": "StopAllAnimations" }] }),
        ),
        ctl(
            "Next scene",
            "Button",
            (8, 3, 1, 1),
            json!({ "label": "Next", "colour": "Teal", "targets": [{ "type": "Function", "function": "NextScene" }] }),
        ),
        ctl(
            "Palette",
            "ColourRow",
            (1, 4, 4, 1),
            json!({ "label": "Venue palette", "targets": [{ "type": "Palette", "palette": "Venue" }, group("Back bars")] }),
        ),
        ctl(
            "Gobos",
            "GoboWheel",
            (5, 4, 4, 1),
            json!({ "label": "Gobos", "targets": [group("Movers")] }),
        ),
        ctl(
            "Effects title",
            "Label",
            (1, 6, 8, 1),
            json!({ "label": "Effects" }),
        ),
    ];
    d.send(
        json!({ "type": "SetLayout", "layout": { "name": "Demo", "columns": 8, "rows": 6, "pages": [
        { "name": "Main", "controls": main },
        { "name": "Effects", "controls": effects },
    ] } }),
    )
    .await;

    // --- Crossfader and the state the show opens in ---
    d.send(json!({ "type": "SetNextScene", "crossfader": 1, "scene": "Party" }))
        .await;
    d.send(json!({ "type": "RecallScene", "name": "Walk-in" }))
        .await;
    tokio::time::sleep(Duration::from_millis(3500)).await;
    d.settle().await;
}
