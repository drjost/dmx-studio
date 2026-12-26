// Describing a new fixture type in dmx-studio (US-083).

use crate::common;

use common::temp_path;
use dmx_studio::engine::Attribute::{Blue, Gobo, Green, Intensity, Red};
use dmx_studio::engine::{
    Attribute, ChannelDetail, Engine, FixtureType, Mode, Percent, ValueRange,
};
use dmx_studio::store::ProjectStore;

fn store() -> ProjectStore {
    ProjectStore::open(&temp_path("fixture-editor").with_extension("db")).unwrap()
}

fn mode(name: &str, channels: &[Attribute]) -> Mode {
    Mode {
        name: name.into(),
        channels: channels.to_vec(),
        ..Default::default()
    }
}

/// "Club Bar" by "Own" with the mode "4ch": intensity, red, green, blue.
fn club_bar() -> FixtureType {
    FixtureType {
        manufacturer: "Own".into(),
        name: "Club Bar".into(),
        modes: vec![mode("4ch", &[Intensity, Red, Green, Blue])],
        ..Default::default()
    }
}

/// A type with the mode "Gobo": one gobo channel whose range "open" is
/// `low` to `high`.
fn gobo_spot(low: u16, high: u16) -> FixtureType {
    FixtureType {
        manufacturer: "Own".into(),
        name: "Gobo Spot".into(),
        modes: vec![Mode {
            details: vec![ChannelDetail {
                ranges: vec![ValueRange {
                    name: "open".into(),
                    low,
                    high,
                }],
                ..Default::default()
            }],
            ..mode("Gobo", &[Gobo])
        }],
        ..Default::default()
    }
}

// @req US-083, FR-177
#[test]
fn a_saved_fixture_type_is_in_the_library() {
    let mut store = store();

    store.save_fixture_type(&club_bar()).expect("saved");

    assert!(store.library().contains(&club_bar()));
}

// @req US-083, FR-177, FR-178, FR-179
#[test]
fn a_saved_fixture_type_keeps_its_versions_fine_channels_defaults_and_ranges_over_a_restart() {
    let path = temp_path("fixture-editor").with_extension("db");
    let mut dimmer = FixtureType {
        version: Some("v2".into()),
        modes: vec![Mode {
            details: vec![
                ChannelDetail {
                    default: 255,
                    ..Default::default()
                },
                ChannelDetail {
                    fine_of: Some(0),
                    ..Default::default()
                },
            ],
            ..mode("16 bit", &[Intensity, Intensity])
        }],
        ..club_bar()
    };
    dimmer.name = "Fine Dimmer".into();
    let mut store = ProjectStore::open(&path).unwrap();
    store.save_fixture_type(&dimmer).unwrap();
    store.save_fixture_type(&gobo_spot(0, 9)).unwrap();
    drop(store);

    let library = ProjectStore::open(&path).unwrap().library();

    assert!(library.contains(&dimmer), "16-bit dimmer lost or changed");
    assert!(library.contains(&gobo_spot(0, 9)), "gobo ranges lost");
}

// @req US-083, FR-178
#[test]
fn a_channel_sends_its_default_value_until_it_is_set() {
    let shutter = FixtureType {
        modes: vec![Mode {
            details: vec![
                ChannelDetail::default(),
                ChannelDetail {
                    default: 255,
                    ..Default::default()
                },
            ],
            ..mode("2ch", &[Red, Intensity])
        }],
        ..club_bar()
    };
    let mut engine = Engine::new();

    engine.add_fixture("Bar", &shutter, "2ch", 1, 1).unwrap();

    let values = engine.frame().universe(1);
    assert_eq!(values[0], 0);
    assert_eq!(values[1], 255, "intensity sends its default");
}

// @req US-083, FR-178
#[test]
fn a_coarse_and_a_fine_channel_send_one_16_bit_value() {
    let dimmer = FixtureType {
        modes: vec![Mode {
            details: vec![
                ChannelDetail::default(),
                ChannelDetail {
                    fine_of: Some(0),
                    ..Default::default()
                },
            ],
            ..mode("16 bit", &[Intensity, Intensity])
        }],
        ..club_bar()
    };
    let mut engine = Engine::new();
    let id = engine
        .add_fixture("Dimmer", &dimmer, "16 bit", 1, 1)
        .unwrap();

    engine.set(&[id], Intensity, Percent(10.0));

    let values = engine.frame().universe(1);
    let sent = u32::from(values[0]) * 256 + u32::from(values[1]);
    let expected = 0.1 * 65535.0;
    assert!(
        (f64::from(sent) - expected).abs() <= 1.0,
        "sent {sent} ({} / {}), expected {expected}",
        values[0],
        values[1]
    );
}

fn refused(store: &mut ProjectStore, fixture_type: &FixtureType) -> String {
    let before = store.library();
    let error = store
        .save_fixture_type(fixture_type)
        .expect_err("the type is refused");
    assert_eq!(store.library(), before, "the library changed");
    error.to_string()
}

// @req US-083, FR-182
#[test]
fn a_type_with_a_mode_without_channels_is_refused_naming_the_mode() {
    let empty = FixtureType {
        modes: vec![
            mode("4ch", &[Intensity, Red, Green, Blue]),
            mode("empty", &[]),
        ],
        ..club_bar()
    };

    let reason = refused(&mut store(), &empty);

    assert!(reason.contains("empty"), "reason: {reason}");
}

// @req US-083, FR-182
#[test]
fn a_type_with_a_mode_of_more_than_512_channels_is_refused() {
    let huge = FixtureType {
        modes: vec![mode("huge", &[Intensity; 513])],
        ..club_bar()
    };

    let reason = refused(&mut store(), &huge);

    assert!(reason.contains("512"), "reason: {reason}");
}

// @req US-083, FR-182
#[test]
fn a_type_with_a_fine_channel_without_its_coarse_channel_is_refused() {
    let broken = FixtureType {
        modes: vec![Mode {
            details: vec![
                ChannelDetail::default(),
                ChannelDetail {
                    fine_of: Some(5),
                    ..Default::default()
                },
            ],
            ..mode("2ch", &[Intensity, Intensity])
        }],
        ..club_bar()
    };

    let reason = refused(&mut store(), &broken);

    assert!(reason.contains("fine"), "reason: {reason}");
}

// @req US-083, FR-182
#[test]
fn a_type_with_details_for_fewer_channels_than_the_mode_has_is_refused_naming_the_mode() {
    let short = FixtureType {
        modes: vec![Mode {
            details: vec![ChannelDetail::default(); 2],
            ..mode("4ch", &[Intensity, Red, Green, Blue])
        }],
        ..club_bar()
    };

    let reason = refused(&mut store(), &short);

    assert!(reason.contains("4ch"), "reason: {reason}");
}

// @req US-083, FR-182
#[test]
fn a_type_with_a_value_range_above_255_is_refused_naming_the_range() {
    let reason = refused(&mut store(), &gobo_spot(250, 300));

    assert!(reason.contains("open"), "reason: {reason}");
}

// @req US-083, FR-182
#[test]
fn a_type_with_the_manufacturer_name_and_version_of_another_is_refused() {
    let mut store = store();
    store.save_fixture_type(&club_bar()).unwrap();
    let copy = FixtureType {
        modes: vec![mode("3ch", &[Red, Green, Blue])],
        ..club_bar()
    };

    let reason = refused(&mut store, &copy);

    assert!(reason.contains("Club Bar"), "reason: {reason}");
}
