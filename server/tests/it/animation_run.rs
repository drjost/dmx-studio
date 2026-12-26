// Running, spreading, adjusting and stopping colour and intensity animations
// (US-011).

use crate::common;

use std::time::{Duration, Instant};

use common::anim::{
    assert_period, assert_share, dimmers, lag, percent, range, relative, samples, secs, shape,
    swing,
};
use dmx_studio::engine::{Animation, Attribute, Engine, FixtureId, Percent, Shape, Spread, Target};

const CYCLE: Duration = Duration::from_secs(4);

/// Share of the samples over one cycle between 25 % and 75 %.
fn middle_share(engine: &Engine, channel: usize, from: Instant) -> f32 {
    let values = samples(engine, channel, from, CYCLE, 80);
    let middle = values
        .iter()
        .filter(|&&v| (25.0..=75.0).contains(&v))
        .count();
    middle as f32 / values.len() as f32
}

/// Number of jumps of more than 50 % between neighbouring samples over one cycle.
fn jumps(engine: &Engine, channel: usize, from: Instant) -> usize {
    let values = samples(engine, channel, from, CYCLE, 80);
    // The cycle repeats, so the last sample is followed by the first.
    (0..values.len())
        .filter(|&i| (values[(i + 1) % values.len()] - values[i]).abs() > 50.0)
        .count()
}

/// A dimmer running `form` from `start`, measured 10 s later.
fn running(form: Shape) -> (Engine, Instant) {
    let (mut engine, ids) = dimmers(1);
    let start = Instant::now();
    engine
        .start_animation(shape("Test", &ids, form), start)
        .unwrap();
    (engine, start + Duration::from_secs(10))
}

// @req US-011, FR-016
#[test]
fn a_sine_swings_over_the_full_size_once_per_cycle() {
    let (engine, at) = running(Shape::Sine);

    assert_period(&engine, 1, at, CYCLE);
    let (low, high) = range(&engine, 1, at, CYCLE);
    assert!(low <= 2.0 && high >= 98.0, "from {low} % to {high} %");
    let middle = middle_share(&engine, 1, at);
    assert!(
        (0.25..=0.42).contains(&middle),
        "a sine spends a third of its cycle between 25 % and 75 %, got {middle}"
    );
    assert_eq!(jumps(&engine, 1, at), 0, "a sine does not jump");
}

// @req US-011, FR-016
#[test]
fn a_triangle_rises_and_falls_evenly() {
    let (engine, at) = running(Shape::Triangle);

    assert_period(&engine, 1, at, CYCLE);
    let middle = middle_share(&engine, 1, at);
    assert!(
        (0.45..=0.56).contains(&middle),
        "a triangle spends half its cycle between 25 % and 75 %, got {middle}"
    );
    assert_eq!(jumps(&engine, 1, at), 0, "a triangle does not jump");
}

// @req US-011, FR-016
#[test]
fn a_sawtooth_ramps_and_jumps_back_once_per_cycle() {
    let (engine, at) = running(Shape::Sawtooth);

    assert_period(&engine, 1, at, CYCLE);
    let middle = middle_share(&engine, 1, at);
    assert!(
        (0.45..=0.56).contains(&middle),
        "a sawtooth spends half its cycle between 25 % and 75 %, got {middle}"
    );
    assert_eq!(jumps(&engine, 1, at), 1, "one jump per cycle");
}

// @req US-011, FR-016
#[test]
fn a_square_switches_between_the_ends_of_its_size() {
    let (engine, at) = running(Shape::Square);

    assert_period(&engine, 1, at, CYCLE);
    let (low, high) = range(&engine, 1, at, CYCLE);
    assert!(low <= 2.0 && high >= 98.0, "from {low} % to {high} %");
    assert_eq!(middle_share(&engine, 1, at), 0.0, "never in between");
    assert_eq!(jumps(&engine, 1, at), 2, "on and off once per cycle");
}

// @req US-011, FR-016
#[test]
fn the_size_sets_how_far_the_attribute_swings() {
    let (mut engine, ids) = dimmers(1);
    let start = Instant::now();
    let half = Animation {
        size: 50.0,
        ..shape("Half", &ids, Shape::Sine)
    };

    engine.start_animation(half, start).unwrap();

    let swung = swing(&engine, 1, start + Duration::from_secs(10), CYCLE);
    assert!((47.0..=53.0).contains(&swung), "swings {swung} %");
}

// @req US-011, FR-016
#[test]
fn an_animation_varies_only_its_fixtures_until_it_is_stopped() {
    let (mut engine, ids) = dimmers(4);
    engine.set(&ids[2..], Attribute::Intensity, Percent(40.0));
    let start = Instant::now();
    engine
        .start_animation(shape("Chase", &ids[..2], Shape::Square), start)
        .unwrap();

    for channel in [1, 2] {
        assert_period(&engine, channel, start + Duration::from_secs(60), CYCLE);
    }
    for channel in [3, 4] {
        let (low, high) = range(&engine, channel, start + Duration::from_secs(60), CYCLE);
        assert!(
            (low - 40.0).abs() < 1.0 && (high - 40.0).abs() < 1.0,
            "channel {channel} is not part of the animation: {low} % to {high} %"
        );
    }

    let stop = start + Duration::from_secs(61);
    engine.stop_animation("Chase", stop).unwrap();
    let after = stop + Duration::from_secs(1);
    assert_eq!(swing(&engine, 1, after, CYCLE), 0.0, "stopped");
}

/// Four dimmers with a sine whose fixtures follow each other by a quarter
/// cycle in `spread` order; the lag of each channel behind channel 1.
fn lags(spread: Spread) -> Vec<f32> {
    lags_of(spread, 4)
}

/// `count` dimmers as in `lags`; the lag of each channel behind channel 1.
fn lags_of(spread: Spread, count: u16) -> Vec<f32> {
    let (mut engine, ids) = dimmers(count);
    let start = Instant::now();
    let animation = Animation {
        offset: 0.25,
        spread,
        ..shape("Wave", &ids, Shape::Sine)
    };
    engine.start_animation(animation, start).unwrap();
    let at = start + Duration::from_secs(10);
    (1..=usize::from(count))
        .map(|c| lag(&engine, 1, c, at, CYCLE))
        .collect()
}

fn assert_lags(spread: Spread, expected: [f32; 4]) {
    let measured = lags(spread);
    for (index, (&actual, &wanted)) in measured.iter().zip(&expected).enumerate() {
        assert_share(
            actual,
            wanted,
            &format!("{spread:?}: fixture {} behind fixture 1", index + 1),
        );
    }
}

// @req US-011, FR-018
#[test]
fn forward_each_fixture_follows_the_previous_one_by_the_offset() {
    assert_lags(Spread::Forward, [0.0, 0.25, 0.5, 0.75]);
}

// @req FR-018
#[test]
fn reverse_each_fixture_follows_the_next_one_by_the_offset() {
    // The last fixture leads: the first is three quarters behind it.
    assert_lags(Spread::Reverse, [0.0, 0.75, 0.5, 0.25]);
}

// @req US-011, FR-018
#[test]
fn from_the_centre_the_middle_fixtures_lead_and_the_outer_ones_follow() {
    // Fixture 1 is outer: the middle ones are a quarter ahead of it.
    assert_lags(Spread::CentreOut, [0.0, 0.75, 0.75, 0.0]);
}

// @req FR-018
#[test]
fn to_the_centre_the_outer_fixtures_lead_and_the_middle_ones_follow() {
    assert_lags(Spread::OutsideIn, [0.0, 0.25, 0.25, 0.0]);
}

// @req FR-018
#[test]
fn mirrored_the_second_half_runs_as_the_mirror_image_of_the_first() {
    // Six dimmers: 1 to 3 follow each other by the offset, and 6 to 4 do the
    // same, so that fixtures at the same distance from the middle match.
    let measured = lags_of(Spread::Mirrored, 6);
    let expected = [0.0, 0.25, 0.5, 0.5, 0.25, 0.0];
    for (index, (&actual, &wanted)) in measured.iter().zip(&expected).enumerate() {
        assert_share(
            actual,
            wanted,
            &format!("Mirrored: fixture {} behind fixture 1", index + 1),
        );
    }
}

// @req FR-018
#[test]
fn random_order_uses_each_position_once_and_keeps_it_while_running() {
    let (mut engine, ids) = dimmers(4);
    let start = Instant::now();
    let animation = Animation {
        offset: 0.25,
        spread: Spread::Random,
        ..shape("Sparkle", &ids, Shape::Sine)
    };
    engine.start_animation(animation, start).unwrap();

    // Lags behind fixture 1, in quarters of a cycle.
    let measure = |at: Instant| -> Vec<f32> {
        (1..=4)
            .map(|c| (lag(&engine, 1, c, at, CYCLE) * 4.0).round() % 4.0 / 4.0)
            .collect()
    };
    let early = measure(start + Duration::from_secs(10));
    let late = measure(start + Duration::from_secs(70));

    let mut positions = early.clone();
    positions.sort_by(f32::total_cmp);
    assert_eq!(positions, vec![0.0, 0.25, 0.5, 0.75], "each position once");
    assert_eq!(early, late, "the order stays fixed while running");
}

/// A sawtooth on dimmer 1 and its twin on dimmer 2, started together.
fn twins() -> (Engine, Vec<FixtureId>, Instant) {
    let (mut engine, ids) = dimmers(3);
    let start = Instant::now();
    engine
        .start_animation(shape("Changed", &ids[..1], Shape::Sawtooth), start)
        .unwrap();
    engine
        .start_animation(shape("Twin", &ids[2..], Shape::Sawtooth), start)
        .unwrap();
    (engine, ids, start)
}

// @req US-011, FR-019
#[test]
fn a_new_speed_continues_the_pattern_from_its_current_point() {
    let (mut engine, ids, start) = twins();
    // Halfway through a cycle, far from the jump of the sawtooth.
    let change = start + Duration::from_secs(10);
    let before = percent(&engine, change, 1);

    let faster = Animation {
        cycle: Duration::from_secs(1),
        ..shape("Changed", &ids[..1], Shape::Sawtooth)
    };
    engine.update_animation(faster, change).unwrap();

    let after = percent(&engine, change + Duration::from_millis(25), 1);
    assert!(
        (after - before).abs() < 8.0,
        "no jump at the change: {before} % before, {after} % after"
    );
    assert_period(&engine, 1, change + Duration::from_secs(2), secs(1.0));
}

// @req FR-019
#[test]
fn a_new_size_keeps_the_point_in_the_pattern() {
    let (mut engine, ids, start) = twins();
    let change = start + Duration::from_secs(9);

    let smaller = Animation {
        size: 50.0,
        ..shape("Changed", &ids[..1], Shape::Sawtooth)
    };
    engine.update_animation(smaller, change).unwrap();

    let at = change + Duration::from_secs(4);
    let swung = swing(&engine, 1, at, CYCLE);
    assert!((47.0..=53.0).contains(&swung), "swings {swung} %");
    assert_share(lag(&engine, 3, 1, at, CYCLE), 0.0, "in step with the twin");
}

// @req FR-019
#[test]
fn a_new_offset_moves_the_fixtures_apart_without_restarting() {
    let (mut engine, ids) = dimmers(3);
    let start = Instant::now();
    engine
        .start_animation(shape("Pair", &ids[..2], Shape::Sine), start)
        .unwrap();
    engine
        .start_animation(shape("Twin", &ids[2..], Shape::Sine), start)
        .unwrap();
    let change = start + Duration::from_secs(9);

    let spread = Animation {
        offset: 0.25,
        ..shape("Pair", &ids[..2], Shape::Sine)
    };
    engine.update_animation(spread, change).unwrap();

    let at = change + Duration::from_secs(4);
    assert_share(
        lag(&engine, 3, 1, at, CYCLE),
        0.0,
        "first fixture keeps its point",
    );
    assert_share(
        lag(&engine, 1, 2, at, CYCLE),
        0.25,
        "second follows by the offset",
    );
}

// @req US-011, FR-020
#[test]
fn stopping_an_animation_on_a_scene_outputs_the_scene_again() {
    let (mut engine, ids) = dimmers(1);
    engine.set(&ids, Attribute::Intensity, Percent(80.0));
    engine.save_scene("Look", &ids, Duration::ZERO).unwrap();
    engine.set(&ids, Attribute::Intensity, Percent(0.0));
    let start = Instant::now();
    engine.recall_scene("Look", start).unwrap();
    engine
        .start_animation(relative("Pulse", &ids, Shape::Sine), start)
        .unwrap();
    assert!(
        swing(&engine, 1, start + Duration::from_secs(2), CYCLE) > 70.0,
        "the animation runs on the scene"
    );

    let stop = start + Duration::from_secs(10);
    engine.stop_animation("Pulse", stop).unwrap();

    let (low, high) = range(&engine, 1, stop + Duration::from_millis(25), CYCLE);
    assert!(
        (low - 80.0).abs() < 1.0 && (high - 80.0).abs() < 1.0,
        "scene value of 80 %: {low} % to {high} %"
    );
}

// @req US-011, FR-019
#[test]
fn starting_an_animation_whose_name_runs_is_refused_and_keeps_the_pattern() {
    let (mut engine, ids) = dimmers(1);
    let start = Instant::now();
    engine
        .start_animation(shape("Pulse", &ids, Shape::Sawtooth), start)
        .unwrap();
    let again = start + Duration::from_secs(11);
    let before = percent(&engine, again, 1);

    let result = engine.start_animation(shape("Pulse", &ids, Shape::Sawtooth), again);

    assert!(result.is_err(), "a second start of a running name");
    let after = percent(&engine, again + Duration::from_millis(25), 1);
    assert!(
        (after - before).abs() < 6.0,
        "the pattern goes on: {before} % before, {after} % after"
    );
}

/// Two dimmers; the group "Front" holds dimmer 1 and a sine runs on the
/// group from the returned moment.
fn on_front() -> (Engine, Vec<FixtureId>, Instant) {
    let (mut engine, ids) = dimmers(2);
    engine.save_group("Front", &ids[..1]).unwrap();
    let start = Instant::now();
    let animation = Animation {
        target: Target::Group("Front".into()),
        ..shape("Wave", &[], Shape::Sine)
    };
    engine.start_animation(animation, start).unwrap();
    (engine, ids, start)
}

// @req FR-055, FR-016, FR-053
#[test]
fn an_animation_on_a_group_runs_on_the_current_fixtures_of_the_group() {
    let (mut engine, ids, start) = on_front();
    let at = start + Duration::from_secs(10);
    assert!(swing(&engine, 1, at, CYCLE) > 90.0, "dimmer 1 in the group");
    assert_eq!(swing(&engine, 2, at, CYCLE), 0.0, "dimmer 2 not yet");

    engine.set_group_fixtures("Front", &ids).unwrap();

    assert!(
        swing(&engine, 2, at + Duration::from_secs(1), CYCLE) > 90.0,
        "dimmer 2 joins the animation with the group"
    );
}

// @req FR-055
#[test]
fn an_animation_on_a_group_keeps_running_when_the_group_is_renamed() {
    let (mut engine, ids, start) = on_front();

    engine.rename_group("Front", "Stage").unwrap();
    engine.set_group_fixtures("Stage", &ids).unwrap();

    let at = start + Duration::from_secs(10);
    for channel in [1, 2] {
        assert!(
            swing(&engine, channel, at, CYCLE) > 90.0,
            "channel {channel} follows the renamed group"
        );
    }
}
