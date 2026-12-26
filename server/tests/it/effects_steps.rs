// What the steps of the first set compute (US-504, US-505).

use crate::common;

use common::effects::*;
use dmx_studio::effects::{EffectDefinition, EffectStep, LaneType, Runner, StepKind};
use dmx_studio::engine::{Palette, PaletteColour, PaletteRef, Rgb, Step};

/// A definition of one step that reads an input `In` of 0 to 1.
fn one(step: EffectStep, outputs: &[&str]) -> EffectDefinition {
    definition(
        "One",
        vec![input("In", LaneType::UNIT, 0.0)],
        vec![step],
        outputs,
    )
}

/// The outputs `outputs` of one fixture for the input `value`.
fn at(definition: &EffectDefinition, value: f32, seconds: f64) -> Vec<f32> {
    let mut runner = Runner::new(definition, 1, &[]).unwrap();
    runner.input("In", value);
    runner.step(seconds);
    definition
        .outputs
        .iter()
        .map(|o| runner.output(0, &o.name).unwrap())
        .collect()
}

fn near(a: f32, b: f32) {
    assert!((a - b).abs() < 0.01, "{a} instead of {b}");
}

// @req FR-826
#[test]
fn clock_rises_to_one_in_its_cycle_at_the_show_tempo() {
    let definition = one(
        step(1, StepKind::Clock, &[("cycle", 2.0)], &[add("Phase")]),
        &["Phase"],
    );
    let mut runner = Runner::new(&definition, 1, &[]).unwrap();
    runner.tempo(120.0);
    runner.step(0.5);
    near(runner.output(0, "Phase").unwrap(), 0.5);
    runner.step(0.25);
    near(runner.output(0, "Phase").unwrap(), 0.75);
    runner.step(0.25);
    near(runner.output(0, "Phase").unwrap(), 0.0);
    // Seconds instead of beats, and backwards.
    let definition = one(
        step(
            1,
            StepKind::Clock,
            &[("cycle", 4.0), ("clock", 1.0), ("direction", 1.0)],
            &[add("Phase")],
        ),
        &["Phase"],
    );
    near(at(&definition, 0.0, 1.0)[0], 0.75);
}

// @req FR-826
#[test]
fn wave_gives_each_shape_of_a_phase() {
    let wave = |shape: f32, phase: f32| {
        let step = read(
            step(
                1,
                StepKind::Wave,
                &[("shape", shape), ("duty", 0.25)],
                &[add("W")],
            ),
            "phase",
            "In",
        );
        at(&one(step, &["W"]), phase, 0.0)[0]
    };
    near(wave(0.0, 0.5), 1.0);
    near(wave(1.0, 0.25), 0.5);
    near(wave(2.0, 0.25), 0.25);
    near(wave(3.0, 0.25), 0.75);
    near(wave(4.0, 0.1), 1.0);
    near(wave(4.0, 0.5), 0.0);
    near(wave(5.0, 0.125), 1.0);
    near(wave(5.0, 0.5), 0.0);
}

// @req FR-826
#[test]
fn steps_walks_a_list_and_glides() {
    let mut list = read(step(1, StepKind::Steps, &[], &[add("S")]), "phase", "In");
    list.values = vec![0.0, 1.0];
    near(at(&one(list.clone(), &["S"]), 0.25, 0.0)[0], 0.0);
    near(at(&one(list.clone(), &["S"]), 0.75, 0.0)[0], 255.0);
    list.settings.insert(
        "glide".into(),
        dmx_studio::effects::EffectSetting::fixed(1.0),
    );
    near(at(&one(list, &["S"]), 0.25, 0.0)[0], 127.5);
}

// @req FR-826
#[test]
fn random_keeps_a_value_for_a_beat_and_differs_per_fixture() {
    let definition = one(step(1, StepKind::Random, &[], &[add("R")]), &["R"]);
    let mut runner = Runner::new(&definition, 4, &[]).unwrap();
    runner.tempo(60.0);
    let all = |r: &Runner| {
        (0..4)
            .map(|i| r.output(i, "R").unwrap())
            .collect::<Vec<_>>()
    };
    runner.step(0.1);
    let first = all(&runner);
    runner.step(0.5);
    assert_eq!(all(&runner), first, "the same beat");
    runner.step(0.5);
    assert_ne!(all(&runner), first, "the next beat");
    assert!(first.windows(2).any(|w| w[0] != w[1]));
    assert!(first.iter().all(|v| (0.0..=1.0).contains(v)));
}

// @req FR-826
#[test]
fn a_colour_list_cuts_and_follows_palette_colours() {
    let mut list = read(
        step(
            1,
            StepKind::ColourList,
            &[],
            &[add("R"), add("G"), add("B")],
        ),
        "phase",
        "In",
    );
    let red = Rgb {
        red: 100.0,
        green: 0.0,
        blue: 0.0,
    };
    list.colours = vec![
        Step::Colour(red),
        Step::Palette(PaletteRef {
            palette: "P".into(),
            colour: "C".into(),
        }),
    ];
    let definition = one(list, &["R", "G", "B"]);
    let palettes = [Palette {
        name: "P".into(),
        colours: vec![PaletteColour {
            name: "C".into(),
            colour: Rgb {
                red: 0.0,
                green: 0.0,
                blue: 100.0,
            },
        }],
    }];
    let colour = |phase| {
        let mut runner = Runner::new(&definition, 1, &palettes).unwrap();
        runner.input("In", phase);
        runner.step(0.0);
        ["R", "G", "B"].map(|n| runner.output(0, n).unwrap())
    };
    assert_eq!(colour(0.25), [255.0, 0.0, 0.0]);
    assert_eq!(colour(0.75), [0.0, 0.0, 255.0]);
}

// @req FR-826
#[test]
fn hue_shape_and_value_make_colour_position_and_a_fixed_lane() {
    let hue = read(
        step(1, StepKind::Hue, &[], &[add("R"), add("G"), add("B")]),
        "hue",
        "In",
    );
    let rgb = at(&one(hue, &["R", "G", "B"]), 1.0 / 3.0, 0.0);
    near(rgb[0], 0.0);
    near(rgb[1], 255.0);
    near(rgb[2], 0.0);
    let shape = read(
        step(
            1,
            StepKind::Shape,
            &[("size", 1.0)],
            &[add("Pan"), add("Tilt")],
        ),
        "phase",
        "In",
    );
    let shape = one(shape, &["Pan", "Tilt"]);
    near(at(&shape, 0.0, 0.0)[0], 65535.0);
    near(at(&shape, 0.5, 0.0)[0], 0.0);
    near(at(&shape, 0.25, 0.0)[1], 65535.0);
    let value = step(1, StepKind::Value, &[("value", 1.0)], &[add("V")]);
    near(at(&one(value, &["V"]), 0.0, 0.0)[0], 255.0);
}

/// A change step on the input lane `In`.
fn changed(kind: StepKind, settings: &[(&str, f32)], value: f32) -> f32 {
    let step = read(step(1, kind, settings, &[change("In")]), "in", "In");
    at(&one(step, &["In"]), value, 0.0)[0]
}

// @req FR-828
#[test]
fn range_curve_limit_and_snap_change_a_lane() {
    near(
        changed(StepKind::Range, &[("low", 0.3), ("high", 0.1)], 0.0),
        0.3,
    );
    near(
        changed(StepKind::Range, &[("low", 0.3), ("high", 0.1)], 1.0),
        0.1,
    );
    let curve = |kind: f32, x| changed(StepKind::Curve, &[("curve", kind), ("strength", 1.0)], x);
    near(curve(0.0, 0.5), 0.0625);
    near(curve(1.0, 0.5), 0.9375);
    near(curve(2.0, 0.5), 0.5);
    near(curve(3.0, 0.0), 0.0);
    near(curve(3.0, 1.0), 1.0);
    near(
        changed(StepKind::Limit, &[("lowest", 0.2), ("highest", 0.6)], 0.9),
        0.6,
    );
    near(
        changed(StepKind::Limit, &[("lowest", 0.2), ("highest", 0.6)], 0.0),
        0.2,
    );
    near(changed(StepKind::Snap, &[("levels", 4.0)], 0.4), 1.0 / 3.0);
}

// @req FR-828
#[test]
fn math_and_blend_mix_two_lanes() {
    let math = |operation: f32| {
        let step = read(
            step(
                1,
                StepKind::Math,
                &[("b", 0.5), ("operation", operation)],
                &[add("M")],
            ),
            "a",
            "In",
        );
        at(&one(step, &["M"]), 0.5, 0.0)[0]
    };
    near(math(0.0), 1.0);
    near(math(1.0), 0.0);
    near(math(2.0), 0.25);
    near(math(3.0), 0.5);
    near(math(4.0), 0.5);
    near(math(5.0), 0.5);
    let blend = read(
        step(
            1,
            StepKind::Blend,
            &[("b", 1.0), ("amount", 0.25)],
            &[add("M")],
        ),
        "a",
        "In",
    );
    near(at(&one(blend, &["M"]), 0.0, 0.0)[0], 0.25);
}

// @req FR-828
#[test]
fn smooth_glides_with_the_up_and_the_down_time() {
    let smooth = read(
        step(
            1,
            StepKind::Smooth,
            &[("up", 1.0), ("down", 2.0)],
            &[change("In")],
        ),
        "in",
        "In",
    );
    let definition = one(smooth, &["In"]);
    let mut runner = Runner::new(&definition, 1, &[]).unwrap();
    let mut step = |value, seconds| {
        runner.input("In", value);
        runner.step(seconds);
        runner.output(0, "In").unwrap()
    };
    near(step(0.0, 0.025), 0.0);
    near(step(1.0, 0.5), 0.5);
    near(step(1.0, 0.5), 1.0);
    near(step(0.0, 1.0), 0.5);
}
