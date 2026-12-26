// Instances that read the value before them, feed one another, spread along
// the stage and are stopped together (US-506, US-509, US-510).

use crate::common;

use std::time::{Duration, Instant};

use common::effects::*;
use common::fixture_type;
use dmx_studio::effects::{
    BuiltIn, EffectConnection, EffectDefinition, EffectInput, EffectInstance, EffectTarget,
    LaneType, StepKind,
};
use dmx_studio::engine::{Attribute, Engine, FixtureId};
use dmx_studio::stageplan::Placement;

/// `count` fixtures with intensity and red at addresses 1, 3, ..., in "Front".
fn rig(count: u16) -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity, Attribute::Red]);
    let ids: Vec<FixtureId> = (0..count)
        .map(|i| {
            engine
                .add_fixture(&format!("Par {i}"), &par, "Standard", 1, 1 + 2 * i)
                .unwrap()
        })
        .collect();
    engine.save_group("Front", &ids).unwrap();
    (engine, ids)
}

/// Passes its input, which is `value` while nothing is connected.
fn level(value: f32) -> EffectDefinition {
    definition(
        &format!("Level {value}"),
        vec![input("Level", LaneType::Dmx8, value)],
        Vec::new(),
        &["Level"],
    )
}

/// Half of the value before it.
fn half() -> EffectDefinition {
    let before = EffectInput {
        builtin: Some(BuiltIn::Before),
        ..input("Before", LaneType::Dmx8, 0.0)
    };
    let times = read(
        step(
            1,
            StepKind::Math,
            &[("b", 0.5), ("operation", 2.0)],
            &[add("Level")],
        ),
        "a",
        "Before",
    );
    definition("Half", vec![before], vec![times], &["Level"])
}

fn instance(name: &str, definition: &str, attributes: &[(&str, Attribute)]) -> EffectInstance {
    EffectInstance {
        name: name.into(),
        definition: definition.into(),
        group: "Front".into(),
        outputs: attributes
            .iter()
            .map(|&(output, attribute)| (output.into(), EffectTarget::Attribute { attribute }))
            .collect(),
        ..EffectInstance::default()
    }
}

fn run(engine: &mut Engine, instance: EffectInstance, now: Instant) {
    let name = instance.name.clone();
    engine.set_effect_instance(instance).unwrap();
    engine.start_effect(&name, now).unwrap();
}

fn feed(mut instance: EffectInstance, from: &str) -> EffectInstance {
    let connection = EffectConnection::Output {
        instance: from.into(),
        output: "Level".into(),
    };
    instance.inputs.insert("Level".into(), connection);
    instance
}

fn dmx(engine: &Engine, now: Instant, channel: usize) -> u8 {
    engine.frame_at(now).universe(1)[channel - 1]
}

// @req FR-816
#[test]
fn an_instance_that_reads_the_value_before_it_replaces_the_mixed_value() {
    let now = Instant::now();
    let (mut engine, _) = rig(2);
    engine.set_effect_definition(half()).unwrap();
    engine.set_effect_definition(level(200.0)).unwrap();
    // Started before the source: it still acts after the mix.
    run(
        &mut engine,
        instance("Dim", "Half", &[("Level", Attribute::Red)]),
        now,
    );
    assert_eq!(dmx(&engine, now, 2), 0, "half of the value nothing drives");
    run(
        &mut engine,
        instance("A", "Level 200", &[("Level", Attribute::Red)]),
        now,
    );
    assert_eq!((dmx(&engine, now, 2), dmx(&engine, now, 4)), (100, 100));
    assert_eq!(dmx(&engine, now, 1), 0, "a channel it does not target");
    engine.stop_effect("Dim").unwrap();
    assert_eq!(dmx(&engine, now, 2), 200);
}

// @req FR-816
#[test]
fn each_channel_an_instance_targets_gives_it_its_own_value_before() {
    let now = Instant::now();
    let (mut engine, _) = rig(1);
    let mut both = half();
    both.outputs = vec![publish("Level"), {
        let mut second = publish("Level");
        second.name = "Second".into();
        second
    }];
    engine.set_effect_definition(both).unwrap();
    engine.set_effect_definition(level(200.0)).unwrap();
    engine.set_effect_definition(level(100.0)).unwrap();
    run(
        &mut engine,
        instance("A", "Level 200", &[("Level", Attribute::Red)]),
        now,
    );
    run(
        &mut engine,
        instance("B", "Level 100", &[("Level", Attribute::Intensity)]),
        now,
    );
    let outputs = [("Level", Attribute::Red), ("Second", Attribute::Intensity)];
    run(&mut engine, instance("Dim", "Half", &outputs), now);
    assert_eq!((dmx(&engine, now, 1), dmx(&engine, now, 2)), (50, 100));
}

// @req FR-817
#[test]
fn an_output_feeds_another_instance_in_the_same_frame_and_loops_are_refused() {
    let now = Instant::now();
    let (mut engine, _) = rig(1);
    engine.set_effect_definition(level(0.0)).unwrap();
    engine.set_effect_definition(half()).unwrap();
    // The reader starts before what feeds it.
    let reader = instance("B", "Level 0", &[("Level", Attribute::Red)]);
    engine
        .set_effect_instance(instance("A", "Level 0", &[]))
        .unwrap();
    run(&mut engine, feed(reader, "A"), now);
    let mut source = instance("A", "Level 0", &[]);
    source
        .inputs
        .insert("Level".into(), EffectConnection::Fixed { value: 90.0 });
    run(&mut engine, source.clone(), now);
    assert_eq!(dmx(&engine, now, 2), 90);

    let refused = engine.set_effect_instance(feed(source, "B")).unwrap_err().0;
    assert!(refused.contains("loop"), "{refused}");
    assert!(refused.contains('A') && refused.contains('B'), "{refused}");

    // A source cannot read what only exists after the mix.
    engine
        .set_effect_instance(instance("Dim", "Half", &[]))
        .unwrap();
    let late = feed(instance("C", "Level 0", &[]), "Dim");
    let refused = engine.set_effect_instance(late).unwrap_err().0;
    assert!(refused.contains("after the mix"), "{refused}");
}

// @req FR-830
#[test]
fn spread_follows_the_places_on_the_stage_and_the_patch() {
    let now = Instant::now();
    let (mut engine, ids) = rig(3);
    // Left to right: 2, 0, 1. Front to back: 1, 2, 0.
    for (id, x, y) in [(ids[0], 0.5, 0.1), (ids[1], 0.9, 0.9), (ids[2], 0.1, 0.5)] {
        engine
            .set_placement(Placement { fixture: id, x, y })
            .unwrap();
    }
    // The group order differs from the patch order.
    engine
        .save_group("Mixed", &[ids[1], ids[0], ids[2]])
        .unwrap();
    for (along, want) in [
        (0.0, [85, 170, 0]),
        (1.0, [170, 0, 85]),
        (2.0, [0, 85, 170]),
    ] {
        let spread = step(1, StepKind::Spread, &[("along", along)], &[add("Level")]);
        let definition = definition("Fan", Vec::new(), vec![spread], &["Level"]);
        engine.set_effect_definition(definition).unwrap();
        let mut fan = instance("F", "Fan", &[("Level", Attribute::Red)]);
        fan.group = "Mixed".into();
        run(&mut engine, fan, now);
        let got = [2, 4, 6]
            .map(|channel| dmx(&engine, now + Duration::from_millis(along as u64), channel));
        assert_eq!(got, want, "along {along}");
        engine.remove_effect_instance("F").unwrap();
    }
}

// @req FR-835
#[test]
fn stop_all_effects_stops_every_instance_however_it_was_started() {
    let now = Instant::now();
    let (mut engine, _) = rig(1);
    engine.set_show_tempo(120.0, false, now);
    engine.set_effect_definition(level(200.0)).unwrap();
    for name in ["A", "B", "Later"] {
        engine
            .set_effect_instance(instance(name, "Level 200", &[("Level", Attribute::Red)]))
            .unwrap();
    }
    engine.start_effect("A", now).unwrap();
    // A Live button starts on the beat.
    engine.launch_effect("B", now).unwrap();
    let soon = now + Duration::from_secs(3);
    engine.tick(soon);
    engine
        .launch_effect("Later", soon + Duration::from_millis(100))
        .unwrap();
    assert!(engine.running_effects().len() >= 2);
    engine.stop_all_effects();
    engine.tick(soon + Duration::from_secs(5));
    assert!(engine.running_effects().is_empty());
    assert!(engine.queued_effects().is_empty());
    assert_eq!(dmx(&engine, soon + Duration::from_secs(5), 2), 0);
}
