// What the server sends when it starts (US-019).
// The recovery time on a Raspberry Pi 4 is TC-080 in docs/test-plan.adoc.

use crate::common;

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::{node, receive_art_dmx, temp_path};
use dmx_studio::engine::FixtureType;
use dmx_studio::engine::{
    self, Attribute, Command, Fixture, FixtureId, Mode, Percent, Scene, SceneTiming, SceneValue,
};
use dmx_studio::output::RouteSetting;
use dmx_studio::projects::{self, Outputs, Project};
use dmx_studio::startup;
use dmx_studio::store::ProjectStore;

fn show_file() -> PathBuf {
    temp_path("startup").with_extension("db")
}

fn dimmer_type() -> FixtureType {
    FixtureType {
        name: "Dimmer".into(),
        modes: vec![Mode {
            name: "1 channel".into(),
            channels: vec![Attribute::Intensity],
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn dimmer(id: u32, universe: u16, address: u16) -> Fixture {
    Fixture {
        id: FixtureId(id),
        name: format!("Dimmer {id}"),
        type_name: "Dimmer".into(),
        mode: "1 channel".into(),
        universe,
        address,
        channels: vec![Attribute::Intensity],
        invert_pan: false,
        invert_tilt: false,
        swap: false,
    }
}

fn art_net(target: SocketAddr, port_address: u16) -> RouteSetting {
    RouteSetting::ArtNet {
        target: target.to_string(),
        port_address,
    }
}

/// A project "Gala" with two dimmers at addresses 1 and 2 of universe 1 and
/// one at address 1 of universe 2, the scene "Work light" (first dimmer at
/// 70 %) and last levels of 30 % on every dimmer.
fn gala(fallback: Option<&str>) -> Project {
    let fixtures = vec![dimmer(1, 1, 1), dimmer(2, 1, 2), dimmer(3, 2, 1)];
    let levels = fixtures
        .iter()
        .map(|f| SceneValue {
            fixture: f.id,
            attribute: Attribute::Intensity,
            level: 30.0,
        })
        .collect();
    Project {
        name: "Gala".into(),
        fixtures,
        fixture_types: vec![dimmer_type()],
        scenes: vec![Scene {
            name: "Work light".into(),
            fade_ms: 0,
            values: vec![SceneValue {
                fixture: FixtureId(1),
                attribute: Attribute::Intensity,
                level: 70.0,
            }],
            colours: Vec::new(),
            clips: BTreeMap::new(),
            timing: SceneTiming::default(),
            ..Scene::default()
        }],
        outputs: BTreeMap::from([
            (1, art_net("127.0.0.1:6454".parse().unwrap(), 0)),
            (2, art_net("127.0.0.1:6454".parse().unwrap(), 1)),
        ]),
        levels,
        fallback: fallback.map(str::to_string),
        layouts: Vec::new(),
        placements: Vec::new(),
        midi_links: Vec::new(),
        master_timeout_s: Some(30),
        buttons_save: false,
        show_tempo: 120.0,
        session: Default::default(),
        effects: Default::default(),
        groups: Vec::new(),
        palettes: Vec::new(),
        channel_mix: Vec::new(),
        mix_defaults: Default::default(),
        channel_orders: Default::default(),
        load_messages: Vec::new(),
        colour_names: Vec::new(),
        master_palette: None,
        palette_change: Default::default(),
        ..Project::default()
    }
}

/// Stores `project` as the active project of a new show file.
fn store_active(path: &Path, project: Project) {
    let mut store = ProjectStore::open(path).unwrap();
    let name = store.import(project, Outputs::FromFile, None).unwrap();
    store.set_active(&name).unwrap();
}

/// Restarts the server on the show file at `path`, switches the DMX output and
/// keeps the state, as the server does while it runs.
async fn restart_and_switch(path: &Path, on: bool) {
    let mut store = ProjectStore::open(path).unwrap();
    let start = startup::restore(&store).unwrap();
    let running = engine::spawn(start.engine, start.output);
    let handle = running.handle();
    handle
        .execute(Command::SetOutputEnabled { enabled: on })
        .await
        .unwrap();
    let mut states = handle.state();
    let state = tokio::time::timeout(
        Duration::from_secs(5),
        states.wait_for(|s| s.output_enabled == on),
    )
    .await
    .expect("the switched state")
    .unwrap()
    .clone();
    store.save_state(&state).unwrap();
    running.stop();
}

/// Whether the output is on after a restart on the show file at `path`.
fn on_after_restart(path: &Path) -> bool {
    let store = ProjectStore::open(path).unwrap();
    startup::restore(&store).unwrap().output.is_enabled()
}

/// "Gala" with its only output on a private node, so that nothing leaves the
/// computer while its output is on.
fn private_gala(target: SocketAddr) -> Project {
    Project {
        outputs: BTreeMap::from([(1, art_net(target, 0))]),
        ..gala(None)
    }
}

// @req FR-1632, US-909
#[tokio::test(flavor = "multi_thread")]
async fn the_output_switch_is_saved_with_the_open_project_and_survives_a_restart() {
    let (_socket, target) = node();
    let path = show_file();
    store_active(&path, private_gala(target));

    restart_and_switch(&path, false).await;
    assert!(!on_after_restart(&path), "switched off");
    let stored = ProjectStore::open(&path).unwrap().load("Gala").unwrap();
    let file: serde_json::Value =
        serde_json::from_slice(&projects::to_file(&stored).unwrap()).unwrap();
    assert_eq!(file["output_enabled"], false, "exported with the project");

    restart_and_switch(&path, true).await;
    assert!(on_after_restart(&path), "switched on again");
}

// @req FR-1632, US-909
#[tokio::test(flavor = "multi_thread")]
async fn a_project_delivered_off_stays_on_after_it_was_switched_on() {
    let (_socket, target) = node();
    let mut file: serde_json::Value =
        serde_json::from_slice(&projects::to_file(&private_gala(target)).unwrap()).unwrap();
    file["output_enabled"] = false.into();
    let delivered = projects::from_file(&serde_json::to_vec(&file).unwrap())
        .expect("a file with the output off");
    let path = show_file();
    store_active(&path, delivered);
    assert!(!on_after_restart(&path), "as delivered");

    restart_and_switch(&path, true).await;

    assert!(on_after_restart(&path));
}

/// Makes the last values of the project `name` unreadable, as a damaged
/// show file would; the rest of the project stays readable.
fn damage_last_values(path: &Path, name: &str) {
    let connection = rusqlite::Connection::open(path).unwrap();
    let data: String = connection
        .query_row("SELECT data FROM projects WHERE name = ?1", [name], |row| {
            row.get(0)
        })
        .unwrap();
    let mut file: serde_json::Value = serde_json::from_str(&data).unwrap();
    file["levels"] = serde_json::Value::String("unreadable".into());
    connection
        .execute(
            "UPDATE projects SET data = ?1 WHERE name = ?2",
            [file.to_string(), name.to_string()],
        )
        .unwrap();
}

// @req US-019, FR-080
#[test]
fn without_a_saved_show_the_server_sends_zero_on_every_channel_of_universe_1() {
    let store = ProjectStore::open(&show_file()).unwrap();

    let start = startup::restore(&store).unwrap();

    let universes: Vec<u16> = start.output.routes().keys().copied().collect();
    assert_eq!(universes, vec![1], "universe 1 is sent");
    assert!(
        start.engine.frame().universe(1).iter().all(|&v| v == 0),
        "zero on every channel"
    );
}

// @req US-019, FR-080
#[test]
fn when_the_last_values_cannot_be_read_the_server_sends_the_fallback_look() {
    let path = show_file();
    store_active(&path, gala(Some("Work light")));
    damage_last_values(&path, "Gala");
    let store = ProjectStore::open(&path).unwrap();

    let start = startup::restore(&store).unwrap();

    assert_eq!(start.engine.fallback(), Some("Work light"));
    let fallback = start
        .engine
        .fallback_frame()
        .expect("the fallback look is known");
    let frame = start.engine.frame();
    for universe in [1, 2] {
        assert_eq!(
            frame.universe(universe),
            fallback.universe(universe),
            "universe {universe} shows the fallback look"
        );
    }
    assert_eq!(frame.universe(1)[0], Percent(70.0).to_dmx());
}

// @req US-019, FR-080
#[test]
fn when_the_last_values_cannot_be_read_and_there_is_no_fallback_look_every_assigned_universe_gets_zero()
 {
    let path = show_file();
    store_active(&path, gala(None));
    damage_last_values(&path, "Gala");
    let store = ProjectStore::open(&path).unwrap();

    let start = startup::restore(&store).unwrap();

    let universes: Vec<u16> = start.output.routes().keys().copied().collect();
    assert_eq!(universes, vec![1, 2], "the universes of the project");
    let frame = start.engine.frame();
    for universe in [1, 2] {
        assert!(
            frame.universe(universe).iter().all(|&v| v == 0),
            "zero on every channel of universe {universe}"
        );
    }
}

/// A project that fills 4 universes with 512 dimmers each, at 50 %, with 20
/// scenes, sent by Art-Net to `target`.
fn full_rig(target: SocketAddr) -> Project {
    let mut fixtures = Vec::new();
    for universe in 1..=4u16 {
        for address in 1..=512u16 {
            let id = u32::from(universe - 1) * 512 + u32::from(address);
            fixtures.push(dimmer(id, universe, address));
        }
    }
    let values = |level: f32| -> Vec<SceneValue> {
        fixtures
            .iter()
            .map(|f| SceneValue {
                fixture: f.id,
                attribute: Attribute::Intensity,
                level,
            })
            .collect()
    };
    let scenes = (0..20)
        .map(|n| Scene {
            name: format!("Scene {n}"),
            fade_ms: 2000,
            values: values(n as f32 * 5.0),
            colours: Vec::new(),
            clips: BTreeMap::new(),
            timing: SceneTiming::default(),
            ..Scene::default()
        })
        .collect();
    Project {
        name: "Festival".into(),
        levels: values(50.0),
        fixtures,
        fixture_types: vec![dimmer_type()],
        scenes,
        outputs: (1..=4u16)
            .map(|universe| (universe, art_net(target, universe - 1)))
            .collect(),
        fallback: None,
        layouts: Vec::new(),
        placements: Vec::new(),
        midi_links: Vec::new(),
        master_timeout_s: Some(30),
        buttons_save: false,
        show_tempo: 120.0,
        session: Default::default(),
        effects: Default::default(),
        groups: Vec::new(),
        palettes: Vec::new(),
        channel_mix: Vec::new(),
        mix_defaults: Default::default(),
        channel_orders: Default::default(),
        load_messages: Vec::new(),
        colour_names: Vec::new(),
        master_palette: None,
        palette_change: Default::default(),
        ..Project::default()
    }
}

// @req US-019, NFR-005
#[test]
fn a_full_show_is_sent_again_within_10_seconds_after_the_server_starts() {
    let (socket, target) = node();
    let path = show_file();
    store_active(&path, full_rig(target));
    let expected = Percent(50.0).to_dmx();

    let started = Instant::now();
    let store = ProjectStore::open(&path).unwrap();
    let start = startup::restore(&store).unwrap();
    let running = engine::spawn(start.engine, start.output);
    let mut restored = BTreeSet::new();
    while restored.len() < 4 && started.elapsed() < Duration::from_secs(10) {
        if let Some((port_address, data)) = receive_art_dmx(&socket)
            && data.iter().all(|&v| v == expected)
        {
            restored.insert(port_address);
        }
    }
    let elapsed = started.elapsed();
    running.stop();

    assert_eq!(
        restored,
        BTreeSet::from([0, 1, 2, 3]),
        "every universe sent with its last values"
    );
    assert!(elapsed < Duration::from_secs(10), "took {elapsed:?}");
}
