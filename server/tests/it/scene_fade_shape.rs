// Fade times per attribute type and the S-curve (US-044).

use crate::common;

use std::time::{Duration, Instant};

use common::fixture_type;
use common::output::{dmx, secs, to_dmx};
use dmx_studio::engine::{Attribute, Curve, Engine, Percent, SceneTiming, Split};

/// A spot with intensity (channel 1), red (2), zoom (3) and gobo (4), all at
/// 0; the scene "Look" stores 100 % of each with a fade time of 4 s.
fn spot() -> Engine {
    let mut engine = Engine::new();
    let channels = [
        Attribute::Intensity,
        Attribute::Red,
        Attribute::Zoom,
        Attribute::Gobo,
    ];
    let spot = fixture_type("Spot", &channels);
    let id = engine.add_fixture("Spot", &spot, "Standard", 1, 1).unwrap();
    for attribute in channels {
        engine.set(&[id], attribute, Percent(100.0));
    }
    engine
        .save_scene("Look", &[id], Duration::from_secs(4))
        .unwrap();
    for attribute in channels {
        engine.set(&[id], attribute, Percent(0.0));
    }
    // Move in black is off, so that the dark spot fades its colour and beam
    // too (FR-112).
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

// @req US-044, FR-110
#[test]
fn a_colour_fade_with_delay_starts_and_ends_on_its_own_time() {
    let mut engine = spot();
    let timing = SceneTiming {
        colour: Some(Split {
            delay: secs(1.0),
            fade: secs(2.0),
        }),
        ..SceneTiming::default()
    };
    engine.set_scene_timing("Look", timing).unwrap();
    let start = Instant::now();

    engine.recall_scene("Look", start).unwrap();

    assert_eq!(
        dmx(&engine, start + secs(0.9), 2),
        0,
        "colour waits for the delay"
    );
    assert_near(
        dmx(&engine, start + secs(2.0), 2),
        50.0,
        "colour halfway after 2 s",
    );
    assert_near(
        dmx(&engine, start + secs(3.0), 2),
        100.0,
        "colour done after 3 s",
    );
    assert_near(
        dmx(&engine, start + secs(2.0), 1),
        50.0,
        "intensity halfway after 2 s",
    );
    assert_near(
        dmx(&engine, start + secs(4.0), 1),
        100.0,
        "intensity done after 4 s",
    );
}

// @req US-044, FR-110
#[test]
fn a_beam_delay_switches_the_gobo_after_the_delay() {
    let mut engine = spot();
    let timing = SceneTiming {
        beam: Some(Split {
            delay: secs(2.0),
            fade: secs(2.0),
        }),
        ..SceneTiming::default()
    };
    engine.set_scene_timing("Look", timing).unwrap();
    let start = Instant::now();

    engine.recall_scene("Look", start).unwrap();

    assert_eq!(
        dmx(&engine, start + secs(1.9), 4),
        0,
        "gobo before the delay"
    );
    assert_eq!(
        dmx(&engine, start + secs(2.1), 4),
        255,
        "gobo after the delay"
    );
    assert_eq!(
        dmx(&engine, start + secs(1.9), 3),
        0,
        "zoom before the delay"
    );
    assert_near(dmx(&engine, start + secs(3.0), 3), 50.0, "zoom halfway");
}

// @req US-044, FR-111
#[test]
fn the_s_curve_starts_and_ends_slowly() {
    let mut engine = spot();
    let timing = SceneTiming {
        curve: Curve::SCurve,
        ..SceneTiming::default()
    };
    engine.set_scene_timing("Look", timing).unwrap();
    let start = Instant::now();

    engine.recall_scene("Look", start).unwrap();

    let early = dmx(&engine, start + secs(1.0), 1);
    let middle = dmx(&engine, start + secs(2.0), 1);
    let late = dmx(&engine, start + secs(3.0), 1);
    assert!(early < to_dmx(24.0), "below 25 % after 1 s, got {early}");
    assert_near(middle, 50.0, "50 % after 2 s");
    assert!(late > to_dmx(76.0), "above 75 % after 3 s, got {late}");
}

// @req US-044, FR-110, FR-111
#[test]
fn the_timing_is_stored_in_the_scene() {
    let mut engine = spot();
    let timing = SceneTiming {
        beam: Some(Split {
            delay: secs(2.0),
            fade: secs(1.0),
        }),
        curve: Curve::SCurve,
        no_move_in_black: true,
        ..SceneTiming::default()
    };

    engine.set_scene_timing("Look", timing).unwrap();

    let look = engine.scenes().iter().find(|s| s.name == "Look").unwrap();
    assert_eq!(look.timing, timing);
}

// @req FR-110
#[test]
fn the_timing_of_an_unknown_scene_is_refused() {
    let mut engine = spot();

    let result = engine.set_scene_timing("Nowhere", SceneTiming::default());

    assert!(result.is_err());
}
