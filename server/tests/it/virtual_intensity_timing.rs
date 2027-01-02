// The virtual Intensity does not slow the frame (R-54, NFR-001, NFR-100).

use crate::common;

use std::time::{Duration, Instant};

use common::fixture_type;
use dmx_studio::engine::Attribute::{Blue, Green, Intensity, Red, White};
use dmx_studio::engine::{Attribute, Engine, FixtureId, Percent};

const FIXTURES: usize = 500;

/// 500 fixtures of these channels, 125 in a universe and 50 in a group, with
/// a value on every channel, `dimmed` also on Intensity.
fn rig(channels: &[Attribute], dimmed: bool) -> Engine {
    let mut engine = Engine::new();
    let par = fixture_type("Par", channels);
    let ids: Vec<FixtureId> = (0..FIXTURES)
        .map(|i| {
            engine
                .add_fixture(
                    &format!("Par {}", i + 1),
                    &par,
                    "Standard",
                    1 + (i / 125) as u16,
                    1 + 4 * (i % 125) as u16,
                )
                .unwrap()
        })
        .collect();
    for (g, members) in ids.chunks(50).enumerate() {
        engine.save_group(&format!("Group {g}"), members).unwrap();
    }
    for &attribute in channels {
        engine.set(&ids, attribute, Percent(80.0));
    }
    if dimmed {
        engine.set_from("Fader", &ids, Intensity, Percent(50.0));
    }
    engine
}

/// The fastest of several blocks of frames of each engine, as the time of one
/// frame. The blocks alternate, so that a slow moment of the machine hits all.
fn frame_times<const N: usize>(engines: &mut [Engine; N]) -> [Duration; N] {
    let now = Instant::now();
    let mut best = [Duration::MAX; N];
    for _ in 0..15 {
        for (engine, best) in engines.iter_mut().zip(&mut best) {
            let start = Instant::now();
            for _ in 0..4 {
                engine.tick(now);
                std::hint::black_box(engine.frame_at(now));
            }
            *best = (*best).min(start.elapsed() / 4);
        }
    }
    best
}

// A comparison on the same machine, so it holds in any build: a fixture with
// red, green, blue and white mixes one channel more than its addresses, so a
// frame may take about 5/4 of the time of one with four real channels. The
// limit is far above that and below work that is done again for each colour.
// @req US-897, FR-1605, FR-1606, NFR-001, NFR-100
#[test]
fn a_rig_of_rgbw_fixtures_takes_about_as_long_as_one_with_real_intensity() {
    let mut engines = [
        rig(&[Intensity, Red, Green, Blue], true),
        rig(&[Red, Green, Blue, White], false),
        rig(&[Red, Green, Blue, White], true),
    ];
    let [real, at_rest, dimmed] = frame_times(&mut engines);

    println!("frame: real {real:?}, virtual at rest {at_rest:?}, dimmed {dimmed:?}");
    assert!(at_rest < real * 5 / 2, "at rest {at_rest:?}, real {real:?}");
    assert!(dimmed < real * 5 / 2, "dimmed {dimmed:?}, real {real:?}");
    let red = engines[2].frame_at(Instant::now()).universe(4)[0];
    assert!(
        red.abs_diff(Percent(40.0).to_dmx()) <= 1,
        "the timed frame is dimmed: {red}"
    );
}

// @req US-897, NFR-001, NFR-100
#[test]
#[ignore = "real-time test: cargo test --release --test it virtual_intensity_timing:: -- --ignored, on an idle CPU"]
fn a_frame_of_500_dimmed_rgbw_fixtures_keeps_its_time() {
    let mut engines = [rig(&[Red, Green, Blue, White], true)];
    let [frame] = frame_times(&mut engines);

    println!("frame: {frame:?}");
    assert!(frame < Duration::from_micros(12_500), "{frame:?}");
}
