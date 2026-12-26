// Darkening or freezing the rig (US-008).

use crate::common;

use std::time::{Duration, Instant};

use common::fixture_type;
use dmx_studio::engine::{self, Attribute, Command, Engine, FixtureId, Percent};
use dmx_studio::output::Output;

/// A par with intensity and red at address 1 and an LED bar with red, green
/// and blue but no intensity at address 3, both in universe 1.
fn rig() -> (Engine, FixtureId, FixtureId) {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity, Attribute::Red]);
    let bar = fixture_type(
        "LED bar",
        &[Attribute::Red, Attribute::Green, Attribute::Blue],
    );
    let par = engine.add_fixture("Par", &par, "Standard", 1, 1).unwrap();
    let bar = engine.add_fixture("Bar", &bar, "Standard", 1, 3).unwrap();
    (engine, par, bar)
}

fn channels(engine: &Engine, at: Instant) -> Vec<u8> {
    engine.frame_at(at).universe(1)[..5].to_vec()
}

// @req US-008, FR-026
#[test]
fn blackout_sends_zero_intensity_whatever_scenes_and_changes_are_active() {
    let (mut engine, par, _) = rig();
    engine.set(&[par], Attribute::Intensity, Percent(80.0));
    engine.save_scene("Look", &[par], Duration::ZERO).unwrap();
    engine.recall_scene("Look", Instant::now()).unwrap();

    engine.set_blackout(true);

    assert!(engine.blackout());
    assert_eq!(
        channels(&engine, Instant::now())[0],
        0,
        "intensity of the par"
    );
}

// @req US-008, FR-026
#[test]
fn blackout_sets_red_green_and_blue_of_a_fixture_without_intensity_to_zero() {
    let (mut engine, _, bar) = rig();
    for attribute in [Attribute::Red, Attribute::Green, Attribute::Blue] {
        engine.set(&[bar], attribute, Percent(100.0));
    }

    engine.set_blackout(true);

    assert_eq!(&channels(&engine, Instant::now())[2..5], &[0, 0, 0]);
}

// @req US-008, FR-026, FR-027
#[test]
fn a_scene_recalled_during_blackout_is_output_when_blackout_is_released() {
    let (mut engine, par, _) = rig();
    engine.set(&[par], Attribute::Intensity, Percent(60.0));
    engine.save_scene("Look", &[par], Duration::ZERO).unwrap();
    engine.set(&[par], Attribute::Intensity, Percent(0.0));
    engine.set_blackout(true);

    engine.recall_scene("Look", Instant::now()).unwrap();
    assert_eq!(
        channels(&engine, Instant::now())[0],
        0,
        "dark during blackout"
    );
    engine.set_blackout(false);

    assert!(!engine.blackout());
    assert_eq!(channels(&engine, Instant::now())[0], Percent(60.0).to_dmx());
}

// @req US-008, FR-028
#[test]
fn freeze_holds_every_channel_while_values_and_fades_change() {
    let (mut engine, par, _) = rig();
    engine.set(&[par], Attribute::Intensity, Percent(20.0));
    engine.set(&[par], Attribute::Red, Percent(100.0));
    engine
        .save_scene("Bright", &[par], Duration::from_secs(2))
        .unwrap();
    engine.set(&[par], Attribute::Red, Percent(10.0));
    let start = Instant::now();
    let held = channels(&engine, start);

    engine.set_freeze(true, start);
    engine.set(&[par], Attribute::Intensity, Percent(80.0));
    engine.recall_scene("Bright", start).unwrap();

    assert!(engine.frozen());
    for later in [
        start,
        start + Duration::from_millis(500),
        start + Duration::from_secs(3),
    ] {
        assert_eq!(channels(&engine, later), held, "no channel changes");
    }
}

// @req US-008, FR-028, FR-027
#[test]
fn releasing_freeze_outputs_the_values_of_that_moment() {
    let (mut engine, par, _) = rig();
    let start = Instant::now();
    engine.set(&[par], Attribute::Intensity, Percent(20.0));
    engine.set_freeze(true, start);
    engine.set(&[par], Attribute::Intensity, Percent(80.0));
    assert_eq!(channels(&engine, start)[0], Percent(20.0).to_dmx(), "held");

    engine.set_freeze(false, start);

    assert!(!engine.frozen());
    assert_eq!(channels(&engine, start)[0], Percent(80.0).to_dmx());
}

// @req US-008, FR-026, FR-027, FR-028
#[test]
fn the_frozen_values_return_after_blackout_during_freeze() {
    let (mut engine, par, _) = rig();
    let start = Instant::now();
    engine.set(&[par], Attribute::Intensity, Percent(40.0));
    engine.set_freeze(true, start);
    engine.set(&[par], Attribute::Intensity, Percent(90.0));

    engine.set_blackout(true);
    assert_eq!(channels(&engine, start)[0], 0, "blackout wins over freeze");
    engine.set_blackout(false);

    assert_eq!(channels(&engine, start)[0], Percent(40.0).to_dmx());
}

// @req US-008, FR-026, FR-028
#[test]
fn every_device_sees_blackout_and_freeze_in_the_state() {
    let (engine, _, _) = rig();
    let running = engine::spawn(engine, Output::new().unwrap());
    let state = running.handle().state();

    running.send(Command::SetBlackout { active: true });
    running.send(Command::SetFreeze { active: true });
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        let s = state.borrow().clone();
        if s.blackout && s.frozen {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    let s = state.borrow().clone();
    assert!(s.blackout, "blackout in the state");
    assert!(s.frozen, "freeze in the state");
    running.stop();
}
