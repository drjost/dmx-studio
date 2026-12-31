// The example show examples/demo-venue.dmxstudio.json: it opens without loss,
// and the ignored test below builds it again through the real server.

use crate::common;

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use common::effects::{add, definition, input, read, step};
use common::{temp_dir, temp_path};
use dmx_studio::effects::{
    BuiltIn, EffectDefinition, EffectInput, EffectInstance, EffectStep, LaneType, StepKind,
};
use dmx_studio::engine::{self, Attribute, Cell, Engine, Step};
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
    // Five scenes and the Default scene, which holds the look of every
    // fixture and is what the show opens with (FR-1126, FR-1127).
    assert_eq!(project.scenes.len(), 6, "scenes");
    assert_eq!(project.scenes[0].name, "Default");
    assert_eq!(project.scenes[0].looks.len(), 24, "Default looks");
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
    // The show has moving light: effects for the PARs, the bars, the movers
    // and the washes, each in a cell of the Session page.
    let instances: Vec<&str> = project
        .effects
        .instances
        .iter()
        .map(|i| i.name.as_str())
        .collect();
    assert_eq!(
        instances,
        ["PAR chase", "Colour wave", "Mover circle", "Wash pulse"]
    );
    assert_eq!(project.effects.definitions.len(), 3, "definitions");
    for name in instances {
        assert!(
            project.scenes.iter().any(|s| s.clips.values().any(|c| *c
                == Cell::Effect {
                    instance: name.into()
                })),
            "no scene runs {name}"
        );
    }
    assert!(project.load_messages.is_empty());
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

// @req US-896, FR-1588, FR-1604
#[test]
fn the_updated_demo_uses_connected_masters_and_keeps_its_opening_light() {
    let bytes = std::fs::read(example_path()).unwrap();
    let file: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(file["version"], 5);
    let project = projects::from_file(&bytes).expect("format 5 demo opens");
    let connections: Vec<_> = file["masters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            (
                m["input"]["control"].as_str().unwrap(),
                m["target"]["group"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        connections,
        [
            ("Front PARs", "Front PARs"),
            ("Back bars", "Back bars"),
            ("Movers", "Movers"),
            ("Stage wash", "Stage wash"),
            ("Wash and PARs", "Stage wash"),
            ("Wash and PARs", "Front PARs"),
        ]
    );
    let levels = &file["scenes"][0]["controls"];
    assert_eq!(levels["Stage wash"], 85.0);
    assert_eq!(levels["Wash and PARs"], 100.0);
    let base = std::time::Instant::now();
    let mut engine = Engine::new();
    engine.open_project(&project, base, Duration::ZERO).unwrap();
    engine.tick(base);
    let frame = engine.frame_at(base);
    // Recorded from format 4 before changing the demo. Addresses are one-based.
    const OPENING: &[(u16, usize, u8)] = &[
        (1, 1, 112),
        (1, 41, 77),
        (1, 65, 130),
        (1, 67, 130),
        (2, 5, 38),
        (2, 31, 38),
    ];
    for &(universe, channel, expected) in OPENING {
        assert_eq!(
            frame.universe(universe)[channel - 1],
            expected,
            "universe {universe}, channel {channel}"
        );
    }
}

// @req US-895, FR-1591, FR-1602
#[test]
fn muting_a_demo_master_fader_releases_its_dimming() {
    let project = projects::from_file(&std::fs::read(example_path()).unwrap()).unwrap();
    let base = std::time::Instant::now();
    let mut engine = Engine::new();
    engine.open_project(&project, base, Duration::ZERO).unwrap();
    engine.set_control_mute("Stage wash", true).unwrap();
    engine.tick(base);
    assert_eq!(engine.frame_at(base).universe(1)[64], 153);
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

/// The project's own fixture files the example imports its types from.
fn own_files() -> [(&'static str, Vec<u8>); 4] {
    [
        ("spot-60.json", sample("spot-60.json")),
        ("beam-7.xml", sample("beam-7.xml")),
        ("strobe-2.json", STROBE_FILE.as_bytes().to_vec()),
        ("par-12.qxf", sample("par-12.qxf")),
    ]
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

// @req FR-1631, FR-1632, US-909
#[tokio::test(flavor = "multi_thread")]
#[ignore = "builds examples/demo-venue.dmxstudio.json; run with DMX_DEMO_OUT=<file>"]
async fn build_the_example_show() {
    let out = std::env::var("DMX_DEMO_OUT").expect("DMX_DEMO_OUT names the file to write");
    let store = ProjectStore::open(&temp_path("demo-build").with_extension("db")).unwrap();
    let folder = Folder::new(temp_dir("demo-build-folder"));
    // Nothing may reach the network while building: the output is off, and
    // bound to loopback because opening the new project switches it on.
    let mut output = Output::new().unwrap();
    output
        .set_local_address(Some(std::net::Ipv4Addr::LOCALHOST))
        .unwrap();
    output.set_enabled(false);
    let running = engine::spawn(Engine::new(), output);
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
    for (name, body) in own_files() {
        let (status, body) = post(addr, &format!("/api/library/files/{name}"), &body);
        assert_eq!(status, 201, "{name}: {body}");
    }
    let mut d = Device::connect(addr).await;
    d.send(json!({ "type": "CreateProject", "name": "Demo Venue" }))
        .await;
    d.send(json!({ "type": "SwitchProject", "name": "Demo Venue" }))
        .await;
    // The example is delivered with the DMX output switched off (FR-1632).
    d.send(json!({ "type": "SetOutputEnabled", "enabled": false }))
        .await;
    for _ in 0..50 {
        if d.state["output_enabled"] == false {
            break;
        }
        d.settle().await;
    }
    assert_eq!(d.state["output_enabled"], false);
    if std::env::var("DMX_DEMO_SCOUT").is_ok() {
        d.send(json!({ "type": "SearchLibrary", "text": "" })).await;
        return;
    }
    build(&mut d).await;
    let bytes = get(addr, "/api/projects/Demo%20Venue/file");
    assert!(!projects::from_file(&bytes).unwrap().output_enabled);
    std::fs::write(out, bytes).unwrap();
}

fn names(prefix: &str, count: usize) -> Vec<String> {
    (1..=count).map(|n| format!("{prefix} {n}")).collect()
}

fn secs(s: f64) -> Value {
    json!({ "secs": s.trunc() as u64, "nanos": ((s.fract()) * 1e9) as u64 })
}

/// A Clock step of `cycle` seconds that writes "Phase", spread over the
/// fixtures in the order of the instance.
fn spread_clock(cycle: f32) -> [EffectStep; 2] {
    [
        step(
            1,
            StepKind::Clock,
            &[("cycle", cycle), ("clock", 1.0)],
            &[add("Phase")],
        ),
        read(
            step(2, StepKind::Spread, &[("amount", 1.0)], &[add("Spread")]),
            "phase",
            "Phase",
        ),
    ]
}

/// Dims what is underneath down to `floor` and back, one fixture after the
/// other.
fn breathe(name: &str, cycle: f32, floor: f32) -> EffectDefinition {
    let before = EffectInput {
        builtin: Some(BuiltIn::Before),
        ..input("Before", LaneType::Dmx8, 0.0)
    };
    let [clock, spread] = spread_clock(cycle);
    let wave = read(
        step(3, StepKind::Wave, &[("shape", 0.0)], &[add("Wave")]),
        "phase",
        "Spread",
    );
    let range = read(
        step(
            4,
            StepKind::Range,
            &[("low", floor), ("high", 1.0)],
            &[add("Share")],
        ),
        "in",
        "Wave",
    );
    let times = read(
        read(
            step(5, StepKind::Math, &[("operation", 2.0)], &[add("Level")]),
            "a",
            "Before",
        ),
        "b",
        "Share",
    );
    definition(
        name,
        vec![before],
        vec![clock, spread, wave, range, times],
        &["Level"],
    )
}

/// Fades the fixtures through four colour names of the master palette.
fn colour_wave() -> EffectDefinition {
    let [clock, spread] = spread_clock(8.0);
    let mut list = read(
        step(
            3,
            StepKind::ColourList,
            &[("blend", 1.0), ("mix", 0.6)],
            &[add("Red"), add("Green"), add("Blue")],
        ),
        "phase",
        "Spread",
    );
    list.colours = ["Red", "Magenta", "Blue", "Cyan"]
        .map(|colour| Step::Name(colour.into()))
        .to_vec();
    definition(
        "Colour wave",
        Vec::new(),
        vec![clock, spread, list],
        &["Red", "Green", "Blue"],
    )
}

/// Draws a circle with the moving heads.
fn mover_circle() -> EffectDefinition {
    let [clock, spread] = spread_clock(8.0);
    let circle = read(
        step(
            3,
            StepKind::Shape,
            &[
                ("figure", 0.0),
                ("size", 0.35),
                ("centre_pan", 0.5),
                ("centre_tilt", 0.55),
            ],
            &[add("Pan"), add("Tilt")],
        ),
        "phase",
        "Spread",
    );
    definition(
        "Mover circle",
        Vec::new(),
        vec![clock, spread, circle],
        &["Pan", "Tilt"],
    )
}

/// An instance on `group` that drives the attributes of its outputs.
fn instance(
    name: &str,
    definition: &str,
    group: &str,
    outputs: &[(&str, Attribute)],
) -> EffectInstance {
    EffectInstance {
        name: name.into(),
        definition: definition.into(),
        targets: vec![common::effects::group(group)],
        channels: common::effects::drives(outputs),
        fade_ms: 1000,
        ..EffectInstance::default()
    }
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

/// A link row of `target` that drives `drive` (FR-1220).
fn row(target: Value, to: &str) -> Value {
    json!({ "target": target, "drive": { "to": to } })
}

fn attribute_rows(group_name: &str, attribute: &str) -> Value {
    json!([{ "target": group(group_name), "drive": { "to": "Attribute", "attribute": attribute } }])
}

/// The output rows of `group_name`, one for each (output, attribute).
fn output_rows(group_name: &str, pairs: &[(&str, &str)]) -> Vec<Value> {
    pairs
        .iter()
        .map(|(output, attribute)| {
            json!({ "target": group(group_name),
                "drive": { "to": "Output", "output": output, "attribute": attribute } })
        })
        .collect()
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

    // --- Palettes ---
    // A new project has the palette "Standard" (FR-1414); the venue takes it over.
    d.send(json!({ "type": "RenamePalette", "from": "Standard", "to": "Venue" }))
        .await;
    let venue = [
        ("Warm", rgb(100.0, 58.0, 18.0)),
        ("Red", rgb(100.0, 0.0, 0.0)),
        ("Magenta", rgb(100.0, 0.0, 70.0)),
        ("Blue", rgb(0.0, 12.0, 100.0)),
        ("Cyan", rgb(0.0, 85.0, 100.0)),
        ("Lime", rgb(55.0, 100.0, 0.0)),
    ];
    // The show keeps its six default names before these.
    // The venue gives colours only to its own names.
    for colour in dmx_studio::engine::DEFAULT_COLOUR_NAMES {
        d.send(json!({ "type": "RemovePaletteColour", "palette": "Venue", "colour": colour }))
            .await;
    }
    for (n, (name, value)) in venue.into_iter().enumerate() {
        d.send(json!({ "type": "AddColourName", "palette": "Venue" }))
            .await;
        let added = format!("Colour {}", 7 + n);
        d.send(json!({ "type": "RenameColourName", "from": added, "to": name }))
            .await;
        d.send(json!({ "type": "SetPaletteColour", "palette": "Venue", "colour": name, "value": value }))
            .await;
    }

    // --- Positions of the movers ---
    let spread: Vec<f64> = vec![20.0, 35.0, 50.0, 50.0, 65.0, 80.0];
    for (id, pan) in mover_ids.iter().zip(&spread) {
        d.fixtures(&[*id], "Pan", *pan).await;
        d.fixtures(&[*id], "Tilt", 40.0).await;
    }

    // --- Scenes ---
    // Walk-in: warm house light, movers low.
    d.send(json!({ "type": "ApplyColourNameToGroup", "group": "Front PARs", "colour": "Warm" }))
        .await;
    d.group("Front PARs", "Intensity", 45.0).await;
    d.colour("Back bars", 30.0, [100.0, 55.0, 15.0, 35.0]).await;
    d.group("Stage wash", "Intensity", 60.0).await;
    d.group("Movers", "Intensity", 15.0).await;
    d.group("Strobes", "Intensity", 0.0).await;
    d.group("Strobes", "Shutter", 0.0).await;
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
    d.group("Strobes", "Shutter", 35.0).await;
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
    d.group("Strobes", "Shutter", 0.0).await;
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

    // --- Effects ---
    for definition in [breathe("Chase", 2.0, 0.4), colour_wave(), mover_circle()] {
        d.send(json!({ "type": "SetEffectDefinition", "definition": definition }))
            .await;
    }
    for effect in [
        instance(
            "PAR chase",
            "Chase",
            "Front PARs",
            &[("Level", Attribute::Intensity)],
        ),
        instance(
            "Colour wave",
            "Colour wave",
            "Back bars",
            &[
                ("Red", Attribute::Red),
                ("Green", Attribute::Green),
                ("Blue", Attribute::Blue),
            ],
        ),
        instance(
            "Mover circle",
            "Mover circle",
            "Movers",
            &[("Pan", Attribute::Pan), ("Tilt", Attribute::Tilt)],
        ),
        instance(
            "Wash pulse",
            "Chase",
            "Stage wash",
            &[("Level", Attribute::Intensity)],
        ),
    ] {
        d.send(json!({ "type": "SetEffectInstance", "instance": effect }))
            .await;
    }

    // --- Session: tempo, quantise, clips and stop marks ---
    d.send(json!({ "type": "SetShowTempo", "bpm": 120.0, "beat_one": false }))
        .await;
    d.send(json!({ "type": "SetQuantise", "quantise": "Bar" }))
        .await;
    let effect = |name: &str| json!({ "type": "Effect", "instance": name });
    let stop = json!({ "type": "Stop" });
    for (scene, column, cell) in [
        ("Party", "Front PARs", effect("PAR chase")),
        ("Party", "Movers", effect("Mover circle")),
        ("Party", "Back bars", effect("Colour wave")),
        ("Blue mood", "Back bars", effect("Colour wave")),
        ("Warm stage", "Stage wash", effect("Wash pulse")),
        ("Blackout", "Front PARs", stop.clone()),
        ("Blackout", "Movers", stop.clone()),
        ("Blackout", "Back bars", stop.clone()),
        ("Blackout", "Stage wash", stop.clone()),
        ("Blackout", "Strobes", stop.clone()),
    ] {
        d.send(json!({ "type": "SetClip", "scene": scene, "column": column, "cell": cell }))
            .await;
    }

    // --- Control pages ---
    let effect_link = |name: &str| json!({ "type": "Effect", "name": name });
    let all_effects = ["PAR chase", "Colour wave", "Mover circle", "Wash pulse"]
        .map(effect_link)
        .to_vec();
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
            json!({ "label": "Front PARs", "caption": "Intensity" , "colour": "Amber" }),
        ),
        ctl(
            "Back bars",
            "Fader",
            (2, 1, 1, 3),
            json!({ "label": "Back bars", "caption": "Intensity", "colour": "Blue",
            "shape": { "low": 0, "high": 100, "curve": "SCurve", "strength": 50, "fan": 0 } }),
        ),
        ctl(
            "Movers",
            "Fader",
            (3, 1, 1, 3),
            json!({ "label": "Movers", "caption": "Intensity", "colour": "Purple" }),
        ),
        ctl(
            "Stage wash",
            "Fader",
            (4, 1, 1, 3),
            json!({ "label": "Wash", "caption": "Intensity", "colour": "Teal" }),
        ),
        ctl(
            "Wash and PARs",
            "Fader",
            (5, 1, 1, 3),
            json!({ "label": "Wash + PARs", "caption": "Wash and PARs intensity", "colour": "Pink",
            "rows": [],
            "shape": { "low": 10, "high": 90, "invert": false, "curve": "Square", "strength": 40, "fan": 0 } }),
        ),
        ctl(
            "White fan",
            "Fader",
            (6, 1, 1, 3),
            json!({ "label": "White fan", "caption": "Front PARs white", "colour": "Grey", "rows": attribute_rows("Front PARs", "White"),
            "shape": { "low": 0, "high": 100, "curve": "Linear", "strength": 0, "fan": 60 } }),
        ),
        ctl(
            "Movers XY",
            "PositionPad",
            (7, 1, 2, 3),
            json!({ "label": "Movers", "colour": "Purple", "rows": output_rows("Movers", &[("X", "Pan"), ("Y", "Tilt")]) }),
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
            json!({ "label": "Zoom", "rows": attribute_rows("Movers", "Zoom") }),
        ),
        ctl(
            "Flash PARs",
            "Button",
            (6, 4, 1, 1),
            json!({ "label": "Flash PARs", "fill": "Amber", "symbol": "Bulb", 
            "press": [{ "type": "FlashSwitch" }, { "type": "FlashFixtures", "fixtures": par_ids }] }),
        ),
        ctl(
            "RGBW mixer",
            "ColourMixer",
            (7, 4, 2, 2),
            json!({ "label": "Mixer", "mixer": "Rgbw", "rows": output_rows("Front PARs",
                &[("Red", "Red"), ("Green", "Green"), ("Blue", "Blue"), ("White", "White")]) }),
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
            json!({ "label": "Strobes", "fill": "Pink", "symbol": "Strobe", 
            "press": [{ "type": "FlashSwitch" }, { "type": "FlashFixtures", "fixtures": strobe_ids }] }),
        ),
        ctl(
            "Blackout",
            "Button",
            (6, 5, 1, 1),
            json!({ "label": "Blackout", "fill": "#7A1F1F", "on_fill": "#FF2A1F", "symbol": "Blackout", "press": [{ "type": "Blackout", "mode": "Toggle" }] }),
        ),
        ctl(
            "Scene Walk-in",
            "Button",
            (1, 6, 1, 1),
            json!({ "label": "Walk-in", "fill": "Amber", "symbol": "Number", "badge": 1, "press": [{ "type": "RecallScene", "name": "Walk-in" }] }),
        ),
        ctl(
            "Scene Warm stage",
            "Button",
            (2, 6, 1, 1),
            json!({ "label": "Warm stage", "fill": "Amber", "symbol": "Number", "badge": 2, "press": [{ "type": "RecallScene", "name": "Warm stage" }] }),
        ),
        ctl(
            "Scene Blue mood",
            "Button",
            (3, 6, 1, 1),
            json!({ "label": "Blue mood", "fill": "Blue", "symbol": "Number", "badge": 3, "press": [{ "type": "RecallScene", "name": "Blue mood" }] }),
        ),
        ctl(
            "Scene Party",
            "Button",
            (4, 6, 1, 1),
            json!({ "label": "Party", "fill": "Pink", "symbol": "Number", "badge": 4, "press": [{ "type": "RecallScene", "name": "Party" }] }),
        ),
        ctl(
            "Scene Blackout",
            "Button",
            (5, 6, 1, 1),
            json!({ "label": "Blackout", "fill": "Grey", "symbol": "Number", "badge": 5, "press": [{ "type": "RecallScene", "name": "Blackout" }] }),
        ),
        ctl(
            "Next scene",
            "Button",
            (6, 6, 1, 1),
            json!({ "label": "Next", "fill": "Teal", "symbol": "Right", "press": [{ "type": "Function", "function": "NextScene" }] }),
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
            json!({ "label": "PAR chase", "fill": "Amber", "symbol": "Play", "on_symbol": "Stop", "latch": true, "press": [{ "type": "StartEffect", "name": "PAR chase" }], "release": [{ "type": "StopEffect", "name": "PAR chase" }] }),
        ),
        ctl(
            "Colour wave",
            "Button",
            (3, 1, 2, 2),
            json!({ "label": "Colour wave", "fill": "Blue", "symbol": "Play", "on_symbol": "Stop", "latch": true, "press": [{ "type": "StartEffect", "name": "Colour wave" }], "release": [{ "type": "StopEffect", "name": "Colour wave" }] }),
        ),
        ctl(
            "Mover circle",
            "Button",
            (5, 1, 2, 2),
            json!({ "label": "Mover circle", "fill": "Purple", "symbol": "Play", "on_symbol": "Stop", "latch": true, "press": [{ "type": "StartEffect", "name": "Mover circle" }], "release": [{ "type": "StopEffect", "name": "Mover circle" }] }),
        ),
        ctl(
            "Wash pulse",
            "Button",
            (7, 1, 2, 2),
            json!({ "label": "Wash pulse", "fill": "Teal", "symbol": "Play", "on_symbol": "Stop", "latch": true, "press": [{ "type": "StartEffect", "name": "Wash pulse" }], "release": [{ "type": "StopEffect", "name": "Wash pulse" }] }),
        ),
        ctl(
            "Speed",
            "Knob",
            (1, 3, 1, 1),
            json!({ "label": "Speed", "caption": "All effects speed", "rows": all_effects.iter().map(|e| row(e.clone(), "Speed")).collect::<Vec<_>>() }),
        ),
        ctl(
            "Size",
            "Knob",
            (2, 3, 1, 1),
            json!({ "label": "Size", "caption": "All effects size", "rows": all_effects.iter().map(|e| row(e.clone(), "Size")).collect::<Vec<_>>() }),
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
            json!({ "label": "Stop all", "fill": "Grey", "symbol": "Stop", "press": [{ "type": "Function", "function": "StopAllEffects" }] }),
        ),
        ctl(
            "Next scene",
            "Button",
            (8, 3, 1, 1),
            json!({ "label": "Next", "fill": "Teal", "symbol": "Right", "press": [{ "type": "Function", "function": "NextScene" }] }),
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

    for (control, groups) in [
        ("Front PARs", &["Front PARs"][..]),
        ("Back bars", &["Back bars"][..]),
        ("Movers", &["Movers"][..]),
        ("Stage wash", &["Stage wash"][..]),
        ("Wash and PARs", &["Stage wash", "Front PARs"][..]),
    ] {
        for group in groups {
            d.send(json!({ "type": "AddMaster", "master": {
                "input": { "from": "Control", "control": control },
                "target": { "type": "Group", "group": group },
                "attribute": "Intensity"
            } }))
            .await;
        }
    }
    d.send(json!({ "type": "SetControlLevel", "control": "Stage wash", "level": 85 }))
        .await;
    d.send(json!({ "type": "SetControlLevel", "control": "Wash and PARs", "level": 100 }))
        .await;

    // --- Crossfader and the state the show opens in ---
    d.send(json!({ "type": "SetNextScene", "crossfader": 1, "scene": "Party" }))
        .await;
    d.send(json!({ "type": "RecallScene", "name": "Walk-in" }))
        .await;
    tokio::time::sleep(Duration::from_millis(3500)).await;
    d.settle().await;
    // The Default scene, which the show opens with, takes that look.
    let ids: Vec<u64> = d.state["fixtures"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["id"].as_u64().unwrap())
        .collect();
    for id in ids {
        d.send(json!({ "type": "SetScenePart", "scene": "Default",
            "part": { "type": "Look", "fixture": id }, "on": true }))
            .await;
    }
    d.settle().await;
}

/// "Add demo venue" (FR-1631): the example is built into the program and added
/// as a new project on request.
mod demo_venue {
    use std::collections::BTreeMap;
    use std::net::{Ipv4Addr, TcpListener};
    use std::process::{Child, Command, Stdio};
    use std::time::Instant;

    use super::*;
    use dmx_studio::engine::{Fixture, FixtureId, FixtureType, Percent, SceneValue, Source};
    use dmx_studio::network::NetworkSettings;
    use dmx_studio::output::RouteSetting;
    use dmx_studio::startup::{self, Start};
    use dmx_studio::{import, library};

    const NAME: &str = "Demo Venue";

    /// The delivered file, read by the test, under `name`.
    fn delivered(name: &str) -> Project {
        let bytes = std::fs::read(example_path()).expect("the example show exists");
        Project {
            name: name.into(),
            ..projects::from_file(&bytes).expect("the example show reads")
        }
    }

    struct Desk {
        web: WebServer,
        running: engine::Running,
        store: PathBuf,
    }

    impl Desk {
        /// A second handle on the show file of the server.
        fn store(&self) -> ProjectStore {
            ProjectStore::open(&self.store).unwrap()
        }
    }

    /// A server whose open project "Rehearsal" has one lit fixture, with the
    /// grand master at 60 %. It has no output assigned, so it sends nothing.
    fn desk(name: &str) -> Desk {
        let path = temp_path(name).with_extension("db");
        let mut store = ProjectStore::open(&path).unwrap();
        store.create("Rehearsal").unwrap();
        store.set_active("Rehearsal").unwrap();
        let Start { mut engine, .. } = startup::restore(&store).unwrap();
        let par = common::fixture_type("Par", &[Attribute::Intensity]);
        let id = engine.add_fixture("Front", &par, "Standard", 1, 1).unwrap();
        engine.set(&[id], Attribute::Intensity, Percent(80.0));
        engine.set_grand_master(Percent(60.0));
        let running = engine::spawn(engine, Output::new().unwrap());
        let web = WebServer::start_with_projects(
            "127.0.0.1:0".parse().unwrap(),
            Assets::Dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client")),
            running.handle(),
            store,
            Folder::new(temp_dir(&format!("{name}-folder"))),
        )
        .expect("server starts");
        Desk {
            web,
            running,
            store: path,
        }
    }

    async fn connect(addr: SocketAddr) -> Socket {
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

    /// The next message for which `wanted` holds; an error of the server fails
    /// the test with its text.
    async fn until(socket: &mut Socket, what: &str, wanted: impl Fn(&Value) -> bool) -> Value {
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                    let value: Value = serde_json::from_str(&text).unwrap();
                    assert_ne!(value["type"], "Error", "{what}: {}", value["message"]);
                    if wanted(&value) {
                        return value;
                    }
                }
            }
        })
        .await
        .unwrap_or_else(|_| panic!("{what}: nothing in time"))
    }

    async fn state_where(socket: &mut Socket, ok: impl Fn(&Value) -> bool) -> Value {
        until(socket, "state", |v| v["type"] == "State" && ok(&v["state"])).await["state"].clone()
    }

    /// Waits for a project list that has the stored project `name`.
    async fn listed(socket: &mut Socket, name: &str) -> Value {
        until(socket, &format!("list with {name}"), |v| {
            v["type"] == "Projects"
                && v["projects"].as_array().is_some_and(|rows| {
                    rows.iter()
                        .any(|r| r["name"] == name && r["stored"] == true)
                })
        })
        .await
    }

    /// Adds the demo venue and waits until it is listed as `name`.
    async fn add_demo(socket: &mut Socket, name: &str) -> Value {
        send(socket, json!({ "type": "AddDemoProject" })).await;
        listed(socket, name).await
    }

    // @req FR-1631, US-909
    #[tokio::test(flavor = "multi_thread")]
    async fn adding_the_demo_venue_leaves_the_open_show_as_it_is() {
        let desk = desk("demo-add");
        let mut device = connect(desk.web.local_addr()).await;
        let before = state_where(&mut device, |s| s["grand_master"] == 60.0).await;

        let list = add_demo(&mut device, NAME).await;

        assert_eq!(list["active"], "Rehearsal");
        // A message that changes no light, handled after the one before.
        let id = before["fixtures"][0]["id"].clone();
        send(
            &mut device,
            json!({ "type": "SaveGroup", "name": "Marker", "fixtures": [id] }),
        )
        .await;
        let after = state_where(&mut device, |s| {
            s["groups"]
                .as_array()
                .is_some_and(|g| g.iter().any(|g| g["name"] == "Marker"))
        })
        .await;
        for key in ["project", "grand_master", "fixtures", "universes"] {
            assert_eq!(after[key], before[key], "{key}");
        }
        desk.running.stop();
    }

    // @req FR-1631, US-909
    #[tokio::test(flavor = "multi_thread")]
    async fn further_copies_are_numbered_and_changed_copies_stay() {
        let desk = desk("demo-copies");
        let mut device = connect(desk.web.local_addr()).await;

        add_demo(&mut device, NAME).await;
        assert_eq!(desk.store().load(NAME).unwrap(), delivered(NAME));

        // The operator changes the first copy.
        send(
            &mut device,
            json!({ "type": "SwitchProject", "name": NAME }),
        )
        .await;
        let state = state_where(&mut device, |s| s["project"] == NAME).await;
        let id = state["fixtures"][0]["id"].clone();
        send(
            &mut device,
            json!({ "type": "SaveGroup", "name": "Mine", "fixtures": [id] }),
        )
        .await;
        state_where(&mut device, |s| {
            s["groups"]
                .as_array()
                .is_some_and(|g| g.iter().any(|g| g["name"] == "Mine"))
        })
        .await;
        send(
            &mut device,
            json!({ "type": "SwitchProject", "name": "Rehearsal" }),
        )
        .await;
        state_where(&mut device, |s| s["project"] == "Rehearsal").await;
        let changed = desk.store().load(NAME).unwrap();
        assert!(changed.groups.iter().any(|g| g.name == "Mine"));

        add_demo(&mut device, "Demo Venue 2").await;
        add_demo(&mut device, "Demo Venue 3").await;

        let store = desk.store();
        assert_eq!(store.load(NAME).unwrap(), changed, "the changed copy");
        for name in ["Demo Venue 2", "Demo Venue 3"] {
            assert_eq!(store.load(name).unwrap(), delivered(name), "{name}");
        }

        // A renamed copy stays; the free name is used again.
        send(
            &mut device,
            json!({ "type": "RenameProject", "from": NAME, "to": "My venue" }),
        )
        .await;
        listed(&mut device, "My venue").await;
        add_demo(&mut device, NAME).await;

        assert_eq!(
            store.load("My venue").unwrap(),
            Project {
                name: "My venue".into(),
                ..changed
            }
        );
        assert_eq!(store.load(NAME).unwrap(), delivered(NAME));
        desk.running.stop();
    }

    // @req FR-1631, US-909
    #[tokio::test(flavor = "multi_thread")]
    async fn a_device_that_is_not_the_master_device_may_add_it_as_it_may_create() {
        let desk = desk("demo-rights");
        let mut laptop = connect(desk.web.local_addr()).await;
        send(
            &mut laptop,
            json!({ "type": "Hello", "device_id": "laptop" }),
        )
        .await;
        until(&mut laptop, "the master device", |v| {
            v["type"] == "Master" && v["master"] == true
        })
        .await;
        let mut phone = connect(desk.web.local_addr()).await;
        send(&mut phone, json!({ "type": "Hello", "device_id": "phone" })).await;
        until(&mut phone, "not the master device", |v| {
            v["type"] == "Master" && v["master"] == false
        })
        .await;

        send(
            &mut phone,
            json!({ "type": "CreateProject", "name": "Tour" }),
        )
        .await;
        listed(&mut phone, "Tour").await;
        add_demo(&mut phone, NAME).await;
        desk.running.stop();
    }

    /// Opens the stored project `name` and returns the first state that shows it.
    async fn open(socket: &mut Socket, name: &str) -> Value {
        send(socket, json!({ "type": "SwitchProject", "name": name })).await;
        state_where(socket, |s| s["project"] == name).await
    }

    /// Switches the DMX output of the open project on or off.
    async fn switch_output(socket: &mut Socket, on: bool) {
        send(socket, json!({ "type": "SetOutputEnabled", "enabled": on })).await;
        state_where(socket, |s| s["output_enabled"] == on).await;
    }

    // @req FR-1632, US-909
    #[tokio::test(flavor = "multi_thread")]
    async fn the_demo_venue_opens_with_the_output_off_and_sends_nothing() {
        let desk = desk("demo-off");
        let mut device = connect(desk.web.local_addr()).await;
        let (node, target) = common::node();
        add_demo(&mut device, NAME).await;

        let state = open(&mut device, NAME).await;
        assert_eq!(state["output_enabled"], false, "the delivered demo");

        // With an output assigned there is somewhere to send to.
        send(
            &mut device,
            json!({ "type": "Assign", "universe": 1, "route": {
                "protocol": "ArtNet", "target": target.to_string(), "port_address": 0 } }),
        )
        .await;
        let state = state_where(&mut device, |s| {
            s["universes"]
                .as_array()
                .is_some_and(|u| u.iter().any(|u| !u["route"].is_null()))
        })
        .await;
        assert_eq!(state["output_enabled"], false);
        assert!(
            common::receive_art_dmx(&node).is_none(),
            "assigned while off"
        );

        // Opening it again, from a project whose output is on, sends nothing.
        open(&mut device, "Rehearsal").await;
        let state = open(&mut device, NAME).await;
        assert_eq!(state["output_enabled"], false);
        assert!(common::receive_art_dmx(&node).is_none(), "opened while off");
        desk.running.stop();
    }

    // Only the switch is checked: without assigned outputs the restored output
    // has the default route, a broadcast, so it is never run here.
    // @req FR-1632, US-909
    #[test]
    fn after_a_restart_with_the_demo_venue_open_the_output_is_still_off() {
        let path = temp_path("demo-restart").with_extension("db");
        let mut store = ProjectStore::open(&path).unwrap();
        store.add_demo().unwrap();
        store.set_active(NAME).unwrap();

        let start = startup::restore(&store).unwrap();

        assert!(!start.output.is_enabled());
    }

    // @req FR-1632, US-909
    #[tokio::test(flavor = "multi_thread")]
    async fn each_project_opens_with_the_output_as_it_was_left() {
        let desk = desk("demo-switches");
        let mut device = connect(desk.web.local_addr()).await;
        switch_output(&mut device, false).await;
        send(
            &mut device,
            json!({ "type": "CreateProject", "name": "Tour" }),
        )
        .await;
        listed(&mut device, "Tour").await;
        add_demo(&mut device, NAME).await;

        let new = open(&mut device, "Tour").await;
        assert_eq!(new["output_enabled"], true, "a new project");
        let demo = open(&mut device, NAME).await;
        assert_eq!(demo["output_enabled"], false, "the delivered demo");
        switch_output(&mut device, true).await;

        let off = open(&mut device, "Rehearsal").await;
        assert_eq!(off["output_enabled"], false, "left off");
        let on = open(&mut device, NAME).await;
        assert_eq!(on["output_enabled"], true, "left on");

        // The switch of the project that is active after a restart counts.
        open(&mut device, "Rehearsal").await;
        desk.running.stop();
        let mut store = ProjectStore::open(&desk.store).unwrap();
        assert!(!startup::restore(&store).unwrap().output.is_enabled());
        store.set_active(NAME).unwrap();
        assert!(startup::restore(&store).unwrap().output.is_enabled());
    }

    /// The dimmer byte of "Dark" (80 %) and of "Lit" (20 %).
    const DARK_LOOK: u8 = 204;
    const LIT_LOOK: u8 = 51;

    /// A project with one dimmer at `level` that sends universe 1 to `node`.
    fn dimmed(name: &str, level: f32, on: bool, node: SocketAddr) -> Project {
        let par = common::fixture_type("Par", &[Attribute::Intensity]);
        Project {
            name: name.into(),
            fixtures: vec![Fixture {
                id: FixtureId(1),
                name: "Front".into(),
                type_name: par.name.clone(),
                mode: "Standard".into(),
                universe: 1,
                address: 1,
                channels: vec![Attribute::Intensity],
                invert_pan: false,
                invert_tilt: false,
                swap: false,
            }],
            fixture_types: vec![par],
            levels: vec![SceneValue {
                fixture: FixtureId(1),
                attribute: Attribute::Intensity,
                level,
            }],
            outputs: BTreeMap::from([(
                1,
                RouteSetting::ArtNet {
                    target: node.to_string(),
                    port_address: 0,
                },
            )]),
            output_enabled: on,
            ..Project::default()
        }
    }

    /// Switches from "Dark", whose output is `dark_on`, to "Lit", whose output
    /// is `lit_on`, with a switch fade of 3 s, after activating Freeze if
    /// `freeze`. An output that is off is then switched on. Returns the dimmer
    /// bytes of the first packets the node of "Lit" gets and whether Freeze is
    /// active when "Lit" is open. Both nodes are private and on loopback.
    async fn first_levels_of_lit(
        name: &str,
        dark_on: bool,
        lit_on: bool,
        freeze: bool,
    ) -> (Vec<u8>, bool) {
        let (dark_node, dark_target) = common::node();
        let (lit_node, lit_target) = common::node();
        let path = temp_path(name).with_extension("db");
        let mut store = ProjectStore::open(&path).unwrap();
        for project in [
            dimmed("Dark", 80.0, dark_on, dark_target),
            dimmed("Lit", 20.0, lit_on, lit_target),
        ] {
            store
                .import(project, projects::Outputs::FromFile, None)
                .unwrap();
        }
        store.set_switch_fade(Duration::from_secs(3)).unwrap();
        store.set_active("Dark").unwrap();
        let Start {
            engine, mut output, ..
        } = startup::restore(&store).unwrap();
        output.set_local_address(Some(Ipv4Addr::LOCALHOST)).unwrap();
        let running = engine::spawn(engine, output);
        let web = WebServer::start_with_projects(
            "127.0.0.1:0".parse().unwrap(),
            Assets::Dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client")),
            running.handle(),
            store,
            Folder::new(temp_dir(&format!("{name}-folder"))),
        )
        .expect("server starts");
        let mut device = connect(web.local_addr()).await;
        state_where(&mut device, |s| s["project"] == "Dark").await;
        let sent = common::receive_art_dmx(&dark_node);
        match dark_on {
            true => assert_eq!(sent.expect("Dark is sent").1[0], DARK_LOOK),
            false => assert!(sent.is_none(), "Dark is off"),
        }

        if freeze {
            send(&mut device, json!({ "type": "SetFreeze", "active": true })).await;
            state_where(&mut device, |s| s["frozen"] == true).await;
        }

        let state = open(&mut device, "Lit").await;
        if !lit_on {
            assert!(common::receive_art_dmx(&lit_node).is_none(), "Lit is off");
            switch_output(&mut device, true).await;
        }
        let levels = (0..6)
            .map(|_| common::receive_art_dmx(&lit_node).expect("Lit is sent").1[0])
            .collect();
        running.stop();
        (levels, state["frozen"].as_bool().expect("frozen"))
    }

    // @req FR-1632, FR-160, US-909
    #[tokio::test(flavor = "multi_thread")]
    async fn switching_on_by_opening_a_project_sends_only_its_light_at_once() {
        let (levels, _) = first_levels_of_lit("demo-off-on", false, true, false).await;

        assert_eq!(levels, [LIT_LOOK; 6]);
    }

    // @req FR-160, US-909
    #[tokio::test(flavor = "multi_thread")]
    async fn a_switch_with_the_output_on_before_still_fades() {
        let (levels, _) = first_levels_of_lit("demo-on-on", true, true, false).await;

        assert!(
            levels[0] > LIT_LOOK,
            "the fade starts near the light before: {levels:?}"
        );
    }

    // @req FR-1632, FR-028, US-909
    #[tokio::test(flavor = "multi_thread")]
    async fn switching_on_by_opening_a_project_releases_freeze() {
        let (levels, frozen) = first_levels_of_lit("demo-off-on-freeze", false, true, true).await;

        assert_eq!(levels, [LIT_LOOK; 6]);
        assert!(!frozen, "Freeze is released");
    }

    // @req FR-1632, FR-028, US-909
    #[tokio::test(flavor = "multi_thread")]
    async fn a_switch_with_the_output_on_before_keeps_freeze() {
        let (levels, frozen) = first_levels_of_lit("demo-on-on-freeze", true, true, true).await;

        assert_eq!(levels, [DARK_LOOK; 6]);
        assert!(frozen, "Freeze stays active");
    }

    // @req FR-1632, FR-028, US-909
    #[tokio::test(flavor = "multi_thread")]
    async fn opening_a_project_that_is_off_while_the_output_is_off_releases_freeze() {
        let (levels, frozen) = first_levels_of_lit("demo-off-off-freeze", false, false, true).await;

        assert!(!frozen, "Freeze is released");
        assert_eq!(levels, [LIT_LOOK; 6]);
    }

    /// Stops the server when the test ends, also when it fails.
    struct Program(Child);

    impl Drop for Program {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    // The program itself, started in an empty folder with an empty data folder,
    // so that the demo can only come out of the program.
    // @req FR-1631, US-909
    #[tokio::test(flavor = "multi_thread")]
    async fn a_fresh_program_starts_empty_and_holds_the_demo_venue_itself() {
        let folder = temp_dir("demo-fresh");
        let show_file = folder.join("show.db");
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        // DMX leaves only through the loopback interface.
        let mut store = ProjectStore::open(&show_file).unwrap();
        store
            .set_network(&NetworkSettings {
                web_port: port,
                output_address: Some("127.0.0.1".into()),
            })
            .unwrap();
        store
            .set_host_name(&format!("dmx-studio-demo-{}", std::process::id()))
            .unwrap();
        drop(store);
        let client = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
        let _program = Program(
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
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let end = Instant::now() + Duration::from_secs(20);
        while TcpStream::connect(addr).is_err() {
            assert!(Instant::now() < end, "no server on port {port}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let mut device = connect(addr).await;

        // The first start opens an empty project, never the demo (FR-161).
        let first = state_where(&mut device, |_| true).await;
        assert_ne!(first["project"], NAME);
        assert_eq!(first["fixtures"], json!([]));
        send(&mut device, json!({ "type": "ListProjects" })).await;
        let list = until(&mut device, "the project list", |v| v["type"] == "Projects").await;
        assert!(
            list["projects"]
                .as_array()
                .unwrap()
                .iter()
                .all(|r| r["name"] != NAME),
            "{list}"
        );

        add_demo(&mut device, NAME).await;
        send(
            &mut device,
            json!({ "type": "SwitchProject", "name": NAME }),
        )
        .await;
        let state = state_where(&mut device, |s| s["project"] == NAME).await;

        assert_eq!(state["fixtures"].as_array().unwrap().len(), 24);
        let names = |list: &Value| -> Vec<String> {
            list.as_array()
                .into_iter()
                .flatten()
                .map(|item| item["name"].as_str().unwrap().into())
                .collect()
        };
        assert_eq!(names(&state["layouts"][0]["pages"]), ["Main", "Effects"]);
        assert_eq!(
            names(&state["effects"]["instances"]),
            ["PAR chase", "Colour wave", "Mover circle", "Wash pulse"]
        );
        assert_eq!(
            names(&state["effects"]["definitions"]).len(),
            delivered(NAME).effects.definitions.len()
        );
        let universes = state["universes"].as_array().unwrap();
        assert!(!universes.is_empty());
        for universe in universes {
            assert!(universe["route"].is_null(), "{}", universe["route"]);
        }
    }

    // What the program ships is dmx-studio's own (NEED-083, FR-1311). This one
    // holds already and keeps foreign fixture data out of the file.
    // @req FR-1631, US-909
    #[test]
    fn every_fixture_type_of_the_demo_venue_is_own_work() {
        // What each type must be: as built in, or as the import of the
        // project's own file gives it.
        let mut own: Vec<FixtureType> = library::builtin()
            .into_iter()
            .filter(
                |t| matches!(&t.source, Source::Builtin { library, .. } if library == "dmx-studio"),
            )
            .collect();
        own.extend(own_files().map(|(file, bytes)| import::read(file, &bytes).expect(file)));

        for fixture_type in delivered(NAME).fixture_types {
            assert!(
                own.contains(&fixture_type),
                "not dmx-studio's own: {fixture_type:?}"
            );
        }
    }
}
