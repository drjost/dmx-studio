// The expression device on the engine (US-196 to US-200, ADR-0062): a
// formula per fixture, the last valid formula, results that are not
// numbers, and script clips in the cells of the session grid.

use crate::common;

use std::time::{Duration, Instant};

use common::anim::{percent, secs};
use common::fixture_type;
use dmx_studio::engine::{
    Attribute, Cell, ChainTarget, Device, DeviceKind, Engine, FixtureId, Layer, Percent, Quantise,
    STARTING_FORMULA, Script,
};

/// Two dimmers in "Front" at 50 % (the look of "Verse"), 120 BPM, beat 0 at
/// `start`, launches at once.
fn rig(start: Instant) -> Engine {
    let mut engine = Engine::new();
    let dimmer = fixture_type("Dimmer", &[Attribute::Intensity]);
    let ids: Vec<FixtureId> = (0..2)
        .map(|i| {
            engine
                .add_fixture(&format!("Dimmer {}", i + 1), &dimmer, "Standard", 1, 1 + i)
                .unwrap()
        })
        .collect();
    engine.save_group("Front", &ids).unwrap();
    engine.set(&ids, Attribute::Intensity, Percent(50.0));
    engine.save_scene("Verse", &ids, Duration::ZERO).unwrap();
    engine.set_show_tempo(120.0, true, start);
    engine.set_quantise(Quantise::None);
    engine
}

fn expression(formula: &str, layer: Layer) -> Device {
    Device {
        acts_on: vec![ChainTarget::GroupChannel {
            channel: "Intensity".into(),
        }],
        layer,
        ..Device::new(
            "Expression",
            DeviceKind::Expression {
                formula: formula.into(),
                last_valid: formula.into(),
            },
        )
    }
}

fn near(actual: f32, expected: f32, what: &str) {
    assert!(
        (actual - expected).abs() <= 0.6,
        "{what}: {actual}, expected {expected}"
    );
}

/// A running rig with one expression device.
fn running(formula: &str, layer: Layer) -> (Engine, Instant) {
    let start = Instant::now();
    let mut engine = rig(start);
    engine.launch_clip("Front", "Verse", start).unwrap();
    engine
        .add_device("Front", expression(formula, layer), None, start)
        .unwrap();
    (engine, start)
}

// @req US-196, FR-490, FR-498
#[test]
fn an_absolute_expression_device_gives_the_value_of_its_formula() {
    let (engine, start) = running("0.25", Layer::Absolute);
    near(percent(&engine, start + secs(1.0), 1), 25.0, "fixture 1");
    near(percent(&engine, start + secs(1.0), 2), 25.0, "fixture 2");
}

// @req US-196, FR-491
#[test]
fn the_formula_sees_the_index_the_count_the_time_and_the_value() {
    let (engine, start) = running("i/n", Layer::Absolute);
    near(percent(&engine, start + secs(1.0), 1), 0.0, "first of two");
    near(
        percent(&engine, start + secs(1.0), 2),
        50.0,
        "second of two",
    );

    // t counts seconds from the launch, beat counts beats of 120 BPM.
    let (engine, start) = running("t/4", Layer::Absolute);
    near(percent(&engine, start + secs(2.0), 1), 50.0, "t");
    let (engine, start) = running("beat/8", Layer::Absolute);
    near(percent(&engine, start + secs(2.0), 1), 50.0, "beat");

    // value is what arrives from the left: the look at 50 %.
    let (engine, start) = running("value*0.5", Layer::Absolute);
    near(percent(&engine, start + secs(1.0), 1), 25.0, "value");
}

// @req US-196, FR-498
#[test]
fn a_relative_expression_device_changes_the_value_by_the_result_minus_a_half() {
    let (engine, start) = running("0.75", Layer::Relative);
    near(percent(&engine, start + secs(1.0), 1), 75.0, "up by 25");
    let (engine, start) = running("0.25", Layer::Relative);
    near(percent(&engine, start + secs(1.0), 1), 25.0, "down by 25");
}

// @req US-197, FR-496, FR-499
#[test]
fn a_result_that_is_no_number_passes_the_value_on_and_others_are_limited() {
    let (engine, start) = running("1/0", Layer::Absolute);
    near(
        percent(&engine, start + secs(1.0), 1),
        50.0,
        "division by zero",
    );
    let (engine, start) = running("sqrt(0-1)", Layer::Absolute);
    near(
        percent(&engine, start + secs(1.0), 1),
        50.0,
        "root of a negative",
    );
    let (engine, start) = running("5", Layer::Absolute);
    near(
        percent(&engine, start + secs(1.0), 1),
        100.0,
        "limited to 1",
    );
    let (engine, start) = running("-5", Layer::Absolute);
    near(percent(&engine, start + secs(1.0), 1), 0.0, "limited to 0");
}

// @req US-197, FR-495, FR-551
#[test]
fn a_refused_text_is_kept_and_the_last_valid_formula_keeps_running() {
    let (mut engine, start) = running("0.25", Layer::Absolute);
    let mut device = engine.chain("Front").unwrap().devices[0].clone();
    device.kind = DeviceKind::Expression {
        formula: "0.25 +".into(),
        last_valid: "garbage".into(),
    };
    engine.update_device("Front", device, start).unwrap();

    let kept = &engine.chain("Front").unwrap().devices[0];
    let DeviceKind::Expression {
        formula,
        last_valid,
    } = &kept.kind
    else {
        panic!("not an expression");
    };
    assert_eq!(formula, "0.25 +", "the refused text stays in the device");
    assert_eq!(last_valid, "0.25", "the last valid formula is kept");
    near(
        percent(&engine, start + secs(1.0), 1),
        25.0,
        "still running",
    );

    // After saving and loading the project the last valid formula runs.
    let saved = serde_json::to_string(engine.chain("Front").unwrap()).unwrap();
    let loaded = serde_json::from_str(&saved).unwrap();
    let mut other = rig(start);
    other.set_chain("Front", loaded, start).unwrap();
    other.launch_clip("Front", "Verse", start).unwrap();
    near(percent(&other, start + secs(1.0), 1), 25.0, "after loading");
}

// @req US-197, FR-494
#[test]
fn a_new_device_without_any_valid_formula_is_refused() {
    let start = Instant::now();
    let mut engine = rig(start);
    let device = Device::new(
        "Expression",
        DeviceKind::Expression {
            formula: "foo".into(),
            last_valid: String::new(),
        },
    );
    let error = engine.add_device("Front", device, None, start).unwrap_err();
    assert!(error.to_string().contains("not known"), "{error}");
}

// @req US-197, FR-490
#[test]
fn the_starting_formula_is_valid() {
    let (engine, start) = running(STARTING_FORMULA, Layer::Absolute);
    let a = percent(&engine, start + secs(0.5), 1);
    let b = percent(&engine, start + secs(0.5), 2);
    assert!((a - b).abs() > 1.0, "fixtures are spread: {a} {b}");
}

// @req US-199, FR-442
#[test]
fn a_script_clip_runs_a_formula_on_the_column_while_it_plays() {
    let start = Instant::now();
    let mut engine = rig(start);
    engine
        .set_clip(
            "Verse",
            "Front",
            Some(Cell::Clip {
                length_beats: 0,
                animations: Vec::new(),
                script: Some(Script {
                    formula: "t/4".into(),
                    last_valid: String::new(),
                    attribute: Attribute::Intensity,
                    layer: Layer::Absolute,
                }),
            }),
        )
        .unwrap();
    let stored = engine.scenes().iter().find(|s| s.name == "Verse").unwrap();
    let Some(Cell::Clip {
        script: Some(script),
        ..
    }) = stored.clips.get("Front")
    else {
        panic!("no script clip");
    };
    assert_eq!(script.last_valid, "t/4");

    engine.launch_clip("Front", "Verse", start).unwrap();
    near(percent(&engine, start + secs(2.0), 1), 50.0, "playing");
    engine.stop_column("Front", start + secs(3.0)).unwrap();
    let after = percent(&engine, start + secs(5.0), 1);
    assert!((after - 100.0 * 5.0 / 4.0).abs() > 1.0, "stopped: {after}");

    let refused = engine.set_clip(
        "Verse",
        "Front",
        Some(Cell::Clip {
            length_beats: 0,
            animations: Vec::new(),
            script: Some(Script {
                formula: "1 +".into(),
                last_valid: String::new(),
                attribute: Attribute::Intensity,
                layer: Layer::Absolute,
            }),
        }),
    );
    assert!(refused.is_err(), "a script needs a valid formula");
}

// @req US-200, NFR-055
#[test]
fn frames_of_four_universes_with_a_formula_on_every_fixture_stay_cheap() {
    let start = Instant::now();
    let mut engine = Engine::new();
    let dimmer = fixture_type("Dimmer", &[Attribute::Intensity]);
    let ids: Vec<FixtureId> = (0..2_048u16)
        .map(|i| {
            engine
                .add_fixture(
                    &format!("D{i}"),
                    &dimmer,
                    "Standard",
                    1 + i / 512,
                    1 + i % 512,
                )
                .unwrap()
        })
        .collect();
    engine.save_group("Front", &ids).unwrap();
    engine.set(&ids, Attribute::Intensity, Percent(50.0));
    engine.save_scene("Verse", &ids, Duration::ZERO).unwrap();
    engine.set_show_tempo(120.0, true, start);
    engine.set_quantise(Quantise::None);
    engine.launch_clip("Front", "Verse", start).unwrap();
    engine
        .add_device(
            "Front",
            expression(STARTING_FORMULA, Layer::Absolute),
            None,
            start,
        )
        .unwrap();

    let began = Instant::now();
    for frame in 0..40u32 {
        let frame = engine.frame_at(start + Duration::from_millis(u64::from(frame) * 25));
        assert!(frame.universe(1).iter().any(|v| *v != 0));
    }
    // One second of output in a debug build, with a very generous margin;
    // a frame must fit in 25 ms on a Raspberry Pi 4 in release (TC-113).
    assert!(
        began.elapsed() < Duration::from_secs(10),
        "40 frames took {:?}",
        began.elapsed()
    );
}
