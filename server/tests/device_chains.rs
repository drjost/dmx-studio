// Device chains of the Session columns on the engine (US-183 to US-195,
// ADR-0061): animations, movements and effects in chain order, modulation,
// macros, presets and the limits of a column. The engine gets fixed
// instants, so the clock is exact.

mod common;

use std::time::{Duration, Instant};

use common::anim::{dmx, percent, secs, to_dmx};
use common::fixture_type;
use dmx_studio::engine::{
    Attribute, Chain, ChainTarget, Device, DeviceKind, Effect, Engine, FixtureId, Layer,
    MacroMapping, MoveShape, Param, Percent, Quantise, ResponseCurve, Shape, Speed,
};

/// Four dimmers: "Front" holds channels 1 and 2, "Back" channels 3 and 4.
/// The scene "Verse" sets Front to 50 % (the look clip of Front); every
/// dimmer is at 50 %. The tempo is 120 BPM with beat 0 at `start`, launches
/// happen at once.
fn rig(start: Instant) -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let dimmer = fixture_type("Dimmer", &[Attribute::Intensity]);
    let ids: Vec<FixtureId> = (0..4)
        .map(|i| {
            engine
                .add_fixture(&format!("Dimmer {}", i + 1), &dimmer, "Standard", 1, 1 + i)
                .unwrap()
        })
        .collect();
    engine.save_group("Front", &ids[..2]).unwrap();
    engine.save_group("Back", &ids[2..]).unwrap();
    engine.set(&ids, Attribute::Intensity, Percent(50.0));
    engine
        .save_scene("Verse", &ids[..2], Duration::ZERO)
        .unwrap();
    engine.set_show_tempo(120.0, true, start);
    engine.set_quantise(Quantise::None);
    (engine, ids)
}

fn intensity() -> Vec<ChainTarget> {
    vec![ChainTarget::GroupChannel {
        channel: "Intensity".into(),
    }]
}

/// An animation device on the group channel Intensity.
fn wave(name: &str, shape: Shape, layer: Layer) -> Device {
    Device {
        acts_on: intensity(),
        layer,
        depth: 100.0,
        ..Device::new(name, DeviceKind::Animation { shape, steps: 0 })
    }
}

/// An effect on the group channel Intensity.
fn effect(name: &str, effect: Effect) -> Device {
    Device {
        acts_on: intensity(),
        ..Device::new(name, DeviceKind::Effect { effect })
    }
}

fn limit(at: f32) -> Device {
    Device {
        limit: at,
        ..effect("Limit", Effect::Limit)
    }
}

fn assert_near(actual: f32, expected: f32, tolerance: f32, what: &str) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{what}: {actual}, expected {expected} ± {tolerance}"
    );
}

/// `count` values of `channel` in percent over `span` from `from`.
fn samples(engine: &Engine, channel: usize, from: Instant, span: Duration, count: u32) -> Vec<f32> {
    (0..count)
        .map(|k| percent(engine, from + span * k / count, channel))
        .collect()
}

fn highest(values: &[f32]) -> f32 {
    values.iter().copied().fold(f32::MIN, f32::max)
}

fn lowest(values: &[f32]) -> f32 {
    values.iter().copied().fold(f32::MAX, f32::min)
}

// @req US-183, FR-460
#[test]
fn every_column_keeps_its_own_device_chain() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);

    let id = engine.add_device("Back", limit(30.0), None, start).unwrap();

    assert_eq!(engine.chain("Back").unwrap().devices[0].id, id);
    assert!(engine.chain("Front").is_none_or(|c| c.devices.is_empty()));
    let state = engine.session_state(start);
    assert_eq!(state.chains["Back"].devices[0].name, "Limit");
    assert!(
        engine
            .add_device("Nowhere", limit(30.0), None, start)
            .is_err(),
        "a chain belongs to a column"
    );
}

// @req US-183, FR-461, US-191, FR-477
#[test]
fn each_device_works_on_what_the_devices_to_its_left_produce() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    engine.launch_clip("Front", "Verse", start).unwrap();
    engine
        .add_device(
            "Front",
            wave("Up", Shape::Square, Layer::Absolute),
            None,
            start,
        )
        .unwrap();
    engine
        .add_device("Front", limit(30.0), None, start)
        .unwrap();

    let values = samples(&engine, 1, start, secs(1.0), 40);
    assert!(
        highest(&values) <= 31.0,
        "the limit right of the square caps it: {values:?}"
    );

    // Absolute replaces what arrives: moved to the end, the square wins.
    let square = engine.chain("Front").unwrap().devices[0].id;
    engine.move_device("Front", square, 1, start).unwrap();
    let values = samples(&engine, 1, start, secs(1.0), 40);
    assert!(
        highest(&values) >= 95.0,
        "the square right of the limit replaces its value: {values:?}"
    );
}

// @req US-185, FR-464
#[test]
fn a_device_switched_off_fades_out_and_keeps_its_settings() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    let id = engine
        .add_device(
            "Front",
            Device {
                fade_out_ms: 1000,
                ..limit(20.0)
            },
            None,
            start,
        )
        .unwrap();
    assert_near(percent(&engine, start, 1), 20.0, 1.0, "limit on");

    let mut off = engine.chain("Front").unwrap().devices[0].clone();
    off.on = false;
    engine.update_device("Front", off, start).unwrap();

    assert_near(
        percent(&engine, start + secs(0.5), 1),
        35.0,
        2.0,
        "half way through the fade-out",
    );
    assert_near(
        percent(&engine, start + secs(1.1), 1),
        50.0,
        1.0,
        "after the fade-out",
    );
    let kept = &engine.chain("Front").unwrap().devices[0];
    assert_eq!((kept.id, kept.on, kept.limit), (id, false, 20.0));
}

// @req US-185, FR-465
#[test]
fn moving_a_device_does_not_restart_its_pattern() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    engine
        .add_device("Front", limit(80.0), None, start)
        .unwrap();
    let sine = engine
        .add_device(
            "Front",
            wave("Sine", Shape::Sine, Layer::Relative),
            None,
            start,
        )
        .unwrap();
    let later = start + secs(0.3);
    engine.tick(later);
    let before = engine.device_phase("Front", sine, later).unwrap();

    engine.move_device("Front", sine, 0, later).unwrap();

    let after = engine.device_phase("Front", sine, later).unwrap();
    assert!((before - after).abs() < 1e-6, "{before} then {after}");
    assert_eq!(engine.chain("Front").unwrap().devices[0].id, sine);
    assert!(engine.move_device("Front", sine, 5, later).is_err());
}

// @req US-185, FR-466
#[test]
fn removing_a_device_removes_its_modulations_and_macro_mappings() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    let saw = engine
        .add_device(
            "Front",
            Device {
                acts_on: vec![],
                ..wave("Slow saw", Shape::Sawtooth, Layer::Relative)
            },
            None,
            start,
        )
        .unwrap();
    let cap = engine
        .add_device("Front", limit(60.0), None, start)
        .unwrap();
    engine
        .set_modulation("Front", saw, cap, Param::Limit, Some(30.0))
        .unwrap();
    let energy = engine.add_macro("Front", "Energy").unwrap();
    engine
        .map_macro(
            "Front",
            &energy,
            MacroMapping {
                device: saw,
                param: Param::Depth,
                low: 0.0,
                high: 100.0,
            },
            false,
        )
        .unwrap();

    engine.remove_device("Front", saw, start).unwrap();

    let chain = engine.chain("Front").unwrap();
    assert_eq!(chain.devices.len(), 1);
    assert!(chain.devices.iter().all(|d| d.modulations.is_empty()));
    assert!(chain.macros[0].mappings.is_empty());
}

// @req US-191, FR-524
#[test]
fn with_no_clip_playing_animations_rest_and_effects_still_apply() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    engine
        .add_device(
            "Front",
            wave("Square", Shape::Square, Layer::Absolute),
            None,
            start,
        )
        .unwrap();
    engine
        .add_device("Front", limit(40.0), Some(0), start)
        .unwrap();

    let values = samples(&engine, 1, start, secs(1.0), 40);
    assert!(
        values.iter().all(|v| (v - 40.0).abs() <= 1.0),
        "nothing plays: only the limit acts: {values:?}"
    );

    engine.launch_clip("Front", "Verse", start).unwrap();
    let values = samples(&engine, 1, start, secs(1.0), 40);
    assert!(
        highest(&values) >= 95.0 && lowest(&values) <= 1.0,
        "the square runs while the clip plays: {values:?}"
    );
}

// @req US-189, FR-472
#[test]
fn a_speed_in_beats_follows_the_show_tempo_without_restarting() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    let beats = engine
        .add_device(
            "Front",
            Device {
                speed: Speed::Beats(2.0),
                ..wave("Beats", Shape::Sine, Layer::Relative)
            },
            None,
            start,
        )
        .unwrap();
    let seconds = engine
        .add_device(
            "Front",
            Device {
                speed: Speed::Seconds(4.0),
                ..wave("Seconds", Shape::Sine, Layer::Relative)
            },
            None,
            start,
        )
        .unwrap();
    let one = start + secs(1.0);
    engine.tick(one);
    assert_near(
        engine.device_phase("Front", beats, one).unwrap() as f32,
        1.0,
        0.01,
        "2 beats at 120 BPM take 1 s",
    );

    engine.set_show_tempo(60.0, false, one);

    assert_near(
        engine.device_phase("Front", beats, one).unwrap() as f32,
        1.0,
        0.01,
        "the tempo change does not restart the pattern",
    );
    let three = start + secs(3.0);
    assert_near(
        engine.device_phase("Front", beats, three).unwrap() as f32,
        2.0,
        0.01,
        "2 beats at 60 BPM take 2 s",
    );
    assert_near(
        engine.device_phase("Front", seconds, three).unwrap() as f32,
        0.75,
        0.01,
        "a speed in seconds ignores the tempo",
    );
}

// @req US-189, FR-473
#[test]
fn parameters_outside_their_range_are_refused() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    let too_deep = Device {
        depth: 150.0,
        ..wave("Deep", Shape::Sine, Layer::Relative)
    };
    assert!(engine.add_device("Front", too_deep, None, start).is_err());
    let too_many_flashes = Device {
        rate: 9.0,
        ..effect("Strobe", Effect::Strobe)
    };
    assert!(
        engine
            .add_device("Front", too_many_flashes, None, start)
            .is_err(),
        "a strobe flashes 1 to 8 times per beat"
    );
    let fades = Device {
        fade_in_ms: 2000,
        fade_out_ms: 500,
        ..wave("Faded", Shape::Sine, Layer::Relative)
    };
    let id = engine.add_device("Front", fades, None, start).unwrap();
    let kept = &engine.chain("Front").unwrap().devices[0];
    assert_eq!(
        (kept.id, kept.fade_in_ms, kept.fade_out_ms),
        (id, 2000, 500)
    );
}

// @req US-190, FR-474, FR-475
#[test]
fn a_device_acts_only_on_its_targets_and_a_group_channel_covers_its_fixtures() {
    let start = Instant::now();
    let (mut engine, ids) = rig(start);
    engine
        .add_device(
            "Front",
            Device {
                acts_on: vec![ChainTarget::Channel {
                    fixture: ids[1],
                    attribute: Attribute::Intensity,
                }],
                ..limit(10.0)
            },
            None,
            start,
        )
        .unwrap();
    assert_near(percent(&engine, start, 1), 50.0, 1.0, "Dimmer 1 untouched");
    assert_near(percent(&engine, start, 2), 10.0, 1.0, "Dimmer 2 limited");

    let both = Device {
        acts_on: vec![
            ChainTarget::GroupChannel {
                channel: "Intensity".into(),
            },
            ChainTarget::Channel {
                fixture: ids[1],
                attribute: Attribute::Intensity,
            },
        ],
        ..limit(10.0)
    };
    let id = engine.add_device("Front", both, None, start).unwrap();
    let stored = engine
        .chain("Front")
        .unwrap()
        .devices
        .iter()
        .find(|d| d.id == id)
        .unwrap()
        .acts_on
        .clone();
    assert_eq!(stored, intensity(), "the group channel covers Dimmer 2");
}

// @req US-190, FR-550, FR-470
#[test]
fn a_movement_drives_the_pan_and_tilt_pair_and_takes_no_single_channels() {
    let start = Instant::now();
    let mut engine = Engine::new();
    let head = fixture_type("Head", &[Attribute::Pan, Attribute::Tilt]);
    let ids: Vec<FixtureId> = (0..2)
        .map(|i| {
            engine
                .add_fixture(&format!("Head {}", i + 1), &head, "Standard", 1, 1 + 2 * i)
                .unwrap()
        })
        .collect();
    engine.save_group("Heads", &ids).unwrap();
    engine.set(&ids, Attribute::Pan, Percent(50.0));
    engine.set(&ids, Attribute::Tilt, Percent(50.0));
    engine.save_scene("Look", &ids, Duration::ZERO).unwrap();
    engine.set_show_tempo(120.0, true, start);
    engine.set_quantise(Quantise::None);
    engine.launch_clip("Heads", "Look", start).unwrap();

    let single = Device {
        acts_on: vec![ChainTarget::Channel {
            fixture: ids[0],
            attribute: Attribute::Pan,
        }],
        ..Device::new(
            "Circle",
            DeviceKind::Movement {
                figure: MoveShape::Circle,
            },
        )
    };
    assert!(engine.add_device("Heads", single, None, start).is_err());

    let circle = Device {
        acts_on: vec![ChainTarget::Group],
        depth: 40.0,
        ..Device::new(
            "Circle",
            DeviceKind::Movement {
                figure: MoveShape::Circle,
            },
        )
    };
    engine.add_device("Heads", circle, None, start).unwrap();
    let pan = samples(&engine, 1, start, secs(1.0), 40);
    let tilt = samples(&engine, 2, start, secs(1.0), 40);
    assert!(highest(&pan) - lowest(&pan) > 20.0, "pan moves: {pan:?}");
    assert!(
        highest(&tilt) - lowest(&tilt) > 20.0,
        "tilt moves: {tilt:?}"
    );
}

// @req US-190, FR-476
#[test]
fn an_animation_without_target_changes_no_channel() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    engine.launch_clip("Front", "Verse", start).unwrap();
    engine
        .add_device(
            "Front",
            Device {
                acts_on: vec![],
                ..wave("Modulator", Shape::Square, Layer::Absolute)
            },
            None,
            start,
        )
        .unwrap();

    let values = samples(&engine, 1, start, secs(1.0), 20);
    assert!(values.iter().all(|v| (v - 50.0).abs() <= 1.0), "{values:?}");
}

// @req US-191, FR-478
#[test]
fn a_relative_device_changes_the_value_and_an_absolute_one_replaces_it() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    engine.launch_clip("Front", "Verse", start).unwrap();
    engine
        .add_device(
            "Front",
            Device {
                depth: 50.0,
                ..wave("Dip", Shape::Square, Layer::Relative)
            },
            None,
            start,
        )
        .unwrap();
    let values = samples(&engine, 1, start, secs(1.0), 40);
    assert!(
        highest(&values) <= 51.0,
        "relative stays at or under 50 %: {values:?}"
    );
    assert!(
        lowest(&values) >= 24.0 && lowest(&values) <= 26.0,
        "dips by half: {values:?}"
    );
}

// @req US-191, FR-479
#[test]
fn a_strobe_flashes_on_the_beat_of_the_show_tempo() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    engine
        .add_device(
            "Front",
            Device {
                rate: 2.0,
                on_time: 50.0,
                ..effect("Strobe", Effect::Strobe)
            },
            None,
            start,
        )
        .unwrap();
    // 2 flashes per beat at 120 BPM: one flash every 250 ms, on for 125 ms.
    assert_eq!(dmx(&engine, start + secs(0.05), 1), to_dmx(50.0));
    assert_eq!(dmx(&engine, start + secs(0.2), 1), 0);
    assert_eq!(dmx(&engine, start + secs(0.3), 1), to_dmx(50.0));
    assert_eq!(dmx(&engine, start + secs(0.45), 1), 0);
}

// @req US-191, FR-480
#[test]
fn flicker_only_dips_and_noise_moves_within_its_amount() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    let flicker = engine
        .add_device(
            "Front",
            Device {
                amount: 40.0,
                ..effect("Flicker", Effect::Flicker)
            },
            None,
            start,
        )
        .unwrap();
    let values = samples(&engine, 1, start, secs(4.0), 400);
    assert!(highest(&values) <= 50.5, "flicker never raises: {values:?}");
    assert!(lowest(&values) < 48.0, "flicker dips");
    assert!(lowest(&values) >= 29.0, "at most 40 % of 50 %");

    engine.remove_device("Front", flicker, start).unwrap();
    engine
        .add_device(
            "Front",
            Device {
                amount: 20.0,
                rate: 4.0,
                ..effect("Noise", Effect::Noise)
            },
            None,
            start,
        )
        .unwrap();
    let values = samples(&engine, 1, start, secs(4.0), 400);
    assert!(
        highest(&values) > 52.0 && lowest(&values) < 48.0,
        "noise moves both ways"
    );
    assert!(
        highest(&values) <= 70.5 && lowest(&values) >= 29.5,
        "by at most 20 %"
    );
}

// @req US-191, FR-481
#[test]
fn smooth_glides_to_a_new_value_over_its_glide_time() {
    let start = Instant::now();
    let (mut engine, ids) = rig(start);
    engine.set(&ids[..2], Attribute::Intensity, Percent(0.0));
    engine
        .add_device(
            "Front",
            Device {
                glide_ms: 1000,
                ..effect("Smooth", Effect::Smooth)
            },
            None,
            start,
        )
        .unwrap();
    assert_near(percent(&engine, start, 1), 0.0, 1.0, "settled at 0 %");

    engine.set(&ids[..2], Attribute::Intensity, Percent(100.0));
    let jump = start + secs(0.025);
    percent(&engine, jump, 1);
    assert_near(
        percent(&engine, jump + secs(0.5), 1),
        50.0,
        6.0,
        "half way after half the glide time",
    );
    assert_near(percent(&engine, jump + secs(1.1), 1), 100.0, 1.0, "arrived");
}

// @req US-191, FR-482
#[test]
fn limit_caps_and_curve_reshapes_by_its_strength() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    let cap = engine
        .add_device("Front", limit(40.0), None, start)
        .unwrap();
    assert_near(percent(&engine, start, 1), 40.0, 1.0, "limit");

    engine.remove_device("Front", cap, start).unwrap();
    engine
        .add_device(
            "Front",
            Device {
                curve: ResponseCurve::Square,
                strength: 100.0,
                ..effect("Curve", Effect::Curve)
            },
            None,
            start,
        )
        .unwrap();
    assert_near(
        percent(&engine, start, 1),
        25.0,
        1.0,
        "square curve of 50 %",
    );
}

// @req US-192, FR-483
#[test]
fn an_animation_swings_a_parameter_around_its_setting() {
    let start = Instant::now();
    let (mut engine, ids) = rig(start);
    engine.set(&ids[..2], Attribute::Intensity, Percent(100.0));
    engine.launch_clip("Front", "Verse", start).unwrap();
    engine.set(&ids[..2], Attribute::Intensity, Percent(100.0));
    let square = engine
        .add_device(
            "Front",
            Device {
                acts_on: vec![],
                ..wave("Square", Shape::Square, Layer::Relative)
            },
            None,
            start,
        )
        .unwrap();
    let cap = engine
        .add_device("Front", limit(50.0), None, start)
        .unwrap();
    engine
        .set_modulation("Front", square, cap, Param::Limit, Some(40.0))
        .unwrap();

    let values = samples(&engine, 1, start, secs(1.0), 40);
    assert_near(highest(&values), 90.0, 1.5, "limit up by 40 %");
    assert_near(lowest(&values), 10.0, 1.5, "limit down by 40 %");
}

// @req US-192, FR-483
#[test]
fn a_modulated_speed_never_restarts_the_device() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    engine.launch_clip("Front", "Verse", start).unwrap();
    let lfo = engine
        .add_device(
            "Front",
            Device {
                acts_on: vec![],
                ..wave("LFO", Shape::Sine, Layer::Relative)
            },
            None,
            start,
        )
        .unwrap();
    let sine = engine
        .add_device(
            "Front",
            wave("Sine", Shape::Sine, Layer::Relative),
            None,
            start,
        )
        .unwrap();
    engine
        .set_modulation("Front", lfo, sine, Param::Speed, Some(100.0))
        .unwrap();

    let mut last = engine.device_phase("Front", sine, start).unwrap();
    let mut rates = Vec::new();
    for k in 1..=80 {
        let at = start + secs(0.025 * k as f32);
        engine.tick(at);
        let phase = engine.device_phase("Front", sine, at).unwrap();
        assert!(
            phase >= last && phase - last < 0.2,
            "frame {k}: phase {last} then {phase}"
        );
        rates.push(phase - last);
        last = phase;
    }
    let fastest = rates.iter().copied().fold(f64::MIN, f64::max);
    let slowest = rates.iter().copied().fold(f64::MAX, f64::min);
    assert!(fastest > slowest * 1.5, "the speed is modulated: {rates:?}");
}

// @req US-192, FR-549
#[test]
fn a_modulation_loop_is_refused_with_the_devices_named() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    let free = |name: &str| Device {
        acts_on: vec![],
        ..wave(name, Shape::Sine, Layer::Relative)
    };
    let a = engine.add_device("Front", free("A"), None, start).unwrap();
    let b = engine.add_device("Front", free("B"), None, start).unwrap();
    engine
        .set_modulation("Front", a, b, Param::Depth, Some(30.0))
        .unwrap();

    let error = engine
        .set_modulation("Front", b, a, Param::Speed, Some(30.0))
        .unwrap_err();
    assert!(
        error.0.contains('A') && error.0.contains('B'),
        "{}",
        error.0
    );
    assert!(
        engine
            .set_modulation("Front", a, a, Param::Depth, Some(30.0))
            .is_err(),
        "a device does not modulate itself"
    );
}

// @req US-184, FR-554
#[test]
fn a_column_refuses_more_than_16_devices_4_mappings_and_8_macros() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    let mut ids = Vec::new();
    for k in 0..16 {
        let device = Device {
            acts_on: vec![],
            ..wave(&format!("Wave {k}"), Shape::Sine, Layer::Relative)
        };
        ids.push(engine.add_device("Front", device, None, start).unwrap());
    }
    let error = engine
        .add_device("Front", limit(50.0), None, start)
        .unwrap_err();
    assert!(error.0.contains("16"), "{}", error.0);

    for target in &ids[1..5] {
        engine
            .set_modulation("Front", ids[0], *target, Param::Depth, Some(10.0))
            .unwrap();
    }
    let error = engine
        .set_modulation("Front", ids[0], ids[5], Param::Depth, Some(10.0))
        .unwrap_err();
    assert!(error.0.contains('4'), "{}", error.0);

    for k in 0..8 {
        engine.add_macro("Front", &format!("Macro {k}")).unwrap();
    }
    let error = engine.add_macro("Front", "Ninth").unwrap_err();
    assert!(error.0.contains('8'), "{}", error.0);
}

// @req US-193, FR-485, FR-486
#[test]
fn a_macro_sets_its_parameters_and_a_single_parameter_moves_its_macro() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    let cap = engine
        .add_device("Front", limit(100.0), None, start)
        .unwrap();
    let energy = engine.add_macro("Front", "Energy").unwrap();
    engine
        .map_macro(
            "Front",
            &energy,
            MacroMapping {
                device: cap,
                param: Param::Limit,
                low: 20.0,
                high: 60.0,
            },
            false,
        )
        .unwrap();

    engine.set_macro("Front", &energy, 50.0, start).unwrap();
    assert_eq!(engine.chain("Front").unwrap().devices[0].limit, 40.0);
    assert_near(percent(&engine, start, 1), 40.0, 1.0, "output follows");

    let mut changed = engine.chain("Front").unwrap().devices[0].clone();
    changed.limit = 60.0;
    engine.update_device("Front", changed, start).unwrap();
    assert_eq!(engine.chain("Front").unwrap().macros[0].value, 100.0);
}

// @req US-187, FR-546
#[test]
fn a_saved_chain_is_a_preset_that_adds_its_devices_to_another_column() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    let saw = engine
        .add_device(
            "Front",
            Device {
                acts_on: vec![],
                ..wave("Saw", Shape::Sawtooth, Layer::Relative)
            },
            None,
            start,
        )
        .unwrap();
    let cap = engine
        .add_device("Front", limit(60.0), None, start)
        .unwrap();
    engine
        .set_modulation("Front", saw, cap, Param::Limit, Some(20.0))
        .unwrap();

    engine.save_preset("Front", "Breathing").unwrap();
    engine.add_device("Back", limit(90.0), None, start).unwrap();
    engine.add_preset("Back", "Breathing", start).unwrap();

    assert_eq!(engine.presets()[0].name, "Breathing");
    let back = engine.chain("Back").unwrap();
    let names: Vec<&str> = back.devices.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["Limit", "Saw", "Limit"]);
    let saw_in_back = &back.devices[1];
    assert_eq!(
        saw_in_back.modulations[0].target, back.devices[2].id,
        "the modulation points at the copied limit"
    );
    assert!(engine.save_preset("Front", "Breathing").is_ok(), "replaces");
    assert_eq!(engine.presets().len(), 1);
}

// @req US-186, FR-547, FR-548
#[test]
fn setting_a_whole_chain_restores_it_and_keeps_running_phases() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    let sine = engine
        .add_device(
            "Front",
            wave("Sine", Shape::Sine, Layer::Relative),
            None,
            start,
        )
        .unwrap();
    let before: Chain = engine.chain("Front").unwrap().clone();
    engine
        .add_device("Front", limit(30.0), None, start)
        .unwrap();
    let later = start + secs(0.4);
    engine.tick(later);
    let phase = engine.device_phase("Front", sine, later).unwrap();

    engine.set_chain("Front", before.clone(), later).unwrap();

    assert_eq!(engine.chain("Front").unwrap(), &before);
    let after = engine.device_phase("Front", sine, later).unwrap();
    assert!(
        (phase - after).abs() < 1e-6,
        "undo does not restart the sine"
    );
}

// @req US-186, FR-548
#[test]
fn a_device_added_at_a_place_lands_next_to_the_original() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    engine
        .add_device("Front", limit(30.0), None, start)
        .unwrap();
    engine
        .add_device(
            "Front",
            wave("Sine", Shape::Sine, Layer::Relative),
            None,
            start,
        )
        .unwrap();
    let copy = Device {
        on: false,
        ..limit(30.0)
    };
    let id = engine.add_device("Front", copy, Some(1), start).unwrap();
    let devices = &engine.chain("Front").unwrap().devices;
    assert_eq!(devices[1].id, id);
    assert!(!devices[1].on);
}

// @req US-188, FR-469
#[test]
fn the_state_carries_the_phase_of_each_device_for_the_live_preview() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    let sine = engine
        .add_device(
            "Front",
            wave("Sine", Shape::Sine, Layer::Relative),
            None,
            start,
        )
        .unwrap();
    let later = start + secs(0.5);
    engine.tick(later);
    let state = engine.session_state(later);
    let phase = state
        .phases
        .iter()
        .find(|p| p.column == "Front" && p.id == sine)
        .unwrap();
    assert_near(phase.phase as f32, 0.5, 0.01, "half a cycle after 0.5 s");
    assert_near(phase.rate as f32, 1.0, 0.01, "one cycle per second");
}

// @req US-195, NFR-053
#[test]
fn a_frame_with_full_chains_in_every_column_takes_under_half_a_frame_period() {
    let start = Instant::now();
    let mut engine = Engine::new();
    let par = fixture_type(
        "Par",
        &[
            Attribute::Intensity,
            Attribute::Red,
            Attribute::Green,
            Attribute::Blue,
        ],
    );
    // 4 universes of 32 pars, one group (column) per universe: every
    // fixture is reached by 16 devices. The measurement on a Raspberry Pi 4
    // with more fixtures is TC-111.
    for universe in 1..=4u16 {
        let ids: Vec<FixtureId> = (0..32u16)
            .map(|i| {
                engine
                    .add_fixture(
                        &format!("Par {universe}.{i}"),
                        &par,
                        "Standard",
                        universe,
                        1 + 4 * i,
                    )
                    .unwrap()
            })
            .collect();
        engine.set(&ids, Attribute::Intensity, Percent(80.0));
        engine
            .save_group(&format!("Universe {universe}"), &ids)
            .unwrap();
    }
    engine.set_quantise(Quantise::None);
    let all: Vec<FixtureId> = engine.fixtures().iter().map(|f| f.id).collect();
    engine.save_scene("Show", &all, Duration::ZERO).unwrap();
    for universe in 1..=4 {
        let column = format!("Universe {universe}");
        let mut ids = Vec::new();
        for k in 0..16 {
            let device = if k % 4 == 3 {
                effect(&format!("Effect {k}"), Effect::Limit)
            } else {
                Device {
                    spread: 50.0,
                    ..wave(&format!("Wave {k}"), Shape::Sine, Layer::Relative)
                }
            };
            ids.push(engine.add_device(&column, device, None, start).unwrap());
        }
        for (k, source) in ids.iter().enumerate() {
            for m in 1..=4 {
                let target = ids[(k + m) % 16];
                if target > *source {
                    let _ =
                        engine.set_modulation(&column, *source, target, Param::Depth, Some(10.0));
                }
            }
        }
        for m in 0..8 {
            let name = engine.add_macro(&column, &format!("Macro {m}")).unwrap();
            engine
                .map_macro(
                    &column,
                    &name,
                    MacroMapping {
                        device: ids[m * 2],
                        param: Param::Spread,
                        low: 0.0,
                        high: 100.0,
                    },
                    false,
                )
                .unwrap();
        }
        engine.launch_clip(&column, "Show", start).unwrap();
    }

    let frames = 20;
    let began = Instant::now();
    for k in 0..frames {
        let at = start + Duration::from_millis(25 * k);
        engine.tick(at);
        let frame = engine.frame_at(at);
        assert_eq!(frame.universes().len(), 4);
    }
    let each = began.elapsed() / frames as u32;
    assert!(
        each < Duration::from_micros(12_500),
        "one frame took {each:?}"
    );
}
