// Moving-head settings in project files: fine channels, invert and swap,
// named wheel positions (US-009, US-010, FR-225).

use std::path::Path;
use std::time::{Duration, Instant};

use dmx_studio::engine::Attribute::{ColorWheel, Intensity, Pan, Tilt};
use dmx_studio::engine::{
    ChannelDetail, Engine, Fixture, FixtureId, FixtureType, Mode, Percent, ValueRange,
};
use dmx_studio::projects::{self, Project};
use serde_json::{Value, json};

/// The level in percent that a 16-bit value stands for.
fn level16(value: u16) -> Percent {
    Percent(f32::from(value) / 65535.0 * 100.0)
}

fn fine_of(coarse: u16) -> ChannelDetail {
    ChannelDetail {
        fine_of: Some(coarse),
        ..ChannelDetail::default()
    }
}

/// A head with 16-bit pan and tilt (channels 1 to 4), a colour wheel with
/// "Deep blue" at 40 to 49 (channel 5) and intensity (channel 6).
fn head_type() -> FixtureType {
    FixtureType {
        name: "Spot 16".into(),
        modes: vec![Mode {
            name: "Extended".into(),
            channels: vec![Pan, Pan, Tilt, Tilt, ColorWheel, Intensity],
            details: vec![
                ChannelDetail::default(),
                fine_of(0),
                ChannelDetail::default(),
                fine_of(2),
                ChannelDetail {
                    ranges: vec![
                        ValueRange {
                            name: "Open".into(),
                            low: 0,
                            high: 9,
                        },
                        ValueRange {
                            name: "Deep blue".into(),
                            low: 40,
                            high: 49,
                        },
                    ],
                    ..ChannelDetail::default()
                },
                ChannelDetail::default(),
            ],
        }],
        ..Default::default()
    }
}

fn dimmer_type() -> FixtureType {
    FixtureType {
        name: "Generic dimmer".into(),
        modes: vec![Mode {
            name: "1 channel".into(),
            channels: vec![Intensity],
            details: Vec::new(),
        }],
        ..Default::default()
    }
}

fn fixture(id: u32, name: &str, t: &FixtureType, address: u16) -> Fixture {
    Fixture {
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
    }
}

/// A show with a head at address 1 that hangs with inverted pan and swapped
/// pan and tilt, and a dimmer at address 21.
fn show() -> Project {
    let (head, dimmer) = (head_type(), dimmer_type());
    Project {
        name: "Tour".into(),
        fixtures: vec![
            Fixture {
                invert_pan: true,
                swap: true,
                ..fixture(1, "Spot left", &head, 1)
            },
            fixture(2, "Front", &dimmer, 21),
        ],
        fixture_types: vec![head, dimmer],
        ..Project::default()
    }
}

/// `project` after saving it to a file and opening that file again.
fn reopened(project: &Project) -> Project {
    let bytes = projects::to_file(project).expect("export");
    projects::from_file(&bytes).expect("import")
}

/// An engine with `project` loaded.
fn engine_with(project: &Project) -> Engine {
    let mut engine = Engine::new();
    engine
        .load_project(project, Instant::now(), Duration::ZERO)
        .expect("load");
    engine
}

/// The output value of a channel (1 to 512) of universe 1 now.
fn output(engine: &Engine, channel: usize) -> u8 {
    engine.frame_at(Instant::now()).universe(1)[channel - 1]
}

// @req US-009, US-010, FR-037, FR-038, FR-225
#[test]
fn fine_channels_invert_swap_and_named_positions_import_unchanged() {
    let project = show();

    assert_eq!(reopened(&project), project);
}

// @req US-009, FR-036, FR-037, FR-225
#[test]
fn fine_channels_invert_and_swap_are_in_effect_after_reopening() {
    let mut engine = engine_with(&reopened(&show()));
    let head = FixtureId(1);

    engine.set(&[head], Pan, level16(0x1234));
    engine.set(&[head], Tilt, level16(0xABCD));

    let bytes: Vec<u8> = (1..=4).map(|channel| output(&engine, channel)).collect();
    assert_eq!(
        bytes,
        vec![0xAB, 0xCD, 0xED, 0xCB],
        "pan channels carry tilt, tilt channels carry the mirrored pan, both 16 bit"
    );
}

// @req US-010, FR-038, FR-225
#[test]
fn a_named_colour_wheel_position_is_chosen_by_name_after_reopening() {
    let mut engine = engine_with(&reopened(&show()));

    engine.choose_slot(&[FixtureId(1)], ColorWheel, "Deep blue");

    let colour = output(&engine, 5);
    assert!((40..=49).contains(&colour), "colour wheel is {colour}");
}

// @req US-009, US-010, FR-225
#[test]
fn moving_head_settings_are_written_only_where_they_are_set() {
    let bytes = projects::to_file(&show()).expect("export");
    let file: Value = serde_json::from_slice(&bytes).expect("export is JSON");

    let head = &file["fixtures"][0];
    assert_eq!(head["invert_pan"], json!(true), "{head}");
    assert_eq!(head["swap"], json!(true), "{head}");
    assert_eq!(head.get("invert_tilt"), None, "{head}");
    let details = &file["fixture_types"][0]["modes"][0]["details"];
    assert_eq!(details[1]["fine_of"], json!(0), "{details}");
    assert_eq!(
        details[4]["ranges"][1]["name"],
        json!("Deep blue"),
        "{details}"
    );
    let dimmer = &file["fixtures"][1];
    for field in ["invert_pan", "invert_tilt", "swap"] {
        assert_eq!(dimmer.get(field), None, "{dimmer}");
    }
    let dimmer_mode = &file["fixture_types"][1]["modes"][0];
    assert_eq!(dimmer_mode.get("details"), None, "{dimmer_mode}");
}

// @req US-010, FR-225
#[test]
fn a_format_1_file_without_moving_head_settings_opens_without_them() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/projects/v1-gala.dmxstudio.json");
    let bytes = std::fs::read(path).expect("test data");

    let project = projects::from_file(&bytes).expect("import");

    for fixture in &project.fixtures {
        assert!(
            !fixture.invert_pan && !fixture.invert_tilt && !fixture.swap,
            "{fixture:?}"
        );
    }
    let modes = project.fixture_types.iter().flat_map(|t| &t.modes);
    for mode in modes {
        assert!(mode.details.is_empty(), "{mode:?}");
    }
}
