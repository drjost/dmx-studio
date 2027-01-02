// Master faders and knobs keep their position over a restart (US-895,
// FR-1611): the running engine saves to the show file, and the server's
// startup path reads it again.

use crate::common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{fixture_type, temp_dir, temp_path};
use dmx_studio::engine::{
    self, Attribute, Command, Engine, FixtureId, Master, MasterInput, MasterTarget, Percent,
    Running, State,
};
use dmx_studio::layouts::{
    COLUMNS, Control, ControlKind, Layout, Link, LinkRow, Page, ROWS, RowDrive,
};
use dmx_studio::output::Output;
use dmx_studio::projects::{Folder, Outputs, Project};
use dmx_studio::startup::{self, Start};
use dmx_studio::store::{ProjectStore, Saver};
use dmx_studio::web::{Assets, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

const INTENSITY: Attribute = Attribute::Intensity;

/// PAR 1 to PAR 3 and a fixture "Wash" in the group "Back", all at 80 %. The
/// Live page has the unlinked fader "Front dim", the unlinked knob "Side dim"
/// and the fader "Back dim" with a row on "Back"; none is a master yet.
fn rig() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[INTENSITY]);
    let ids: Vec<FixtureId> = ["PAR 1", "PAR 2", "PAR 3", "Wash"]
        .into_iter()
        .zip(1u16..)
        .map(|(name, address)| {
            engine
                .add_fixture(name, &par, "Standard", 1, address)
                .unwrap()
        })
        .collect();
    engine.save_group("Back", &ids[3..]).unwrap();
    engine.set(&ids, INTENSITY, Percent(80.0));
    let mut back = Control::new("Back dim", ControlKind::Fader, 3, 1, 1, 3);
    back.rows = vec![LinkRow {
        target: Link::Group {
            name: "Back".into(),
        },
        drive: RowDrive::Attribute {
            attribute: INTENSITY,
        },
        send: 100.0,
    }];
    engine
        .set_layout(Layout {
            name: "Desk".into(),
            columns: COLUMNS,
            rows: ROWS,
            pages: vec![Page {
                columns: None,
                rows: None,
                name: "Show".into(),
                controls: vec![
                    Control::new("Front dim", ControlKind::Fader, 1, 1, 1, 3),
                    Control::new("Side dim", ControlKind::Knob, 2, 1, 1, 1),
                    back,
                ],
                left_out: Vec::new(),
            }],
        })
        .unwrap();
    (engine, ids)
}

fn master(control: &str, fixture: FixtureId) -> Master {
    Master {
        input: MasterInput::Control {
            control: control.into(),
        },
        target: MasterTarget::Fixture { fixture },
        attribute: INTENSITY,
    }
}

/// A server that runs on a new show file and saves what it publishes.
struct Server {
    path: std::path::PathBuf,
    running: Running,
    saver: Saver,
}

/// The rig with "Front dim" the master of PAR 1 at 60 %, "Side dim" of PAR 2
/// at 30 % and "Back dim" of PAR 3 at 40 %, running and saving.
fn server() -> (Server, Vec<FixtureId>) {
    let (mut engine, ids) = rig();
    engine.add_master(master("Front dim", ids[0])).unwrap();
    engine.add_master(master("Side dim", ids[1])).unwrap();
    engine.add_master(master("Back dim", ids[2])).unwrap();
    let path = temp_path("masters-restart").with_extension("db");
    ProjectStore::open(&path).unwrap();
    let running = engine::spawn(engine, Output::new().unwrap());
    let saver = Saver::start(&path, running.handle().state()).unwrap();
    for (control, level) in [("Front dim", 60.0), ("Side dim", 30.0), ("Back dim", 40.0)] {
        running.send(Command::SetControlLevel {
            control: control.into(),
            level,
        });
    }
    let server = Server {
        path,
        running,
        saver,
    };
    server.published("three positions", |s| {
        level_of(s, "Front dim") == Some(60.0)
            && level_of(s, "Side dim") == Some(30.0)
            && level_of(s, "Back dim") == Some(40.0)
    });
    (server, ids)
}

fn level_of(state: &State, control: &str) -> Option<f32> {
    let json = serde_json::to_value(state).unwrap();
    json["control_levels"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|l| l["control"] == control)
        .map(|l| l["level"].as_f64().unwrap() as f32)
}

impl Server {
    #[track_caller]
    fn published(&self, what: &str, check: impl Fn(&State) -> bool) -> Arc<State> {
        let state = self.running.handle().state();
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let current = state.borrow().clone();
            if check(&current) {
                return current;
            }
            assert!(Instant::now() < deadline, "not published: {what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// A clean stop, which commits the last changes.
    fn stop(self) -> std::path::PathBuf {
        drop(self.saver);
        self.running.stop();
        self.path
    }
}

/// What the server starts with from the show file at `path`.
fn restart(path: &std::path::Path) -> Start {
    let store = ProjectStore::open(path).unwrap();
    startup::restore(&store).unwrap()
}

/// The DMX values of PAR 1, PAR 2 and PAR 3 in the first frame.
fn first_frame(start: &Start) -> [u8; 3] {
    let frame = start.engine.frame();
    let data = frame.universe(1);
    [data[0], data[1], data[2]]
}

/// 80 % at 60 %, at 30 % and at 40 %.
const DIMMED: [u8; 3] = [122, 61, 82];

// @req US-895, FR-1611
#[test]
fn master_faders_and_knobs_stand_where_they_were_after_a_restart() {
    let (server, _) = server();
    let path = server.stop();

    let start = restart(&path);

    assert_eq!(start.engine.control_level("Front dim"), Some(60.0));
    assert_eq!(start.engine.control_level("Side dim"), Some(30.0));
    assert_eq!(start.engine.control_level("Back dim"), Some(40.0));
    assert_eq!(first_frame(&start), DIMMED, "from the first frame");
}

// @req US-895, FR-1611
#[test]
fn master_positions_are_kept_after_a_crash_without_a_clean_stop() {
    let (server, _) = server();

    // The server still runs: only what it saved while running is there.
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let start = restart(&server.path);
        let level = start.engine.control_level("Front dim");
        if level == Some(60.0) && first_frame(&start) == DIMMED {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "not saved while running: Front dim {level:?}, frame {:?}",
            first_frame(&start)
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    server.stop();
}

// @req US-895, FR-1611, FR-1603
#[test]
fn a_renamed_master_fader_stands_where_it_was_after_a_restart() {
    let (server, _) = server();
    let state = server.published("layout", |s| !s.layouts.is_empty());
    let mut layout = state.layouts[0].clone();
    layout.pages[0].controls[0].name = "Stage dim".into();
    server.running.send(Command::SetLayout { layout });
    server.published("renamed", |s| level_of(s, "Stage dim") == Some(60.0));
    let path = server.stop();

    let start = restart(&path);

    assert_eq!(start.engine.control_level("Stage dim"), Some(60.0));
    assert_eq!(start.engine.control_level("Front dim"), None);
    assert_eq!(first_frame(&start), DIMMED);
}

// @req US-895, FR-1611
#[test]
fn a_fader_that_is_no_master_any_more_is_not_set_at_a_restart() {
    let (server, ids) = server();
    server.running.send(Command::RemoveMaster {
        master: master("Front dim", ids[0]),
    });
    server.published("removed", |s| s.masters.len() == 2);
    let path = server.stop();

    let start = restart(&path);

    assert_eq!(start.engine.control_level("Front dim"), None);
    assert_eq!(start.engine.control_level("Side dim"), Some(30.0));
    assert_eq!(first_frame(&start), [204, 61, 82]);
}

// @req US-895, FR-1611
#[test]
fn a_deleted_master_fader_is_ignored_at_a_restart() {
    let (server, _) = server();
    let state = server.published("layout", |s| !s.layouts.is_empty());
    let mut layout = state.layouts[0].clone();
    layout.pages[0].controls.remove(0);
    server.running.send(Command::SetLayout { layout });
    server.published("deleted", |s| s.masters.len() == 2);
    let path = server.stop();

    let start = restart(&path);

    assert_eq!(start.engine.control_level("Front dim"), None);
    assert_eq!(start.engine.control_level("Side dim"), Some(30.0));
    assert_eq!(first_frame(&start), [204, 61, 82]);
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn state_where(socket: &mut Socket, check: impl Fn(&Value) -> bool) -> Value {
    tokio::time::timeout(Duration::from_secs(5), async {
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

async fn send(socket: &mut Socket, message: Value) {
    socket
        .send(Message::Text(message.to_string().into()))
        .await
        .unwrap();
}

/// The position that devices show for `control`.
fn position(state: &Value, control: &str) -> f64 {
    state["control_levels"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|l| l["control"] == control)
        .map_or(0.0, |l| l["level"].as_f64().unwrap())
}

// @req US-895, FR-1611, FR-1127
#[tokio::test(flavor = "multi_thread")]
async fn switching_away_and_back_is_no_restart_and_keeps_no_old_position() {
    let (server, _) = server();
    let path = server.stop();

    // The restarted server, with the projects; no output is assigned.
    let start = restart(&path);
    assert_eq!(start.engine.control_level("Front dim"), Some(60.0));
    let running = engine::spawn(start.engine, Output::new().unwrap());
    let saver = Saver::start(&path, running.handle().state()).unwrap();
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let web = WebServer::start_with_projects(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
        ProjectStore::open(&path).unwrap(),
        Folder::new(temp_dir("masters-restart-folder")),
    )
    .unwrap();
    let (mut socket, _) = tokio_tungstenite::connect_async(format!("ws://{}/ws", web.local_addr()))
        .await
        .unwrap();

    send(
        &mut socket,
        json!({"type": "CreateProject", "name": "Tour"}),
    )
    .await;
    send(
        &mut socket,
        json!({"type": "SwitchProject", "name": "Tour"}),
    )
    .await;
    state_where(&mut socket, |s| s["project"] == "Tour").await;
    send(
        &mut socket,
        json!({"type": "SwitchProject", "name": "Show"}),
    )
    .await;
    let back = state_where(&mut socket, |s| s["project"] == "Show").await;

    assert_eq!(position(&back, "Front dim"), 0.0, "a switch is no restart");
    assert_eq!(position(&back, "Side dim"), 0.0, "a switch is no restart");
    assert_ne!(position(&back, "Back dim"), 40.0, "a switch is no restart");
    drop(web);
    drop(saver);
    running.stop();
    let again = restart(&path);
    assert_eq!(
        again.engine.control_level("Front dim").unwrap_or(0.0),
        0.0,
        "where it stood before this stop, not before the switch"
    );
    assert_eq!(first_frame(&again)[0], 0);
}

// @req US-895, FR-1611
#[test]
fn a_show_without_stored_positions_still_starts() {
    let (mut engine, ids) = rig();
    engine.add_master(master("Front dim", ids[0])).unwrap();
    let running = engine::spawn(engine, Output::new().unwrap());
    let state = running.handle().state().borrow().clone();
    let project = Project::from_state("Old", &state);
    running.stop();
    let path = temp_path("masters-old").with_extension("db");
    let mut store = ProjectStore::open(&path).unwrap();
    let name = store.import(project, Outputs::FromFile, None).unwrap();
    store.set_active(&name).unwrap();
    drop(store);

    let start = restart(&path);

    assert_eq!(start.engine.masters().len(), 1);
    assert_eq!(start.engine.control_level("Front dim"), None);
    assert_eq!(first_frame(&start), [0, 204, 204]);
}
