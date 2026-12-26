// Project files and the project folder (US-070, US-071, US-072, US-074).

use crate::common;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, SystemTime};

use common::temp_dir;
use dmx_studio::engine::{
    Animation, Attribute, Cell, Chain, ChainTarget, Curve, Device, DeviceKind, Effect, Fixture,
    FixtureId, FixtureType, Layer, Macro, MacroMapping, Mode, Modulation, PaletteRef, Param,
    Pattern, Quantise, Rgb, SavedChain, Scene, SceneTiming, SceneValue, Session, Shape, Speed,
    Split, Spread, Step, Target,
};
use dmx_studio::output::RouteSetting;
use dmx_studio::projects::{
    self, FORMAT, FORMAT_VERSION, FileEntry, Folder, MAX_FILE_BYTES, Newer, Project, ProjectError,
};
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

/// The project of `tests/data/projects/v1-gala.dmxstudio.json`.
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
        show_tempo: 120.0,
        session: Default::default(),
        effects: Default::default(),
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
    // @req FR-460, FR-546
    let chain = Chain {
        devices: vec![
            Device {
                id: 1,
                modulations: vec![Modulation {
                    target: 2,
                    param: Param::Limit,
                    amount: -30.0,
                }],
                ..Device::new(
                    "Slow saw",
                    DeviceKind::Animation {
                        shape: Shape::Sawtooth,
                        steps: 0,
                    },
                )
            },
            Device {
                id: 2,
                on: false,
                acts_on: vec![ChainTarget::GroupChannel {
                    channel: "Intensity".into(),
                }],
                limit: 60.0,
                speed: Speed::Seconds(3.0),
                ..Device::new(
                    "Limit",
                    DeviceKind::Effect {
                        effect: Effect::Limit,
                    },
                )
            },
        ],
        macros: vec![Macro {
            name: "Energy".into(),
            value: 40.0,
            mappings: vec![MacroMapping {
                device: 2,
                param: Param::Limit,
                low: 20.0,
                high: 80.0,
            }],
        }],
    };
    project.session = Session {
        quantise: Quantise::TwoBars,
        free_columns: vec!["FX".into()],
        chains: [("Front".to_string(), chain.clone())].into_iter().collect(),
        presets: vec![SavedChain {
            name: "Breathing".into(),
            chain,
        }],
    };
    let scene = &mut project.scenes[0];
    scene.clips.insert("FX".into(), Cell::Stop);
    let animations = vec![Animation {
        name: "Pulse".into(),
        target: Target::Group("Front".into()),
        pattern: Pattern::Steps {
            steps: vec![
                Step::Palette(PaletteRef {
                    palette: "Warm".into(),
                    colour: "Amber".into(),
                }),
                Step::Colour(Rgb {
                    red: 0.0,
                    green: 0.0,
                    blue: 100.0,
                }),
            ],
            transition: 0.5,
        },
        size: 80.0,
        cycle: Duration::from_millis(1500),
        offset: 0.25,
        spread: Spread::Mirrored,
        layer: Layer::Absolute,
        fade_in: Duration::from_millis(500),
        fade_out: Duration::from_secs(1),
    }];
    scene.clips.insert(
        "Front".into(),
        Cell::Clip {
            length_beats: 8,
            animations,
            script: None,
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

/// A format 1 file of an older server: two groups, "Verse" with a pulse on
/// the group "Front" and a chase on a fixture list, "Chorus" with values for
/// "Front" and no animations, "Out" with nothing.
fn older_file() -> Vec<u8> {
    let pulse = json!({
        "name": "Pulse",
        "target": { "Group": "Front" },
        "pattern": { "type": "Shape", "shape": "Sine", "attribute": "Intensity" },
        "size": 50.0,
        "cycle": { "secs": 2, "nanos": 0 },
        "offset": 0.0,
        "spread": "Forward",
        "layer": "Relative",
        "fade_in": { "secs": 0, "nanos": 0 },
        "fade_out": { "secs": 1, "nanos": 0 }
    });
    let mut chase = pulse.clone();
    chase["name"] = json!("Chase");
    chase["target"] = json!({ "Fixtures": [2] });
    let file = json!({
        "format": FORMAT,
        "version": 1,
        "name": "Old",
        "fixture_types": [],
        "fixtures": [],
        "scenes": [
            { "name": "Verse", "fade_ms": 0, "values": [], "animations": [pulse, chase] },
            { "name": "Chorus", "fade_ms": 0,
              "values": [{ "fixture": 1, "attribute": "Intensity", "level": 80.0 }] },
            { "name": "Out", "fade_ms": 0, "values": [] }
        ],
        "outputs": [],
        "levels": [],
        "groups": [
            { "name": "Front", "fixtures": [1] },
            { "name": "Back", "fixtures": [2] }
        ]
    });
    serde_json::to_vec(&file).unwrap()
}

// @req US-178, FR-522
#[test]
fn scene_animations_of_an_older_file_become_clips_of_their_columns() {
    let project = projects::from_file(&older_file()).expect("import");

    let verse = &project.scenes[0];
    let names = |column: &str| -> Vec<String> {
        verse.clips[column]
            .animations()
            .iter()
            .map(|a| a.name.clone())
            .collect()
    };
    assert_eq!(
        names("Front"),
        ["Pulse"],
        "the pulse goes to the group column"
    );
    assert_eq!(
        names("Animations"),
        ["Chase"],
        "the chase goes to a free column"
    );
    assert_eq!(project.session.free_columns, ["Animations"]);
    let Cell::Clip { length_beats, .. } = &verse.clips["Front"] else {
        panic!("Front holds a clip");
    };
    assert_eq!(*length_beats, 4, "a 2 s cycle at 120 BPM lasts 4 beats");
}

// @req US-178, FR-522
#[test]
fn scenes_without_a_columns_animations_get_a_stop_mark_there() {
    let project = projects::from_file(&older_file()).expect("import");

    let chorus = &project.scenes[1];
    let out = &project.scenes[2];
    assert!(
        !chorus.clips.contains_key("Front"),
        "Chorus has a look clip in Front, so it needs no stop mark"
    );
    assert_eq!(chorus.clips["Animations"], Cell::Stop);
    assert_eq!(out.clips["Front"], Cell::Stop);
    assert_eq!(out.clips["Animations"], Cell::Stop);
    assert!(!out.clips.contains_key("Back"), "no scene used Back");
}

// @req US-178, FR-522
#[test]
fn a_migrated_file_is_written_with_clips_only() {
    let project = projects::from_file(&older_file()).expect("import");

    let bytes = projects::to_file(&project).expect("export");

    let file: Value = serde_json::from_slice(&bytes).unwrap();
    for scene in file["scenes"].as_array().unwrap() {
        assert!(scene.get("animations").is_none(), "{scene}");
    }
    assert_eq!(projects::from_file(&bytes).expect("again"), project);
}

// --- Reading files (US-071, US-072) ---

// @req US-071, FR-153
#[test]
fn the_sample_file_reads_as_the_gala_project() {
    let project = projects::from_file(&data("v1-gala.dmxstudio.json")).expect("import");

    assert_eq!(project, gala());
}

// @req US-072, FR-156
#[test]
fn every_sample_file_of_a_released_format_version_imports() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/projects");
    let mut checked = 0;
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if !name.starts_with('v') || !name.ends_with(projects::FILE_SUFFIX) {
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
    let mut file: Value = serde_json::from_slice(&data("v1-gala.dmxstudio.json")).unwrap();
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

// @req US-072, FR-158
#[test]
fn a_damaged_file_is_refused() {
    let mut bytes = data("v1-gala.dmxstudio.json");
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
    let mut file: Value = serde_json::from_slice(&data("v1-gala.dmxstudio.json")).unwrap();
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
        .store_upload(&data("v1-gala.dmxstudio.json"))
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
        let mut file: Value = serde_json::from_slice(&data("v1-gala.dmxstudio.json")).unwrap();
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
        data("v1-gala.dmxstudio.json"),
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
        data("v1-gala.dmxstudio.json"),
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
