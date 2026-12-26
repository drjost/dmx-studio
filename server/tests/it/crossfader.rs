// A crossfader that fades to the next scene by hand (US-048).

use crate::common;

use std::time::{Duration, Instant};

use common::fixture_type;
use common::output::{dmx, secs, to_dmx};
use dmx_studio::engine::{Attribute, Engine, Percent, SceneTiming, Split};

const FADER: u32 = 1;

/// A par with intensity (channel 1) and red (channel 2) at 0; "Chorus"
/// stores both at 100 % with a fade time of 4 s and a colour delay of 1 s.
/// Move in black is off, so that the dark par fades its colour too.
fn chorus() -> Engine {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity, Attribute::Red]);
    let id = engine.add_fixture("Par", &par, "Standard", 1, 1).unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(100.0));
    engine.set(&[id], Attribute::Red, Percent(100.0));
    engine
        .save_scene("Chorus", &[id], Duration::from_secs(4))
        .unwrap();
    let timing = SceneTiming {
        colour: Some(Split {
            delay: secs(1.0),
            fade: secs(3.0),
        }),
        ..SceneTiming::default()
    };
    engine.set_scene_timing("Chorus", timing).unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(0.0));
    engine.set(&[id], Attribute::Red, Percent(0.0));
    engine.set_move_in_black(false);
    engine
}

fn assert_near(actual: u8, level: f32, what: &str) {
    let wanted = to_dmx(level);
    assert!(
        actual.abs_diff(wanted) <= 2,
        "{what}: {actual}, expected about {wanted} ({level} %)"
    );
}

/// Picks "Chorus" as next scene and moves the fader to `positions` in turn;
/// returns a moment just after the last move.
fn move_to(engine: &mut Engine, positions: &[f32]) -> Instant {
    let mut at = Instant::now();
    engine.set_next_scene(FADER, Some("Chorus"), at).unwrap();
    for &position in positions {
        at += secs(0.5);
        engine
            .move_crossfader(FADER, Percent(position), at)
            .unwrap();
    }
    at + Duration::from_millis(25)
}

// @req US-048, FR-116
#[test]
fn the_fader_position_sets_the_point_of_the_fade() {
    let mut engine = chorus();

    let at = move_to(&mut engine, &[50.0]);

    assert_eq!(engine.next_scene(FADER), Some("Chorus"));
    assert_near(dmx(&engine, at, 1), 50.0, "intensity at half the fader");
    assert_near(
        dmx(&engine, at + secs(10.0), 1),
        50.0,
        "the output stays while the fader rests",
    );
}

// @req US-048, FR-116
#[test]
fn the_fader_keeps_the_delays_of_the_next_scene() {
    let mut engine = chorus();

    let at = move_to(&mut engine, &[20.0]);

    assert_near(dmx(&engine, at, 1), 20.0, "intensity at 20 %");
    assert_eq!(dmx(&engine, at, 2), 0, "the colour has not started");
}

// @req US-048, FR-116
#[test]
fn moving_the_fader_back_returns_to_the_earlier_point() {
    let mut engine = chorus();

    let at = move_to(&mut engine, &[50.0, 25.0]);

    assert_near(dmx(&engine, at, 1), 25.0, "intensity of the fade at 25 %");
}

// @req US-048, FR-117
#[test]
fn the_end_of_the_fader_recalls_the_next_scene_and_clears_it() {
    let mut engine = chorus();

    let at = move_to(&mut engine, &[99.0, 100.0]);

    assert_eq!(engine.next_scene(FADER), None, "no next scene left");
    assert_eq!([dmx(&engine, at, 1), dmx(&engine, at, 2)], [255, 255]);
    // Without a next scene, moving the fader changes nothing.
    engine
        .move_crossfader(FADER, Percent(30.0), at + secs(1.0))
        .unwrap();
    let later = at + secs(1.5);
    assert_eq!([dmx(&engine, later, 1), dmx(&engine, later, 2)], [255, 255]);
}

// @req US-048, FR-116
#[test]
fn each_crossfader_number_has_its_own_next_scene() {
    let mut engine = chorus();
    let mut at = Instant::now();
    engine.set_next_scene(FADER, Some("Chorus"), at).unwrap();

    assert_eq!(engine.next_scene(FADER), Some("Chorus"));
    assert_eq!(engine.next_scene(2), None, "crossfader 2 has none");
    // Crossfader 2 has no next scene, so moving it changes nothing.
    at += secs(0.5);
    engine.move_crossfader(2, Percent(50.0), at).unwrap();
    assert_eq!(dmx(&engine, at + secs(0.1), 1), 0, "crossfader 2 moved");
    at += secs(0.5);
    engine.move_crossfader(FADER, Percent(50.0), at).unwrap();
    assert_near(dmx(&engine, at + secs(0.1), 1), 50.0, "crossfader 1 moved");
}
