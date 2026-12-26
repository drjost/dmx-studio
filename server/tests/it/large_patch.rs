// Time limits with 500 patched fixtures (US-142, NFR-058). The full
// measurement on a Raspberry Pi 4 is TC-100 in docs/test-plan.adoc; these
// tests repeat the limits of NFR-001, NFR-002 and NFR-003 on the build
// machine with a patch of 500 fixtures.

use crate::common;

use std::collections::HashMap;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use common::{fixture_type, node, receive_art_dmx};
use dmx_studio::engine::{
    self, Animation, Attribute, Command, Engine, FixtureId, Layer, Pattern, Percent, Shape, Spread,
    Target,
};
use dmx_studio::output::{Output, Route};

/// 500 fixtures with intensity, red, green and blue: 125 in each of
/// universes 1 to 4, back to back from address 1.
fn rig() -> (Engine, Vec<FixtureId>) {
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
    let mut ids = Vec::with_capacity(500);
    for universe in 1..=4u16 {
        for i in 0..125u16 {
            ids.push(
                engine
                    .add_fixture(
                        &format!("Par {}", ids.len() + 1),
                        &par,
                        "Standard",
                        universe,
                        1 + 4 * i,
                    )
                    .unwrap(),
            );
        }
    }
    (engine, ids)
}

fn wave(fixtures: &[FixtureId]) -> Animation {
    Animation {
        name: "Wave".into(),
        target: Target::Fixtures(fixtures.to_vec()),
        pattern: Pattern::Shape {
            shape: Shape::Sine,
            attribute: Attribute::Red,
        },
        size: 100.0,
        cycle: Duration::from_secs(2),
        offset: 0.01,
        spread: Spread::Forward,
        layer: Layer::Absolute,
        fade_in: Duration::ZERO,
        fade_out: Duration::ZERO,
    }
}

fn routed(universes: u16, target: std::net::SocketAddr) -> Output {
    let mut output = Output::new().unwrap();
    for universe in 1..=universes {
        output.assign(
            universe,
            Route::ArtNet {
                target,
                port_address: universe - 1,
            },
        );
    }
    output
}

// @req US-142, NFR-058
#[test]
#[ignore = "real-time test: needs an idle CPU; CI runs it with --ignored"]
fn a_frame_of_500_fixtures_with_an_animation_takes_less_than_half_a_frame_period() {
    let (mut engine, ids) = rig();
    engine.start_animation(wave(&ids), Instant::now()).unwrap();
    engine.set(&ids, Attribute::Intensity, Percent(80.0));

    let start = Instant::now();
    let mut frames = 0u32;
    while frames < 100 {
        let frame = engine.frame();
        assert_eq!(frame.universe(4)[0], 204, "universe 4 is computed");
        frames += 1;
    }
    let each = start.elapsed() / frames;

    // A frame is due every 25 ms (40 per second); computing one may take at
    // most half of that, also in a debug build, so that sending keeps the rest.
    assert!(
        each < Duration::from_micros(12_500),
        "one frame took {each:?}"
    );
}

// @req US-142, NFR-058
#[test]
#[ignore = "real-time test: needs an idle CPU; CI runs it with --ignored"]
fn the_state_of_500_fixtures_is_ready_for_the_devices_within_10_ms() {
    let (engine, _) = rig();
    let running = engine::spawn(engine, Output::new().unwrap());
    let state = running.handle().state();

    let start = Instant::now();
    for _ in 0..20 {
        let s = state.borrow().clone();
        let json = serde_json::to_string(&*s).unwrap();
        assert!(json.len() > 1000);
    }
    let each = start.elapsed() / 20;
    running.stop();

    assert!(each < Duration::from_millis(10), "one state took {each:?}");
}

// @req US-142, NFR-058, NFR-001
#[test]
#[ignore = "real-time test: needs an idle CPU; CI runs it with --ignored"]
fn with_500_fixtures_four_animated_universes_are_each_sent_40_times_per_second_without_gaps() {
    let (socket, target) = node();
    let (mut engine, ids) = rig();
    engine.start_animation(wave(&ids), Instant::now()).unwrap();
    let running = engine::spawn(engine, routed(4, target));
    const MEASURE: Duration = Duration::from_secs(2);

    let (done_tx, done_rx) = mpsc::channel();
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
        done_tx.send(()).unwrap();
        arrivals
    });
    let mut step = 0u32;
    while done_rx.try_recv().is_err() {
        step += 1;
        running.send(Command::Set {
            fixtures: ids.clone(),
            attribute: Attribute::Intensity,
            level: Percent((step % 100) as f32),
        });
        thread::sleep(Duration::from_millis(20));
    }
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

// @req US-142, NFR-058, NFR-002, NFR-003
#[test]
#[ignore = "real-time test: needs an idle CPU; CI runs it with --ignored"]
fn with_500_fixtures_a_change_and_blackout_are_sent_within_100_ms() {
    let (socket, target) = node();
    let (mut engine, ids) = rig();
    engine.start_animation(wave(&ids), Instant::now()).unwrap();
    let running = engine::spawn(engine, routed(1, target));

    let mut latencies = Vec::new();
    for sample in 0..40u64 {
        // A cycle of four: set full, blackout, release blackout, set zero.
        let expected = if sample % 4 < 1 || sample % 4 == 2 {
            255
        } else {
            0
        };
        let sent = Instant::now();
        match sample % 4 {
            0 | 3 => running.send(Command::Set {
                fixtures: vec![ids[0]],
                attribute: Attribute::Intensity,
                level: Percent(if expected == 255 { 100.0 } else { 0.0 }),
            }),
            phase => running.send(Command::SetBlackout { active: phase == 1 }),
        }
        loop {
            let (_, data) = receive_art_dmx(&socket).expect("output keeps running");
            if data[0] == expected {
                latencies.push(sent.elapsed());
                break;
            }
            assert!(
                sent.elapsed() < Duration::from_secs(1),
                "value never arrived"
            );
        }
        thread::sleep(Duration::from_millis(7 * (sample % 5)));
    }
    running.stop();

    latencies.sort();
    let p95 = latencies[latencies.len() * 95 / 100 - 1];
    assert!(p95 <= Duration::from_millis(100), "95th percentile {p95:?}");
}
