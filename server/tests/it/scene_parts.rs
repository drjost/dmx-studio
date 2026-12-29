// Scenes as snapshots of the Live controls and the look (NEED-081, ADR-0127).

use crate::common;

use std::time::{Duration, Instant};

use common::effects::*;
use common::fixture_type;
use dmx_studio::effects::EffectInstance;
use dmx_studio::engine::{
    Attribute, Engine, FixtureId, FlowQuery, Percent, Quantise, Scene, ScenePart, SourceKind,
};
use dmx_studio::layouts::{Behaviour, COLUMNS, Control, ControlKind, Layout, Link, Page, ROWS};
use dmx_studio::projects::{self, FORMAT_VERSION, Project, ProjectError};

const SEC: Duration = Duration::from_secs(1);

fn fader(name: &str, x: u8, group: &str) -> Control {
    let mut control = Control::new(name, ControlKind::Fader, x, 1, 1, 3);
    control.behaviour = Some(Behaviour::Level);
    control.targets = vec![Link::Group { name: group.into() }];
    control
}

fn layout(controls: Vec<Control>) -> Layout {
    Layout {
        name: "Desk".into(),
        columns: COLUMNS,
        rows: ROWS,
        pages: vec![Page {
            name: "Show".into(),
            controls,
            left_out: Vec::new(),
        }],
    }
}

struct Rig {
    engine: Engine,
    spot: FixtureId,
    other: FixtureId,
}

/// An opened show with two dimmers, "Spot 1" and "Spot 2", a group for each,
/// the faders "Front" and "Haze" on them, and the stopped effect "Strobe".
fn rig() -> Rig {
    let mut engine = Engine::new();
    let project = Project {
        name: "Show".into(),
        ..Project::default()
    };
    engine
        .open_project(&project, Instant::now(), Duration::ZERO)
        .unwrap();
    let dimmer = fixture_type("Dimmer", &[Attribute::Intensity, Attribute::Red]);
    let spot = engine
        .add_fixture("Spot 1", &dimmer, "Standard", 1, 1)
        .unwrap();
    let other = engine
        .add_fixture("Spot 2", &dimmer, "Standard", 1, 3)
        .unwrap();
    engine.save_group("Front", &[spot]).unwrap();
    engine.save_group("Back", &[other]).unwrap();
    engine
        .set_layout(layout(vec![
            fader("Front", 1, "Front"),
            fader("Haze", 2, "Back"),
        ]))
        .unwrap();
    engine.set_effect_definition(sawtooth("Saw", 1.0)).unwrap();
    engine
        .set_effect_instance(EffectInstance {
            name: "Strobe".into(),
            definition: "Saw".into(),
            targets: vec![group("Front")],
            channels: drives(&[("Level", Attribute::Red)]),
            ..EffectInstance::default()
        })
        .unwrap();
    engine.set_quantise(Quantise::None);
    Rig {
        engine,
        spot,
        other,
    }
}

fn scene<'a>(engine: &'a Engine, name: &str) -> &'a Scene {
    engine.scenes().iter().find(|s| s.name == name).unwrap()
}

fn control(name: &str) -> ScenePart {
    ScenePart::Control { name: name.into() }
}

/// A scene "Chorus" that holds only the fader Front at 100 %.
fn chorus(rig: &mut Rig) {
    let now = Instant::now();
    rig.engine.set_control_level("Front", 100.0);
    rig.engine.save_scene_as_new(now).unwrap();
    rig.engine.rename_scene("Scene 1", "Chorus").unwrap();
    let parts = [
        control("Haze"),
        ScenePart::Palette,
        ScenePart::Effect {
            name: "Strobe".into(),
        },
        ScenePart::Look { fixture: rig.spot },
        ScenePart::Look { fixture: rig.other },
    ];
    for part in &parts {
        rig.engine
            .set_scene_part("Chorus", part, false, now)
            .unwrap();
    }
    rig.engine
        .set_scene_fade("Chorus", Duration::from_secs(2))
        .unwrap();
}

// @req US-650, FR-1120, FR-1121, FR-1122
#[test]
fn a_recall_moves_the_faders_the_scene_holds_and_no_others() {
    let mut rig = rig();
    chorus(&mut rig);
    rig.engine.set_control_level("Front", 20.0);
    rig.engine.set_control_level("Haze", 40.0);
    let t0 = Instant::now();

    rig.engine.recall_scene("Chorus", t0).unwrap();

    rig.engine.tick(t0 + SEC);
    assert_eq!(rig.engine.control_level("Front"), Some(60.0), "half way");
    rig.engine.tick(t0 + 3 * SEC);
    assert_eq!(rig.engine.control_level("Front"), Some(100.0));
    assert_eq!(rig.engine.control_level("Haze"), Some(40.0));
    assert_eq!(rig.engine.groups()[0].master, 100.0);
}

// @req US-650, FR-1122
#[test]
fn a_fader_moved_during_the_fade_stays_at_the_hand_position() {
    let mut rig = rig();
    chorus(&mut rig);
    rig.engine.set_control_level("Front", 20.0);
    let t0 = Instant::now();
    rig.engine.recall_scene("Chorus", t0).unwrap();

    rig.engine.set_control_level("Front", 33.0);
    rig.engine.tick(t0 + 3 * SEC);

    assert_eq!(rig.engine.control_level("Front"), Some(33.0));
}

// @req US-650, FR-1123
#[test]
fn a_recall_starts_and_stops_only_the_effects_the_scene_holds() {
    let mut rig = rig();
    let now = Instant::now();
    rig.engine.start_effect("Strobe", now).unwrap();
    rig.engine.save_scene_as_new(now).unwrap();
    rig.engine.stop_effect("Strobe").unwrap();
    rig.engine.recall_scene("Default", now).unwrap();
    assert!(rig.engine.running_effects().is_empty(), "Default: stopped");

    rig.engine.recall_scene("Scene 1", now).unwrap();
    assert_eq!(rig.engine.running_effects(), ["Strobe"]);

    // A scene without the part leaves it running.
    rig.engine
        .set_scene_part("Default", &ScenePart::Palette, false, now)
        .unwrap_err();
    rig.engine
        .set_scene_part(
            "Scene 1",
            &ScenePart::Effect {
                name: "Strobe".into(),
            },
            false,
            now,
        )
        .unwrap();
    rig.engine.recall_scene("Scene 1", now).unwrap();
    assert_eq!(rig.engine.running_effects(), ["Strobe"]);
}

// @req US-650, FR-1121, FR-1148
#[test]
fn a_recall_releases_hand_holds_only_on_the_channels_its_look_holds() {
    let mut rig = rig();
    let t0 = Instant::now();
    rig.engine
        .set(&[rig.spot], Attribute::Intensity, Percent(100.0));
    rig.engine
        .save_scene("Verse", &[rig.spot], Duration::ZERO)
        .unwrap();
    rig.engine.set_channel(1, 1, 30).unwrap();
    rig.engine.set_channel(1, 3, 70).unwrap();

    rig.engine.recall_scene("Verse", t0).unwrap();

    let frame = rig.engine.frame_at(t0 + SEC);
    assert_eq!(frame.universe(1)[0], 255, "released and set to the look");
    assert_eq!(frame.universe(1)[2], 70, "still held");
    assert_eq!(rig.engine.set_channels(1), [3]);
}

// @req US-651, FR-1141
#[test]
fn a_value_set_by_hand_is_saved_into_the_look() {
    let mut rig = rig();
    let now = Instant::now();
    rig.engine.set_channel(1, 2, 128).unwrap();

    rig.engine.save_scene_as_new(now).unwrap();

    let red = scene(&rig.engine, "Scene 1")
        .values
        .iter()
        .find(|v| v.fixture == rig.spot && v.attribute == Attribute::Red)
        .expect("the hand-set channel is part of the look");
    assert!((red.level - 50.2).abs() < 0.1, "{}", red.level);
}

// @req US-651, FR-1125, FR-1129, FR-1130
#[test]
fn modified_follows_held_parts_and_save_takes_only_ticked_others() {
    let mut rig = rig();
    chorus(&mut rig);
    let t0 = Instant::now();
    rig.engine.recall_scene("Chorus", t0).unwrap();
    rig.engine.tick(t0 + 3 * SEC);
    assert!(
        !rig.engine.scene_modified(),
        "the fade itself does not count"
    );

    rig.engine.set_control_level("Haze", 25.0);
    assert!(!rig.engine.scene_modified(), "not held");
    assert_eq!(rig.engine.changed_parts(), [control("Haze")]);

    rig.engine.set_control_level("Front", 50.0);
    assert!(rig.engine.scene_modified());

    rig.engine.save_current_scene(&[], t0).unwrap();
    assert!(!rig.engine.scene_modified());
    assert_eq!(scene(&rig.engine, "Chorus").controls["Front"], 50.0);
    assert!(!scene(&rig.engine, "Chorus").controls.contains_key("Haze"));
    assert_eq!(rig.engine.changed_parts(), [control("Haze")]);

    rig.engine
        .save_current_scene(&[control("Haze")], t0)
        .unwrap();
    assert_eq!(scene(&rig.engine, "Chorus").controls["Haze"], 25.0);
    assert!(rig.engine.changed_parts().is_empty());
}

// @req US-651, FR-1131
#[test]
fn save_as_new_stores_every_part_with_the_next_number_and_the_fade_of_the_current_scene() {
    let mut rig = rig();
    chorus(&mut rig);
    let now = Instant::now();
    rig.engine.recall_scene("Chorus", now).unwrap();

    let name = rig.engine.save_scene_as_new(now).unwrap();

    assert_eq!(name, "Scene 1");
    assert_eq!(rig.engine.current_scene(), Some("Scene 1"));
    let saved = scene(&rig.engine, "Scene 1");
    assert_eq!(saved.fade_ms, 2000);
    assert!(saved.controls.contains_key("Haze"));
    assert!(saved.effects.contains_key("Strobe"));
    assert_eq!(saved.looks.len(), 2);
}

// @req US-652, FR-1134, FR-1147
#[test]
fn ticking_a_part_stores_its_present_setting_and_keep_only_leaves_the_looks_of_the_selection() {
    let mut rig = rig();
    chorus(&mut rig);
    let now = Instant::now();
    rig.engine.set_control_level("Haze", 70.0);
    rig.engine
        .set_scene_part("Chorus", &control("Haze"), true, now)
        .unwrap();
    assert_eq!(scene(&rig.engine, "Chorus").controls["Haze"], 70.0);
    rig.engine
        .set_scene_part("Chorus", &ScenePart::Look { fixture: rig.spot }, true, now)
        .unwrap();

    rig.engine
        .keep_only_fixtures("Chorus", &[rig.spot])
        .unwrap();

    let chorus = scene(&rig.engine, "Chorus");
    assert!(chorus.controls.is_empty() && chorus.effects.is_empty() && chorus.palette.is_none());
    assert_eq!(chorus.looks, [rig.spot]);
}

// @req US-653, FR-1126
#[test]
fn every_show_has_a_default_scene_that_follows_what_is_added_and_is_protected() {
    let mut rig = rig();
    assert_eq!(rig.engine.scenes()[0].name, "Default");
    let default = scene(&rig.engine, "Default");
    assert!(default.controls.contains_key("Front"));
    assert!(default.effects.contains_key("Strobe"));
    assert_eq!(default.looks, [rig.spot, rig.other]);

    assert!(rig.engine.rename_scene("Default", "Start").is_err());
    assert!(rig.engine.delete_scene("Default").is_err());
    assert!(
        rig.engine
            .set_scene_part("Default", &control("Front"), false, Instant::now())
            .is_err()
    );
    assert!(
        rig.engine
            .keep_only_fixtures("Default", &[rig.spot])
            .is_err()
    );
    assert!(rig.engine.save_scene("Default", &[rig.spot], SEC).is_err());
}

// @req US-653, FR-1127
#[test]
fn opening_a_show_recalls_its_default_scene_at_once() {
    let mut rig = rig();
    let now = Instant::now();
    rig.engine.set_control_level("Front", 50.0);
    rig.engine.recall_scene("Default", now).unwrap();
    rig.engine.set_control_level("Front", 50.0);
    rig.engine.save_current_scene(&[], now).unwrap();
    rig.engine.set_grand_master(Percent(60.0));
    let mut project = Project {
        name: "Show".into(),
        fixtures: rig.engine.fixtures().to_vec(),
        fixture_types: vec![fixture_type(
            "Dimmer",
            &[Attribute::Intensity, Attribute::Red],
        )],
        scenes: rig.engine.scenes().to_vec(),
        groups: rig.engine.groups().to_vec(),
        layouts: rig.engine.layouts().to_vec(),
        effects: rig.engine.effects().clone(),
        ..Project::default()
    };
    project.groups[0].master = 90.0;

    let mut engine = Engine::new();
    engine.open_project(&project, now, Duration::ZERO).unwrap();

    assert_eq!(engine.current_scene(), Some("Default"));
    assert_eq!(engine.control_level("Front"), Some(50.0));
    // The fader drives the intensity channels, under the master (FR-1228).
    assert_eq!(engine.groups()[0].master, 90.0);
    assert_eq!(engine.frame_at(now).universe(1)[0], 115);
}

// @req US-656, FR-1142
#[test]
fn a_show_file_of_the_format_before_scene_parts_is_refused() {
    assert_eq!(FORMAT_VERSION, 4);
    let old = br#"{"format": "dmx-studio-project", "version": 2, "name": "Old"}"#;

    let error = projects::from_file(old).unwrap_err();

    assert_eq!(error, ProjectError::OlderVersion { file: 2, server: 4 });
}

// @req US-656, FR-1144
#[test]
fn a_flash_of_a_scene_outputs_its_look_and_moves_no_control() {
    let mut rig = rig();
    chorus(&mut rig);
    rig.engine.set_control_level("Front", 10.0);

    rig.engine
        .press_flash(
            1,
            dmx_studio::engine::FlashTarget::Scene {
                name: "Chorus".into(),
            },
        )
        .unwrap();
    rig.engine.tick(Instant::now() + 5 * SEC);

    assert_eq!(rig.engine.control_level("Front"), Some(10.0));
}

// @req US-656, FR-1145
#[test]
fn a_crossfader_halfway_moves_the_faders_halfway() {
    let mut rig = rig();
    chorus(&mut rig);
    rig.engine.set_control_level("Front", 20.0);
    let now = Instant::now();
    rig.engine.set_next_scene(1, Some("Chorus"), now).unwrap();

    rig.engine.move_crossfader(1, Percent(50.0), now).unwrap();

    assert_eq!(rig.engine.control_level("Front"), Some(60.0));
}

// @req US-641, FR-1063
#[test]
fn previous_scene_recalls_the_scene_that_was_current_before() {
    let mut rig = rig();
    chorus(&mut rig);
    let now = Instant::now();
    rig.engine.recall_scene("Default", now).unwrap();
    rig.engine.recall_scene("Chorus", now).unwrap();

    rig.engine.recall_previous_scene(now).unwrap();

    assert_eq!(rig.engine.current_scene(), Some("Default"));
}

// @req US-641, FR-1065
#[test]
fn a_button_saves_only_where_the_show_allows_it() {
    let mut rig = rig();
    chorus(&mut rig);
    let now = Instant::now();
    rig.engine.recall_scene("Chorus", now).unwrap();
    rig.engine.tick(now + 3 * SEC);
    rig.engine.set_control_level("Front", 5.0);

    assert!(rig.engine.save_current_scene_from_button(now).is_err());
    assert_eq!(scene(&rig.engine, "Chorus").controls["Front"], 100.0);

    rig.engine.set_buttons_save(true);
    rig.engine.save_current_scene_from_button(now).unwrap();
    assert_eq!(scene(&rig.engine, "Chorus").controls["Front"], 5.0);
}

// @req US-656, FR-1140
#[test]
fn a_recalled_level_is_the_row_of_its_control_and_the_look_the_row_scenes() {
    let mut rig = rig();
    let now = Instant::now();
    rig.engine.set(&[rig.other], Attribute::Red, Percent(40.0));
    rig.engine.set_control_level("Front", 80.0);
    rig.engine.save_scene_as_new(now).unwrap();
    rig.engine.set_control_level("Front", 10.0);
    rig.engine.recall_scene("Scene 1", now).unwrap();
    rig.engine.tick(now + 3 * SEC);

    let report = rig.engine.flow(
        &FlowQuery::Fixtures {
            fixtures: vec![rig.other],
        },
        now + 3 * SEC,
    );

    let red = report.fixtures[0]
        .channels
        .iter()
        .find(|c| c.attribute == Attribute::Red)
        .unwrap();
    assert!(
        red.sources.iter().any(|s| s.kind == SourceKind::Scene),
        "the look: {:?}",
        red.sources
    );
}
