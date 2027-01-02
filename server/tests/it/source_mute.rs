// Mute of a Live control or an effect instance as a source of the mix
// (ADR-0137, US-705).

use std::time::Instant;

use crate::common;

use common::effects::{drives, group as effect_group, sawtooth, steady};
use common::fixture_type;
use dmx_studio::effects::{EffectConnection, EffectInstance};
use dmx_studio::engine::{
    Attribute, ChannelRule, Engine, FixtureId, FlowQuery, Percent, RowState, SourceKind,
};
use dmx_studio::layouts::{
    Behaviour, COLUMNS, Control, ControlKind, Layout, Link, LinkRow, Page, ROWS, RowDrive,
};

const PAR: [Attribute; 2] = [Attribute::Intensity, Attribute::Red];

/// One par at 1, in the group "Front".
fn rig() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &PAR);
    let ids = vec![engine.add_fixture("Par 1", &par, "Standard", 1, 1).unwrap()];
    engine.save_group("Front", &ids).unwrap();
    (engine, ids)
}

fn fader(name: &str, x: u8, rows: Vec<LinkRow>) -> Control {
    let mut control = Control::new(name, ControlKind::Fader, x, 1, 1, 3);
    control.rows = rows;
    control
}

fn intensity() -> LinkRow {
    LinkRow {
        target: Link::Group {
            name: "Front".into(),
        },
        drive: RowDrive::Attribute {
            attribute: Attribute::Intensity,
        },
        send: 100.0,
    }
}

fn desk(engine: &mut Engine, controls: Vec<Control>) {
    engine
        .set_layout(Layout {
            name: "Desk".into(),
            columns: COLUMNS,
            rows: ROWS,
            pages: vec![Page {
                columns: None,
                rows: None,
                name: "Show".into(),
                controls,
                left_out: Vec::new(),
            }],
        })
        .unwrap();
}

fn dmx(engine: &Engine) -> u8 {
    engine.frame().universe(1)[0]
}

/// The fader "Front" at 80 % over a scene value of 30 %.
fn front_over_scene() -> (Engine, Vec<FixtureId>) {
    let (mut engine, ids) = rig();
    engine.set(&ids, Attribute::Intensity, Percent(30.0));
    desk(&mut engine, vec![fader("Front", 1, vec![intensity()])]);
    engine.set_control_level("Front", 80.0);
    assert_eq!(dmx(&engine), 204);
    (engine, ids)
}

// @req US-889, US-890, FR-1590, FR-1279
#[test]
fn a_muted_fader_leaves_the_channel_to_the_next_source_and_keeps_its_position() {
    let (mut engine, _) = front_over_scene();

    engine.set_control_mute("Front", true).unwrap();

    assert_eq!(dmx(&engine), 77);
    assert_eq!(engine.control_level("Front"), Some(80.0));
}

// A level of zero would still win under Lowest wins and Last changed wins
// and pull Add up and Average down; a muted fader takes no part at all.
// @req US-889, US-890, FR-1590
#[test]
fn a_muted_fader_drops_out_of_the_mix_under_every_rule() {
    let rules = [
        ChannelRule::Highest,
        ChannelRule::Lowest,
        ChannelRule::Latest,
        ChannelRule::Top,
        ChannelRule::Add,
        ChannelRule::Average,
    ];
    for rule in rules {
        let (mut engine, ids) = front_over_scene();
        engine
            .set_channel_rule(ids[0], Attribute::Intensity, Some(rule))
            .unwrap();
        engine.set_control_level("Front", 10.0);

        engine.set_control_mute("Front", true).unwrap();

        assert_eq!(dmx(&engine), 77, "{rule:?}: the scene value alone");
    }
}

// @req US-889, FR-1279, FR-1280
#[test]
fn a_muted_fader_follows_its_moves_and_counts_again_at_once_when_unmuted() {
    let (mut engine, _) = front_over_scene();
    engine.set_control_mute("Front", true).unwrap();

    engine.set_control_level("Front", 50.0);

    assert_eq!(
        (dmx(&engine), engine.control_level("Front")),
        (77, Some(50.0))
    );
    engine.set_control_mute("Front", false).unwrap();
    assert_eq!(dmx(&engine), 128);
}

// @req US-889, FR-1590, FR-1284
#[test]
fn the_flow_lists_a_muted_source_in_its_place_as_muted() {
    let (mut engine, ids) = front_over_scene();
    let query = FlowQuery::Fixtures {
        fixtures: vec![ids[0]],
    };
    let rows = |engine: &Engine| {
        engine.flow(&query, Instant::now()).fixtures[0].channels[0]
            .sources
            .iter()
            .map(|s| (s.name.clone(), s.state, s.counts))
            .collect::<Vec<_>>()
    };
    let places =
        |rows: &[(String, RowState, bool)]| rows.iter().map(|r| r.0.clone()).collect::<Vec<_>>();
    let before = rows(&engine);

    engine.set_control_mute("Front", true).unwrap();

    let after = rows(&engine);
    assert_eq!(places(&after), places(&before));
    let fader = after.iter().find(|r| r.0 == "Front").unwrap();
    assert_eq!((fader.1, fader.2), (RowState::Muted, false));
    let flow = engine.flow(&query, Instant::now());
    let muted = flow.fixtures[0].channels[0]
        .sources
        .iter()
        .find(|s| s.kind == SourceKind::Control)
        .unwrap();
    assert_eq!(muted.sent, 80.0);
}

// @req US-889, FR-1590
#[test]
fn a_muted_source_is_left_out_of_the_saved_levels() {
    let (mut engine, ids) = front_over_scene();

    engine.set_control_mute("Front", true).unwrap();

    assert_eq!(
        engine.programmed_levels()[&ids[0]][&Attribute::Intensity],
        30.0
    );
}

fn instance(engine: &mut Engine) {
    engine.set_effect_definition(steady("Flat", 255.0)).unwrap();
    engine
        .set_effect_instance(EffectInstance {
            name: "Beat".into(),
            definition: "Flat".into(),
            targets: vec![effect_group("Front")],
            channels: drives(&[("Level", Attribute::Intensity)]),
            ..EffectInstance::default()
        })
        .unwrap();
}

// @req US-889, FR-1590, FR-1279, FR-1280
#[test]
fn a_muted_instance_adds_nothing_and_keeps_running() {
    let (mut engine, _) = rig();
    instance(&mut engine);
    engine.start_effect("Beat", Instant::now()).unwrap();
    assert_eq!(dmx(&engine), 255);

    engine.set_effect_mute("Beat", true).unwrap();

    assert_eq!(dmx(&engine), 0);
    assert_eq!(engine.running_effects(), ["Beat"]);
    engine.set_effect_mute("Beat", false).unwrap();
    assert_eq!(dmx(&engine), 255);
}

// @req US-889, FR-1283
#[test]
fn editing_a_muted_instance_keeps_its_mute() {
    let (mut engine, _) = rig();
    instance(&mut engine);
    engine.set_effect_mute("Beat", true).unwrap();
    let mut edited = engine.effects().instances[0].clone();
    edited.muted = false;
    edited.fade_ms = 100;

    engine.set_effect_instance(edited).unwrap();

    assert!(engine.effects().instances[0].muted);
}

// @req US-889, FR-1590
#[test]
fn a_muted_control_feeds_no_input_of_an_instance() {
    let (mut engine, _) = rig();
    instance(&mut engine);
    let mut fed = engine.effects().instances[0].clone();
    fed.inputs.insert(
        "Level".into(),
        EffectConnection::Control {
            control: "Front".into(),
        },
    );
    desk(&mut engine, vec![fader("Front", 1, Vec::new())]);
    engine.set_effect_instance(fed).unwrap();
    engine.set_control_level("Front", 20.0);
    engine.start_effect("Beat", Instant::now()).unwrap();
    assert_eq!(dmx(&engine), 51);

    engine.set_control_mute("Front", true).unwrap();

    // The default of the input.
    assert_eq!(dmx(&engine), 255);
}

// @req US-889, FR-1285
#[test]
fn a_renamed_fader_stays_muted() {
    let (mut engine, _) = rig();
    desk(&mut engine, vec![fader("Front", 1, vec![intensity()])]);
    engine.set_control_mute("Front", true).unwrap();

    let mut renamed = engine.layouts()[0].clone();
    renamed.pages[0].controls[0].name = "Wash".into();
    engine.set_layout(renamed).unwrap();

    assert!(engine.layouts()[0].pages[0].controls[0].muted);
}

// @req US-889, FR-1590
#[test]
fn buttons_can_mute_but_unknown_names_displays_and_labels_cannot() {
    let (mut engine, _) = rig();
    let mut button = Control::new("Go", ControlKind::Button, 1, 1, 1, 1);
    button.behaviour = Some(Behaviour::Flash);
    let display = Control::new("Meter", ControlKind::LevelMeter, 2, 1, 1, 1);
    let label = Control::new("Title", ControlKind::Label, 3, 1, 1, 1);
    desk(&mut engine, vec![button, display, label]);

    engine.set_control_mute("Go", true).unwrap();
    assert!(engine.layouts()[0].pages[0].controls[0].muted);
    for name in ["Nothing", "Meter", "Title"] {
        assert_eq!(
            engine.set_control_mute(name, true).unwrap_err().0,
            format!("there is no control '{name}' to mute")
        );
    }
    assert!(engine.set_effect_mute("Nothing", true).is_err());
}

// @req US-890, FR-1591
#[test]
fn a_fader_without_source_rows_cannot_be_muted() {
    let (mut engine, _) = rig();
    desk(&mut engine, vec![fader("Empty", 1, vec![])]);

    assert_eq!(
        engine.set_control_mute("Empty", true).unwrap_err().0,
        "there is no control 'Empty' to mute"
    );
}

// @req US-890, FR-1591
#[test]
fn speed_and_size_rows_alone_do_not_make_a_fader_a_muteable_source() {
    let (mut engine, _) = rig();
    instance(&mut engine);
    let effect = Link::Effect {
        name: "Beat".into(),
    };
    desk(
        &mut engine,
        vec![
            fader(
                "Speed",
                1,
                vec![LinkRow::new(effect.clone(), RowDrive::Speed)],
            ),
            fader("Size", 2, vec![LinkRow::new(effect, RowDrive::Size)]),
        ],
    );
    for name in ["Speed", "Size"] {
        assert!(
            engine.set_control_mute(name, true).is_err(),
            "{name} is no source"
        );
    }
}

// @req US-890, FR-1590, FR-1591
#[test]
fn muting_a_red_source_leaves_its_speed_row_active() {
    // Speed is what the fader is moved to while it is muted.
    let sample = |level, moved| {
        let (mut engine, _) = rig();
        engine.set_effect_definition(sawtooth("Ramp", 1.0)).unwrap();
        engine
            .set_effect_instance(EffectInstance {
                name: "Beat".into(),
                definition: "Ramp".into(),
                targets: vec![effect_group("Front")],
                channels: drives(&[("Level", Attribute::Intensity)]),
                ..EffectInstance::default()
            })
            .unwrap();
        let rows = vec![
            LinkRow::new(
                Link::Effect {
                    name: "Beat".into(),
                },
                RowDrive::Speed,
            ),
            LinkRow::new(
                Link::Group {
                    name: "Front".into(),
                },
                RowDrive::Attribute {
                    attribute: Attribute::Red,
                },
            ),
        ];
        desk(&mut engine, vec![fader("Red and speed", 1, rows)]);
        let start = Instant::now();
        engine.start_effect("Beat", start).unwrap();
        engine.set_control_level("Red and speed", level);
        assert!(engine.frame_at(start).universe(1)[1] > 0);
        engine.set_control_mute("Red and speed", true).unwrap();
        assert_eq!(
            engine.frame_at(start).universe(1)[1],
            0,
            "Red leaves the mix"
        );
        assert_eq!(engine.running_effects(), ["Beat"]);
        engine.set_control_level("Red and speed", moved);
        assert_eq!(engine.frame_at(start).universe(1)[1], 0, "Red stays out");
        engine
            .frame_at(start + std::time::Duration::from_millis(250))
            .universe(1)[0]
    };
    let fast = sample(80.0, 80.0);
    let slow = sample(25.0, 25.0);
    assert!(
        slow < fast,
        "Speed still changes the effect: {slow} < {fast}"
    );
    assert_eq!(sample(80.0, 25.0), slow, "moved down while muted");
    assert_eq!(sample(25.0, 80.0), fast, "moved up while muted");
}

// @req US-889, FR-1590, FR-1541
#[test]
fn a_channel_value_counts_until_every_fader_of_it_is_muted() {
    let (mut engine, _) = rig();
    let shared = LinkRow {
        target: Link::Channel {
            universe: 1,
            channel: 1,
        },
        drive: RowDrive::ChannelValue,
        send: 100.0,
    };
    desk(
        &mut engine,
        vec![
            fader("A", 1, vec![shared.clone()]),
            fader("B", 2, vec![shared]),
        ],
    );
    engine.set_control_level("A", 100.0);
    assert_eq!(dmx(&engine), 255);

    engine.set_control_mute("A", true).unwrap();
    assert_eq!(dmx(&engine), 255);

    engine.set_control_mute("B", true).unwrap();
    assert_eq!(dmx(&engine), 0);
}

// @req US-890, FR-1590, FR-1591
#[test]
fn a_muted_fader_keeps_its_position_but_its_intensity_source_stops() {
    let (mut engine, ids) = rig();
    engine.set(&ids, Attribute::Intensity, Percent(50.0));
    let master = LinkRow::new(
        Link::Group {
            name: "Front".into(),
        },
        RowDrive::Attribute {
            attribute: Attribute::Intensity,
        },
    );
    desk(&mut engine, vec![fader("Front", 1, vec![master])]);
    engine.set_control_level("Front", 40.0);

    engine.set_control_mute("Front", true).unwrap();

    assert_eq!(
        dmx(&engine),
        128,
        "the scene at 50% counts after the muted source is removed"
    );
    assert_eq!(engine.control_level("Front"), Some(40.0));
}

// @req US-890, FR-1542
#[test]
fn saving_a_scene_omits_a_muted_faders_values_but_keeps_its_position() {
    let (mut engine, ids) = rig();
    desk(&mut engine, vec![fader("Front", 1, vec![intensity()])]);
    engine.set_control_level("Front", 80.0);
    engine.set_control_mute("Front", true).unwrap();

    let name = engine.save_scene_as_new(Instant::now()).unwrap();

    let scene = engine
        .scenes()
        .iter()
        .find(|scene| scene.name == name)
        .unwrap();
    assert_eq!(scene.controls.get("Front"), Some(&80.0));
    assert!(
        !scene
            .values
            .iter()
            .any(|value| value.fixture == ids[0] && value.attribute == Attribute::Intensity)
    );
}

// @req US-889, FR-1590
#[test]
fn a_muted_fader_of_a_dmx_channel_without_a_fixture_leaves_it_at_zero() {
    let mut engine = Engine::new();
    let row = LinkRow {
        target: Link::Channel {
            universe: 1,
            channel: 40,
        },
        drive: RowDrive::Value,
        send: 100.0,
    };
    desk(&mut engine, vec![fader("Raw", 1, vec![row])]);
    engine.set_control_level("Raw", 100.0);

    engine.set_control_mute("Raw", true).unwrap();

    assert_eq!(engine.frame().universe(1)[39], 0);
}
