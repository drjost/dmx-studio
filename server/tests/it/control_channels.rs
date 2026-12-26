// A fader, knob or button linked to a single DMX channel is a control source
// named after the control, not a value set by hand (FR-420, FR-421, FR-371).

use crate::common;

use std::time::Instant;

use common::fixture_type;
use dmx_studio::engine::{Attribute, Engine, FixtureId, Percent, SourceKind};

/// Two pars with intensity and red at 1 and 3 in the group "Front".
fn rig() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity, Attribute::Red]);
    let ids = vec![
        engine.add_fixture("Par 1", &par, "Standard", 1, 1).unwrap(),
        engine.add_fixture("Par 2", &par, "Standard", 1, 3).unwrap(),
    ];
    engine.save_group("Front", &ids).unwrap();
    (engine, ids)
}

// @req FR-420, FR-371
#[test]
fn a_control_on_a_channel_is_a_control_source_and_not_by_hand() {
    let (mut engine, _) = rig();
    engine.set_channel_from("Front dim", 1, 1, 128).unwrap();

    let report = engine.channels(1, Instant::now());

    assert_eq!(report.output[0], 128, "the value reaches the output");
    assert!(engine.set_channels(1).is_empty(), "nothing is set by hand");
    let source = report.sources.iter().find(|s| s.address == 1).unwrap();
    assert_eq!(source.kind, SourceKind::Control);
    assert_eq!(source.name, "Front dim");
}

// @req FR-420, FR-371
#[test]
fn a_value_set_by_hand_wins_over_a_control_on_the_channel() {
    let (mut engine, _) = rig();
    engine.set_channel_from("Front dim", 1, 1, 128).unwrap();
    engine.set_channel(1, 1, 10).unwrap();
    engine.set_channel_from("Front dim", 1, 1, 200).unwrap();

    let report = engine.channels(1, Instant::now());
    assert_eq!(report.output[0], 10);
    assert_eq!(
        report.sources.iter().find(|s| s.address == 1).unwrap().kind,
        SourceKind::ByHand
    );

    // Releasing in the Channels view gives the channel back to the control.
    engine.release_channel(1, 1).unwrap();
    let report = engine.channels(1, Instant::now());
    assert_eq!(report.output[0], 200);
}

// @req FR-420, FR-339
#[test]
fn releasing_by_hand_does_not_touch_a_control_and_a_control_can_end_itself() {
    let (mut engine, _) = rig();
    engine.set_channel_from("Front dim", 1, 1, 90).unwrap();

    engine.release_channel(1, 1).unwrap();
    assert_eq!(engine.channels(1, Instant::now()).output[0], 90);

    engine.release_channel_from("Front dim", 1, 1).unwrap();
    let report = engine.channels(1, Instant::now());
    assert_eq!(report.output[0], 0);
    assert!(report.sources.iter().all(|s| s.address != 1));
}

// @req FR-421
#[test]
fn the_latest_control_wins_on_a_raw_channel() {
    let (mut engine, _) = rig();
    engine.set_channel_from("A", 1, 2, 200).unwrap();
    engine.set_channel_from("B", 1, 2, 50).unwrap();
    assert_eq!(engine.channels(1, Instant::now()).output[1], 50);
    engine.set_channel_from("A", 1, 2, 120).unwrap();
    assert_eq!(engine.channels(1, Instant::now()).output[1], 120);
}

// @req FR-360, FR-420
#[test]
fn a_group_channel_fader_is_not_blocked_by_a_channel_fader_on_the_same_channel() {
    let (mut engine, _) = rig();
    engine.set_channel_from("Raw red", 1, 2, 255).unwrap();
    engine
        .send_group_channel("Group red", "Front", "Red", Percent(40.0), Instant::now())
        .unwrap();

    let report = engine.channels(1, Instant::now());

    assert_eq!(report.output[1], 102, "the later group channel send wins");
}
