// The definition model: names, lanes, limits, ranges and lane removal.

use crate::common;

use common::effects::*;
use dmx_studio::effects::{
    EffectDefinition, EffectOutput, LaneType, LaneUse, Runner, SettingRange, StepKind, TimeUnit,
    convert,
};

fn number(low: f32, high: f32) -> LaneType {
    LaneType::Number { low, high }
}

// @req FR-800, FR-802
#[test]
fn a_new_definition_passes_its_dmx_8_input_through() {
    let definition = EffectDefinition::new("Flash");
    definition.check().unwrap();
    assert_eq!(definition.name, "Flash");
    assert_eq!(definition.inputs, vec![input("Value", LaneType::Dmx8, 0.0)]);
    assert!(definition.steps.is_empty());
    assert_eq!(definition.outputs, vec![publish("Value")]);
    let mut runner = Runner::new(&definition, 1, &[]).unwrap();
    runner.input("Value", 200.0);
    runner.step(0.025);
    assert_eq!(runner.output(0, "Value"), Some(200.0));
}

// @req FR-801
#[test]
fn inputs_have_distinct_names_and_a_type() {
    let mut definition = EffectDefinition::new("A");
    definition
        .inputs
        .push(input("Speed", number(0.0, 4.0), 1.0));
    definition.inputs.push(input(
        "Hold",
        LaneType::Time {
            unit: TimeUnit::Beats,
        },
        1.0,
    ));
    definition.inputs.push(input("On", LaneType::Switch, 0.0));
    definition.inputs.push(input("Fine", LaneType::Dmx16, 0.0));
    definition.check().unwrap();
    definition.inputs.push(input("Speed", LaneType::Dmx8, 0.0));
    assert!(definition.check().unwrap_err().0.contains("Speed"));
    definition.inputs.pop();
    // A lane name that is a word of the formulas is refused (ADR-0111).
    definition.inputs.push(input("beat", LaneType::Dmx8, 0.0));
    assert!(definition.check().is_err());
    definition.inputs.pop();
    definition.inputs.push(input("Bad", number(1.0, 1.0), 0.0));
    assert!(definition.check().is_err());
}

// @req FR-803, FR-804
#[test]
fn a_step_adds_lanes_and_passes_the_rest() {
    let definition = definition(
        "Move",
        vec![input("Size", LaneType::Dmx8, 255.0)],
        vec![
            step(1, StepKind::Clock, &[("cycle", 4.0)], &[add("Phase")]),
            read(
                step(2, StepKind::Shape, &[], &[add("Pan"), add("Tilt")]),
                "phase",
                "Phase",
            ),
        ],
        &["Pan", "Size"],
    );
    definition.check().unwrap();
    let names = |place| {
        definition
            .lanes_at(place)
            .into_iter()
            .map(|l| l.0)
            .collect::<Vec<_>>()
    };
    assert_eq!(names(0), ["Size"]);
    assert_eq!(names(1), ["Size", "Phase"]);
    assert_eq!(names(2), ["Size", "Phase", "Pan", "Tilt"]);
    assert_eq!(definition.lanes_at(2)[2].1, LaneType::Dmx16);
    // A step cannot read a lane that only a later step adds.
    let mut wrong = definition.clone();
    wrong.steps[0] = read(wrong.steps[0].clone(), "offset", "Pan");
    assert!(wrong.check().is_err());
    let mut runner = Runner::new(&definition, 1, &[]).unwrap();
    runner.step(1.0);
    assert_eq!(runner.lane(0, "Size"), Some(255.0));
    assert!((runner.lane(0, "Phase").unwrap() - 0.5).abs() < 0.001);
}

// @req FR-805, FR-806
#[test]
fn a_setting_reads_a_lane_scaled_to_its_range_and_keeps_its_fixed_value() {
    let range = SettingRange::Number(0.0, 4.0);
    assert!((convert(255.0, LaneType::Dmx8, range) - 4.0).abs() < 1e-4);
    assert!((convert(128.0, LaneType::Dmx8, range) - 2.0).abs() < 0.01);
    assert!((convert(65535.0, LaneType::Dmx16, range) - 4.0).abs() < 1e-4);
    assert!((convert(15.0, number(10.0, 20.0), range) - 2.0).abs() < 1e-4);
    assert_eq!(convert(1.0, LaneType::Switch, range), 4.0);
    assert_eq!(convert(0.0, LaneType::Switch, range), 0.0);
    assert_eq!(convert(128.0, LaneType::Dmx8, SettingRange::Switch), 1.0);
    assert_eq!(convert(127.0, LaneType::Dmx8, SettingRange::Switch), 0.0);
    let time = LaneType::Time {
        unit: TimeUnit::Seconds,
    };
    assert_eq!(convert(2.5, time, SettingRange::Time(0.0, 60.0)), 2.5);

    let mut definition = definition(
        "Level",
        vec![input("Level", LaneType::Dmx8, 255.0)],
        vec![step(1, StepKind::Value, &[("value", 0.4)], &[add("Out")])],
        &["Out"],
    );
    let out = |definition: &EffectDefinition| {
        let mut runner = Runner::new(definition, 1, &[]).unwrap();
        runner.step(0.025);
        runner.output(0, "Out").unwrap()
    };
    assert_eq!(out(&definition), 0.4 * 255.0);
    definition.steps[0] = read(definition.steps[0].clone(), "value", "Level");
    assert_eq!(out(&definition), 255.0);
    definition.steps[0].settings.get_mut("value").unwrap().lane = None;
    assert_eq!(out(&definition), 0.4 * 255.0, "the fixed value is back");
}

fn sized() -> EffectDefinition {
    definition(
        "Sized",
        vec![input("Size", LaneType::Dmx8, 255.0)],
        vec![
            read(
                step(1, StepKind::Value, &[("value", 0.2)], &[add("Out")]),
                "value",
                "Size",
            ),
            step(2, StepKind::Range, &[("in", 0.5)], &[change("Size")]),
        ],
        &["Out", "Size"],
    )
}

// @req FR-808
#[test]
fn removing_a_used_lane_lists_the_uses_and_unsets_them() {
    let mut definition = sized();
    let uses = definition.uses_of("Size");
    assert_eq!(
        uses,
        vec![
            LaneUse::Setting {
                step: 0,
                setting: "value".into()
            },
            LaneUse::Write { step: 1 },
            LaneUse::Output {
                name: "Size".into()
            },
        ]
    );
    assert!(!definition.has_unset());
    definition.remove_lane("Size").unwrap();
    definition.check().unwrap();
    assert!(definition.has_unset());
    assert!(definition.inputs.is_empty());
    assert!(definition.steps[0].settings["value"].unset);
    assert_eq!(definition.steps[1].writes[0].lane, None);
    assert_eq!(definition.outputs[1].lane, None);
    let mut runner = Runner::new(&definition, 1, &[]).unwrap();
    runner.step(0.025);
    assert_eq!(runner.output(0, "Out"), Some(0.2 * 255.0));
    assert_eq!(runner.output(0, "Size"), None);
}

// @req FR-809
#[test]
fn an_output_name_is_used_once() {
    let mut definition = sized();
    definition.outputs = vec![
        publish("Out"),
        EffectOutput {
            name: "Out".into(),
            lane: Some("Size".into()),
        },
    ];
    let message = definition.check().unwrap_err().0;
    assert!(
        message.contains("'Out'") && message.contains("lane 'Out'"),
        "{message}"
    );
}

// @req FR-810
#[test]
fn a_bypassed_step_passes_the_lanes_and_adds_the_starting_value() {
    let mut definition = definition(
        "Half",
        vec![input("In", LaneType::Dmx8, 255.0)],
        vec![
            read(
                step(1, StepKind::Range, &[("high", 0.5)], &[change("In")]),
                "in",
                "In",
            ),
            step(2, StepKind::Value, &[("value", 1.0)], &[add("Extra")]),
        ],
        &["In", "Extra"],
    );
    definition.steps[0].bypass = true;
    definition.steps[1].bypass = true;
    let mut runner = Runner::new(&definition, 1, &[]).unwrap();
    runner.step(0.025);
    assert_eq!(runner.output(0, "In"), Some(255.0));
    assert_eq!(runner.output(0, "Extra"), Some(0.0));
}

// @req FR-822
#[test]
fn a_17th_step_and_a_25th_lane_are_refused_with_the_limit() {
    let steps = |count: u32| {
        (0..count)
            .map(|i| step(i, StepKind::Value, &[], &[add(&format!("L{i}"))]))
            .collect()
    };
    definition("S", Vec::new(), steps(16), &[]).check().unwrap();
    let message = definition("S", Vec::new(), steps(17), &[])
        .check()
        .unwrap_err()
        .0;
    assert!(message.contains("16"), "{message}");
    let inputs = |count: usize| {
        (0..count)
            .map(|i| input(&format!("I{i}"), LaneType::Dmx8, 0.0))
            .collect()
    };
    definition("L", inputs(24), Vec::new(), &[])
        .check()
        .unwrap();
    let message = definition("L", inputs(23), steps(2), &[])
        .check()
        .unwrap_err()
        .0;
    assert!(message.contains("24"), "{message}");
}
