// The mute of sources in the show (ADR-0137, US-706).

use std::time::{Duration, Instant};

use crate::common;

use common::effects::{drives, group as effect_group, steady};
use common::fixture_type;
use dmx_studio::effects::EffectInstance;
use dmx_studio::engine::{Attribute, Engine, FixtureId, MuteTarget};
use dmx_studio::layouts::{
    COLUMNS, Control, ControlKind, Layout, Link, LinkRow, Page, ROWS, RowDrive,
};
use dmx_studio::projects::{self, Project};

fn rig() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity]);
    let ids = vec![
        engine
            .add_fixture("Spot 1", &par, "Standard", 1, 1)
            .unwrap(),
    ];
    engine.save_group("Front", &ids).unwrap();
    let mut fader = Control::new("Front", ControlKind::Fader, 1, 1, 1, 3);
    fader.rows = vec![LinkRow {
        target: Link::Group {
            name: "Front".into(),
        },
        drive: RowDrive::Attribute {
            attribute: Attribute::Intensity,
        },
        send: 100.0,
    }];
    engine
        .set_layout(Layout {
            name: "Desk".into(),
            columns: COLUMNS,
            rows: ROWS,
            pages: vec![Page {
                columns: None,
                rows: None,
                name: "Show".into(),
                controls: vec![fader],
                left_out: Vec::new(),
            }],
        })
        .unwrap();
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
    (engine, ids)
}

fn dmx(engine: &Engine) -> u8 {
    engine.frame().universe(1)[0]
}

fn saved(engine: &Engine) -> Project {
    Project {
        name: "Show".into(),
        fixtures: engine.fixtures().to_vec(),
        fixture_types: engine.fixture_types().to_vec(),
        groups: engine.groups().to_vec(),
        effects: engine.effects().clone(),
        layouts: engine.layouts().to_vec(),
        ..Project::default()
    }
}

fn muted(engine: &Engine) -> (bool, bool) {
    (
        engine.layouts()[0].pages[0].controls[0].muted,
        engine.effects().instances[0].muted,
    )
}

// @req US-706, FR-1285
#[test]
fn the_show_keeps_the_mute_of_controls_and_instances() {
    let (mut engine, _) = rig();
    engine.set_control_mute("Front", true).unwrap();
    engine.set_effect_mute("Beat", true).unwrap();

    let file = projects::to_file(&saved(&engine)).unwrap();
    let mut other = Engine::new();
    other
        .load_project(
            &projects::from_file(&file).unwrap(),
            Instant::now(),
            Duration::ZERO,
        )
        .unwrap();

    assert_eq!(muted(&other), (true, true));
}

// @req US-706, FR-1285
#[test]
fn a_show_without_any_mute_stores_none_and_opens_unmuted() {
    let (engine, _) = rig();

    let file = projects::to_file(&saved(&engine)).unwrap();

    assert!(!String::from_utf8_lossy(&file).contains("\"muted\""));
    let read = projects::from_file(&file).unwrap();
    assert!(!read.layouts[0].pages[0].controls[0].muted);
    assert!(!read.effects.instances[0].muted);
}

// @req US-706, FR-1285
#[test]
fn a_scene_neither_stores_nor_changes_a_mute() {
    let (mut engine, ids) = rig();
    engine.start_effect("Beat", Instant::now()).unwrap();
    engine.save_scene("Loud", &ids, Duration::ZERO).unwrap();
    engine.set_control_mute("Front", true).unwrap();
    engine.set_effect_mute("Beat", true).unwrap();

    engine.recall_scene("Loud", Instant::now()).unwrap();

    assert_eq!(muted(&engine), (true, true));
    assert_eq!(dmx(&engine), 0);
    engine.save_scene("Again", &ids, Duration::ZERO).unwrap();
    let scenes = serde_json::to_string(engine.scenes()).unwrap();
    assert!(!scenes.contains("\"muted\""));
}

// @req US-706, FR-1286
#[test]
fn unmuting_a_source_does_not_light_a_muted_fixture() {
    let (mut engine, ids) = rig();
    engine.set_control_level("Front", 80.0);
    engine.set_control_mute("Front", true).unwrap();
    engine.set_mute(MuteTarget::Fixture { id: ids[0] }, true);

    engine.set_control_mute("Front", false).unwrap();

    assert_eq!(dmx(&engine), 0);
    engine.set_mute(MuteTarget::Fixture { id: ids[0] }, false);
    assert_eq!(dmx(&engine), 204);
}
