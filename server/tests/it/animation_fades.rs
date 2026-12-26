// Animations grow in when started and fade out when stopped (US-046).

use crate::common;

use std::time::{Duration, Instant};

use common::anim::{depth, dimmers, range, relative, secs};
use dmx_studio::engine::{Animation, Attribute, Engine, Percent, Shape};

/// A short square cycle, so that one cycle shows the size of the moment.
const CYCLE: Duration = Duration::from_millis(40);

/// A dimmer at 100 % with a relative square at full size and the given fades.
fn pulsing(fade_in: Duration, fade_out: Duration) -> (Engine, Instant) {
    let (mut engine, ids) = dimmers(1);
    engine.set(&ids, Attribute::Intensity, Percent(100.0));
    let start = Instant::now();
    let pulse = Animation {
        cycle: CYCLE,
        fade_in,
        fade_out,
        ..relative("Pulse", &ids, Shape::Square)
    };
    engine.start_animation(pulse, start).unwrap();
    (engine, start)
}

fn assert_size(engine: &Engine, at: Instant, expected: f32, what: &str) {
    let size = depth(engine, 1, at, CYCLE);
    assert!(
        (size - expected).abs() <= 0.07,
        "{what}: runs at {size} of its size, expected {expected}"
    );
}

// @req US-046, FR-113
#[test]
fn an_animation_grows_to_its_size_over_its_fade_in_time() {
    let half = secs(0.5);
    let (engine, start) = pulsing(half, half);

    assert_size(&engine, start + secs(0.23), 0.5, "after 0.25 s");
    assert_size(&engine, start + secs(0.5), 1.0, "after 0.5 s");
}

// @req US-046, FR-113
#[test]
fn an_animation_without_fade_in_runs_at_full_size_at_once() {
    let (engine, start) = pulsing(Duration::ZERO, Duration::ZERO);

    assert_size(&engine, start, 1.0, "at the start");
}

// @req US-046, FR-113, FR-020
#[test]
fn a_stopped_animation_shrinks_over_its_fade_out_time_to_the_values_without_it() {
    let (mut engine, start) = pulsing(Duration::ZERO, Duration::from_secs(2));
    let stop = start + Duration::from_secs(5);
    assert_size(&engine, stop - CYCLE, 1.0, "before the stop");

    engine.stop_animation("Pulse", stop).unwrap();

    assert_size(&engine, stop + secs(0.98), 0.5, "after 1 s");
    let (low, high) = range(&engine, 1, stop + secs(2.0), CYCLE);
    assert!(
        low >= 99.0 && high >= 99.0,
        "100 % without the animation after 2 s: {low} % to {high} %"
    );
}
