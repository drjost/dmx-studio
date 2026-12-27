// The numbers of the fixtures of an instance: its order, the Direction, Each
// target on its own, and the per-fixture lanes on group channels (US-627,
// US-628).

use crate::common;

use std::time::Instant;

use common::effects::*;
use common::fixture_type;
use dmx_studio::effects::{
    BuiltIn, EffectDefinition, EffectDirection, EffectInput, EffectInstance, EffectTarget,
    LaneType, StepKind,
};
use dmx_studio::engine::{Attribute, Engine, FixtureId, Percent};

/// Washes "W1" to "W4" (intensity) at 1 to 4 and the single "PAR" at 5; the
/// group "Wash", and the group "Back" with the pars "B1" and "B2" at 6 and 7.
struct Rig {
    engine: Engine,
    wash: Vec<FixtureId>,
    par: FixtureId,
    back: Vec<FixtureId>,
}

/// A built-in input, published by an output of its name.
fn builtin(name: &str, which: BuiltIn, high: f32) -> EffectInput {
    EffectInput {
        builtin: Some(which),
        ..input(name, LaneType::Number { low: 0.0, high }, 0.0)
    }
}

/// The value DMX 200 on the output "Intensity".
fn level() -> EffectDefinition {
    definition(
        "Level",
        vec![input("Intensity", LaneType::Dmx8, 200.0)],
        Vec::new(),
        &["Intensity"],
    )
}

fn fan(settings: &[(&str, f32)]) -> EffectDefinition {
    definition(
        "Fan",
        Vec::new(),
        vec![step(1, StepKind::Spread, settings, &[add("Intensity")])],
        &["Intensity"],
    )
}

fn rig() -> Rig {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity]);
    let mut add = |name: &str, address| {
        engine
            .add_fixture(name, &par, "Standard", 1, address)
            .unwrap()
    };
    let wash: Vec<FixtureId> = (1..5).map(|i| add(&format!("W{i}"), i)).collect();
    let par = add("PAR", 5);
    let back = vec![add("B1", 6), add("B2", 7)];
    engine.save_group("Wash", &wash).unwrap();
    engine.save_group("Back", &back).unwrap();
    for d in [level(), fan(&[])] {
        engine.set_effect_definition(d).unwrap();
    }
    Rig {
        engine,
        wash,
        par,
        back,
    }
}

fn run(engine: &mut Engine, definition: &str, targets: Vec<EffectTarget>, now: Instant) {
    let instance = EffectInstance {
        name: "A".into(),
        definition: definition.into(),
        targets,
        ..EffectInstance::default()
    };
    engine.set_effect_instance(instance).unwrap();
    engine.start_effect("A", now).unwrap();
}

fn bytes<const N: usize>(engine: &Engine, now: Instant) -> [u8; N] {
    let frame = engine.frame_at(now);
    std::array::from_fn(|i| frame.universe(1)[i])
}

fn point(engine: &mut Engine, direction: EffectDirection) {
    engine.set_effect_direction("A", direction).unwrap();
}

use EffectDirection::{CentreOut, LeftToRight, Mirror, RightToLeft, SameForAll};

// @req FR-968, FR-971, FR-977
#[test]
fn direction_numbers_the_fixtures_of_the_order() {
    let now = Instant::now();
    let mut r = rig();
    let targets = vec![group("Wash"), single(r.par)];
    run(&mut r.engine, "Fan", targets, now);
    for (direction, want) in [
        (LeftToRight, [0, 51, 102, 153, 204]),
        (RightToLeft, [204, 153, 102, 51, 0]),
        (Mirror, [0, 85, 170, 85, 0]),
        (CentreOut, [170, 85, 0, 85, 170]),
        (SameForAll, [0; 5]),
    ] {
        point(&mut r.engine, direction);
        assert_eq!(bytes(&r.engine, now), want, "{direction:?}");
    }
    point(&mut r.engine, LeftToRight);
    // The order of the instance is the one that counts.
    r.engine.move_effect_fixture("A", r.par, 0).unwrap();
    assert_eq!(bytes(&r.engine, now), [51, 102, 153, 204, 0]);
}

// @req FR-971, FR-977
#[test]
fn wings_repeat_within_the_numbers_of_the_direction() {
    let now = Instant::now();
    let mut r = rig();
    r.engine
        .set_effect_definition(fan(&[("wings", 2.0), ("amount", 0.4)]))
        .unwrap();
    let targets = vec![group("Wash"), single(r.par)];
    run(&mut r.engine, "Fan", targets, now);
    point(&mut r.engine, Mirror);
    assert_eq!(bytes(&r.engine, now), [0, 51, 0, 51, 0]);
}

// @req FR-968, FR-970, FR-978, FR-979
#[test]
fn fixture_count_position_and_pattern_count_in_the_order() {
    let now = Instant::now();
    let mut r = rig();
    for (name, which, high) in [
        ("Position", BuiltIn::Position, 1.0),
        ("Fixture", BuiltIn::Fixture, 5.0),
        ("Count", BuiltIn::Count, 10.0),
    ] {
        r.engine
            .set_effect_definition(definition(
                name,
                vec![builtin(name, which, high)],
                Vec::new(),
                &[name],
            ))
            .unwrap();
    }
    r.engine
        .set_effect_definition(definition(
            "Odd",
            Vec::new(),
            vec![step(1, StepKind::Pattern, &[], &[add("Intensity")])],
            &["Intensity"],
        ))
        .unwrap();
    let targets = vec![group("Wash"), single(r.par)];
    let drive = |r: &mut Rig, definition: &str| {
        run(&mut r.engine, definition, targets.clone(), now);
        if definition != "Odd" {
            r.engine
                .set_effect_channels(
                    "A",
                    definition,
                    None,
                    Some(vec![attribute(Attribute::Intensity)]),
                )
                .unwrap();
        }
        point(&mut r.engine, RightToLeft);
    };
    drive(&mut r, "Position");
    assert_eq!(bytes(&r.engine, now), [255, 191, 128, 64, 0]);
    point(&mut r.engine, Mirror);
    assert_eq!(bytes(&r.engine, now), [0, 128, 255, 128, 0]);
    drive(&mut r, "Fixture");
    assert_eq!(bytes(&r.engine, now), [204, 153, 102, 51, 0]);
    drive(&mut r, "Count");
    point(&mut r.engine, Mirror);
    assert_eq!(bytes(&r.engine, now), [77; 5]);
    drive(&mut r, "Odd");
    assert_eq!(bytes(&r.engine, now), [255, 0, 255, 0, 255]);
    point(&mut r.engine, SameForAll);
    assert_eq!(bytes(&r.engine, now), [255; 5]);
}

// @req FR-970, FR-997
#[test]
fn one_fixture_and_same_for_all_have_position_zero() {
    let now = Instant::now();
    let mut r = rig();
    r.engine
        .set_effect_definition(definition(
            "Position",
            vec![builtin("Intensity", BuiltIn::Position, 1.0)],
            Vec::new(),
            &["Intensity"],
        ))
        .unwrap();
    let targets = vec![single(r.par)];
    run(&mut r.engine, "Position", targets, now);
    assert_eq!(bytes::<5>(&r.engine, now)[4], 0);
    r.engine
        .set_effect_target("A", group("Wash"), true)
        .unwrap();
    assert_eq!(bytes::<1>(&r.engine, now), [64]);
    point(&mut r.engine, SameForAll);
    assert_eq!(bytes(&r.engine, now), [0; 5]);
}

// @req FR-997
#[test]
fn same_for_all_gives_a_random_step_per_fixture_one_value() {
    let now = Instant::now();
    let mut r = rig();
    r.engine
        .set_effect_definition(definition(
            "Sparks",
            Vec::new(),
            vec![step(1, StepKind::Random, &[], &[add("Intensity")])],
            &["Intensity"],
        ))
        .unwrap();
    let targets = vec![group("Wash"), single(r.par)];
    run(&mut r.engine, "Sparks", targets, now);
    let apart: [u8; 5] = bytes(&r.engine, now);
    assert!(apart.iter().any(|&v| v != apart[0]), "{apart:?}");
    point(&mut r.engine, SameForAll);
    let same: [u8; 5] = bytes(&r.engine, now);
    assert_eq!(same, [apart[0]; 5]);
}

// @req FR-974
#[test]
fn each_target_on_its_own_counts_every_group_and_the_singles_from_the_first() {
    let now = Instant::now();
    let mut r = rig();
    let targets = vec![group("Wash"), single(r.par), group("Back")];
    run(&mut r.engine, "Fan", targets, now);
    // A single fixture in the middle of a group does not break its count.
    r.engine.move_effect_fixture("A", r.par, 2).unwrap();
    r.engine.set_effect_each_target("A", true).unwrap();
    assert_eq!(bytes(&r.engine, now), [0, 64, 128, 191, 0, 0, 128]);
    point(&mut r.engine, RightToLeft);
    assert_eq!(bytes(&r.engine, now), [191, 128, 64, 0, 0, 128, 0]);
    r.engine.set_effect_each_target("A", false).unwrap();
    point(&mut r.engine, LeftToRight);
    assert_eq!(bytes(&r.engine, now), [0, 36, 109, 146, 73, 182, 219]);
    assert_eq!(r.wash.len() + r.back.len(), 6);
}

// @req FR-972, FR-973
#[test]
fn a_definition_is_phased_only_when_an_output_can_differ_between_fixtures() {
    let mut r = rig();
    let dmx = |name: &str| input(name, LaneType::Dmx8, 10.0);
    let math = |id, lane: &str, out: &str| {
        read(
            step(id, StepKind::Math, &[("operation", 0.0)], &[add(out)]),
            "a",
            lane,
        )
    };
    let script = |text: &str| step(1, StepKind::Script, &[], &[formula(change("Level"), text)]);
    let cases = [
        // Per fixture through a chain of steps; the other output is not.
        (
            definition(
                "Chain",
                vec![builtin("Fixture", BuiltIn::Fixture, 255.0), dmx("Level")],
                vec![math(1, "Fixture", "X"), math(2, "X", "Y")],
                &["Y", "Level"],
            ),
            vec!["Y"],
        ),
        (
            definition(
                "Pattern",
                Vec::new(),
                vec![step(1, StepKind::Pattern, &[], &[add("On")])],
                &["On"],
            ),
            vec!["On"],
        ),
        (
            definition(
                "Together",
                Vec::new(),
                vec![step(
                    1,
                    StepKind::Random,
                    &[("per_fixture", 0.0)],
                    &[add("On")],
                )],
                &["On"],
            ),
            vec![],
        ),
        (
            definition(
                "Script",
                vec![dmx("Level")],
                vec![script("i / n")],
                &["Level"],
            ),
            vec!["Level"],
        ),
        (
            definition(
                "Wave",
                vec![dmx("Level")],
                vec![script("value")],
                &["Level"],
            ),
            vec![],
        ),
        // A step that replaces the lane ends the difference.
        (
            definition(
                "Replaced",
                vec![dmx("Level")],
                vec![
                    step(1, StepKind::Spread, &[], &[change("Level")]),
                    step(2, StepKind::Value, &[], &[change("Level")]),
                ],
                &["Level"],
            ),
            vec![],
        ),
    ];
    for (definition, want) in cases {
        let name = definition.name.clone();
        r.engine.set_effect_definition(definition).unwrap();
        let found = r.engine.per_fixture_outputs().remove(&name);
        assert_eq!(found.unwrap_or_default(), want, "{name}");
    }
    assert!(!r.engine.per_fixture_outputs().contains_key("Level"));
}

// @req FR-969, FR-972
#[test]
fn a_lane_that_does_not_differ_reaches_all_whatever_the_direction() {
    let now = Instant::now();
    let mut r = rig();
    let targets = vec![group("Wash"), group_channel("Back", "Intensity")];
    run(&mut r.engine, "Level", targets, now);
    for direction in [LeftToRight, Mirror, SameForAll] {
        point(&mut r.engine, direction);
        assert_eq!(
            bytes(&r.engine, now),
            [200, 200, 200, 200, 0, 200, 200],
            "{direction:?}"
        );
    }
    assert!(r.engine.effect_errors().is_empty());
}

// @req FR-975, FR-997
#[test]
fn a_phased_lane_on_a_group_channel_is_an_error_except_with_same_for_all() {
    let now = Instant::now();
    let mut r = rig();
    let targets = vec![group("Wash"), group_channel("Back", "Intensity")];
    run(&mut r.engine, "Fan", targets, now);
    // The channel gets nothing; the rest of the instance runs.
    assert_eq!(bytes(&r.engine, now), [0, 64, 128, 191, 0, 0, 0]);
    let errors = r.engine.effect_errors();
    assert_eq!(errors.len(), 1);
    let error = &errors[0];
    assert_eq!(
        (
            &*error.instance,
            &*error.output,
            &*error.group,
            &*error.channel
        ),
        ("A", "Intensity", "Back", "Intensity")
    );
    assert_eq!(error.message, "Phased lane on a group channel");

    point(&mut r.engine, SameForAll);
    assert!(r.engine.effect_errors().is_empty());
    r.engine
        .set_effect_definition(definition(
            "Fan",
            Vec::new(),
            vec![step(
                1,
                StepKind::Spread,
                &[("phase", 0.4)],
                &[add("Intensity")],
            )],
            &["Intensity"],
        ))
        .unwrap();
    assert_eq!(bytes(&r.engine, now), [102, 102, 102, 102, 0, 102, 102]);
}

// @req FR-976
#[test]
fn a_group_channel_mixes_with_its_fader_and_the_fader_stays() {
    let now = Instant::now();
    let mut r = rig();
    r.engine
        .send_group_channel("Desk", "Back", "Intensity", Percent(20.0), now)
        .unwrap();
    let sent = |engine: &Engine| format!("{:?}", engine.group_channels("Back").unwrap());
    let before = sent(&r.engine);
    let targets = vec![group_channel("Back", "Intensity")];
    run(&mut r.engine, "Level", targets, now);
    // The later change wins by ADR-0060.
    assert_eq!(bytes::<7>(&r.engine, now)[5..], [200, 200]);
    assert_eq!(sent(&r.engine), before);
    r.engine.stop_effect("A").unwrap();
    assert_eq!(bytes::<7>(&r.engine, now)[5..], [51, 51]);
}
