// Project files and the project folder (US-070, US-071, US-072, US-074).

use crate::common;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use common::temp_dir;
use dmx_studio::engine::{
    self, Attribute, Cell, Curve, Engine, Fixture, FixtureId, FixtureType, Mode, Quantise, Scene,
    SceneTiming, SceneValue, Session, Split,
};
use dmx_studio::output::RouteSetting;
use dmx_studio::projects::{
    self, FORMAT, FORMAT_VERSION, FileEntry, Folder, MAX_FILE_BYTES, Newer, Outputs, Project,
    ProjectError,
};
use dmx_studio::startup;
use dmx_studio::store::ProjectStore;
use serde_json::{Value, json};

fn data(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/projects")
        .join(name);
    std::fs::read(path).expect("test data")
}

fn mode(name: &str, channels: &[Attribute]) -> Mode {
    Mode {
        name: name.into(),
        channels: channels.to_vec(),
        ..Default::default()
    }
}

/// The project of `tests/data/projects/v5-gala.dmxstudio.json`.
fn gala() -> Project {
    use Attribute::{Blue, Green, Intensity, Red};
    let dimmer = FixtureType {
        name: "Generic dimmer".into(),
        modes: vec![mode("1 channel", &[Intensity])],
        ..Default::default()
    };
    let rgb = FixtureType {
        name: "Stage RGB".into(),
        modes: vec![mode("3 channels", &[Red, Green, Blue])],
        ..Default::default()
    };
    let fixture = |id, name: &str, t: &FixtureType, address| Fixture {
        id: FixtureId(id),
        name: name.into(),
        type_name: t.name.clone(),
        mode: t.modes[0].name.clone(),
        universe: 1,
        address,
        channels: t.modes[0].channels.clone(),
        invert_pan: false,
        invert_tilt: false,
        swap: false,
    };
    Project {
        name: "Gala".into(),
        fixtures: vec![
            fixture(1, "Front left", &dimmer, 1),
            fixture(2, "Wash", &rgb, 10),
        ],
        fixture_types: vec![dimmer, rgb],
        scenes: vec![Scene {
            name: "Ballad".into(),
            fade_ms: 2000,
            values: vec![SceneValue {
                fixture: FixtureId(1),
                attribute: Intensity,
                level: 80.0,
            }],
            colours: Vec::new(),
            clips: BTreeMap::new(),
            timing: SceneTiming::default(),
            ..Scene::default()
        }],
        outputs: BTreeMap::from([(
            1,
            RouteSetting::ArtNet {
                target: "192.168.1.50".into(),
                port_address: 0,
            },
        )]),
        levels: vec![SceneValue {
            fixture: FixtureId(1),
            attribute: Intensity,
            level: 50.0,
        }],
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
        ..Project::default()
    }
}

fn exported(project: &Project) -> Value {
    let bytes = projects::to_file(project).expect("export");
    serde_json::from_slice(&bytes).expect("export is JSON")
}

// --- Export (US-070) ---

// @req US-070, FR-150
#[test]
fn an_export_is_one_json_file_with_format_and_version() {
    let file = exported(&gala());

    assert_eq!(file["format"], json!(FORMAT));
    assert_eq!(file["version"], json!(FORMAT_VERSION));
    assert_eq!(file["name"], json!("Gala"));
}

// @req US-070, FR-150
#[test]
fn an_export_contains_the_fixture_types_of_the_project() {
    let file = exported(&gala());

    let names: Vec<_> = file["fixture_types"]
        .as_array()
        .expect("fixture types")
        .iter()
        .map(|t| t["name"].clone())
        .collect();
    assert_eq!(names, vec![json!("Generic dimmer"), json!("Stage RGB")]);
}

// @req US-070, FR-150
#[test]
fn an_export_contains_the_output_assignments() {
    let file = exported(&gala());

    assert_eq!(file["outputs"][0]["universe"], json!(1));
    assert_eq!(file["outputs"][0]["route"]["target"], json!("192.168.1.50"));
}

// @req US-070, FR-150
#[test]
fn an_export_contains_no_settings_of_the_server() {
    let file = exported(&gala());

    let keys: Vec<&str> = file
        .as_object()
        .expect("object")
        .keys()
        .map(String::as_str)
        .collect();
    for server_setting in ["web_port", "network", "master_device", "switch_fade"] {
        assert!(!keys.contains(&server_setting), "{server_setting} exported");
    }
}

// @req US-070, NFR-025
#[test]
fn an_exported_project_imports_unchanged() {
    let project = gala();

    let bytes = projects::to_file(&project).expect("export");
    let imported = projects::from_file(&bytes).expect("import");

    assert_eq!(imported, project);
}

// @req US-070, FR-150, NFR-025
#[test]
fn an_exported_fallback_look_imports_unchanged() {
    let project = Project {
        fallback: Some("Ballad".into()),
        ..gala()
    };

    let bytes = projects::to_file(&project).expect("export");

    assert_eq!(projects::from_file(&bytes).expect("import"), project);
}

// @req US-044, US-178, FR-442, FR-110, NFR-025
#[test]
fn an_exported_scene_keeps_its_clips_and_timing() {
    let mut project = gala();
    project.show_tempo = 96.0;
    project.session = Session {
        quantise: Quantise::TwoBars,
        free_columns: vec!["FX".into()],
    };
    let scene = &mut project.scenes[0];
    scene.clips.insert("FX".into(), Cell::Stop);
    scene.clips.insert(
        "Front".into(),
        Cell::Effect {
            instance: "Pulse".into(),
        },
    );
    scene.timing = SceneTiming {
        colour: Some(Split {
            delay: Duration::from_secs(1),
            fade: Duration::from_secs(3),
        }),
        curve: Curve::SCurve,
        no_move_in_black: true,
        ..SceneTiming::default()
    };

    let bytes = projects::to_file(&project).expect("export");

    assert_eq!(projects::from_file(&bytes).expect("import"), project);
}

/// A file with everything that effects replace:
/// scene animations, animation and script clips, device chains with an
/// expression device, saved chains, links and the "Stop all animations"
/// function. "Chorus" has values for the group "Front".
fn older_file() -> Vec<u8> {
    let pulse = json!({
        "name": "Pulse",
        "target": { "Group": "Front" },
        "pattern": { "type": "Shape", "shape": "Sine", "attribute": "Intensity" },
        "size": 50.0
    });
    let chain = json!({ "devices": [
        { "id": 1, "kind": { "type": "Expression", "formula": "1" } },
        { "id": 2, "kind": { "type": "Effect", "effect": "Limit" } }
    ], "macros": [] });
    let control = |name: &str, x: u8, targets: Value| {
        json!({
            "name": name, "kind": "Button", "x": x, "y": 1, "w": 1, "h": 1,
            "targets": targets
        })
    };
    let file = json!({
        "format": FORMAT,
        "version": FORMAT_VERSION,
        "name": "Old",
        "fixture_types": [],
        "fixtures": [],
        "scenes": [
            { "name": "Verse", "fade_ms": 0, "values": [], "animations": [pulse, pulse],
              "clips": {
                  "Front": { "type": "Clip", "length_beats": 4, "animations": [pulse] },
                  "Back": { "type": "Clip", "length_beats": 0,
                            "script": { "formula": "1", "attribute": "Intensity",
                                        "layer": "Absolute" } },
                  "FX": { "type": "Stop" }
              } },
            { "name": "Chorus", "fade_ms": 0,
              "values": [{ "fixture": 1, "attribute": "Intensity", "level": 80.0 }] }
        ],
        "outputs": [],
        "levels": [],
        "groups": [ { "name": "Front", "fixtures": [1] } ],
        "session": { "quantise": "Bar", "free_columns": ["FX"],
                     "chains": { "Front": chain },
                     "presets": [{ "name": "Breathing", "chain": chain }] },
        "layouts": [{ "name": "Desk", "columns": 8, "pages": [{ "name": "One", "controls": [
            control("Wave", 1, json!([
                { "type": "Animation", "name": "Pulse", "animation": pulse },
                { "type": "Scene", "name": "Chorus" }
            ])),
            control("Energy", 2, json!([{ "type": "Macro", "column": "Front", "name": "E" }])),
            control("Stop", 3, json!([
                { "type": "Function", "function": "StopAllAnimations" }
            ]))
        ] }] }],
        "midi_links": [{
            "input": { "device": "Pad", "kind": "Note", "channel": 1, "number": 1 },
            "link": { "type": "Animation", "name": "Pulse" }
        }]
    });
    serde_json::to_vec(&file).unwrap()
}

// @req US-071, FR-225
#[test]
fn an_older_file_loads_without_what_effects_replace_and_says_what_was_left_out() {
    let project = projects::from_file(&older_file()).expect("import");

    let lines: Vec<&str> = project
        .load_messages
        .iter()
        .map(|m| m.split(':').next().unwrap())
        .collect();
    assert_eq!(
        lines,
        [
            "Left out 3 animation(s)",
            "Left out 1 device chain(s)",
            "Left out 1 saved device chain(s)",
            "Left out 2 expression device(s)",
            "Left out 1 clip script(s)",
            "Left out 3 control or MIDI link(s) to animations or macros",
        ]
    );
    let verse = &project.scenes[0];
    assert_eq!(verse.clips.keys().collect::<Vec<_>>(), ["FX"]);
    assert_eq!(project.session.free_columns, ["FX"]);
    let controls = &project.layouts[0].pages[0].controls;
    assert_eq!(controls.len(), 3, "the controls stay");
    assert!(project.midi_links.is_empty());
    let written = String::from_utf8(projects::to_file(&project).unwrap()).unwrap();
    for gone in [
        "animations",
        "\"Animation\"",
        "Macro",
        "chains",
        "presets",
        "\"Clip\"",
        "StopAllAnimations",
    ] {
        assert!(!written.contains(gone), "{gone} is still written");
    }
    assert!(written.contains("StopAllEffects"));
}

// @req US-178, FR-522
#[test]
fn the_scene_values_of_an_older_file_are_the_look_clips_of_their_columns() {
    let project = projects::from_file(&older_file()).expect("import");
    let mut engine = Engine::new();
    engine
        .load_project(&project, Instant::now(), Duration::ZERO)
        .unwrap();
    engine.set_quantise(Quantise::None);

    engine
        .launch_clip("Front", "Chorus", Instant::now())
        .unwrap();

    assert_eq!(engine.playing("Front"), Some("Chorus"));
}

// @req US-178, FR-522, FR-225
#[test]
fn an_older_file_written_again_reads_without_a_message() {
    let project = projects::from_file(&older_file()).expect("import");

    let bytes = projects::to_file(&project).expect("export");

    let again = projects::from_file(&bytes).expect("again");
    assert!(again.load_messages.is_empty(), "{:?}", again.load_messages);
    assert_eq!(again.scenes, project.scenes);
}

// --- Reading files (US-071, US-072) ---

// @req US-071, FR-153
#[test]
fn the_sample_file_reads_as_the_gala_project() {
    let project = projects::from_file(&data("v5-gala.dmxstudio.json")).expect("import");

    assert_eq!(project, gala());
}

// @req US-072, FR-153
#[test]
fn every_sample_file_of_the_current_format_version_imports() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/projects");
    let mut checked = 0;
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let current = format!("v{FORMAT_VERSION}-");
        if !name.starts_with(&current) || !name.ends_with(projects::FILE_SUFFIX) {
            continue;
        }
        let result = projects::from_file(&std::fs::read(&path).unwrap());
        assert!(result.is_ok(), "{name}: {:?}", result.err());
        checked += 1;
    }
    assert!(checked >= 1);
}

// @req US-072, FR-157
#[test]
fn a_file_of_a_newer_version_is_refused_naming_both_versions() {
    let mut file: Value = serde_json::from_slice(&data("v5-gala.dmxstudio.json")).unwrap();
    file["version"] = json!(FORMAT_VERSION + 1);

    let error = projects::from_file(file.to_string().as_bytes()).unwrap_err();

    assert_eq!(
        error,
        ProjectError::NewerVersion {
            file: FORMAT_VERSION + 1,
            server: FORMAT_VERSION
        }
    );
    let message = error.to_string();
    assert!(
        message.contains(&(FORMAT_VERSION + 1).to_string()),
        "{message}"
    );
    assert!(message.contains(&FORMAT_VERSION.to_string()), "{message}");
}

// @req US-072, FR-1075
#[test]
fn a_file_of_an_older_version_is_refused_naming_both_versions() {
    let mut file: Value = serde_json::from_slice(&data("v5-gala.dmxstudio.json")).unwrap();
    file["version"] = json!(1);

    let error = projects::from_file(file.to_string().as_bytes()).unwrap_err();

    assert_eq!(
        error,
        ProjectError::OlderVersion {
            file: 1,
            server: FORMAT_VERSION
        }
    );
    let message = error.to_string();
    assert!(message.contains("format version 1"), "{message}");
    assert!(
        message.contains(&format!("version {FORMAT_VERSION}")),
        "{message}"
    );
}

// @req US-896, FR-1604
#[test]
fn format_four_is_refused_for_format_six_and_keeps_the_open_show() {
    let mut engine = Engine::new();
    let before = gala();
    engine
        .open_project(&before, Instant::now(), Duration::ZERO)
        .unwrap();
    let open_scenes = engine.scenes().to_vec();
    let mut old = exported(&before);
    old["version"] = json!(4);
    old["name"] = json!("Old show");

    let result = projects::from_file(old.to_string().as_bytes());
    if let Ok(candidate) = &result {
        engine
            .open_project(candidate, Instant::now(), Duration::ZERO)
            .unwrap();
    }
    let error = result.unwrap_err();
    assert_eq!(error, ProjectError::OlderVersion { file: 4, server: 6 });
    let message = error.to_string();
    assert!(message.contains("version 4"), "{message}");
    assert!(message.contains("version 6"), "{message}");
    assert_eq!(engine.scenes(), open_scenes.as_slice());
}

// @req US-896, FR-1604
#[test]
fn new_show_exports_as_format_six() {
    assert_eq!(FORMAT_VERSION, 6);
    assert_eq!(exported(&gala())["version"], 6);
}

// A file of a project with the output on reads as before (show format 5).
// @req FR-1632, US-909
#[test]
fn a_new_project_and_a_file_without_the_switch_have_the_output_on() {
    let path = temp_dir("output-switch-default").join("show.db");
    let mut store = ProjectStore::open(&path).unwrap();
    store.create("Tour").unwrap();
    let file = exported(&gala());
    assert!(file.get("output_enabled").is_none(), "on is not written");
    let without = projects::from_file(&serde_json::to_vec(&file).unwrap()).unwrap();
    store.import(without, Outputs::FromFile, None).unwrap();

    for name in ["Tour", "Gala"] {
        assert!(
            exported(&store.load(name).unwrap())
                .get("output_enabled")
                .is_none()
        );
        store.set_active(name).unwrap();
        // The output is not run: without assigned outputs it would broadcast.
        let start = startup::restore(&store).unwrap();
        assert!(start.output.is_enabled(), "{name}");
    }
}

// @req FR-1632, US-909
#[test]
fn export_and_import_keep_the_output_off() {
    let mut file = exported(&gala());
    file["output_enabled"] = json!(false);
    let imported = projects::from_file(&serde_json::to_vec(&file).unwrap())
        .expect("a file with the output off");
    let path = temp_dir("output-switch-off").join("show.db");
    let mut store = ProjectStore::open(&path).unwrap();
    let name = store.import(imported, Outputs::FromFile, None).unwrap();

    let stored = store.load(&name).unwrap();
    assert_eq!(exported(&stored)["output_enabled"], json!(false));
    store.set_active(&name).unwrap();
    assert!(!startup::restore(&store).unwrap().output.is_enabled());
}

// @req FR-1075
#[test]
fn a_stored_project_of_an_older_version_is_refused_and_left_unchanged() {
    let path = temp_dir("older-store").join("show.db");
    let mut store = ProjectStore::open(&path).unwrap();
    store.import(gala(), Outputs::FromFile, None).unwrap();
    store.set_active("Gala").unwrap();
    let older = String::from_utf8(data("v4-gala.dmxstudio.json"))
        .unwrap()
        .replace("\"version\": 4", "\"version\": 1");
    let database = rusqlite::Connection::open(&path).unwrap();
    database
        .execute("UPDATE projects SET data = ?1", [&older])
        .unwrap();
    let stored = || -> String {
        database
            .query_row("SELECT data FROM projects WHERE name = 'Gala'", [], |row| {
                row.get(0)
            })
            .unwrap()
    };

    let error = store.load("Gala").unwrap_err();
    assert!(
        matches!(error, ProjectError::OlderVersion { file: 1, .. }),
        "{error:?}"
    );

    // Neither the start of the server nor what it keeps afterwards writes
    // over the project.
    let start = startup::restore(&store).unwrap();
    let running = engine::spawn(start.engine, start.output);
    let state = running.handle().state().borrow().clone();
    running.stop();
    store.save_state(&state).unwrap();
    assert_eq!(stored(), older);

    // Another project can still be imported and opened.
    let mut other = gala();
    other.name = "New".into();
    store.import(other, Outputs::FromActive, None).unwrap();
    store.set_active("New").unwrap();
    assert_eq!(stored(), older);
}

// @req US-072, FR-158
#[test]
fn a_damaged_file_is_refused() {
    let mut bytes = data("v5-gala.dmxstudio.json");
    bytes.truncate(bytes.len() / 2);

    let error = projects::from_file(&bytes).unwrap_err();

    assert!(
        matches!(error, ProjectError::Unreadable { .. }),
        "{error:?}"
    );
}

// @req US-072, FR-158
#[test]
fn a_json_file_that_is_no_project_file_is_refused() {
    let error = projects::from_file(br#"{"format": "something else", "version": 1}"#).unwrap_err();

    assert!(
        matches!(error, ProjectError::Unreadable { .. }),
        "{error:?}"
    );
}

// @req US-072, FR-158, NFR-025
#[test]
fn a_file_with_unknown_fields_is_refused_instead_of_dropping_them() {
    let mut file: Value = serde_json::from_slice(&data("v5-gala.dmxstudio.json")).unwrap();
    file["fixtures"][0]["colour_temperature"] = json!(3200);

    let error = projects::from_file(file.to_string().as_bytes()).unwrap_err();

    assert!(
        matches!(error, ProjectError::Unreadable { .. }),
        "{error:?}"
    );
    assert!(error.to_string().contains("colour_temperature"), "{error}");
}

// @req US-071, NFR-011
#[test]
fn a_file_larger_than_50_mb_is_refused_before_it_is_parsed() {
    let bytes = vec![b' '; MAX_FILE_BYTES + 1];

    let error = projects::from_file(&bytes).unwrap_err();

    assert_eq!(
        error,
        ProjectError::TooLarge {
            bytes: MAX_FILE_BYTES + 1
        }
    );
}

// --- The project folder (US-071, US-072) ---

// @req US-071, FR-151
#[test]
fn an_upload_is_stored_in_the_project_folder_under_its_project_name() {
    let folder = Folder::new(temp_dir("upload"));

    let entry = folder
        .store_upload(&data("v5-gala.dmxstudio.json"))
        .expect("stored");

    assert_eq!(entry.file_name, "Gala.dmxstudio.json");
    assert!(folder.root().join("Gala.dmxstudio.json").is_file());
}

// @req US-071, NFR-026
#[test]
fn an_upload_with_a_path_as_project_name_stays_inside_the_folder() {
    let root = temp_dir("escape");
    let folder = Folder::new(root.join("projects"));
    std::fs::create_dir_all(folder.root()).unwrap();
    for name in [
        "../../escape",
        "..\\..\\escape",
        "/etc/escape",
        "C:\\escape",
    ] {
        let mut file: Value = serde_json::from_slice(&data("v5-gala.dmxstudio.json")).unwrap();
        file["name"] = json!(name);

        let entry = folder
            .store_upload(file.to_string().as_bytes())
            .unwrap_or_else(|e| panic!("{name}: {e}"));

        let stored = folder.root().join(&entry.file_name);
        assert!(stored.is_file(), "{name}: {}", stored.display());
        assert_eq!(
            stored.parent().unwrap().canonicalize().unwrap(),
            folder.root().canonicalize().unwrap(),
            "{name}"
        );
    }
    let outside: Vec<_> = std::fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(outside, vec![std::ffi::OsString::from("projects")]);
}

// @req US-072, FR-158
#[test]
fn a_damaged_upload_is_refused_and_not_stored() {
    let folder = Folder::new(temp_dir("damaged"));

    let error = folder.store_upload(b"{ not json").unwrap_err();

    assert!(
        matches!(error, ProjectError::Unreadable { .. }),
        "{error:?}"
    );
    assert_eq!(std::fs::read_dir(folder.root()).unwrap().count(), 0);
}

// @req US-071, FR-152
#[test]
fn a_file_copied_into_the_folder_is_listed_without_a_restart() {
    let folder = Folder::new(temp_dir("list"));
    assert!(folder.list().unwrap().is_empty());

    std::fs::write(
        folder.root().join("Gala.dmxstudio.json"),
        data("v5-gala.dmxstudio.json"),
    )
    .unwrap();

    let names: Vec<_> = folder
        .list()
        .unwrap()
        .into_iter()
        .map(|e| e.file_name)
        .collect();
    assert_eq!(names, vec!["Gala.dmxstudio.json"]);
}

// @req US-071, FR-153
#[test]
fn a_file_of_the_folder_is_read_as_a_project() {
    let folder = Folder::new(temp_dir("read"));
    std::fs::write(
        folder.root().join("Gala.dmxstudio.json"),
        data("v5-gala.dmxstudio.json"),
    )
    .unwrap();

    let project = folder.read("Gala.dmxstudio.json").expect("read");

    assert_eq!(project, gala());
}

// @req US-072, FR-158
#[test]
fn a_damaged_file_of_the_folder_is_refused_with_its_name_and_the_reason() {
    let folder = Folder::new(temp_dir("broken"));
    std::fs::write(
        folder.root().join("broken.dmxstudio.json"),
        b"{ \"format\": ",
    )
    .unwrap();

    let error = folder.read("broken.dmxstudio.json").unwrap_err();

    let ProjectError::Unreadable { file, reason } = &error else {
        panic!("{error:?}");
    };
    assert_eq!(file.as_deref(), Some("broken.dmxstudio.json"));
    assert!(!reason.is_empty());
}

// --- The project list (US-074) ---

fn file(name: &str, modified: SystemTime) -> FileEntry {
    FileEntry {
        file_name: name.into(),
        modified,
    }
}

// @req US-074, FR-163
#[test]
fn the_list_shows_that_the_project_on_the_server_is_newer_than_its_file() {
    let now = SystemTime::now();
    let stored = vec![("Gala".to_string(), now)];
    let files = vec![file("Gala.dmxstudio.json", now - Duration::from_secs(3600))];

    let list = projects::listing(&stored, &files);

    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "Gala");
    assert_eq!(list[0].file.as_deref(), Some("Gala.dmxstudio.json"));
    assert_eq!(list[0].newer, Some(Newer::Stored));
}

// @req US-074, FR-163
#[test]
fn the_list_shows_that_a_file_is_newer_than_the_project_on_the_server() {
    let now = SystemTime::now();
    let stored = vec![("Gala".to_string(), now - Duration::from_secs(3600))];
    let files = vec![file("Gala.dmxstudio.json", now)];

    let list = projects::listing(&stored, &files);

    assert_eq!(list[0].newer, Some(Newer::File));
}

// @req US-071, FR-152
#[test]
fn the_list_holds_the_projects_of_the_server_and_the_files_of_the_folder() {
    let now = SystemTime::now();
    let stored = vec![("Rehearsal".to_string(), now)];
    let files = vec![file("Gala.dmxstudio.json", now)];

    let list = projects::listing(&stored, &files);

    let rows: Vec<_> = list
        .iter()
        .map(|e| {
            (
                e.name.as_str(),
                e.stored.is_some(),
                e.file.is_some(),
                e.newer,
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            ("Gala", false, true, None),
            ("Rehearsal", true, false, None)
        ]
    );
}

// @req US-903, FR-1622, FR-1075
#[test]
fn saving_a_stored_format_five_project_writes_six_and_protects_four_and_seven() {
    let path = temp_dir("page-size-store").join("show.db");
    let mut store = ProjectStore::open(&path).unwrap();
    store.import(gala(), Outputs::FromFile, None).unwrap();
    store.set_active("Gala").unwrap();
    let database = rusqlite::Connection::open(&path).unwrap();
    for version in [4, 7, 5] {
        let mut file = exported(&gala());
        file["version"] = json!(version);
        let before = file.to_string();
        database
            .execute(
                "UPDATE projects SET data = ?1 WHERE name = 'Gala'",
                [&before],
            )
            .unwrap();
        assert_eq!(store.load("Gala").is_ok(), version == 5);
        store
            .save_state(&dmx_studio::engine::State::default())
            .unwrap();
        let after: String = database
            .query_row("SELECT data FROM projects WHERE name = 'Gala'", [], |row| {
                row.get(0)
            })
            .unwrap();
        if version == 5 {
            assert_eq!(serde_json::from_str::<Value>(&after).unwrap()["version"], 6);
        } else {
            assert_eq!(after, before);
        }
    }
}
