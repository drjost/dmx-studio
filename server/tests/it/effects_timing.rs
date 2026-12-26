// NFR-070: with 32 instances of definitions of 16 steps and 24 lanes on 4
// universes, each universe is sent 40 times per second with no gap longer
// than 50 ms. The measurement on a Raspberry Pi 4 is still to be done; these
// tests check the numbers on the build machine.

use crate::common;

use std::collections::HashMap;
use std::thread;
use std::time::{Duration, Instant};

use common::effects::*;
use common::{fixture_type, node, receive_art_dmx};
use dmx_studio::effects::{
    EffectDefinition, EffectInstance, EffectTarget, LaneType, MAX_LANES, MAX_RUNNING, MAX_STEPS,
    StepKind,
};
use dmx_studio::engine::{self, Attribute, Engine};
use dmx_studio::output::{Output, Route};

/// 16 steps and 24 lanes: 8 inputs and 16 added lanes, with clocks, waves,
/// smoothing and formulas.
fn heavy() -> EffectDefinition {
    let inputs = (0..8)
        .map(|i| input(&format!("in{i}"), LaneType::Dmx8, 100.0))
        .collect();
    let mut steps = Vec::new();
    for k in 0..4u32 {
        let id = 4 * k;
        let name = |s: &str| format!("{s}{k}");
        steps.push(step(id, StepKind::Clock, &[], &[add(&name("p"))]));
        steps.push(read(
            step(id + 1, StepKind::Wave, &[], &[add(&name("w"))]),
            "phase",
            &name("p"),
        ));
        steps.push(read(
            step(id + 2, StepKind::Smooth, &[("up", 0.5)], &[add(&name("s"))]),
            "in",
            &name("w"),
        ));
        steps.push(step(
            id + 3,
            StepKind::Script,
            &[],
            &[formula(
                add(&name("x")),
                &format!("0.5 + 0.5 * sin(2 * pi * ({} + i / n))", name("p")),
            )],
        ));
    }
    definition("Heavy", inputs, steps, &["x0", "s1", "w2"])
}

/// 512 fixtures with intensity, red, green and blue: 4 full universes, 16 in
/// each of 32 groups.
fn rig() -> Engine {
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
    let mut ids = Vec::new();
    for universe in 1..=4u16 {
        for i in 0..128u16 {
            ids.push(
                engine
                    .add_fixture(
                        &format!("P{}", ids.len()),
                        &par,
                        "Standard",
                        universe,
                        1 + 4 * i,
                    )
                    .unwrap(),
            );
        }
    }
    let definition = heavy();
    assert_eq!(definition.steps.len(), MAX_STEPS);
    assert_eq!(definition.lanes_at(MAX_STEPS).len(), MAX_LANES);
    engine.set_effect_definition(definition).unwrap();
    let now = Instant::now();
    for (g, group) in ids.chunks(16).enumerate() {
        engine.save_group(&format!("G{g}"), group).unwrap();
        let target = |attribute| EffectTarget::Attribute { attribute };
        engine
            .set_effect_instance(EffectInstance {
                name: format!("I{g}"),
                definition: "Heavy".into(),
                group: format!("G{g}"),
                outputs: [
                    ("x0".into(), target(Attribute::Intensity)),
                    ("s1".into(), target(Attribute::Red)),
                    ("w2".into(), target(Attribute::Green)),
                ]
                .into(),
                ..EffectInstance::default()
            })
            .unwrap();
        engine.start_effect(&format!("I{g}"), now).unwrap();
    }
    assert_eq!(engine.running_effects().len(), MAX_RUNNING);
    engine
}

// @req NFR-070
#[test]
#[ignore = "real-time test: cargo test --release --test it effects_timing:: -- --ignored, on an idle CPU"]
fn a_frame_of_32_instances_takes_less_than_half_a_frame_period() {
    let engine = rig();
    let start = Instant::now();
    for frame in 0..40u64 {
        let out = engine.frame_at(start + Duration::from_millis(25 * frame));
        assert_eq!(out.universes(), vec![1, 2, 3, 4]);
    }
    let each = start.elapsed() / 40;
    assert!(
        each < Duration::from_micros(12_500),
        "one frame took {each:?}"
    );
}

// @req NFR-070
#[test]
#[ignore = "real-time test: cargo test --release --test it effects_timing:: -- --ignored, on an idle CPU"]
fn with_32_instances_four_universes_are_sent_40_times_per_second_without_gaps() {
    let (socket, target) = node();
    let mut output = Output::new().unwrap();
    for universe in 1..=4 {
        output.assign(
            universe,
            Route::ArtNet {
                target,
                port_address: universe - 1,
            },
        );
    }
    let running = engine::spawn(rig(), output);
    const MEASURE: Duration = Duration::from_secs(2);
    let receiver = thread::spawn(move || {
        let mut arrivals: HashMap<u16, Vec<Instant>> = HashMap::new();
        let start = Instant::now();
        while start.elapsed() < MEASURE + Duration::from_millis(500) {
            if let Some((port_address, _)) = receive_art_dmx(&socket) {
                arrivals
                    .entry(port_address)
                    .or_default()
                    .push(Instant::now());
            }
        }
        arrivals
    });
    let arrivals = receiver.join().unwrap();
    running.stop();
    for port_address in 0..4 {
        let times = arrivals.get(&port_address).expect("universe was sent");
        let first = times[0];
        let window: Vec<_> = times
            .iter()
            .filter(|t| t.duration_since(first) < MEASURE)
            .collect();
        assert!(
            (76..=84).contains(&window.len()),
            "universe {}: {} packets in 2 s, expected 80",
            port_address + 1,
            window.len()
        );
        let longest = window
            .windows(2)
            .map(|pair| pair[1].duration_since(*pair[0]))
            .max()
            .unwrap();
        assert!(
            longest <= Duration::from_millis(50),
            "universe {}: gap of {longest:?}",
            port_address + 1
        );
    }
}
