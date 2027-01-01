// The state slot: save and recall one state (US-802, FR-1407, FR-1408).

use crate::common;

use std::time::{Duration, Instant};

use common::effects::*;
use common::fixture_type;
use dmx_studio::effects::EffectInstance;
use dmx_studio::engine::{Attribute, Engine, FixtureId, Percent, Quantise};
use dmx_studio::layouts::{
    COLUMNS, Control, ControlKind, Layout, Link, LinkRow, Page, ROWS, RowDrive,
};
use dmx_studio::projects::Project;

const SEC: Duration = Duration::from_secs(1);

fn fader(name: &str, x: u8, group: &str) -> Control {
    let mut control = Control::new(name, ControlKind::Fader, x, 1, 1, 3);
    control.rows = vec![LinkRow::new(
        Link::Group { name: group.into() },
        RowDrive::Attribute {
            attribute: Attribute::Intensity,
        },
    )];
    control
}

fn show() -> Project {
    Project {
        name: "Show".into(),
        ..Project::default()
    }
}

/// Dimmers "Spot 1" and "Spot 2" with a group and a fader each, the stopped
/// effect "Strobe" and the scene "Warm" that holds only the fader Front.
fn rig() -> (Engine, FixtureId) {
    rig_with(vec![fader("Front", 1, "Front"), fader("Haze", 2, "Back")])
}

fn rig_with(controls: Vec<Control>) -> (Engine, FixtureId) {
    let mut engine = Engine::new();
    engine
        .open_project(&show(), Instant::now(), Duration::ZERO)
        .unwrap();
    let dimmer = fixture_type("Dimmer", &[Attribute::Intensity, Attribute::Red]);
    let spot = engine
        .add_fixture("Spot 1", &dimmer, "Standard", 1, 1)
        .unwrap();
    let other = engine
        .add_fixture("Spot 2", &dimmer, "Standard", 1, 3)
        .unwrap();
    engine.save_group("Front", &[spot]).unwrap();
    engine.save_group("Back", &[other]).unwrap();
    engine
        .set_layout(Layout {
            name: "Desk".into(),
            columns: COLUMNS,
            rows: ROWS,
            pages: vec![Page {
                columns: None,
                rows: None,
                name: "Show".into(),
                controls,
                left_out: Vec::new(),
            }],
        })
        .unwrap();
    engine.set_effect_definition(sawtooth("Saw", 1.0)).unwrap();
    engine
        .set_effect_instance(EffectInstance {
            name: "Strobe".into(),
            definition: "Saw".into(),
            targets: vec![group("Front")],
            channels: drives(&[("Level", Attribute::Red)]),
            ..EffectInstance::default()
        })
        .unwrap();
    engine.set_quantise(Quantise::None);
    (engine, spot)
}

/// A move on a device: the server drives what the rows of the fader say.
fn move_fader(engine: &mut Engine, name: &str, level: f32) {
    engine.set_control_level(name, level);
}

// @req US-802, FR-1407, FR-1408
#[test]
fn a_recall_brings_faders_and_light_back_at_once() {
    let (mut engine, spot) = rig();
    let now = Instant::now();
    engine.set(&[spot], Attribute::Intensity, Percent(100.0));
    move_fader(&mut engine, "Front", 30.0);
    move_fader(&mut engine, "Haze", 70.0);
    engine.save_state(now);
    assert!(engine.state_saved());

    move_fader(&mut engine, "Front", 0.0);
    move_fader(&mut engine, "Haze", 0.0);
    engine.set(&[spot], Attribute::Intensity, Percent(0.0));
    engine.recall_state(now);

    assert_eq!(engine.control_level("Front"), Some(30.0));
    assert_eq!(engine.control_level("Haze"), Some(70.0));
    assert_eq!(
        engine.frame_at(now).universe(1)[0],
        77,
        "recalled intensity source"
    );
    assert!(engine.recalled_controls().contains(&"Front".to_string()));
}

// @req US-802, FR-1407, FR-1408
#[test]
fn a_recall_sets_effects_and_keeps_the_current_scene_marked_modified() {
    let (mut engine, _) = rig();
    let now = Instant::now();
    move_fader(&mut engine, "Front", 30.0);
    engine.start_effect("Strobe", now).unwrap();
    engine.save_state(now);
    engine.stop_effect("Strobe").unwrap();
    move_fader(&mut engine, "Front", 80.0);
    engine.save_scene_as_new(now).unwrap();
    assert!(!engine.scene_modified());

    engine.recall_state(now);

    assert_eq!(engine.current_scene(), Some("Scene 1"), "stays current");
    assert!(engine.scene_modified());
    assert_eq!(engine.running_effects(), ["Strobe"]);
}

// @req FR-1408
#[test]
fn a_recall_takes_the_time_of_a_fade_time_action() {
    let (mut engine, _) = rig();
    let t0 = Instant::now();
    move_fader(&mut engine, "Front", 100.0);
    engine.save_state(t0);
    move_fader(&mut engine, "Front", 0.0);
    engine.set_recall_fade(Some(2 * SEC));

    engine.recall_state(t0);

    engine.tick(t0 + SEC);
    assert_eq!(engine.control_level("Front"), Some(50.0));
    engine.tick(t0 + 3 * SEC);
    assert_eq!(engine.control_level("Front"), Some(100.0));
}

// @req US-802, FR-1407, FR-1615
#[test]
fn the_slot_is_one_and_empty_until_saved_and_after_opening_a_show() {
    let (mut engine, _) = rig();
    let now = Instant::now();
    move_fader(&mut engine, "Front", 40.0);
    assert!(!engine.state_saved());
    engine.recall_state(now);
    assert_eq!(engine.control_level("Front"), Some(40.0), "nothing changes");

    engine.save_state(now);
    move_fader(&mut engine, "Front", 60.0);
    engine.save_state(now);
    move_fader(&mut engine, "Front", 10.0);
    engine.recall_state(now);
    assert_eq!(engine.control_level("Front"), Some(60.0), "the last save");

    engine.open_project(&show(), now, Duration::ZERO).unwrap();
    assert!(!engine.state_saved());
}

// @req US-802, FR-1407, FR-1408, FR-1588
#[test]
fn a_recall_brings_back_the_light_a_fader_drives_through_its_rows() {
    let front = fader("Front", 1, "Front");
    let (mut engine, _) = rig_with(vec![front]);
    let now = Instant::now();
    move_fader(&mut engine, "Front", 30.0);
    engine.save_state(now);
    move_fader(&mut engine, "Front", 0.0);
    assert_eq!(engine.frame_at(now).universe(1)[0], 0);

    engine.recall_state(now);

    assert_eq!(engine.control_level("Front"), Some(30.0));
    assert_eq!(engine.frame_at(now).universe(1)[0], 77, "30 %");
}
