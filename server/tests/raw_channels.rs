// Raw channels: channels of an imported fixture that dmx-studio has no
// attribute for (US-211, FR-560, ADR-0080).

use std::time::{Duration, Instant};

use dmx_studio::engine::{Attribute, Attribute::*, ChannelDetail, Engine, FixtureType, Mode};
use dmx_studio::import;

/// A par with intensity, a strobe channel without an attribute and red,
/// as the import gives it.
fn strobe_par() -> FixtureType {
    let detail = |name: &str| ChannelDetail {
        name: name.into(),
        ..Default::default()
    };
    FixtureType {
        name: "Strobe par".into(),
        modes: vec![Mode {
            name: "3 channel".into(),
            channels: vec![Intensity, Raw(2), Red],
            details: vec![detail(""), detail("Strobe"), detail("")],
        }],
        ..Default::default()
    }
}

// @req US-211, FR-560
#[test]
fn a_raw_channel_keeps_the_addresses_of_the_following_channels() {
    let mut engine = Engine::new();
    let id = engine
        .add_fixture("P", &strobe_par(), "3 channel", 1, 10)
        .unwrap();

    engine.set(&[id], Red, dmx_studio::engine::Percent(100.0));

    let universe = engine.frame().universe(1);
    assert_eq!(universe[11], 255, "red stays on channel 12");
    assert_eq!(universe[10], 0, "the strobe channel stays at its default");
}

// @req US-211, FR-560, FR-339
#[test]
fn a_raw_channel_set_by_hand_is_stored_in_a_scene_and_recalled() {
    let mut engine = Engine::new();
    let id = engine
        .add_fixture("P", &strobe_par(), "3 channel", 1, 10)
        .unwrap();
    engine.set_channel(1, 11, 200).unwrap();

    engine.save_scene("Strobe", &[id], Duration::ZERO).unwrap();
    engine.release_channel(1, 11).unwrap();
    assert_eq!(engine.frame().universe(1)[10], 0, "released");

    let scene = &engine.scenes()[0];
    assert!(
        scene
            .values
            .iter()
            .any(|v| v.fixture == id && v.attribute == Raw(2)),
        "the scene stores the raw channel: {:?}",
        scene.values
    );
    engine.recall_scene("Strobe", Instant::now()).unwrap();
    assert_eq!(engine.frame().universe(1)[10], 200, "recalled");
}

// @req US-211, FR-560
#[test]
fn an_imported_raw_channel_is_patched_and_output_like_any_channel() {
    let file = r#"{
        "name": "Strobe Bar",
        "availableChannels": {
            "Dimmer": { "capability": { "type": "Intensity" } },
            "Strobe": { "capability": { "type": "ShutterStrobe", "shutterEffect": "Strobe" } },
            "Red": { "capability": { "type": "ColorIntensity", "color": "Red" } }
        },
        "modes": [ { "name": "3ch", "channels": ["Dimmer", "Strobe", "Red"] } ]
    }"#;
    let bar = import::read("bar.json", file.as_bytes()).expect("imported");
    let mut engine = Engine::new();
    let id = engine.add_fixture("Bar", &bar, "3ch", 1, 1).unwrap();
    let patched = engine.fixtures().iter().find(|f| f.id == id).unwrap();
    assert_eq!(patched.channels, [Intensity, Raw(2), Red]);

    engine.set_channel(1, 2, 77).unwrap();

    assert_eq!(engine.frame().universe(1)[1], 77);
    assert!(
        Attribute::Raw(2).is_stepped(),
        "a raw channel jumps, it never fades through macros"
    );
}
