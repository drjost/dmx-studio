// Operating with a MIDI controller (US-013, US-092). The browser reads the
// controller with Web MIDI (ADR-0078) and sends the linked function as the
// normal command; the server keeps the links in the show.

use crate::common;

use std::time::{Duration, Instant};

use common::fixture_type;
use dmx_studio::engine::{self, Attribute, Command, Engine, FixtureId, Percent, State};
use dmx_studio::layouts::Link;
use dmx_studio::midi::{MidiInput, MidiKind, MidiLink};
use dmx_studio::output::Output;
use dmx_studio::projects::{self, Project};
use dmx_studio::web::{Assets, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

fn input(kind: MidiKind, channel: u8, number: u8) -> MidiInput {
    MidiInput {
        device: "nanoKONTROL2".into(),
        kind,
        channel,
        number,
    }
}

/// Note 41 on channel 1 linked to blackout.
fn blackout_button() -> MidiLink {
    MidiLink {
        input: input(MidiKind::Note, 1, 41),
        link: Link::Blackout,
    }
}

/// Fader CC 0 on channel 1 linked to the intensity of the group "Front".
fn front_fader() -> MidiLink {
    MidiLink {
        input: input(MidiKind::ControlChange, 1, 0),
        link: Link::Attribute {
            attribute: Attribute::Intensity,
            group: Some("Front".into()),
        },
    }
}

fn wait_for(
    state: &tokio::sync::watch::Receiver<std::sync::Arc<State>>,
    done: impl Fn(&State) -> bool,
) -> State {
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        let s = state.borrow().clone();
        if done(&s) {
            return (*s).clone();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    (*state.borrow().clone()).clone()
}

// @req US-013, FR-031
#[test]
fn an_assigned_button_is_linked_in_the_state_of_every_device() {
    let running = engine::spawn(Engine::new(), Output::new().unwrap());
    let state = running.handle().state();

    running.send(Command::SetMidiLink {
        link: blackout_button(),
    });

    let s = wait_for(&state, |s| !s.midi_links.is_empty());
    assert_eq!(s.midi_links, vec![blackout_button()]);
    running.stop();
}

// @req US-013, FR-031
#[test]
fn assigning_a_linked_button_again_replaces_its_function() {
    let mut engine = Engine::new();
    engine.set_midi_link(blackout_button()).unwrap();
    engine.set_midi_link(front_fader()).unwrap();

    let freeze = MidiLink {
        link: Link::Freeze,
        ..blackout_button()
    };
    engine.set_midi_link(freeze.clone()).unwrap();

    assert_eq!(engine.midi_links(), &[freeze, front_fader()]);
}

// @req US-013, FR-031
#[test]
fn the_same_number_on_another_channel_kind_or_controller_is_another_input() {
    let mut engine = Engine::new();
    engine.set_midi_link(blackout_button()).unwrap();

    let other_channel = MidiLink {
        input: input(MidiKind::Note, 2, 41),
        link: Link::Freeze,
    };
    let other_kind = MidiLink {
        input: input(MidiKind::ControlChange, 1, 41),
        link: Link::Freeze,
    };
    let other_device = MidiLink {
        input: MidiInput {
            device: "APC mini".into(),
            ..input(MidiKind::Note, 1, 41)
        },
        link: Link::Freeze,
    };
    for link in [&other_channel, &other_kind, &other_device] {
        engine.set_midi_link(link.clone()).unwrap();
    }

    assert_eq!(engine.midi_links().len(), 4);
}

// @req US-013, FR-031
#[test]
fn an_input_without_controller_or_outside_the_midi_ranges_is_refused() {
    let mut engine = Engine::new();

    let refused = [
        input(MidiKind::Note, 0, 41),
        input(MidiKind::Note, 17, 41),
        input(MidiKind::ControlChange, 1, 128),
        MidiInput {
            device: " ".into(),
            ..input(MidiKind::Note, 1, 41)
        },
    ];
    for input in refused {
        let error = engine
            .set_midi_link(MidiLink {
                input,
                link: Link::Blackout,
            })
            .unwrap_err();
        assert!(!error.0.is_empty(), "the refusal names the reason");
    }
    assert!(engine.midi_links().is_empty());
}

// @req US-013, FR-031
#[test]
fn a_link_can_be_removed_and_removing_an_unlinked_input_is_refused() {
    let mut engine = Engine::new();
    engine.set_midi_link(blackout_button()).unwrap();
    engine.set_midi_link(front_fader()).unwrap();

    engine.remove_midi_link(&blackout_button().input).unwrap();

    assert_eq!(engine.midi_links(), &[front_fader()]);
    assert!(engine.remove_midi_link(&blackout_button().input).is_err());
}

// @req US-013, FR-033
#[test]
fn links_are_kept_with_the_project_and_its_file() {
    let state = State {
        midi_links: vec![blackout_button(), front_fader()],
        ..State::default()
    };

    let project = Project::from_state("Gala", &state);
    let imported = projects::from_file(&projects::to_file(&project).unwrap()).unwrap();

    assert_eq!(project.midi_links, vec![blackout_button(), front_fader()]);
    assert_eq!(imported.midi_links, project.midi_links);
}

// @req US-013, FR-033
#[test]
fn switching_projects_brings_the_midi_links_of_the_other_project() {
    let mut engine = Engine::new();
    engine.set_midi_link(blackout_button()).unwrap();
    let project = Project {
        name: "Other".into(),
        midi_links: vec![front_fader()],
        ..Project::default()
    };

    engine
        .load_project(&project, Instant::now(), Duration::ZERO)
        .unwrap();

    assert_eq!(engine.midi_links(), &[front_fader()]);
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn connect(server: &WebServer) -> Socket {
    let url = format!("ws://{}/ws", server.local_addr());
    tokio_tungstenite::connect_async(url).await.unwrap().0
}

async fn send(socket: &mut Socket, message: Value) {
    socket
        .send(Message::Text(message.to_string().into()))
        .await
        .unwrap();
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

fn start(engine: Engine) -> (engine::Running, WebServer) {
    let running = engine::spawn(engine, Output::new().unwrap());
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let server = WebServer::start(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
    )
    .unwrap();
    (running, server)
}

// @req US-013, FR-031
#[tokio::test(flavor = "multi_thread")]
async fn a_device_links_and_unlinks_a_midi_input_over_the_connection() {
    let (running, server) = start(Engine::new());
    let mut laptop = connect(&server).await;

    send(
        &mut laptop,
        json!({"type": "SetMidiLink", "link": {
            "input": {"device": "nanoKONTROL2", "kind": "Note", "channel": 1, "number": 41},
            "link": {"type": "Blackout"}
        }}),
    )
    .await;
    let s = state_where(&mut laptop, |s| s["midi_links"].is_array()).await;
    assert_eq!(s["midi_links"][0]["input"]["number"], 41);
    assert_eq!(s["midi_links"][0]["link"]["type"], "Blackout");

    send(
        &mut laptop,
        json!({"type": "RemoveMidiLink",
            "input": {"device": "nanoKONTROL2", "kind": "Note", "channel": 1, "number": 41}}),
    )
    .await;
    state_where(&mut laptop, |s| s["midi_links"].is_null()).await;
    drop(server);
    running.stop();
}

/// Two front pars with intensity at addresses 1 and 2, at 30 %.
fn front_show() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity]);
    let front: Vec<FixtureId> = (0..2u16)
        .map(|i| {
            engine
                .add_fixture(&format!("Front {}", i + 1), &par, "Standard", 1, 1 + i)
                .unwrap()
        })
        .collect();
    engine.set(&front, Attribute::Intensity, Percent(30.0));
    (engine, front)
}

/// The output value of channel `channel` of universe 1 in a published state.
fn channel(state: &Value, channel: usize) -> Option<u64> {
    state["universes"]
        .as_array()?
        .iter()
        .find(|u| u["universe"] == 1)?["values"][channel - 1]
        .as_u64()
}

// @req US-092, FR-213, FR-032
#[tokio::test(flavor = "multi_thread")]
async fn a_held_midi_flash_brings_full_intensity_like_an_on_screen_flash_and_ends_on_release() {
    let (engine, front) = front_show();
    let (running, server) = start(engine);
    let mut laptop = connect(&server).await;
    let thirty = u64::from(Percent(30.0).to_dmx());
    state_where(&mut laptop, |s| channel(s, 1) == Some(thirty)).await;
    let target = json!({"type": "Fixtures", "fixtures": front});

    // What the browser sends for note on and note off of the linked button.
    send(&mut laptop, json!({"type": "PressFlash", "target": target})).await;
    state_where(&mut laptop, |s| {
        channel(s, 1) == Some(255) && channel(s, 2) == Some(255)
    })
    .await;
    send(
        &mut laptop,
        json!({"type": "ReleaseFlash", "target": target}),
    )
    .await;
    state_where(&mut laptop, |s| {
        channel(s, 1) == Some(thirty) && channel(s, 2) == Some(thirty)
    })
    .await;
    drop(server);
    running.stop();
}

// @req US-092, FR-213
#[test]
fn a_midi_flash_of_a_deleted_scene_changes_no_value() {
    let (mut engine, _) = front_show();
    let before = engine.frame_at(Instant::now()).universe(1).to_vec();

    let refused = engine.press_flash(
        1,
        dmx_studio::engine::FlashTarget::Scene {
            name: "Deleted".into(),
        },
    );

    assert!(refused.is_err());
    assert_eq!(engine.frame_at(Instant::now()).universe(1), &before[..]);
}

// @req US-703, FR-1271, FR-1272
#[tokio::test(flavor = "multi_thread")]
async fn next_and_previous_page_are_kept_as_button_actions_and_midi_functions() {
    let (running, server) = start(Engine::new());
    let mut laptop = connect(&server).await;
    let layout = json!({"name": "Desk", "columns": 8, "rows": 6, "pages": [
        {"name": "Show", "controls": [
            {"name": "Cue", "kind": "Button", "x": 1, "y": 1, "w": 1, "h": 1,
             "press": [{"type": "NextPage"}, {"type": "PreviousPage"}]}
        ]}
    ]});

    send(&mut laptop, json!({"type": "SetLayout", "layout": layout})).await;
    for (number, function) in [(1, "NextPage"), (2, "PreviousPage")] {
        send(
            &mut laptop,
            json!({"type": "SetMidiLink", "link": {
                "input": {"device": "Pad", "kind": "Note", "channel": 1, "number": number},
                "link": {"type": "Function", "function": function}
            }}),
        )
        .await;
    }

    let s = state_where(&mut laptop, |s| {
        s["midi_links"].as_array().is_some_and(|l| l.len() == 2)
    })
    .await;
    assert_eq!(s["midi_links"][0]["link"]["function"], "NextPage");
    let press = &s["layouts"][0]["pages"][0]["controls"][0]["press"];
    assert_eq!(press[0]["type"], "NextPage");
    assert_eq!(press[1]["type"], "PreviousPage");
    drop(server);
    running.stop();
}
