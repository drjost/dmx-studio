// "No scene": leaving the current scene (US-805, FR-1509, FR-1420).

use crate::common;

use std::time::{Duration, Instant};

use common::fixture_type;
use dmx_studio::engine::{Attribute, Engine, FixtureId, Percent};
use dmx_studio::layouts::{Behaviour, COLUMNS, Control, ControlKind, Layout, Link, Page, ROWS};
use dmx_studio::projects::Project;

const SEC: Duration = Duration::from_secs(1);

/// A dimmer with a fader "Haze" on another one, and the current scene "Scene 1"
/// with the first dimmer at 80 % over 2 s.
fn rig() -> (Engine, FixtureId, Instant) {
    let mut engine = Engine::new();
    let project = Project {
        name: "Show".into(),
        ..Project::default()
    };
    let now = Instant::now();
    engine.open_project(&project, now, Duration::ZERO).unwrap();
    let dimmer = fixture_type("Dimmer", &[Attribute::Intensity]);
    let spot = engine
        .add_fixture("Spot 1", &dimmer, "Standard", 1, 1)
        .unwrap();
    let other = engine
        .add_fixture("Spot 2", &dimmer, "Standard", 1, 2)
        .unwrap();
    engine.save_group("Back", &[other]).unwrap();
    let mut fader = Control::new("Haze", ControlKind::Fader, 1, 1, 1, 3);
    fader.behaviour = Some(Behaviour::Level);
    fader.targets = vec![Link::Group {
        name: "Back".into(),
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
                controls: vec![fader],
                left_out: Vec::new(),
            }],
        })
        .unwrap();
    engine.set(&[spot], Attribute::Intensity, Percent(80.0));
    engine.set_control_level("Haze", 40.0);
    engine.save_scene_as_new(now).unwrap();
    engine.set_scene_fade("Scene 1", 2 * SEC).unwrap();
    (engine, spot, now)
}

fn dimmer(engine: &Engine, at: Instant) -> u8 {
    engine.frame_at(at).universe(1)[0]
}

// @req US-805, FR-1509, FR-1420
#[test]
fn leaving_the_scene_changes_no_value() {
    let (mut engine, spot, t0) = rig();
    assert_eq!(dimmer(&engine, t0), 204);

    engine.leave_scene();

    assert_eq!(engine.current_scene(), None);
    assert_eq!(engine.status_scene(), None);
    assert!(!engine.scene_modified());
    for after in [Duration::ZERO, SEC, 3 * SEC] {
        engine.tick(t0 + after);
        assert_eq!(dimmer(&engine, t0 + after), 204);
    }
    assert_eq!(
        engine.level(spot, Attribute::Intensity),
        Some(Percent(80.0))
    );
    assert_eq!(engine.control_level("Haze"), Some(40.0));
}

// @req FR-1509
#[test]
fn leaving_ignores_the_time_of_a_fade_time_action() {
    let (mut engine, _, t0) = rig();
    engine.set_recall_fade(Some(Duration::ZERO));
    engine.leave_scene();
    engine.tick(t0 + SEC);
    assert_eq!(dimmer(&engine, t0 + SEC), 204);
}

// @req FR-1509
#[test]
fn a_running_recall_fade_goes_on() {
    let (mut engine, spot, t0) = rig();
    engine.set(&[spot], Attribute::Intensity, Percent(0.0));
    engine.recall_scene("Scene 1", t0).unwrap();
    engine.tick(t0 + SEC);
    assert_eq!(dimmer(&engine, t0 + SEC), 102, "half way");

    engine.leave_scene();

    assert_eq!(dimmer(&engine, t0 + SEC), 102);
    engine.tick(t0 + 3 * SEC);
    assert_eq!(dimmer(&engine, t0 + 3 * SEC), 204);
}

// @req FR-1509
#[test]
fn leaving_does_not_end_the_fallback_look() {
    let (mut engine, _, t0) = rig();
    engine.set_fallback(Some("Scene 1")).unwrap();
    engine.activate_fallback(t0).unwrap();

    engine.leave_scene();

    assert!(engine.fallback_active());
}

// @req US-805, FR-1420
#[test]
fn changes_while_no_scene_is_current_mark_nothing() {
    let (mut engine, spot, t0) = rig();
    engine.leave_scene();
    engine.set_control_level("Haze", 90.0);
    engine.set(&[spot], Attribute::Intensity, Percent(20.0));
    assert!(!engine.scene_modified());
    assert!(engine.changed_parts().is_empty());
    assert!(engine.save_current_scene(&[], t0).is_err());
    // A second time there is nothing to leave.
    engine.leave_scene();
    assert_eq!(
        engine.level(spot, Attribute::Intensity),
        Some(Percent(20.0))
    );
}
