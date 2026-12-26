// The Pattern, Spread and time steps and the built-in inputs (US-506, US-507).

use crate::common;

use common::effects::*;
use dmx_studio::effects::{
    BuiltIn, EffectDefinition, EffectInput, EffectStep, LaneType, Runner, StepKind,
};

/// A definition of one step that may read the input `In` of 0 to 1.
fn one(step: EffectStep, outputs: &[&str]) -> EffectDefinition {
    definition(
        "One",
        vec![input("In", LaneType::UNIT, 0.0)],
        vec![step],
        outputs,
    )
}

/// `step` with its setting `setting` reading the input `In`.
fn from_in(kind: StepKind, settings: &[(&str, f32)], setting: &str) -> EffectStep {
    read(step(1, kind, settings, &[add("Out")]), setting, "In")
}

fn outputs(runner: &Runner, n: usize) -> Vec<f32> {
    (0..n).map(|i| runner.output(i, "Out").unwrap()).collect()
}

fn near(got: &[f32], want: &[f32]) {
    assert_eq!(got.len(), want.len());
    for (a, b) in got.iter().zip(want) {
        assert!((a - b).abs() < 0.01, "{got:?} instead of {want:?}");
    }
}

fn pattern(settings: &[(&str, f32)], n: usize) -> Vec<f32> {
    let definition = one(
        step(1, StepKind::Pattern, settings, &[add("Out")]),
        &["Out"],
    );
    definition.check().unwrap();
    assert_eq!(definition.lanes_at(1)[1].1, LaneType::Switch);
    let mut runner = Runner::new(&definition, n, &[]).unwrap();
    runner.step(0.025);
    outputs(&runner, n)
}

// @req FR-829
#[test]
fn a_pattern_picks_fixtures_and_invert_picks_the_others() {
    let odd = [1.0, 0.0, 1.0, 0.0, 1.0, 0.0];
    near(&pattern(&[], 6), &odd);
    near(&pattern(&[("invert", 1.0)], 6), &odd.map(|v| 1.0 - v));
    near(&pattern(&[("pattern", 1.0)], 6), &odd.map(|v| 1.0 - v));
    near(
        &pattern(&[("pattern", 2.0), ("size", 3.0)], 6),
        &[1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    );
    near(&pattern(&[("pattern", 3.0)], 5), &[1.0, 1.0, 1.0, 0.0, 0.0]);
    near(
        &pattern(&[("pattern", 4.0), ("size", 2.0)], 6),
        &[1.0, 1.0, 0.0, 0.0, 1.0, 1.0],
    );
}

fn spread(settings: &[(&str, f32)], phase: f32) -> Vec<f32> {
    let definition = one(from_in(StepKind::Spread, settings, "phase"), &["Out"]);
    let mut runner = Runner::new(&definition, 6, &[]).unwrap();
    runner.input("In", phase);
    runner.step(0.025);
    outputs(&runner, 6)
}

// @req FR-830
#[test]
fn spread_offsets_each_fixture_by_amount_along_the_order_and_over_wings() {
    let sixths = |parts: [u8; 6], of: f32| parts.map(|p| f32::from(p) / of);
    near(&spread(&[], 0.0), &sixths([0, 1, 2, 3, 4, 5], 6.0));
    near(
        &spread(&[("amount", 0.5)], 0.25),
        &sixths([0, 1, 2, 3, 4, 5], 12.0).map(|v| v + 0.25),
    );
    // The phase runs round.
    near(
        &spread(&[], 0.5),
        &[0.5, 0.6667, 0.8333, 0.0, 0.1667, 0.3333],
    );
    // Mirrored: the outer two fixtures have the same phase.
    near(
        &spread(&[("order", 1.0)], 0.0),
        &sixths([0, 1, 2, 2, 1, 0], 3.0),
    );
    // Two wings: fixtures 1 and 4 have the same phase.
    near(
        &spread(&[("wings", 2.0)], 0.0),
        &sixths([0, 1, 2, 0, 1, 2], 3.0),
    );
}

// @req FR-831
#[test]
fn trigger_is_on_once_per_beat_or_bar_and_when_a_lane_passes_a_level() {
    let count = |every: f32, seconds: u32| {
        let definition = one(
            step(1, StepKind::Trigger, &[("every", every)], &[add("Out")]),
            &["Out"],
        );
        assert_eq!(definition.lanes_at(1)[1].1, LaneType::Switch);
        let mut runner = Runner::new(&definition, 1, &[]).unwrap();
        runner.tempo(60.0);
        (1..seconds * 40)
            .filter(|_| {
                runner.step(0.025);
                runner.output(0, "Out").unwrap() > 0.5
            })
            .count()
    };
    assert_eq!(count(0.0, 4), 4, "once per beat, the first one included");
    assert_eq!(count(1.0, 8), 2, "once per bar of 4 beats");

    let definition = one(
        from_in(StepKind::Trigger, &[("every", 2.0)], "in"),
        &["Out"],
    );
    let mut runner = Runner::new(&definition, 1, &[]).unwrap();
    let on: Vec<f32> = [0.2, 0.7, 0.9, 0.3, 0.5, 0.5]
        .iter()
        .map(|&v| {
            runner.input("In", v);
            runner.step(0.025);
            runner.output(0, "Out").unwrap()
        })
        .collect();
    near(&on, &[0.0, 1.0, 0.0, 0.0, 1.0, 0.0]);
}

// @req FR-831
#[test]
fn hold_keeps_a_value_until_the_next_beat_bar_or_trigger() {
    let run = |when: f32, at: &[(f64, f32)]| {
        let definition = one(from_in(StepKind::Hold, &[("when", when)], "in"), &["Out"]);
        let mut runner = Runner::new(&definition, 1, &[]).unwrap();
        runner.tempo(60.0);
        at.iter()
            .map(|&(seconds, value)| {
                runner.input("In", value);
                runner.step(seconds);
                runner.output(0, "Out").unwrap()
            })
            .collect::<Vec<_>>()
    };
    // At beats 0.5, 0.75, 1.0 and 1.25.
    let beats = [(0.5, 0.2), (0.25, 0.8), (0.25, 0.6), (0.25, 0.1)];
    near(&run(0.0, &beats), &[0.2, 0.2, 0.6, 0.6]);
    // At beats 2, 3, 4 and 5: the change in the middle of the bar waits.
    let bars = [(2.0, 0.2), (1.0, 0.8), (1.0, 0.6), (1.0, 0.1)];
    near(&run(1.0, &bars), &[0.2, 0.2, 0.6, 0.6]);

    let held = read(
        from_in(StepKind::Hold, &[("when", 2.0)], "in"),
        "trigger",
        "Go",
    );
    let definition = definition(
        "Held",
        vec![
            input("In", LaneType::UNIT, 0.0),
            input("Go", LaneType::Switch, 0.0),
        ],
        vec![held],
        &["Out"],
    );
    let mut runner = Runner::new(&definition, 1, &[]).unwrap();
    let got: Vec<f32> = [(0.3, 0.0), (0.5, 0.0), (0.7, 1.0), (0.9, 1.0)]
        .iter()
        .map(|&(value, go)| {
            runner.input("In", value);
            runner.input("Go", go);
            runner.step(0.025);
            runner.output(0, "Out").unwrap()
        })
        .collect();
    near(&got, &[0.3, 0.3, 0.7, 0.7]);
}

// @req FR-831
#[test]
fn delay_gives_the_value_of_one_beat_or_some_seconds_earlier() {
    for (settings, tempo) in [
        (&[("time", 1.0)][..], 120.0),
        (&[("time", 0.5), ("clock", 1.0)][..], 60.0),
    ] {
        let definition = one(from_in(StepKind::Delay, settings, "in"), &["Out"]);
        let mut runner = Runner::new(&definition, 1, &[]).unwrap();
        runner.tempo(tempo);
        // Half a second is 20 frames of 25 ms.
        let got: Vec<f32> = (0..60)
            .map(|frame| {
                runner.input("In", frame as f32 / 100.0);
                runner.step(0.025);
                runner.output(0, "Out").unwrap()
            })
            .collect();
        near(
            &got[20..],
            &(0..40).map(|f| f as f32 / 100.0).collect::<Vec<_>>(),
        );
        near(&got[..20], &[0.0; 20]);
    }
}

// @req FR-831
#[test]
fn an_envelope_rises_holds_and_falls_each_time_its_switch_turns_on() {
    let definition = one(from_in(StepKind::Envelope, &[], "trigger"), &["Out"]);
    let mut runner = Runner::new(&definition, 1, &[]).unwrap();
    let mut at = |value: f32, seconds: f64| {
        runner.input("In", value);
        runner.step(seconds);
        runner.output(0, "Out").unwrap()
    };
    let got = [
        at(0.0, 0.025),
        at(1.0, 0.025),
        at(1.0, 0.05),
        at(1.0, 0.05),
        at(1.0, 0.2),
        at(1.0, 0.25),
        at(1.0, 0.25),
        at(0.0, 0.1),
        at(1.0, 0.1),
        at(1.0, 0.1),
    ];
    near(&got, &[0.0, 0.0, 0.5, 1.0, 1.0, 0.5, 0.0, 0.0, 0.0, 1.0]);
}

// @req FR-836
#[test]
fn a_setting_that_reads_the_fixture_index_is_offset_by_index_over_count() {
    let built = |name: &str, builtin| EffectInput {
        builtin: Some(builtin),
        ..input(
            name,
            LaneType::Number {
                low: 0.0,
                high: 255.0,
            },
            0.0,
        )
    };
    let offset = read(
        step(1, StepKind::Clock, &[("clock", 1.0)], &[add("Out")]),
        "offset",
        "Fixture",
    );
    let definition = definition(
        "Offset",
        vec![built("Fixture", BuiltIn::Fixture)],
        vec![offset],
        &["Out", "Fixture"],
    );
    let mut runner = Runner::new(&definition, 4, &[]).unwrap();
    runner.step(0.0);
    near(&outputs(&runner, 4), &[0.0, 0.25, 0.5, 0.75]);
    for i in 0..4 {
        assert_eq!(runner.output(i, "Fixture"), Some(i as f32));
    }
}
