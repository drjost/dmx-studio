// An XY pad or colour mixer feeds the inputs of an effect (US-871, FR-1522).

use crate::common;

use std::time::Instant;

use common::effects::{add, definition, group as effect_group, input, read, step};
use common::fixture_type;
use dmx_studio::effects::{EffectConnection, EffectDefinition, EffectInstance, LaneType, StepKind};
use dmx_studio::engine::{Attribute, Engine};
use dmx_studio::layouts::{
    COLUMNS, Control, ControlKind, Layout, Link, LinkRow, OutputValue, Page, ROWS, RowDrive,
    RowOutput,
};

fn circle() -> Link {
    Link::Effect {
        name: "Circle".into(),
    }
}

/// An instance "Circle" of a definition with these inputs.
fn rig_with(kind: ControlKind, inputs: &[(&str, LaneType)]) -> Engine {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity]);
    let id = engine.add_fixture("Par 1", &par, "Standard", 1, 1).unwrap();
    engine.save_group("Front", &[id]).unwrap();
    let first = inputs[0].0;
    let of: EffectDefinition = definition(
        "Move",
        inputs
            .iter()
            .map(|&(name, kind)| input(name, kind, 10.0))
            .collect(),
        vec![read(
            step(1, StepKind::Math, &[("operation", 0.0)], &[add("Out")]),
            "a",
            first,
        )],
        &["Out"],
    );
    engine.set_effect_definition(of).unwrap();
    engine
        .set_effect_instance(EffectInstance {
            name: "Circle".into(),
            definition: "Move".into(),
            targets: vec![effect_group("Front")],
            ..EffectInstance::default()
        })
        .unwrap();
    engine
        .set_layout(layout(Control::new("F", kind, 1, 1, 2, 3)))
        .unwrap();
    engine
}

fn rig(kind: ControlKind) -> Engine {
    rig_with(
        kind,
        &[
            ("Centre pan", LaneType::Dmx8),
            ("On", LaneType::Switch),
            ("Centre tilt", LaneType::Dmx8),
        ],
    )
}

fn layout(control: Control) -> Layout {
    Layout {
        name: "Desk".into(),
        columns: COLUMNS,
        rows: ROWS,
        pages: vec![Page {
            columns: None,
            rows: None,
            name: "Show".into(),
            controls: vec![control],
            left_out: Vec::new(),
        }],
    }
}

fn placed(engine: &Engine) -> Control {
    engine.layouts()[0].pages[0].controls[0].clone()
}

fn feed(output: RowOutput, name: &str) -> LinkRow {
    LinkRow::new(
        circle(),
        RowDrive::Feed {
            output,
            name: name.into(),
        },
    )
}

fn connection(engine: &Engine, input: &str) -> Option<EffectConnection> {
    engine.effects().instances[0].inputs.get(input).cloned()
}

fn by_control() -> Option<EffectConnection> {
    Some(EffectConnection::Control {
        control: "F".into(),
    })
}

fn move_pad(engine: &mut Engine, x: f32, y: f32) {
    let outputs =
        [(RowOutput::X, x), (RowOutput::Y, y)].map(|(output, level)| OutputValue { output, level });
    engine.set_control_outputs("F", &outputs).unwrap();
}

// @req US-871, FR-1522
#[test]
fn a_pad_gets_a_row_per_output_for_the_inputs_in_order_without_switches() {
    let mut engine = rig(ControlKind::PositionPad);

    engine.add_row("Desk", "F", circle()).unwrap();

    assert_eq!(
        placed(&engine).rows,
        [
            feed(RowOutput::X, "Centre pan"),
            feed(RowOutput::Y, "Centre tilt"),
        ]
    );
    assert_eq!(connection(&engine, "Centre pan"), by_control());
    assert_eq!(connection(&engine, "Centre tilt"), by_control());
}

// @req US-871, FR-1522, FR-1232
#[test]
fn an_output_sets_its_input_over_the_range_of_the_input() {
    let mut engine = rig(ControlKind::PositionPad);
    engine.add_row("Desk", "F", circle()).unwrap();

    move_pad(&mut engine, 25.0, 100.0);
    engine.remove_row("Desk", "F", 1).unwrap();
    engine.remove_row("Desk", "F", 0).unwrap();

    // The inputs keep the last value the rows sent.
    assert_eq!(
        connection(&engine, "Centre pan"),
        Some(EffectConnection::Fixed { value: 63.75 })
    );
    assert_eq!(
        connection(&engine, "Centre tilt"),
        Some(EffectConnection::Fixed { value: 255.0 })
    );
}

// @req US-871, FR-1522, FR-1225
#[test]
fn a_row_changes_its_input_and_duplicate_takes_the_next_unused_one() {
    let mut engine = rig(ControlKind::PositionPad);
    engine.add_row("Desk", "F", circle()).unwrap();
    engine.remove_row("Desk", "F", 1).unwrap();

    engine.duplicate_row("Desk", "F", 0).unwrap();

    assert_eq!(
        placed(&engine).rows,
        [
            feed(RowOutput::X, "Centre pan"),
            feed(RowOutput::X, "Centre tilt"),
        ]
    );
    assert!(
        engine.duplicate_row("Desk", "F", 0).is_err(),
        "none is left"
    );
    engine
        .set_row("Desk", "F", 1, feed(RowOutput::Y, "Centre tilt"))
        .unwrap();
    assert!(
        engine
            .set_row("Desk", "F", 1, feed(RowOutput::Y, "Centre pan"))
            .is_err(),
        "an input has one row"
    );
}

// @req US-871, FR-1522
#[test]
fn an_instance_without_inputs_to_feed_is_listed_without_a_row() {
    let mut engine = rig_with(ControlKind::ColourMixer, &[("On", LaneType::Switch)]);

    engine.add_row("Desk", "F", circle()).unwrap();

    assert!(placed(&engine).rows.is_empty());
    assert_eq!(placed(&engine).targets, [circle()]);
}

// @req US-871, FR-1522
#[test]
fn a_mixer_with_one_input_gets_the_row_of_red_only() {
    let mut engine = rig_with(ControlKind::ColourMixer, &[("Level", LaneType::Dmx8)]);

    engine.add_row("Desk", "F", circle()).unwrap();

    assert_eq!(placed(&engine).rows, [feed(RowOutput::Red, "Level")]);
}

// @req US-871, FR-1522
#[test]
fn an_effect_picked_into_the_layout_gets_its_rows_too() {
    let mut engine = rig(ControlKind::PositionPad);
    let mut pad = placed(&engine);
    pad.targets = vec![circle()];

    engine.set_layout(layout(pad)).unwrap();

    assert_eq!(placed(&engine).rows.len(), 2);
    assert!(placed(&engine).targets.is_empty());
    assert_eq!(connection(&engine, "Centre pan"), by_control());
}

// @req US-871, FR-1522, FR-1232
#[test]
fn a_row_goes_when_the_input_takes_another_source() {
    let mut engine = rig(ControlKind::PositionPad);
    engine.add_row("Desk", "F", circle()).unwrap();
    let mut instance = engine.effects().instances[0].clone();
    instance
        .inputs
        .insert("Centre pan".into(), EffectConnection::Fixed { value: 3.0 });

    engine.set_effect_instance(instance).unwrap();

    assert_eq!(placed(&engine).rows, [feed(RowOutput::Y, "Centre tilt")]);
    let _ = Instant::now();
}
