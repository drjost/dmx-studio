// Moving heads: aim them, with inverted or swapped pan and tilt (US-009).

use crate::common;

use std::time::{Duration, Instant};

use common::fixture_type;
use dmx_studio::engine::Attribute::{Intensity, Pan, Tilt};
use dmx_studio::engine::{
    ChannelDetail, Engine, FixtureEdit, FixtureId, FixtureType, FlashTarget, Mode, Orientation,
    Percent,
};

const NO_FADE: Duration = Duration::ZERO;

/// The level in percent that a 16-bit value stands for.
fn level16(value: u16) -> Percent {
    Percent(f32::from(value) / 65535.0 * 100.0)
}

/// A channel that carries the fine part of the channel at `coarse` (from 0).
fn fine_of(coarse: u16) -> ChannelDetail {
    ChannelDetail {
        fine_of: Some(coarse),
        ..ChannelDetail::default()
    }
}

/// A type with 16-bit pan and tilt: pan coarse and fine, tilt coarse and
/// fine, intensity.
fn head16() -> FixtureType {
    FixtureType {
        name: "Head 16".into(),
        modes: vec![Mode {
            name: "Standard".into(),
            channels: vec![Pan, Pan, Tilt, Tilt, Intensity],
            details: vec![
                ChannelDetail::default(),
                fine_of(0),
                ChannelDetail::default(),
                fine_of(2),
                ChannelDetail::default(),
            ],
        }],
        ..Default::default()
    }
}

/// A head with 16-bit pan and tilt at address 1 (pan 1-2, tilt 3-4,
/// intensity 5), a head with 8-bit pan and tilt at address 11 and a dimmer at
/// address 21.
fn rig() -> (Engine, FixtureId, FixtureId, FixtureId) {
    let mut engine = Engine::new();
    let head16 = head16();
    let head8 = fixture_type("Head 8", &[Pan, Tilt]);
    let dimmer = fixture_type("Dimmer", &[Intensity]);
    let a = engine
        .add_fixture("Head A", &head16, "Standard", 1, 1)
        .unwrap();
    let b = engine
        .add_fixture("Head B", &head8, "Standard", 1, 11)
        .unwrap();
    let c = engine
        .add_fixture("Dimmer", &dimmer, "Standard", 1, 21)
        .unwrap();
    (engine, a, b, c)
}

/// The output value of a channel (1 to 512) of universe 1 now.
fn output(engine: &Engine, channel: usize) -> u8 {
    engine.frame_at(Instant::now()).universe(1)[channel - 1]
}

// @req US-009, FR-036
#[test]
fn the_position_pad_sets_pan_and_tilt_with_the_resolution_of_each_fixture() {
    let (mut engine, a, b, c) = rig();
    engine.set(&[c], Intensity, Percent(40.0));
    let selection = [a, b, c];

    engine.set(&selection, Pan, level16(0x1234));
    engine.set(&selection, Tilt, level16(0xABCD));

    assert_eq!(output(&engine, 1), 0x12, "16-bit pan coarse");
    assert_eq!(output(&engine, 2), 0x34, "16-bit pan fine");
    assert_eq!(output(&engine, 3), 0xAB, "16-bit tilt coarse");
    assert_eq!(output(&engine, 4), 0xCD, "16-bit tilt fine");
    assert_eq!(output(&engine, 11), 18, "8-bit pan");
    assert_eq!(output(&engine, 12), 171, "8-bit tilt");
    assert_eq!(
        output(&engine, 21),
        102,
        "fixture without pan and tilt unchanged"
    );
}

// @req US-009, FR-037
#[test]
fn inverted_pan_decreases_when_the_pad_moves_to_the_right() {
    let (mut engine, a, b, _) = rig();
    let inverted = Orientation {
        invert_pan: true,
        ..Orientation::default()
    };
    engine.set_orientation(a, inverted).unwrap();
    engine.set_orientation(b, inverted).unwrap();

    engine.set(&[a, b], Tilt, Percent(30.0));
    engine.set(&[a, b], Pan, Percent(20.0));
    let left = output(&engine, 11);
    engine.set(&[a, b], Pan, Percent(30.0));
    let right = output(&engine, 11);
    engine.set(&[a], Pan, level16(0x1234));

    assert_eq!(left, 204, "8-bit pan at 20 % inverted");
    assert_eq!(right, 179, "8-bit pan at 30 % inverted");
    assert_eq!(output(&engine, 12), 77, "tilt not inverted");
    assert_eq!(output(&engine, 1), 0xED, "16-bit pan coarse inverted");
    assert_eq!(output(&engine, 2), 0xCB, "16-bit pan fine inverted");
}

// @req US-009, FR-037
#[test]
fn inverted_tilt_is_applied_to_the_tilt_channel() {
    let (mut engine, _, b, _) = rig();
    let inverted = Orientation {
        invert_tilt: true,
        ..Orientation::default()
    };
    engine.set_orientation(b, inverted).unwrap();

    engine.set(&[b], Pan, Percent(20.0));
    engine.set(&[b], Tilt, Percent(10.0));

    assert_eq!(output(&engine, 11), 51, "pan not inverted");
    assert_eq!(output(&engine, 12), 230, "tilt at 10 % inverted");
}

// @req US-009, FR-037
#[test]
fn swapped_pan_and_tilt_put_the_pan_value_on_the_tilt_channel() {
    let (mut engine, _, b, _) = rig();
    let swapped = Orientation {
        swap: true,
        ..Orientation::default()
    };
    engine.set_orientation(b, swapped).unwrap();

    engine.set(&[b], Pan, Percent(20.0));
    engine.set(&[b], Tilt, Percent(60.0));

    assert_eq!(output(&engine, 11), 153, "pan channel carries tilt");
    assert_eq!(output(&engine, 12), 51, "tilt channel carries pan");
}

// @req US-009, FR-037
#[test]
fn a_recalled_scene_position_is_swapped_too() {
    let (mut engine, _, b, _) = rig();
    let swapped = Orientation {
        swap: true,
        ..Orientation::default()
    };
    engine.set_orientation(b, swapped).unwrap();
    engine.set(&[b], Pan, Percent(20.0));
    engine.set(&[b], Tilt, Percent(60.0));
    engine.save_scene("Singer", &[b], NO_FADE).unwrap();
    engine.set(&[b], Pan, Percent(0.0));
    engine.set(&[b], Tilt, Percent(0.0));

    engine.recall_scene("Singer", Instant::now()).unwrap();

    assert_eq!(output(&engine, 11), 153, "pan channel carries tilt");
    assert_eq!(output(&engine, 12), 51, "tilt channel carries pan");
}

// @req US-009, FR-037
#[test]
fn the_fallback_look_applies_the_orientation() {
    let (mut engine, _, b, _) = rig();
    let inverted = Orientation {
        invert_tilt: true,
        ..Orientation::default()
    };
    engine.set_orientation(b, inverted).unwrap();
    engine.set(&[b], Pan, Percent(20.0));
    engine.set(&[b], Tilt, Percent(10.0));
    engine.save_scene("Safe", &[b], NO_FADE).unwrap();

    engine.set_fallback(Some("Safe")).unwrap();

    let fallback = engine.fallback_frame().expect("fallback look").universe(1);
    assert_eq!(fallback[10], 51, "pan not inverted");
    assert_eq!(fallback[11], 230, "tilt inverted");
}

// @req US-009, FR-037
#[test]
fn the_orientation_is_kept_on_the_patched_fixture() {
    let (mut engine, a, b, _) = rig();
    let mounted = Orientation {
        invert_pan: true,
        invert_tilt: false,
        swap: true,
    };

    engine.set_orientation(a, mounted).unwrap();

    let fixture = |id| engine.fixtures().iter().find(|f| f.id == id).unwrap();
    let a = fixture(a);
    assert!(a.invert_pan && !a.invert_tilt && a.swap, "{a:?}");
    let b = fixture(b);
    assert!(!b.invert_pan && !b.invert_tilt && !b.swap, "{b:?}");
}

// @req US-009, FR-036, FR-037
#[test]
fn an_inverted_swapped_16_bit_head_outputs_the_scene_position_on_four_channels() {
    let (mut engine, a, _, _) = rig();
    let mounted = Orientation {
        invert_pan: true,
        invert_tilt: false,
        swap: true,
    };
    engine.set_orientation(a, mounted).unwrap();
    engine.set(&[a], Pan, level16(0x1234));
    engine.set(&[a], Tilt, level16(0xABCD));
    engine.save_scene("Singer", &[a], NO_FADE).unwrap();
    engine.set(&[a], Pan, Percent(0.0));
    engine.set(&[a], Tilt, Percent(0.0));

    engine.recall_scene("Singer", Instant::now()).unwrap();

    let bytes: Vec<u8> = (1..=4).map(|channel| output(&engine, channel)).collect();
    assert_eq!(
        bytes,
        vec![0xAB, 0xCD, 0xED, 0xCB],
        "pan channels carry tilt, tilt channels carry the mirrored pan"
    );
}

// @req US-094, FR-219, FR-220, FR-037
#[test]
fn inverted_and_swapped_pan_and_tilt_are_set_on_every_selected_head_at_once() {
    let (mut engine, a, b, c) = rig();
    engine
        .set_orientation(
            b,
            Orientation {
                invert_tilt: true,
                ..Orientation::default()
            },
        )
        .unwrap();
    let edit = FixtureEdit {
        invert_pan: Some(true),
        swap: Some(true),
        ..FixtureEdit::default()
    };

    engine.edit_fixtures(&[a, b], &edit, &[], false).unwrap();

    let fixture = |id| {
        engine
            .fixtures()
            .iter()
            .find(|f| f.id == id)
            .unwrap()
            .clone()
    };
    let (a, b, c) = (fixture(a), fixture(b), fixture(c));
    assert!(a.invert_pan && !a.invert_tilt && a.swap, "{a:?}");
    assert!(b.invert_pan && b.invert_tilt && b.swap, "tilt kept: {b:?}");
    assert!(!c.invert_pan && !c.swap, "not selected: {c:?}");
    assert_eq!((a.address, b.address), (1, 11), "addresses unchanged");
}

// @req US-009, FR-037, FR-206
#[test]
fn a_flashed_scene_position_is_inverted_too() {
    let (mut engine, _, b, _) = rig();
    engine
        .set_orientation(
            b,
            Orientation {
                invert_pan: true,
                ..Orientation::default()
            },
        )
        .unwrap();
    engine.set(&[b], Pan, Percent(20.0));
    engine.set(&[b], Tilt, Percent(10.0));
    engine.save_scene("Drums", &[b], NO_FADE).unwrap();
    engine.set(&[b], Pan, Percent(0.0));

    engine
        .press_flash(
            1,
            FlashTarget::Scene {
                name: "Drums".into(),
            },
        )
        .unwrap();

    assert_eq!(output(&engine, 11), 204, "flashed pan at 20 % inverted");
    assert_eq!(output(&engine, 12), 26, "flashed tilt");
}

// @req US-009, FR-036, FR-200
#[test]
fn the_grand_master_dims_a_16_bit_intensity_as_one_value() {
    let mut engine = Engine::new();
    let dimmer16 = FixtureType {
        name: "Dimmer 16".into(),
        modes: vec![Mode {
            name: "16 bit".into(),
            channels: vec![Intensity, Intensity],
            details: vec![ChannelDetail::default(), fine_of(0)],
        }],
        ..Default::default()
    };
    let d = engine
        .add_fixture("Dimmer", &dimmer16, "16 bit", 1, 1)
        .unwrap();
    engine.set(&[d], Intensity, level16(0x0101));

    engine.set_grand_master(Percent(50.0));

    assert_eq!(output(&engine, 1), 0x00, "coarse of half of 0x0101");
    assert_eq!(output(&engine, 2), 0x81, "fine of half of 0x0101");
}
