// Instances of definitions as sources of the mix (US-509).

use crate::common;

use std::time::{Duration, Instant};

use common::effects::*;
use common::fixture_type;
use dmx_studio::effects::{
    BuiltIn, EffectConnection, EffectDefinition, EffectInput, EffectInstance, EffectTarget,
    LaneType, StepKind,
};
use dmx_studio::engine::{
    Attribute, ChannelRoute, Engine, FixtureId, FlowQuery, MixRule, Percent, SourceKind,
};
use dmx_studio::layouts::Link;

/// Two fixtures with intensity and red at addresses 1 and 3, in "Front".
fn rig() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity, Attribute::Red]);
    let ids: Vec<FixtureId> = (0..2)
        .map(|i| {
            engine
                .add_fixture(&format!("Par {i}"), &par, "Standard", 1, 1 + 2 * i)
                .unwrap()
        })
        .collect();
    engine.save_group("Front", &ids).unwrap();
    (engine, ids)
}

fn level() -> EffectDefinition {
    definition(
        "Level",
        vec![input("Level", LaneType::Dmx8, 255.0)],
        Vec::new(),
        &["Level"],
    )
}

fn instance(name: &str, definition: &str, attribute: Attribute) -> EffectInstance {
    EffectInstance {
        name: name.into(),
        definition: definition.into(),
        group: "Front".into(),
        outputs: [("Level".into(), EffectTarget::Attribute { attribute })].into(),
        ..EffectInstance::default()
    }
}

fn run(engine: &mut Engine, instance: EffectInstance, now: Instant) {
    let name = instance.name.clone();
    engine.set_effect_instance(instance).unwrap();
    engine.start_effect(&name, now).unwrap();
}

fn connect(mut instance: EffectInstance, connection: EffectConnection) -> EffectInstance {
    instance.inputs.insert("Level".into(), connection);
    instance
}

fn dmx(engine: &Engine, now: Instant, channel: usize) -> u8 {
    engine.frame_at(now).universe(1)[channel - 1]
}

// @req FR-814
#[test]
fn an_instance_needs_a_group_and_known_inputs_and_outputs() {
    let (mut engine, _) = rig();
    engine.set_effect_definition(level()).unwrap();
    let mut wrong = instance("A", "Level", Attribute::Red);
    wrong.group = "Back".into();
    assert!(engine.set_effect_instance(wrong).is_err());
    assert!(
        engine
            .set_effect_instance(instance("A", "Nothing", Attribute::Red))
            .is_err()
    );
    let mut wrong = instance("A", "Level", Attribute::Red);
    wrong
        .inputs
        .insert("Speed".into(), EffectConnection::Fixed { value: 1.0 });
    assert!(engine.set_effect_instance(wrong).is_err());
    let mut wrong = instance("A", "Level", Attribute::Red);
    wrong.outputs.insert(
        "Other".into(),
        EffectTarget::Attribute {
            attribute: Attribute::Red,
        },
    );
    assert!(engine.set_effect_instance(wrong).is_err());
    engine
        .set_effect_instance(instance("A", "Level", Attribute::Red))
        .unwrap();
    assert_eq!(engine.effects().instances.len(), 1);
}

// @req FR-815
#[test]
fn a_running_instance_is_a_source_of_the_channels_it_targets() {
    let now = Instant::now();
    let (mut engine, ids) = rig();
    engine.set_effect_definition(level()).unwrap();
    let fixed = connect(
        instance("Glow", "Level", Attribute::Red),
        EffectConnection::Fixed { value: 100.0 },
    );
    engine.set_effect_instance(fixed).unwrap();
    assert_eq!(dmx(&engine, now, 2), 0, "not running");
    engine.start_effect("Glow", now).unwrap();
    assert_eq!(dmx(&engine, now, 2), 100);
    assert_eq!(dmx(&engine, now, 4), 100);
    assert_eq!(dmx(&engine, now, 1), 0, "only the connected channel");
    assert!(
        engine.programmed_levels()[&ids[0]].is_empty(),
        "an effect is not saved as a level"
    );
    let report = engine.flow(
        &FlowQuery::Fixtures {
            fixtures: vec![ids[0]],
        },
        now,
    );
    let red = &report.fixtures[0].channels[1];
    assert_eq!(red.sources[0].kind, SourceKind::Effect);
    assert_eq!(red.sources[0].name, "Glow");
    assert!(red.sources[0].counts);
    engine.stop_effect("Glow").unwrap();
    assert_eq!(dmx(&engine, now, 2), 0);
}

// @req FR-815
#[test]
fn an_instance_mixes_by_the_fixed_rule_with_the_channel_value() {
    let now = Instant::now();
    let (mut engine, _) = rig();
    engine.set_effect_definition(level()).unwrap();
    let red = Link::Channel {
        universe: 1,
        channel: 2,
    };
    engine.set_channel_value(&red, 80.0, now).unwrap();
    let low = EffectConnection::Fixed { value: 51.0 };
    run(
        &mut engine,
        connect(instance("Red", "Level", Attribute::Red), low.clone()),
        now,
    );
    assert_eq!(dmx(&engine, now, 2), 51, "the latest change wins");
    engine.set_channel_value(&red, 80.0, now).unwrap();
    assert_eq!(dmx(&engine, now, 2), 204, "the channel value changed last");

    // Intensity: the highest wins.
    let first = Link::Channel {
        universe: 1,
        channel: 1,
    };
    engine.set_channel_value(&first, 80.0, now).unwrap();
    run(
        &mut engine,
        connect(instance("Dim", "Level", Attribute::Intensity), low),
        now,
    );
    assert_eq!(dmx(&engine, now, 1), 204);
    assert_eq!(dmx(&engine, now, 3), 51);
    let report = engine.flow(&FlowQuery::Source { name: "Dim".into() }, now);
    assert_eq!(report.fixtures[0].channels[0].rule, MixRule::Highest);
}

// @req FR-814, FR-815
#[test]
fn inputs_follow_a_control_a_group_channel_and_another_instance() {
    let now = Instant::now();
    let (mut engine, _) = rig();
    engine.set_effect_definition(level()).unwrap();
    engine.set_control_level("Fader 1", 20.0);
    run(
        &mut engine,
        connect(
            instance("A", "Level", Attribute::Red),
            EffectConnection::Control {
                control: "Fader 1".into(),
            },
        ),
        now,
    );
    assert_eq!(dmx(&engine, now, 2), 51);
    engine.set_control_level("Fader 1", 40.0);
    assert_eq!(dmx(&engine, now, 2), 102);

    engine
        .send_group_channel("Desk", "Front", "Intensity", Percent(60.0), now)
        .unwrap();
    run(
        &mut engine,
        connect(
            instance("B", "Level", Attribute::Red),
            EffectConnection::GroupChannel {
                group: "Front".into(),
                channel: "Intensity".into(),
            },
        ),
        now,
    );
    assert_eq!(dmx(&engine, now, 2), 153);
    engine.stop_effect("B").unwrap();

    let from_a = EffectConnection::Output {
        instance: "A".into(),
        output: "Level".into(),
    };
    run(
        &mut engine,
        connect(instance("C", "Level", Attribute::Intensity), from_a),
        now,
    );
    assert_eq!(dmx(&engine, now, 1), 153, "the control of B above A");
    engine.set_control_level("Fader 1", 80.0);
    assert_eq!(dmx(&engine, now, 1), 204, "the value of the same frame");

    // A loop is refused and names its instances.
    let back = connect(
        instance("A", "Level", Attribute::Red),
        EffectConnection::Output {
            instance: "C".into(),
            output: "Level".into(),
        },
    );
    let message = engine.set_effect_instance(back).unwrap_err().0;
    assert!(message.contains('A') && message.contains('C'), "{message}");
}

// @req FR-815
#[test]
fn a_group_channel_target_passes_its_processing_and_a_group_keeps_its_instances() {
    let now = Instant::now();
    let (mut engine, _) = rig();
    engine.set_effect_definition(level()).unwrap();
    let mut through = instance("A", "Level", Attribute::Red);
    through.outputs.insert(
        "Level".into(),
        EffectTarget::Channel {
            channel: "Intensity".into(),
        },
    );
    run(&mut engine, through, now);
    assert_eq!(dmx(&engine, now, 1), 255);
    assert_eq!(dmx(&engine, now, 3), 255);
    engine.rename_group("Front", "Back").unwrap();
    assert_eq!(engine.effects().instances[0].group, "Back");
    assert_eq!(dmx(&engine, now, 1), 255);
}

// @req FR-815, FR-832
#[test]
fn the_phase_runs_on_while_the_definition_is_edited() {
    let now = Instant::now();
    let (mut engine, _) = rig();
    let clock = |extra: bool| {
        let mut steps = vec![step(
            7,
            StepKind::Clock,
            &[("cycle", 4.0), ("clock", 1.0)],
            &[add("Level")],
        )];
        if extra {
            steps.insert(0, step(8, StepKind::Value, &[], &[add("Extra")]));
        }
        definition("Ramp", Vec::new(), steps, &["Level"])
    };
    engine.set_effect_definition(clock(false)).unwrap();
    run(&mut engine, instance("R", "Ramp", Attribute::Red), now);
    let second = Duration::from_secs(1);
    assert_eq!(dmx(&engine, now + second, 2), 64);
    engine.set_effect_definition(clock(true)).unwrap();
    assert_eq!(dmx(&engine, now + second * 2, 2), 128);
}

// @req FR-822
#[test]
fn a_33rd_running_instance_is_refused_with_the_limit() {
    let now = Instant::now();
    let (mut engine, _) = rig();
    engine.set_effect_definition(level()).unwrap();
    for i in 0..32 {
        run(
            &mut engine,
            instance(&format!("I{i}"), "Level", Attribute::Red),
            now,
        );
    }
    engine
        .set_effect_instance(instance("Over", "Level", Attribute::Red))
        .unwrap();
    let message = engine.start_effect("Over", now).unwrap_err().0;
    assert!(message.contains("32"), "{message}");
    engine.start_effect("I0", now).unwrap();
    engine.stop_effect("I0").unwrap();
    engine.start_effect("Over", now).unwrap();
}

// @req FR-800, FR-808
#[test]
fn definitions_are_copied_renamed_and_deleted_and_lanes_removed_after_confirmation() {
    let (mut engine, _) = rig();
    engine.create_effect_definition("Flash").unwrap();
    assert!(engine.create_effect_definition("Flash").is_err());
    engine.copy_effect_definition("Flash", "Copy").unwrap();
    engine.rename_effect_definition("Copy", "Other").unwrap();
    let names: Vec<_> = engine
        .effects()
        .definitions
        .iter()
        .map(|d| d.name.clone())
        .collect();
    assert_eq!(names, ["Flash", "Other"]);
    let mut on = instance("A", "Other", Attribute::Red);
    on.outputs = [(
        "Value".into(),
        EffectTarget::Attribute {
            attribute: Attribute::Red,
        },
    )]
    .into();
    engine.set_effect_instance(on).unwrap();
    let message = engine
        .delete_effect_definition("Other", false)
        .unwrap_err()
        .0;
    assert!(message.contains('A'), "{message}");
    engine.delete_effect_definition("Other", true).unwrap();
    assert!(engine.effects().instances.is_empty());
    let message = engine
        .remove_effect_lane("Flash", "Value", false)
        .unwrap_err()
        .0;
    assert!(message.contains("output Value"), "{message}");
    engine.remove_effect_lane("Flash", "Value", true).unwrap();
    assert!(engine.effects().definitions[0].has_unset());
}

// @req FR-814
#[test]
fn an_instance_loses_the_connections_of_inputs_and_outputs_that_are_gone() {
    let (mut engine, _) = rig();
    engine.set_effect_definition(level()).unwrap();
    let on = connect(
        instance("A", "Level", Attribute::Red),
        EffectConnection::Fixed { value: 1.0 },
    );
    engine.set_effect_instance(on).unwrap();
    engine
        .set_effect_definition(definition("Level", Vec::new(), Vec::new(), &[]))
        .unwrap();
    let kept = engine.effects().instances[0].clone();
    assert!(kept.inputs.is_empty() && kept.outputs.is_empty());
    engine.set_effect_instance(kept).unwrap();
}

// @req FR-815, FR-822
#[test]
fn a_stateful_step_advances_once_per_frame_however_often_the_frame_is_read() {
    let now = Instant::now();
    let (mut engine, ids) = rig();
    let clock = definition(
        "Ramp",
        Vec::new(),
        vec![step(
            7,
            StepKind::Clock,
            &[("cycle", 4.0), ("clock", 1.0)],
            &[add("Level")],
        )],
        &["Level"],
    );
    engine.set_effect_definition(clock).unwrap();
    run(&mut engine, instance("R", "Ramp", Attribute::Red), now);
    let frame = now + Duration::from_secs(1);
    assert_eq!(dmx(&engine, frame, 2), 64);
    let runs = engine.effect_runs();
    let query = FlowQuery::Fixtures {
        fixtures: vec![ids[0]],
    };
    let channels = engine.channels(1, frame);
    let flow = engine.flow(&query, frame);
    assert_eq!(engine.effect_runs(), runs, "the frame was run once");
    assert_eq!(channels.output[1], 64);
    assert_eq!(flow.fixtures[0].channels[1].dmx, vec![64]);
    dmx(&engine, frame + Duration::from_millis(25), 2);
    assert_eq!(engine.effect_runs(), runs + 1);
}

// @req FR-808
#[test]
fn after_a_lane_is_removed_the_fixed_value_counts_and_its_output_drives_nothing() {
    let now = Instant::now();
    let (mut engine, _) = rig();
    let mut value = step(1, StepKind::Value, &[("value", 0.2)], &[add("Out")]);
    value = read(value, "value", "Size");
    let definition = definition(
        "Sized",
        vec![input("Size", LaneType::Dmx8, 255.0)],
        vec![value],
        &["Out", "Size"],
    );
    engine.set_effect_definition(definition).unwrap();
    let mut on = instance("A", "Sized", Attribute::Red);
    let to = |attribute| EffectTarget::Attribute { attribute };
    on.outputs = [
        ("Out".into(), to(Attribute::Red)),
        ("Size".into(), to(Attribute::Intensity)),
    ]
    .into();
    run(&mut engine, on, now);
    assert_eq!((dmx(&engine, now, 1), dmx(&engine, now, 2)), (255, 255));
    engine.remove_effect_lane("Sized", "Size", true).unwrap();
    assert_eq!(dmx(&engine, now, 2), 51, "the fixed value of the setting");
    assert_eq!(dmx(&engine, now, 1), 0, "the removed output");
}

// @req FR-814, FR-833
#[test]
fn lane_names_match_without_regard_to_case_in_formulas_and_connections() {
    let now = Instant::now();
    let (mut engine, _) = rig();
    let definition = definition(
        "Product",
        vec![
            input("Phase", LaneType::Dmx8, 255.0),
            input("Size", LaneType::Dmx8, 51.0),
        ],
        vec![step(
            1,
            StepKind::Script,
            &[],
            &[formula(add("Level"), "phase * size")],
        )],
        &["Level"],
    );
    engine.set_effect_definition(definition).unwrap();
    let mut on = instance("A", "Product", Attribute::Red);
    on.inputs
        .insert("size".into(), EffectConnection::Fixed { value: 102.0 });
    on.outputs = [(
        "level".into(),
        EffectTarget::Attribute {
            attribute: Attribute::Red,
        },
    )]
    .into();
    run(&mut engine, on, now);
    assert_eq!(dmx(&engine, now, 2), 102);
    let kept = &engine.effects().instances[0];
    assert!(kept.inputs.contains_key("Size") && kept.outputs.contains_key("Level"));
    let twice = common::effects::definition(
        "Twice",
        vec![
            input("Size", LaneType::Dmx8, 0.0),
            input("size", LaneType::Dmx8, 0.0),
        ],
        Vec::new(),
        &[],
    );
    assert!(engine.set_effect_definition(twice).is_err());
}

/// The own group channel "Warm" of "Front", routed to the red of both.
fn warm(engine: &mut Engine, ids: &[FixtureId]) {
    engine.create_group_channel("Front", "Warm").unwrap();
    for &fixture in ids {
        let route = ChannelRoute {
            fixture,
            attribute: Some(Attribute::Red),
            scale: 100.0,
            invert: false,
        };
        engine.set_channel_route("Front", "Warm", route).unwrap();
    }
}

// @req FR-354, FR-815
#[test]
fn an_output_still_drives_an_own_channel_after_it_is_renamed() {
    let now = Instant::now();
    let (mut engine, ids) = rig();
    warm(&mut engine, &ids);
    engine.set_effect_definition(level()).unwrap();
    let mut through = instance("A", "Level", Attribute::Red);
    let target = |channel: &str| EffectTarget::Channel {
        channel: channel.into(),
    };
    through.outputs.insert("Level".into(), target("Warm"));
    run(&mut engine, through, now);
    assert_eq!(dmx(&engine, now, 2), 255);

    engine
        .rename_group_channel("Front", "Warm", "Amber")
        .unwrap();

    assert_eq!(
        engine.effects().instances[0].outputs["Level"],
        target("Amber")
    );
    assert_eq!(dmx(&engine, now, 2), 255);
    assert_eq!(dmx(&engine, now, 4), 255);
}

// @req FR-354, FR-815, FR-816
#[test]
fn an_output_after_the_mix_still_drives_a_renamed_own_channel() {
    let now = Instant::now();
    let (mut engine, ids) = rig();
    warm(&mut engine, &ids);
    let before = EffectInput {
        builtin: Some(BuiltIn::Before),
        ..input("Before", LaneType::Dmx8, 0.0)
    };
    let definition = definition(
        "After",
        vec![before, input("Level", LaneType::Dmx8, 255.0)],
        Vec::new(),
        &["Level"],
    );
    engine.set_effect_definition(definition).unwrap();
    let mut through = instance("A", "After", Attribute::Red);
    through.outputs.insert(
        "Level".into(),
        EffectTarget::Channel {
            channel: "Warm".into(),
        },
    );
    run(&mut engine, through, now);
    assert_eq!(dmx(&engine, now, 2), 255);

    engine
        .rename_group_channel("Front", "Warm", "Amber")
        .unwrap();

    assert_eq!(dmx(&engine, now, 2), 255);
}

// @req FR-354, FR-814
#[test]
fn an_input_still_reads_an_own_channel_after_it_is_renamed() {
    let now = Instant::now();
    let (mut engine, ids) = rig();
    warm(&mut engine, &ids);
    engine.set_effect_definition(level()).unwrap();
    engine
        .send_group_channel("Desk", "Front", "Warm", Percent(60.0), now)
        .unwrap();
    let source = |channel: &str| EffectConnection::GroupChannel {
        group: "Front".into(),
        channel: channel.into(),
    };
    run(
        &mut engine,
        connect(instance("A", "Level", Attribute::Intensity), source("Warm")),
        now,
    );
    assert_eq!(dmx(&engine, now, 1), 153);

    engine
        .rename_group_channel("Front", "Warm", "Amber")
        .unwrap();

    assert_eq!(
        engine.effects().instances[0].inputs["Level"],
        source("Amber")
    );
    assert_eq!(dmx(&engine, now, 1), 153);
    engine
        .send_group_channel("Desk", "Front", "Amber", Percent(20.0), now)
        .unwrap();
    assert_eq!(dmx(&engine, now, 1), 51);
}
