// Dimming the whole rig with the grand master (US-090).

use crate::common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{fixture_type, temp_dir, temp_path};
use dmx_studio::engine::{
    self, Attribute, Command, Engine, FixtureId, FlashTarget, Percent, Running, State,
};
use dmx_studio::output::Output;
use dmx_studio::projects::{Folder, Project};
use dmx_studio::store::{ProjectStore, Saver};
use dmx_studio::web::{Assets, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

/// Two front pars with intensity and red at addresses 1 and 3; the scene
/// "Front" stores them at 80 % intensity and 30 % red. The programmer is
/// cleared afterwards.
fn front() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity, Attribute::Red]);
    let ids: Vec<FixtureId> = (0..2u16)
        .map(|i| {
            engine
                .add_fixture(&format!("Front {}", i + 1), &par, "Standard", 1, 1 + i * 2)
                .unwrap()
        })
        .collect();
    engine.set(&ids, Attribute::Intensity, Percent(80.0));
    engine.set(&ids, Attribute::Red, Percent(30.0));
    engine.save_scene("Front", &ids, Duration::ZERO).unwrap();
    engine.set(&ids, Attribute::Intensity, Percent(0.0));
    engine.set(&ids, Attribute::Red, Percent(0.0));
    (engine, ids)
}

fn channel(engine: &Engine, channel: usize) -> u8 {
    engine.frame_at(Instant::now()).universe(1)[channel - 1]
}

/// Waits until the engine publishes a state that fulfils `check`.
fn published(running: &Running, check: impl Fn(&State) -> bool) -> Arc<State> {
    let state = running.handle().state();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let current = state.borrow().clone();
        if check(&current) {
            return current;
        }
        assert!(Instant::now() < deadline, "state not published in time");
        std::thread::sleep(Duration::from_millis(10));
    }
}

// @req US-090, FR-200
#[test]
fn the_grand_master_at_half_halves_the_intensity_of_an_active_scene() {
    let (mut engine, _) = front();
    engine.recall_scene("Front", Instant::now()).unwrap();

    engine.set_grand_master(Percent(50.0));

    assert_eq!(engine.grand_master(), Percent(50.0));
    assert_eq!(channel(&engine, 1), Percent(40.0).to_dmx());
    assert_eq!(channel(&engine, 3), Percent(40.0).to_dmx());
    assert_eq!(channel(&engine, 2), Percent(30.0).to_dmx(), "red unchanged");
}

// @req US-090, FR-200
#[test]
fn the_grand_master_scales_scene_faders_and_manual_changes() {
    let (mut engine, ids) = front();
    engine.set_scene_fader("Front", Percent(100.0)).unwrap();
    // Above the fader, as the highest intensity wins (FR-1037).
    engine.set(&ids[1..], Attribute::Intensity, Percent(90.0));

    engine.set_grand_master(Percent(50.0));

    assert_eq!(channel(&engine, 1), Percent(40.0).to_dmx(), "fader");
    assert_eq!(channel(&engine, 3), Percent(45.0).to_dmx(), "manual change");
}

// @req US-090, FR-200
#[test]
fn the_grand_master_scales_a_flash() {
    let (mut engine, ids) = front();
    engine.set_grand_master(Percent(50.0));

    engine
        .press_flash(
            1,
            FlashTarget::Fixtures {
                fixtures: ids.clone(),
            },
        )
        .unwrap();

    assert_eq!(channel(&engine, 1), Percent(50.0).to_dmx());
}

// @req US-090, FR-200
#[test]
fn a_scene_recalled_at_a_grand_master_of_zero_stays_dark_until_it_is_raised() {
    let (mut engine, _) = front();
    engine.set_grand_master(Percent(0.0));

    engine.recall_scene("Front", Instant::now()).unwrap();
    assert_eq!(channel(&engine, 1), 0);
    engine.set_grand_master(Percent(100.0));

    assert_eq!(channel(&engine, 1), Percent(80.0).to_dmx());
}

// @req US-090, FR-201
#[test]
fn the_grand_master_scales_the_colours_of_a_fixture_without_intensity() {
    let mut engine = Engine::new();
    let bar = fixture_type(
        "LED bar",
        &[Attribute::Red, Attribute::Green, Attribute::Blue],
    );
    let bar = engine.add_fixture("Bar", &bar, "Standard", 1, 1).unwrap();
    // Red at DMX 200, green at 100 %.
    engine.set(&[bar], Attribute::Red, Percent(200.0 / 255.0 * 100.0));
    engine.set(&[bar], Attribute::Green, Percent(100.0));

    engine.set_grand_master(Percent(50.0));

    assert_eq!(channel(&engine, 1), 100, "red");
    assert_eq!(channel(&engine, 2), Percent(50.0).to_dmx(), "green");
}

// @req US-090, FR-202
#[test]
fn changing_the_grand_master_during_a_fade_keeps_the_fade_running() {
    let (mut engine, ids) = front();
    engine.set(&ids, Attribute::Intensity, Percent(80.0));
    engine
        .save_scene("Slow", &ids, Duration::from_secs(1))
        .unwrap();
    engine.set(&ids, Attribute::Intensity, Percent(0.0));
    let start = Instant::now();
    engine.recall_scene("Slow", start).unwrap();

    engine.set_grand_master(Percent(50.0));

    let half_way = engine
        .frame_at(start + Duration::from_millis(500))
        .universe(1)[0];
    let done = engine.frame_at(start + Duration::from_secs(1)).universe(1)[0];
    assert_eq!(half_way, Percent(20.0).to_dmx(), "40 % of the fade, halved");
    assert_eq!(done, Percent(40.0).to_dmx(), "80 % at the end, halved");
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn connect(server: &WebServer) -> Socket {
    let url = format!("ws://{}/ws", server.local_addr());
    tokio_tungstenite::connect_async(url).await.unwrap().0
}

/// Waits for a state that fulfils `check`.
async fn state_where(socket: &mut Socket, check: impl Fn(&Value) -> bool) -> Value {
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                let message: Value = serde_json::from_str(&text).unwrap();
                if message["type"] == "State" && check(&message["state"]) {
                    return message["state"].clone();
                }
            }
        }
    })
    .await
    .expect("state in time")
}

// @req US-090, FR-202
#[tokio::test(flavor = "multi_thread")]
async fn a_grand_master_set_on_one_device_is_shown_on_every_device() {
    let running = engine::spawn(Engine::new(), Output::new().unwrap());
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let server = WebServer::start(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
    )
    .unwrap();
    let mut phone = connect(&server).await;
    let mut laptop = connect(&server).await;
    state_where(&mut laptop, |_| true).await;

    phone
        .send(Message::Text(
            json!({"type": "SetGrandMaster", "level": 50.0})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();

    let state = state_where(&mut laptop, |s| s["grand_master"] == 50.0).await;
    assert_eq!(state["grand_master"], 50.0);
    drop(server);
    running.stop();
}

// @req US-090, FR-204
#[test]
fn the_grand_master_is_kept_over_a_restart() {
    let path = temp_path("grand-master").with_extension("db");
    let running = engine::spawn(Engine::new(), Output::new().unwrap());
    let saver = Saver::start(&path, running.handle().state()).unwrap();

    running.send(Command::SetGrandMaster {
        level: Percent(30.0),
    });
    published(&running, |s| s.grand_master == 30.0);
    drop(saver);
    running.stop();

    let store = ProjectStore::open(&path).unwrap();
    assert_eq!(store.grand_master(), Percent(30.0));
}

// @req US-090, FR-205
#[test]
fn opening_another_project_sets_the_grand_master_to_full() {
    let (mut engine, _) = front();
    engine.set_grand_master(Percent(30.0));
    assert_eq!(engine.grand_master(), Percent(30.0));
    let other = Project {
        name: "Other".into(),
        ..Project::default()
    };

    engine
        .load_project(&other, Instant::now(), Duration::ZERO)
        .unwrap();

    assert_eq!(engine.grand_master(), Percent(100.0));
}

// @req US-090, FR-205
#[tokio::test(flavor = "multi_thread")]
async fn creating_a_project_sets_the_grand_master_to_full() {
    let store = ProjectStore::open(&temp_path("gm-create").with_extension("db")).unwrap();
    let folder = Folder::new(temp_dir("gm-create-folder"));
    let running = engine::spawn(Engine::new(), Output::new().unwrap());
    running.send(Command::SetGrandMaster {
        level: Percent(30.0),
    });
    published(&running, |s| s.grand_master == 30.0);
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let server = WebServer::start_with_projects(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
        store,
        folder,
    )
    .unwrap();
    let mut laptop = connect(&server).await;
    state_where(&mut laptop, |s| s["grand_master"] == 30.0).await;

    laptop
        .send(Message::Text(
            json!({"type": "CreateProject", "name": "Tour"})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();

    state_where(&mut laptop, |s| s["grand_master"] == 100.0).await;
    drop(server);
    running.stop();
}
