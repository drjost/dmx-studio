// A Random step writes the lanes the operator chooses (US-624).

use crate::common;

use common::effects::*;
use dmx_studio::effects::{EffectDefinition, EffectStep, EffectWrite, LaneType, Runner, StepKind};

fn random(writes: &[EffectWrite]) -> EffectStep {
    step(
        1,
        StepKind::Random,
        &[("rate", 1.0), ("clock", 1.0), ("per_fixture", 1.0)],
        writes,
    )
}

/// The outputs `outputs` of each of `n` fixtures, once a second for `seconds`.
fn run(definition: &EffectDefinition, n: usize, seconds: usize) -> Vec<Vec<Vec<f32>>> {
    let mut runner = Runner::new(definition, n, &[]).unwrap();
    (0..seconds)
        .map(|_| {
            runner.step(1.0);
            (0..n)
                .map(|i| {
                    definition
                        .outputs
                        .iter()
                        .map(|o| runner.output(i, &o.name).unwrap())
                        .collect()
                })
                .collect()
        })
        .collect()
}

// @req FR-918, US-624
#[test]
fn each_lane_of_a_random_step_has_its_own_values_at_the_same_moments() {
    let definition = definition(
        "Three",
        vec![],
        vec![step(
            1,
            StepKind::Random,
            &[("rate", 1.0), ("clock", 1.0)],
            &[add("A"), add("B"), add("C")],
        )],
        &["A", "B", "C"],
    );
    // Four runs a second: the values hold within a second and change together.
    let mut runner = Runner::new(&definition, 1, &[]).unwrap();
    let mut seen: Vec<[f32; 3]> = Vec::new();
    for _ in 0..24 {
        runner.step(0.25);
        seen.push(["A", "B", "C"].map(|o| runner.output(0, o).unwrap()));
    }
    for k in 1..24 {
        let changed: Vec<bool> = (0..3).map(|w| seen[k][w] != seen[k - 1][w]).collect();
        assert!(changed.iter().all(|&c| c == changed[0]), "at run {k}");
    }
    for [a, b, c] in seen {
        assert!(a != b && b != c && a != c, "{a} {b} {c}");
    }
}

// @req FR-918, US-624
#[test]
fn several_lanes_differ_per_fixture_and_with_smooth() {
    let mut definition = definition(
        "Two",
        vec![],
        vec![random(&[add("A"), add("B")])],
        &["A", "B"],
    );
    definition.steps[0].settings.insert(
        "smooth".into(),
        dmx_studio::effects::EffectSetting::fixed(1.0),
    );
    let values = run(&definition, 2, 4);
    for frame in values {
        assert_ne!(frame[0][0], frame[0][1]);
        assert_ne!(frame[1][0], frame[1][1]);
        assert_ne!(frame[0][0], frame[1][0]);
    }
}

// @req FR-918, US-624
#[test]
fn the_one_lane_of_a_saved_random_step_keeps_its_values() {
    let one = definition("One", vec![], vec![random(&[add("Random")])], &["Random"]);
    let more = definition(
        "More",
        vec![],
        vec![random(&[add("Random"), add("Random 2")])],
        &["Random"],
    );
    let first: Vec<f32> = run(&one, 2, 4)
        .into_iter()
        .flat_map(|f| f.into_iter().map(|o| o[0]))
        .collect();
    // The values of step 1 and the fixtures 0 and 1 before lanes could be
    // chosen.
    let before = [
        0.059703648,
        0.29052764,
        0.8624326,
        0.58811843,
        0.80247694,
        0.2328462,
        0.6206261,
        0.592616,
    ];
    assert_eq!(first, before);
    let with_more: Vec<f32> = run(&more, 2, 4)
        .into_iter()
        .flat_map(|f| f.into_iter().map(|o| o[0]))
        .collect();
    assert_eq!(with_more, before);
}

// @req FR-918, US-624
#[test]
fn an_existing_lane_is_overwritten_from_the_step_onward_in_its_range() {
    let level = LaneType::Number {
        low: 10.0,
        high: 20.0,
    };
    let definition = definition(
        "Over",
        vec![
            input("In", LaneType::Dmx8, 7.0),
            input("Level", level, 0.0),
            input("On", LaneType::Switch, 0.0),
        ],
        vec![
            // Reads In before it is overwritten.
            read(
                step(2, StepKind::Value, &[], &[add("Before")]),
                "value",
                "In",
            ),
            random(&[change("In"), change("Level"), change("On"), add("New")]),
        ],
        &["Before", "In", "Level", "On", "New"],
    );
    let mut ons = Vec::new();
    for frame in run(&definition, 1, 16) {
        let [before, random_in, level, on, new] = frame[0][..] else {
            panic!("five outputs");
        };
        assert!((before - 7.0).abs() < 0.01, "{before}");
        assert!(random_in != 7.0 && (0.0..=255.0).contains(&random_in));
        assert!((10.0..=20.0).contains(&level), "{level}");
        assert!(on == 0.0 || on == 1.0, "{on}");
        assert!((0.0..=1.0).contains(&new));
        ons.push(on);
    }
    assert!(ons.contains(&0.0) && ons.contains(&1.0));
}

// @req FR-918, FR-822, US-624
#[test]
fn a_random_step_writes_at_most_eight_lanes_and_each_once() {
    let lanes = |n: usize| {
        let writes: Vec<EffectWrite> = (0..n).map(|k| add(&format!("R{k}"))).collect();
        definition("Many", vec![], vec![random(&writes)], &[])
    };
    assert_eq!(lanes(8).check(), Ok(()));
    let error = lanes(9).check().unwrap_err();
    assert!(error.0.contains("at most 8 lanes"), "{error}");
    assert!(lanes(0).check().is_err());
    let twice = definition(
        "Twice",
        vec![input("In", LaneType::UNIT, 0.0)],
        vec![random(&[change("In"), change("In")])],
        &[],
    );
    assert!(twice.check().unwrap_err().0.contains("twice"));
}
