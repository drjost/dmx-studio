// The speed master for every animation (US-042).

use crate::common;

use std::time::{Duration, Instant};

use common::anim::{assert_period, dimmers, percent, secs, shape};
use dmx_studio::engine::{Animation, Shape};

// @req US-042, FR-106
#[test]
fn a_speed_master_of_half_doubles_every_cycle_time_without_restarting() {
    let (mut engine, ids) = dimmers(2);
    let start = Instant::now();
    let two = Animation {
        cycle: Duration::from_secs(2),
        ..shape("Two", &ids[..1], Shape::Sawtooth)
    };
    let four = shape("Four", &ids[1..], Shape::Sawtooth);
    engine.start_animation(two, start).unwrap();
    engine.start_animation(four, start).unwrap();
    // Halfway through a cycle of both, far from the jump of the sawtooth.
    let change = start + Duration::from_secs(9);
    let before = [percent(&engine, change, 1), percent(&engine, change, 2)];

    engine.set_speed_master(50.0, change);

    let soon = change + Duration::from_millis(25);
    let after = [percent(&engine, soon, 1), percent(&engine, soon, 2)];
    for (index, (b, a)) in before.iter().zip(&after).enumerate() {
        assert!(
            (a - b).abs() < 6.0,
            "animation {} continues from its point: {b} % before, {a} % after",
            index + 1
        );
    }
    let later = change + Duration::from_secs(1);
    assert_period(&engine, 1, later, secs(4.0));
    assert_period(&engine, 2, later, secs(8.0));
}
