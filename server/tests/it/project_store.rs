// Several projects on one server (US-071, US-073, US-074; ADR-0035, R-25).

use crate::common;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use common::temp_path;
use dmx_studio::engine::{
    Attribute, Fixture, FixtureId, FixtureType, Mode, Scene, SceneTiming, SceneValue,
};
use dmx_studio::output::RouteSetting;
use dmx_studio::projects::{DEFAULT_SWITCH_FADE, OnClash, Outputs, Project, ProjectError};
use dmx_studio::store::ProjectStore;

fn show_file() -> std::path::PathBuf {
    temp_path("projects").with_extension("db")
}

fn open(path: &Path) -> ProjectStore {
    ProjectStore::open(path).expect("show file opens")
}

fn names(store: &ProjectStore) -> Vec<String> {
    store.list().into_iter().map(|p| p.name).collect()
}

fn art_net(target: &str) -> RouteSetting {
    RouteSetting::ArtNet {
        target: target.into(),
        port_address: 0,
    }
}

fn hazer_type() -> FixtureType {
    FixtureType {
        name: "Hazer 2000".into(),
        modes: vec![Mode {
            name: "1 channel".into(),
            channels: vec![Attribute::Intensity],
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// A project with one fixture of its own type, a scene and an output.
fn project(name: &str, scene: &str, output: &str) -> Project {
    let hazer = hazer_type();
    Project {
        name: name.into(),
        fixtures: vec![Fixture {
            id: FixtureId(1),
            name: "Haze".into(),
            type_name: hazer.name.clone(),
            mode: "1 channel".into(),
            universe: 1,
            address: 1,
            channels: vec![Attribute::Intensity],
            invert_pan: false,
            invert_tilt: false,
            swap: false,
        }],
        fixture_types: vec![hazer],
        scenes: vec![Scene {
            name: scene.into(),
            fade_ms: 0,
            values: vec![SceneValue {
                fixture: FixtureId(1),
                attribute: Attribute::Intensity,
                level: 40.0,
            }],
            colours: Vec::new(),
            clips: BTreeMap::new(),
            timing: SceneTiming::default(),
            ..Scene::default()
        }],
        outputs: BTreeMap::from([(1, art_net(output))]),
        levels: Vec::new(),
        fallback: None,
        groups: Vec::new(),
        palettes: Vec::new(),
        layouts: Vec::new(),
        placements: Vec::new(),
        midi_links: Vec::new(),
        master_timeout_s: Some(30),
        buttons_save: false,
        show_tempo: 120.0,
        session: Default::default(),
        effects: Default::default(),
        channel_mix: Vec::new(),
        mix_defaults: Default::default(),
        channel_orders: Default::default(),
        load_messages: Vec::new(),
        colour_names: Vec::new(),
        master_palette: None,
        palette_change: Default::default(),
        kept_colours: Vec::new(),
    }
}

// @req US-074, FR-161
#[test]
fn a_new_show_file_starts_with_one_active_empty_project() {
    let store = open(&show_file());

    let list = names(&store);
    assert_eq!(list.len(), 1);
    assert_eq!(store.active(), Some(list[0].clone()));
    assert!(store.load(&list[0]).unwrap().fixtures.is_empty());
}

// @req FR-029
#[test]
fn the_show_of_an_older_show_file_becomes_the_first_project() {
    // The layout before projects (layout 1, ADR-0013).
    let path = show_file();
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection
        .execute_batch(
            "CREATE TABLE scenes (position INTEGER NOT NULL, name TEXT PRIMARY KEY,
                                  fade_ms INTEGER NOT NULL, scene_values TEXT NOT NULL);
             INSERT INTO scenes VALUES (0, 'Ballad', 2000,
                 '[{\"fixture\":1,\"attribute\":\"Intensity\",\"level\":80.0}]');
             PRAGMA user_version = 1;",
        )
        .unwrap();
    drop(connection);

    let store = open(&path);

    let list = names(&store);
    assert_eq!(list.len(), 1);
    assert_eq!(store.active(), Some(list[0].clone()));
    let scenes: Vec<_> = store
        .load(&list[0])
        .unwrap()
        .scenes
        .into_iter()
        .map(|s| s.name)
        .collect();
    assert_eq!(scenes, vec!["Ballad"]);
}

// @req US-074, FR-161
#[test]
fn a_created_project_is_listed_without_fixtures() {
    let mut store = open(&show_file());

    store.create("Concert").unwrap();

    assert!(names(&store).contains(&"Concert".to_string()));
    assert!(store.load("Concert").unwrap().fixtures.is_empty());
}

// @req US-074, FR-161
#[test]
fn a_renamed_project_keeps_its_content() {
    let mut store = open(&show_file());
    store
        .import(
            project("Gala", "Ballad", "10.0.0.1"),
            Outputs::FromFile,
            None,
        )
        .unwrap();

    store.rename("Gala", "Gala 2027").unwrap();

    assert!(!names(&store).contains(&"Gala".to_string()));
    assert_eq!(store.load("Gala 2027").unwrap().scenes[0].name, "Ballad");
}

// @req US-074, FR-161
#[test]
fn a_project_that_is_not_active_can_be_deleted() {
    let mut store = open(&show_file());
    store.create("Concert").unwrap();

    store.delete("Concert").unwrap();

    assert!(!names(&store).contains(&"Concert".to_string()));
}

// @req US-074, FR-162
#[test]
fn the_active_project_cannot_be_deleted() {
    let mut store = open(&show_file());
    store.create("Gala").unwrap();
    store.set_active("Gala").unwrap();

    let error = store.delete("Gala").unwrap_err();

    assert_eq!(
        error,
        ProjectError::Active {
            name: "Gala".into()
        }
    );
    assert!(names(&store).contains(&"Gala".to_string()));
}

// @req US-071, FR-153
#[test]
fn an_imported_project_keeps_its_own_fixture_types_and_the_library_stays() {
    let mut store = open(&show_file());
    let library = store.library();

    store
        .import(
            project("Gala", "Ballad", "10.0.0.1"),
            Outputs::FromFile,
            None,
        )
        .unwrap();

    let types: Vec<_> = store
        .load("Gala")
        .unwrap()
        .fixture_types
        .into_iter()
        .map(|t| t.name)
        .collect();
    assert_eq!(types, vec!["Hazer 2000"]);
    assert_eq!(store.library(), library);
}

// @req US-071, FR-154
#[test]
fn an_import_can_keep_the_output_assignments_of_the_file() {
    let mut store = open(&show_file());

    store
        .import(
            project("Gala", "Ballad", "10.0.0.1"),
            Outputs::FromFile,
            None,
        )
        .unwrap();

    assert_eq!(
        store.load("Gala").unwrap().outputs,
        BTreeMap::from([(1, art_net("10.0.0.1"))])
    );
}

// @req US-071, FR-154
#[test]
fn an_import_can_take_the_output_assignments_of_the_active_project() {
    let mut store = open(&show_file());
    store
        .import(
            project("Venue", "House", "192.168.1.9"),
            Outputs::FromFile,
            None,
        )
        .unwrap();
    store.set_active("Venue").unwrap();

    store
        .import(
            project("Gala", "Ballad", "10.0.0.1"),
            Outputs::FromActive,
            None,
        )
        .unwrap();

    assert_eq!(
        store.load("Gala").unwrap().outputs,
        BTreeMap::from([(1, art_net("192.168.1.9"))])
    );
}

// @req US-071, FR-155
#[test]
fn an_import_with_an_existing_name_asks_before_changing_anything() {
    let mut store = open(&show_file());
    store
        .import(
            project("Gala", "Ballad", "10.0.0.1"),
            Outputs::FromFile,
            None,
        )
        .unwrap();

    let error = store
        .import(
            project("Gala", "Finale", "10.0.0.1"),
            Outputs::FromFile,
            None,
        )
        .unwrap_err();

    assert_eq!(
        error,
        ProjectError::NameExists {
            name: "Gala".into()
        }
    );
    assert_eq!(store.load("Gala").unwrap().scenes[0].name, "Ballad");
}

// @req US-071, FR-155
#[test]
fn an_import_as_a_copy_gets_a_new_name() {
    let mut store = open(&show_file());
    store
        .import(
            project("Gala", "Ballad", "10.0.0.1"),
            Outputs::FromFile,
            None,
        )
        .unwrap();

    let name = store
        .import(
            project("Gala", "Finale", "10.0.0.1"),
            Outputs::FromFile,
            Some(OnClash::Copy),
        )
        .unwrap();

    assert_eq!(name, "Gala (2)");
    assert_eq!(store.load("Gala").unwrap().scenes[0].name, "Ballad");
    assert_eq!(store.load("Gala (2)").unwrap().scenes[0].name, "Finale");
}

// @req US-071, FR-155
#[test]
fn an_import_can_replace_a_project_of_the_same_name() {
    let mut store = open(&show_file());
    store
        .import(
            project("Gala", "Ballad", "10.0.0.1"),
            Outputs::FromFile,
            None,
        )
        .unwrap();

    store
        .import(
            project("Gala", "Finale", "10.0.0.1"),
            Outputs::FromFile,
            Some(OnClash::Replace),
        )
        .unwrap();

    assert_eq!(store.load("Gala").unwrap().scenes[0].name, "Finale");
    assert_eq!(names(&store).iter().filter(|n| *n == "Gala").count(), 1);
}

// @req US-073, FR-029
#[test]
fn the_active_project_is_active_again_after_a_restart() {
    let path = show_file();
    let mut store = open(&path);
    store.create("Rehearsal").unwrap();
    store.set_active("Rehearsal").unwrap();
    drop(store);

    let store = open(&path);

    assert_eq!(store.active().as_deref(), Some("Rehearsal"));
}

// @req US-073, FR-160
#[test]
fn switching_returns_the_project_to_load() {
    let mut store = open(&show_file());
    store
        .import(
            project("Gala", "Ballad", "10.0.0.1"),
            Outputs::FromFile,
            None,
        )
        .unwrap();

    let loaded = store.set_active("Gala").unwrap();

    assert_eq!(loaded.name, "Gala");
    assert_eq!(loaded.scenes[0].name, "Ballad");
}

// @req US-074, FR-164
#[test]
fn a_fixture_type_of_a_project_can_be_added_to_the_library() {
    let mut store = open(&show_file());
    store
        .import(
            project("Gala", "Ballad", "10.0.0.1"),
            Outputs::FromFile,
            None,
        )
        .unwrap();
    store.create("Concert").unwrap();

    store.add_to_library("Gala", "Hazer 2000").unwrap();

    assert!(store.library().contains(&hazer_type()));
    assert!(store.load("Concert").unwrap().fixture_types.is_empty());
}

// @req US-073, FR-165
#[test]
fn the_switch_fade_takes_3_seconds_until_it_is_set() {
    let store = open(&show_file());

    assert_eq!(store.switch_fade(), DEFAULT_SWITCH_FADE);
    assert_eq!(DEFAULT_SWITCH_FADE, Duration::from_secs(3));
}

// @req US-073, FR-165
#[test]
fn a_switch_fade_of_zero_is_kept_over_a_restart() {
    let path = show_file();
    let mut store = open(&path);
    store.set_switch_fade(Duration::ZERO).unwrap();
    drop(store);

    assert_eq!(open(&path).switch_fade(), Duration::ZERO);
}
