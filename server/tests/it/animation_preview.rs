// Changes made while editing an animation reach the output at once (US-047).

use crate::common;

use std::time::{Duration, Instant};

use common::anim::{dimmers, range, shape, swing};
use dmx_studio::engine::{Animation, Shape};

const CYCLE: Duration = Duration::from_secs(4);

// @req US-047, FR-115
#[test]
fn a_new_group_of_a_running_animation_shows_on_the_next_frame() {
    let (mut engine, ids) = dimmers(4);
    let start = Instant::now();
    engine
        .start_animation(shape("Edited", &ids[..2], Shape::Sine), start)
        .unwrap();
    let change = start + Duration::from_secs(8);
    assert!(
        swing(&engine, 1, change - CYCLE, CYCLE) > 90.0,
        "runs on the first group"
    );

    let regrouped = shape("Edited", &ids[2..], Shape::Sine);
    engine.update_animation(regrouped, change).unwrap();

    let next = change + Duration::from_millis(25);
    assert!(
        swing(&engine, 3, next, CYCLE) > 90.0,
        "runs on the new group"
    );
    assert!(
        swing(&engine, 4, next, CYCLE) > 90.0,
        "runs on the new group"
    );
    assert_eq!(
        range(&engine, 1, next, CYCLE),
        (0.0, 0.0),
        "left the old group"
    );
}

// @req US-047, FR-115
#[test]
fn a_new_size_speed_and_spread_of_a_running_animation_show_at_once() {
    let (mut engine, ids) = dimmers(2);
    let start = Instant::now();
    engine
        .start_animation(shape("Edited", &ids, Shape::Sine), start)
        .unwrap();
    let change = start + Duration::from_secs(8);

    let edited = Animation {
        size: 40.0,
        cycle: Duration::from_secs(1),
        offset: 0.5,
        ..shape("Edited", &ids, Shape::Sine)
    };
    engine.update_animation(edited, change).unwrap();

    let one = Duration::from_secs(1);
    let next = change + Duration::from_millis(25);
    let swung = swing(&engine, 1, next, one);
    assert!(
        (37.0..=43.0).contains(&swung),
        "new size within one new cycle: {swung} %"
    );
    // With half a cycle between them the two dimmers mirror each other.
    let sum: Vec<f32> = (0..8)
        .map(|k| {
            let at = next + one * k / 8;
            common::anim::percent(&engine, at, 1) + common::anim::percent(&engine, at, 2)
        })
        .collect();
    let (low, high) = sum
        .iter()
        .fold((f32::MAX, f32::MIN), |(l, h), &s| (l.min(s), h.max(s)));
    assert!(
        high - low < 4.0,
        "opposite halves of the cycle: sums {sum:?}"
    );
}
