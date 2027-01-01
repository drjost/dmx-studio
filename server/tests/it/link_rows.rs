// Link rows of Live controls: each row names a target, what the control drives
// on it and a send amount (ADR-0136, show format 4).

use std::time::Instant;

use crate::common;

use common::effects::{add, definition, group as effect_group, input, read, step};
use common::fixture_type;
use dmx_studio::effects::{EffectConnection, EffectInstance, LaneType, StepKind};
use dmx_studio::engine::{Attribute, Engine, FixtureId, FlowQuery, RowKind, SourceKind};
use dmx_studio::layouts::{
    Behaviour, COLUMNS, Control, ControlKind, Layout, Link, LinkRow, MixerMode, OutputValue, Page,
    ROWS, RowDrive, RowOutput, TargetSend,
};
use dmx_studio::projects::{self, FORMAT_VERSION, ProjectError};
use dmx_studio::web::ClientMessage;

const PAR: [Attribute; 4] = [
    Attribute::Intensity,
    Attribute::Red,
    Attribute::Green,
    Attribute::Blue,
];

/// Two RGB pars with dimmer at 1 and 5 and a bare dimmer at 9, all in the
/// group "Front".
fn rig() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &PAR);
    let dimmer = fixture_type("Dim", &[Attribute::Intensity]);
    let ids = vec![
        engine.add_fixture("Par 1", &par, "Standard", 1, 1).unwrap(),
        engine.add_fixture("Par 2", &par, "Standard", 1, 5).unwrap(),
        engine
            .add_fixture("Dim", &dimmer, "Standard", 1, 9)
            .unwrap(),
    ];
    engine.save_group("Front", &ids).unwrap();
    (engine, ids)
}

fn front() -> Link {
    Link::Group {
        name: "Front".into(),
    }
}

fn row(target: Link, drive: RowDrive) -> LinkRow {
    LinkRow {
        target,
        drive,
        send: 100.0,
    }
}

fn attribute(target: Link, attribute: Attribute) -> LinkRow {
    row(target, RowDrive::Attribute { attribute })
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

fn control(kind: ControlKind, rows: Vec<LinkRow>) -> Control {
    let mut control = Control::new("F", kind, 1, 1, 2, 3);
    control.rows = rows;
    control
}

fn with(engine: &mut Engine, rows: Vec<LinkRow>) {
    engine
        .set_layout(layout(control(ControlKind::Fader, rows)))
        .unwrap();
}

fn rows_of(engine: &Engine) -> Vec<LinkRow> {
    engine.layouts()[0].pages[0].controls[0].rows.clone()
}

fn dmx(engine: &Engine, channel: usize) -> u8 {
    engine.frame().universe(1)[channel - 1]
}

// @req US-888, FR-1588
#[test]
fn a_group_row_intensity_drives_the_intensity_channels_and_is_a_source_of_them() {
    let (mut engine, ids) = rig();
    with(&mut engine, vec![attribute(front(), Attribute::Intensity)]);

    // Connected before the fader was ever moved.
    let flow = engine.flow(&FlowQuery::Source { name: "F".into() }, Instant::now());
    assert_eq!(flow.fixtures.len(), 3);

    engine.set_control_level("F", 60.0);

    assert_eq!(
        [dmx(&engine, 1), dmx(&engine, 5), dmx(&engine, 9)],
        [153; 3]
    );
    let flow = engine.flow(
        &FlowQuery::Fixtures {
            fixtures: vec![ids[0]],
        },
        Instant::now(),
    );
    let channel = &flow.fixtures[0].channels[0];
    assert_eq!(channel.attribute, Attribute::Intensity);
    let source = &channel.sources[0];
    assert_eq!(
        (source.kind, source.name.as_str()),
        (SourceKind::Control, "F")
    );
    assert_eq!(source.key.as_ref().map(|k| k.kind), Some(RowKind::Control));
}

// @req US-887, FR-1223
#[test]
fn a_row_leaves_fixtures_without_its_attribute_alone() {
    let (mut engine, _) = rig();
    with(&mut engine, vec![attribute(front(), Attribute::Red)]);

    engine.set_control_level("F", 100.0);

    assert_eq!([dmx(&engine, 2), dmx(&engine, 6)], [255, 255]);
    assert_eq!([dmx(&engine, 1), dmx(&engine, 9)], [0, 0]);
}

// @req US-691, FR-1224
#[test]
fn one_target_on_two_rows_drives_both_and_the_same_attribute_is_refused() {
    let (mut engine, _) = rig();
    with(
        &mut engine,
        vec![
            attribute(front(), Attribute::Red),
            attribute(front(), Attribute::Blue),
        ],
    );
    engine.set_control_level("F", 100.0);
    assert_eq!([dmx(&engine, 2), dmx(&engine, 4)], [255, 255]);

    let error = engine
        .set_row("Desk", "F", 1, attribute(front(), Attribute::Red))
        .unwrap_err();

    assert!(error.to_string().contains("Front · Red"), "{error}");
    assert_eq!(rows_of(&engine)[1], attribute(front(), Attribute::Blue));
}

// @req US-887, US-693, US-695, FR-1221, FR-1230, FR-1231
#[test]
fn a_new_target_gets_its_first_row() {
    let (mut engine, ids) = rig();
    wave(&mut engine);
    engine.create_group_channel("Front", "Warmth").unwrap();
    with(&mut engine, Vec::new());
    let targets = [
        front(),
        Link::Fixture { fixture: ids[0] },
        Link::GroupChannel {
            group: "Front".into(),
            channel: "Warmth".into(),
        },
        Link::Channel {
            universe: 1,
            channel: 40,
        },
        Link::Effect {
            name: "Wave".into(),
        },
    ];

    for target in targets.clone() {
        engine.add_row("Desk", "F", target).unwrap();
    }

    let intensity = RowDrive::Attribute {
        attribute: Attribute::Intensity,
    };
    assert_eq!(
        rows_of(&engine),
        [
            row(targets[0].clone(), intensity.clone()),
            row(targets[1].clone(), intensity),
            row(targets[2].clone(), RowDrive::Value),
            row(targets[3].clone(), RowDrive::Value),
            row(targets[4].clone(), RowDrive::Speed),
        ]
    );
}

// @req US-887, US-695, US-693, FR-1221, FR-1230, FR-1231, FR-1246
#[test]
fn targets_written_without_rows_become_rows() {
    let (mut engine, _) = rig();
    let mut fader = control(ControlKind::Fader, Vec::new());
    fader.behaviour = Some(Behaviour::Level);
    fader.targets = vec![
        front(),
        Link::Effect {
            name: "Wave".into(),
        },
    ];
    fader.sends = vec![TargetSend {
        target: "group:Front".into(),
        amount: 50.0,
    }];

    engine.set_layout(layout(fader)).unwrap();

    let kept = &engine.layouts()[0].pages[0].controls[0];
    assert!(kept.targets.is_empty() && kept.sends.is_empty());
    assert_eq!(kept.behaviour, None);
    assert_eq!(
        kept.rows,
        [
            LinkRow {
                send: 50.0,
                ..attribute(front(), Attribute::Intensity)
            },
            row(
                Link::Effect {
                    name: "Wave".into()
                },
                RowDrive::Speed
            ),
        ]
    );
}

// @req US-691, FR-1225, FR-1226
#[test]
fn a_duplicate_takes_the_next_unused_attribute_and_a_row_is_removed_alone() {
    let (mut engine, _) = rig();
    let first = LinkRow {
        send: 40.0,
        ..attribute(front(), Attribute::Red)
    };
    with(&mut engine, vec![first.clone()]);
    engine.set_control_level("F", 100.0);

    engine.duplicate_row("Desk", "F", 0).unwrap();

    let second = LinkRow {
        send: 40.0,
        ..attribute(front(), Attribute::Green)
    };
    assert_eq!(rows_of(&engine), [first, second.clone()]);
    assert_eq!(dmx(&engine, 3), 102, "the new row drives at once");

    engine.remove_row("Desk", "F", 0).unwrap();

    assert_eq!(rows_of(&engine), [second]);
    assert_eq!([dmx(&engine, 2), dmx(&engine, 3)], [0, 102]);
}

// @req US-691, FR-1225
#[test]
fn nothing_is_left_to_duplicate_once_every_choice_is_used() {
    let (mut engine, ids) = rig();
    let dim = Link::Fixture { fixture: ids[2] };
    with(&mut engine, vec![attribute(dim, Attribute::Intensity)]);

    assert!(engine.duplicate_row("Desk", "F", 0).is_err());
}

// @req US-691, FR-1227
#[test]
fn each_row_has_its_send_amount_and_an_own_fixture_row_wins_over_its_group() {
    let (mut engine, ids) = rig();
    with(
        &mut engine,
        vec![
            LinkRow {
                send: 50.0,
                ..attribute(Link::Fixture { fixture: ids[1] }, Attribute::Intensity)
            },
            attribute(front(), Attribute::Intensity),
            LinkRow {
                send: 20.0,
                ..attribute(front(), Attribute::Red)
            },
        ],
    );

    engine.set_control_level("F", 100.0);

    assert_eq!([dmx(&engine, 1), dmx(&engine, 5)], [255, 128]);
    assert_eq!(dmx(&engine, 2), 51);
}

// @req US-887, FR-1587, FR-1588
#[test]
fn a_group_intensity_row_drives_fixture_channels_as_a_source() {
    let (mut engine, _) = rig();
    with(&mut engine, vec![attribute(front(), Attribute::Intensity)]);

    engine.set_control_level("F", 25.0);

    assert_eq!(dmx(&engine, 1), 64);
    assert_eq!(dmx(&engine, 5), 64);
}

// @req US-887, FR-1587, FR-1588
#[test]
fn a_new_group_row_starts_at_intensity_and_sends_to_its_fixtures() {
    let (mut engine, _) = rig();
    with(&mut engine, vec![]);
    engine.add_row("Desk", "F", front()).unwrap();
    assert_eq!(
        rows_of(&engine)[0].drive,
        RowDrive::Attribute {
            attribute: Attribute::Intensity
        }
    );
    engine.set_control_level("F", 50.0);
    assert_eq!(
        [dmx(&engine, 1), dmx(&engine, 5), dmx(&engine, 9)],
        [128, 128, 128]
    );
}

// @req US-896, FR-1604
#[test]
fn retired_set_group_master_message_is_unknown_json() {
    let message = serde_json::json!({"type":"SetGroupMaster","group":"Front","level":50});
    assert!(serde_json::from_value::<ClientMessage>(message).is_err());
}

// @req US-887, FR-1587
#[test]
fn retired_group_master_row_drive_is_unknown_json() {
    let row = serde_json::json!({"target":{"type":"Group","name":"Front"},
        "drive":{"to":"GroupMaster"}});
    assert!(serde_json::from_value::<LinkRow>(row).is_err());
}

// @req US-695, FR-1230
#[test]
fn a_dmx_channel_row_drives_the_channel_and_channel_value_needs_a_single_row() {
    let (mut engine, _) = rig();
    let raw = Link::Channel {
        universe: 1,
        channel: 40,
    };
    with(&mut engine, vec![row(raw.clone(), RowDrive::ChannelValue)]);
    engine.set_control_level("F", 100.0);
    assert_eq!(dmx(&engine, 40), 255);
    assert_eq!(engine.channel_values(Instant::now())[0].level, 100.0);

    engine.add_row("Desk", "F", front()).unwrap();

    assert_eq!(rows_of(&engine)[0], row(raw, RowDrive::Value));
}

// @req US-696, FR-1239, FR-1240, FR-1241
#[test]
fn an_xy_pad_and_a_colour_mixer_fill_the_usual_pairs_and_drive_them() {
    let (mut engine, ids) = rig();
    let mut mixer = control(ControlKind::ColourMixer, Vec::new());
    mixer.mixer = Some(MixerMode::Rgb);
    engine.set_layout(layout(mixer)).unwrap();

    engine.add_row("Desk", "F", front()).unwrap();

    let pair = |output, attribute| row(front(), RowDrive::Output { output, attribute });
    assert_eq!(
        rows_of(&engine),
        [
            pair(RowOutput::Red, Attribute::Red),
            pair(RowOutput::Green, Attribute::Green),
            pair(RowOutput::Blue, Attribute::Blue),
        ]
    );
    engine
        .set_control_outputs(
            "F",
            &[OutputValue {
                output: RowOutput::Green,
                level: 100.0,
            }],
        )
        .unwrap();
    assert_eq!([dmx(&engine, 2), dmx(&engine, 3)], [0, 255]);

    let pad = control(ControlKind::PositionPad, Vec::new());
    engine.set_layout(layout(pad)).unwrap();
    engine
        .add_row("Desk", "F", Link::Fixture { fixture: ids[0] })
        .unwrap();
    let drives: Vec<RowDrive> = rows_of(&engine).into_iter().map(|r| r.drive).collect();
    assert_eq!(
        drives,
        [
            RowDrive::Output {
                output: RowOutput::X,
                attribute: Attribute::Pan
            },
            RowDrive::Output {
                output: RowOutput::Y,
                attribute: Attribute::Tilt
            },
        ]
    );
}

fn wave(engine: &mut Engine) {
    let of = definition(
        "Flat",
        vec![input("Level", LaneType::Dmx8, 10.0)],
        vec![read(
            step(1, StepKind::Math, &[("operation", 0.0)], &[add("Out")]),
            "a",
            "Level",
        )],
        &["Out"],
    );
    engine.set_effect_definition(of).unwrap();
    engine
        .set_effect_instance(EffectInstance {
            name: "Wave".into(),
            definition: "Flat".into(),
            targets: vec![effect_group("Front")],
            ..EffectInstance::default()
        })
        .unwrap();
}

fn level_input(engine: &Engine) -> Option<EffectConnection> {
    engine.effects().instances[0].inputs.get("Level").cloned()
}

// @req US-693, FR-1232
#[test]
fn an_input_row_and_the_input_of_the_instance_stay_the_same() {
    let (mut engine, _) = rig();
    wave(&mut engine);
    let feed = row(
        Link::Effect {
            name: "Wave".into(),
        },
        RowDrive::Input {
            name: "Level".into(),
        },
    );
    with(&mut engine, vec![feed.clone()]);
    assert_eq!(
        level_input(&engine),
        Some(EffectConnection::Control {
            control: "F".into()
        })
    );
    engine.set_control_level("F", 100.0);

    engine.remove_row("Desk", "F", 0).unwrap();

    assert_eq!(
        level_input(&engine),
        Some(EffectConnection::Fixed { value: 255.0 })
    );

    // Connected on the instance, the row shows on the fader.
    let mut instance = engine.effects().instances[0].clone();
    instance.inputs.insert(
        "Level".into(),
        EffectConnection::Control {
            control: "F".into(),
        },
    );
    engine.set_effect_instance(instance.clone()).unwrap();
    assert_eq!(rows_of(&engine), [feed]);

    instance
        .inputs
        .insert("Level".into(), EffectConnection::Fixed { value: 3.0 });
    engine.set_effect_instance(instance).unwrap();
    assert!(rows_of(&engine).is_empty());
}

// @req US-693, FR-1231
#[test]
fn a_speed_row_maps_the_travel_to_0_to_200_percent() {
    let (mut engine, _) = rig();
    wave(&mut engine);
    with(
        &mut engine,
        vec![row(
            Link::Effect {
                name: "Wave".into(),
            },
            RowDrive::Speed,
        )],
    );

    engine
        .set_effect_rate("Wave", dmx_studio::engine::EffectRate::Speed, 150.0)
        .unwrap();

    assert_eq!(engine.control_level("F"), Some(75.0));
}

// @req US-698, FR-1246
#[test]
fn a_show_file_of_format_3_is_refused() {
    assert_eq!(FORMAT_VERSION, 6);
    let old = br#"{"format": "dmx-studio-project", "version": 3, "name": "Old"}"#;

    let error = projects::from_file(old).unwrap_err();

    assert_eq!(error, ProjectError::OlderVersion { file: 3, server: 6 });
}

// @req US-887, FR-1220, FR-1227
#[test]
fn rows_are_kept_with_the_project_file_and_follow_a_renamed_group() {
    let (mut engine, _) = rig();
    let kept = LinkRow {
        send: 30.0,
        ..attribute(front(), Attribute::Red)
    };
    with(&mut engine, vec![kept.clone()]);

    engine.rename_group("Front", "Stage").unwrap();
    let layouts = engine.layouts().to_vec();
    let state = dmx_studio::engine::State {
        layouts: layouts.clone(),
        ..Default::default()
    };
    let file = projects::to_file(&projects::Project::from_state("Gala", &state)).unwrap();

    assert_eq!(projects::from_file(&file).unwrap().layouts, layouts);
    assert_eq!(
        layouts[0].pages[0].controls[0].rows[0].target,
        Link::Group {
            name: "Stage".into()
        }
    );
}

// @req US-697, FR-1243, FR-1245
#[test]
fn a_colour_picker_has_rows_for_the_parts_its_colour_channels_add() {
    let (mut engine, _) = rig();
    let mut picker = control(ControlKind::ColourPicker, Vec::new());
    picker.targets = vec![front()];
    engine.set_layout(layout(picker.clone())).unwrap();
    assert!(rows_of(&engine).is_empty(), "RGB has no rows");

    picker.mixer = Some(MixerMode::RgbawUv);
    engine.set_layout(layout(picker.clone())).unwrap();

    let drives: Vec<RowDrive> = rows_of(&engine).into_iter().map(|r| r.drive).collect();
    let part = |output, attribute| RowDrive::Output { output, attribute };
    assert_eq!(
        drives,
        [
            part(RowOutput::White, Attribute::White),
            part(RowOutput::Amber, Attribute::Amber),
            part(RowOutput::Uv, Attribute::UV),
        ]
    );

    picker.mixer = Some(MixerMode::Rgb);
    picker.rows = rows_of(&engine);
    engine.set_layout(layout(picker)).unwrap();
    assert!(rows_of(&engine).is_empty());
}

// @req US-696, FR-1239, FR-1240, FR-1227
#[test]
fn a_mixer_mixes_white_and_amber_for_fixtures_without_them() {
    let (mut engine, _) = rig();
    let mut mixer = control(ControlKind::ColourMixer, Vec::new());
    mixer.mixer = Some(MixerMode::Rgbaw);
    engine.set_layout(layout(mixer)).unwrap();
    engine.add_row("Desk", "F", front()).unwrap();
    let value = |output, level| OutputValue { output, level };

    engine
        .set_control_outputs(
            "F",
            &[
                value(RowOutput::Red, 0.0),
                value(RowOutput::Green, 0.0),
                value(RowOutput::Blue, 0.0),
                value(RowOutput::White, 20.0),
                value(RowOutput::Amber, 40.0),
            ],
        )
        .unwrap();

    // The pars have neither channel: amber is red and three quarters of green.
    assert_eq!(
        [dmx(&engine, 2), dmx(&engine, 3), dmx(&engine, 4)],
        [153, 128, 51]
    );
}

// @req US-697, FR-1245
#[test]
fn a_target_added_to_a_colour_picker_gets_a_row_for_every_part() {
    let (mut engine, _) = rig();
    let mut picker = control(ControlKind::ColourPicker, Vec::new());
    picker.mixer = Some(MixerMode::Rgbw);
    engine.set_layout(layout(picker.clone())).unwrap();

    picker.targets = vec![front()];
    engine.set_layout(layout(picker.clone())).unwrap();

    let white = RowDrive::Output {
        output: RowOutput::White,
        attribute: Attribute::White,
    };
    assert_eq!(rows_of(&engine), [row(front(), white)]);

    // A row the operator removed does not come back with the next edit.
    engine.remove_row("Desk", "F", 0).unwrap();
    engine.set_layout(layout(picker)).unwrap();
    assert!(rows_of(&engine).is_empty());
}

// @req US-888, FR-1588
#[test]
fn a_fixture_that_leaves_the_group_of_a_row_is_released() {
    let (mut engine, ids) = rig();
    with(&mut engine, vec![attribute(front(), Attribute::Intensity)]);
    engine.set_control_level("F", 60.0);

    // The dimmer moves to a group of its own (FR-313).
    engine.save_group("Back", &[ids[2]]).unwrap();
    assert_eq!(dmx(&engine, 9), 0, "no longer reached by the fader");

    engine.set_group_fixtures("Front", &[ids[0]]).unwrap();
    assert_eq!([dmx(&engine, 1), dmx(&engine, 5)], [153, 0]);

    // One that joins gets the position of the fader at once.
    engine
        .set_group_fixtures("Front", &[ids[0], ids[1]])
        .unwrap();
    assert_eq!(dmx(&engine, 5), 153);

    engine.delete_group("Front", true).unwrap();
    assert_eq!([dmx(&engine, 1), dmx(&engine, 5)], [0, 0]);
}
