// Animations layered on the look underneath (US-041).

use crate::common;

use std::time::{Duration, Instant};

use common::anim::{dimmers, pars, range, relative, shape, swing};
use dmx_studio::engine::{
    Animation, Attribute, Engine, FixtureId, Layer, Pattern, Percent, Rgb, Shape, Spread, Step,
    Target,
};

const CYCLE: Duration = Duration::from_secs(4);

/// Stores the current values of `fixtures` as `name` without a fade.
fn scene(engine: &mut Engine, name: &str, fixtures: &[FixtureId]) {
    engine.save_scene(name, fixtures, Duration::ZERO).unwrap();
}

// @req US-041, FR-102, FR-118
#[test]
fn a_relative_intensity_animation_dims_between_the_scene_and_zero() {
    let (mut engine, ids) = dimmers(1);
    engine.set(&ids, Attribute::Intensity, Percent(80.0));
    scene(&mut engine, "Look", &ids);
    let start = Instant::now();
    engine.recall_scene("Look", start).unwrap();

    engine
        .start_animation(relative("Pulse", &ids, Shape::Sine), start)
        .unwrap();

    let (low, high) = range(&engine, 1, start + Duration::from_secs(10), CYCLE);
    assert!(low <= 2.0, "down to 0 % at full size, got {low} %");
    assert!(
        (78.0..=80.5).contains(&high),
        "up to the scene's 80 % and never above, got {high} %"
    );
}

// @req US-041, FR-118
#[test]
fn a_relative_intensity_animation_keeps_a_dark_fixture_dark() {
    let (mut engine, ids) = dimmers(2);
    engine.set(&ids[1..], Attribute::Intensity, Percent(100.0));
    let start = Instant::now();

    engine
        .start_animation(relative("Pulse", &ids, Shape::Sine), start)
        .unwrap();

    let at = start + Duration::from_secs(10);
    assert!(
        swing(&engine, 2, at, CYCLE) > 90.0,
        "the lit fixture pulses"
    );
    assert_eq!(
        range(&engine, 1, at, CYCLE),
        (0.0, 0.0),
        "the dark one stays at 0 %"
    );
}

// @req US-041, FR-102
#[test]
fn a_relative_animation_follows_a_new_scene_underneath() {
    let (mut engine, ids) = dimmers(1);
    engine.set(&ids, Attribute::Intensity, Percent(80.0));
    scene(&mut engine, "Bright", &ids);
    engine.set(&ids, Attribute::Intensity, Percent(40.0));
    scene(&mut engine, "Dim", &ids);
    let start = Instant::now();
    engine.recall_scene("Bright", start).unwrap();
    engine
        .start_animation(relative("Pulse", &ids, Shape::Sine), start)
        .unwrap();
    let (_, bright) = range(&engine, 1, start + Duration::from_secs(4), CYCLE);
    assert!(
        bright > 78.0,
        "around the first scene, got up to {bright} %"
    );

    engine
        .recall_scene("Dim", start + Duration::from_secs(9))
        .unwrap();

    let (low, high) = range(&engine, 1, start + Duration::from_secs(10), CYCLE);
    assert!(low <= 2.0, "still animated, down to {low} %");
    assert!(
        (38.0..=40.5).contains(&high),
        "around the new scene's 40 %, got up to {high} %"
    );
}

// The mix rule of ADR-0060 lets the highest intensity win (FR-372), so an
// absolute animation replaces a colour underneath and shows on intensity
// only where it is higher (Q-284).
// @req FR-102, FR-372
#[test]
fn an_absolute_animation_replaces_the_value_underneath() {
    let (mut engine, ids) = pars(1);
    engine.set(&ids, Attribute::Red, Percent(30.0));
    engine.set(&ids, Attribute::Intensity, Percent(30.0));
    let start = Instant::now();
    let mut red = shape("Red pulse", &ids, Shape::Sine);
    red.pattern = Pattern::Shape {
        shape: Shape::Sine,
        attribute: Attribute::Red,
    };

    engine.start_animation(red, start).unwrap();
    engine
        .start_animation(shape("Pulse", &ids, Shape::Sine), start)
        .unwrap();

    let later = start + Duration::from_secs(10);
    let (low, high) = range(&engine, 2, later, CYCLE);
    assert!(low <= 2.0 && high >= 98.0, "red from {low} % to {high} %");
    let (low, high) = range(&engine, 1, later, CYCLE);
    assert!(
        (29.0..=31.0).contains(&low) && high >= 98.0,
        "intensity from {low} % to {high} %"
    );
}

// @req US-041, FR-102
#[test]
fn a_scene_recalled_after_an_absolute_colour_animation_outputs_its_colour() {
    let (mut engine, ids) = pars(1);
    engine.set(&ids, Attribute::Red, Percent(30.0));
    scene(&mut engine, "Warm", &ids);
    engine.set(&ids, Attribute::Red, Percent(0.0));
    let start = Instant::now();
    let flicker = Animation {
        name: "Flicker".to_string(),
        target: Target::Fixtures(ids.clone()),
        pattern: Pattern::Steps {
            steps: vec![
                Step::Colour(Rgb {
                    red: 100.0,
                    green: 0.0,
                    blue: 0.0,
                }),
                Step::Colour(Rgb {
                    red: 0.0,
                    green: 0.0,
                    blue: 0.0,
                }),
            ],
            transition: 0.0,
        },
        size: 100.0,
        cycle: CYCLE,
        offset: 0.0,
        spread: Spread::Forward,
        layer: Layer::Absolute,
        fade_in: Duration::ZERO,
        fade_out: Duration::ZERO,
    };
    engine.start_animation(flicker, start).unwrap();
    assert!(
        swing(&engine, 2, start + Duration::from_secs(1), CYCLE) > 90.0,
        "the colour animation runs"
    );

    let recall = start + Duration::from_secs(9);
    engine.recall_scene("Warm", recall).unwrap();

    let (low, high) = range(&engine, 2, recall + Duration::from_millis(25), CYCLE);
    assert!(
        (low - 30.0).abs() < 1.0 && (high - 30.0).abs() < 1.0,
        "the scene's red of 30 %: {low} % to {high} %"
    );
}
