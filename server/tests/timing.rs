// Timing of the running engine on the build machine (US-001, US-008).
// The full measurements on a Raspberry Pi 4 are TC-001, TC-002 and TC-082 in
// docs/test-plan.adoc.

mod common;

use std::collections::HashMap;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use common::{drain, fixture_type, node, receive_art_dmx};
use dmx_studio::engine as chain;
use dmx_studio::engine::{
    self, Attribute, Command, Engine, Layer, Pattern, Percent, Processing, ResponseCurve, Shape,
    Spread, Target,
};
use dmx_studio::output::{Output, Route};

const MEASURE: Duration = Duration::from_secs(2);

// @req US-001, NFR-001
#[test]
#[ignore = "real-time test: needs an idle CPU; CI runs it with --ignored"]
fn four_changing_universes_are_each_sent_40_times_per_second_without_gaps() {
    let (socket, target) = node();
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    let mut ids = Vec::new();
    let mut output = Output::new().unwrap();
    for universe in 1..=4 {
        ids.push(
            engine
                .add_fixture("Dimmer", &dimmer, "Standard", universe, 1)
                .unwrap(),
        );
        output.assign(
            universe,
            Route::ArtNet {
                target,
                port_address: universe - 1,
            },
        );
    }
    let running = engine::spawn(engine, output);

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

// @req US-001, NFR-002
#[test]
#[ignore = "real-time test: needs an idle CPU; CI runs it with --ignored"]
fn a_changed_value_is_sent_within_100_ms_in_95_percent_of_cases() {
    let (socket, target) = node();
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    let id = engine
        .add_fixture("Dimmer", &dimmer, "Standard", 1, 1)
        .unwrap();
    let mut output = Output::new().unwrap();
    output.assign(
        1,
        Route::ArtNet {
            target,
            port_address: 0,
        },
    );
    let running = engine::spawn(engine, output);

    let mut latencies = Vec::new();
    for sample in 0..40 {
        let (level, expected) = if sample % 2 == 0 {
            (100.0, 255)
        } else {
            (0.0, 0)
        };
        let sent = Instant::now();
        running.send(Command::Set {
            fixtures: vec![id],
            attribute: Attribute::Intensity,
            level: Percent(level),
        });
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

/// Waits for the next packet whose first channel satisfies `done` and returns
/// when it arrived.
fn arrival(socket: &std::net::UdpSocket, done: impl Fn(u8) -> bool) -> Instant {
    let start = Instant::now();
    loop {
        let (_, data) = receive_art_dmx(socket).expect("output keeps running");
        if done(data[0]) {
            return Instant::now();
        }
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "value never arrived"
        );
    }
}

/// The arrival of the first packet of the held output after freeze: the first
/// of three packets in a row with the same value, while a fade is running.
fn held_arrival(socket: &std::net::UdpSocket) -> Instant {
    let start = Instant::now();
    let mut run: Option<(u8, Instant, u32)> = None;
    loop {
        let (_, data) = receive_art_dmx(socket).expect("output keeps running");
        let now = Instant::now();
        run = match run {
            Some((value, first, count)) if value == data[0] => {
                if count + 1 == 3 {
                    return first;
                }
                Some((value, first, count + 1))
            }
            _ => Some((data[0], now, 1)),
        };
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "the output was never held"
        );
    }
}

// @req US-008, NFR-003
#[test]
#[ignore = "real-time test: needs an idle CPU; CI runs it with --ignored"]
fn blackout_and_freeze_are_sent_within_100_ms_in_99_9_percent_of_cases() {
    let (socket, target) = node();
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    let id = engine
        .add_fixture("Dimmer", &dimmer, "Standard", 1, 1)
        .unwrap();
    // A fade of 1 s raises the value by about 6 in every frame, so two
    // frames in a row differ until freeze holds the output.
    engine.set(&[id], Attribute::Intensity, Percent(100.0));
    engine
        .save_scene("Up", &[id], Duration::from_secs(1))
        .unwrap();
    let mut output = Output::new().unwrap();
    output.assign(
        1,
        Route::ArtNet {
            target,
            port_address: 0,
        },
    );
    let running = engine::spawn(engine, output);
    let set = |level: f32| Command::Set {
        fixtures: vec![id],
        attribute: Attribute::Intensity,
        level: Percent(level),
    };

    let mut latencies = Vec::new();
    for sample in 0..500u64 {
        running.send(set(100.0));
        arrival(&socket, |v| v == 255);
        thread::sleep(Duration::from_millis(sample % 25));
        drain(&socket);
        let sent = Instant::now();
        running.send(Command::SetBlackout { active: true });
        latencies.push(arrival(&socket, |v| v == 0).duration_since(sent));
        running.send(Command::SetBlackout { active: false });
    }
    for sample in 0..500u64 {
        running.send(set(0.0));
        arrival(&socket, |v| v == 0);
        running.send(Command::RecallScene { name: "Up".into() });
        thread::sleep(Duration::from_millis(100 + sample % 25));
        drain(&socket);
        let sent = Instant::now();
        running.send(Command::SetFreeze { active: true });
        latencies.push(held_arrival(&socket).saturating_duration_since(sent));
        running.send(Command::SetFreeze { active: false });
    }
    running.stop();

    latencies.sort();
    let p999 = latencies[latencies.len() * 999 / 1000 - 1];
    assert!(
        p999 <= Duration::from_millis(100),
        "99.9th percentile {p999:?}, median {:?}, slowest {:?}",
        latencies[latencies.len() / 2],
        latencies.last()
    );
}

// @req US-123, NFR-045
#[test]
#[ignore = "real-time test: needs an idle CPU; CI runs it with --ignored"]
fn four_universes_through_group_channels_are_each_sent_40_times_per_second() {
    // A full rig of 408 fixtures needs an optimised build, as on the
    // Raspberry Pi (TC-095); run with `cargo test --release`.
    if cfg!(debug_assertions) {
        eprintln!("skipped: needs an optimised build (cargo test --release)");
        return;
    }
    let (socket, target) = node();
    let mut engine = Engine::new();
    let par = fixture_type(
        "Par",
        &[
            Attribute::Intensity,
            Attribute::Red,
            Attribute::Green,
            Attribute::Blue,
            Attribute::White,
        ],
    );
    let mut output = Output::new().unwrap();
    let now = Instant::now();
    for universe in 1..=4u16 {
        let ids: Vec<_> = (0..102u16)
            .map(|i| {
                engine
                    .add_fixture(
                        &format!("Par {universe}.{i}"),
                        &par,
                        "Standard",
                        universe,
                        1 + i * 5,
                    )
                    .unwrap()
            })
            .collect();
        let group = format!("Universe {universe}");
        engine.save_group(&group, &ids).unwrap();
        for channel in ["Intensity", "Red", "Green", "Blue", "White"] {
            let processing = Processing {
                limit: 90.0,
                curve: ResponseCurve::SCurve,
                strength: 50.0,
                smooth_ms: 500,
            };
            engine.set_processing(&group, channel, processing).unwrap();
            engine
                .send_group_channel("Fader", &group, channel, Percent(70.0), now)
                .unwrap();
        }
        for (name, attribute, layer) in [
            ("Chase", Attribute::Red, Layer::Absolute),
            ("Breathe", Attribute::Intensity, Layer::Relative),
        ] {
            engine
                .start_animation(
                    dmx_studio::engine::Animation {
                        name: format!("{name} {universe}"),
                        target: Target::Group(group.clone()),
                        pattern: Pattern::Shape {
                            shape: Shape::Sine,
                            attribute,
                        },
                        size: 100.0,
                        cycle: Duration::from_secs(2),
                        offset: 0.05,
                        spread: Spread::Forward,
                        layer,
                        fade_in: Duration::ZERO,
                        fade_out: Duration::ZERO,
                    },
                    now,
                )
                .unwrap();
        }
        output.assign(
            universe,
            Route::ArtNet {
                target,
                port_address: universe - 1,
            },
        );
    }
    let running = engine::spawn(engine, output);
    drain(&socket);
    let mut arrivals: HashMap<u16, Vec<Instant>> = HashMap::new();
    let start = Instant::now();
    while start.elapsed() < MEASURE {
        if let Some((port_address, _)) = receive_art_dmx(&socket) {
            arrivals
                .entry(port_address)
                .or_default()
                .push(Instant::now());
        }
    }
    running.stop();

    for port_address in 0..4 {
        let times = arrivals.get(&port_address).expect("universe was sent");
        assert!(
            times.len() >= 76,
            "universe {}: {} packets in 2 s, expected 80",
            port_address + 1,
            times.len()
        );
        let longest = times
            .windows(2)
            .map(|pair| pair[1].duration_since(pair[0]))
            .max()
            .unwrap();
        assert!(
            longest <= Duration::from_millis(50),
            "universe {}: gap of {longest:?}",
            port_address + 1
        );
    }
}

/// An animation device on the group channel Intensity (device chains).
fn chain_wave(name: &str, shape: Shape, layer: Layer) -> chain::Device {
    chain::Device {
        acts_on: vec![chain::ChainTarget::GroupChannel {
            channel: "Intensity".into(),
        }],
        layer,
        depth: 100.0,
        ..chain::Device::new(name, chain::DeviceKind::Animation { shape, steps: 0 })
    }
}

/// An effect on the group channel Intensity (device chains).
fn chain_effect(name: &str, effect: chain::Effect) -> chain::Device {
    chain::Device {
        acts_on: vec![chain::ChainTarget::GroupChannel {
            channel: "Intensity".into(),
        }],
        ..chain::Device::new(name, chain::DeviceKind::Effect { effect })
    }
}

// Every column at the limits of NFR-053 (16 devices with 4 mappings each and
// 8 macros); the frame of a debug build must stay within half a frame
// period. The measurement on a Raspberry Pi 4 is TC-111.
// @req US-195, NFR-053
#[test]
#[ignore = "real-time test: needs an idle CPU; CI runs it with --ignored"]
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
        let ids: Vec<engine::FixtureId> = (0..32u16)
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
    engine.set_quantise(engine::Quantise::None);
    let all: Vec<engine::FixtureId> = engine.fixtures().iter().map(|f| f.id).collect();
    engine.save_scene("Show", &all, Duration::ZERO).unwrap();
    for universe in 1..=4 {
        let column = format!("Universe {universe}");
        let mut ids = Vec::new();
        for k in 0..16 {
            let device = if k % 4 == 3 {
                chain_effect(&format!("Effect {k}"), chain::Effect::Limit)
            } else {
                chain::Device {
                    spread: 50.0,
                    ..chain_wave(&format!("Wave {k}"), Shape::Sine, Layer::Relative)
                }
            };
            ids.push(engine.add_device(&column, device, None, start).unwrap());
        }
        for (k, source) in ids.iter().enumerate() {
            for m in 1..=4 {
                let target = ids[(k + m) % 16];
                if target > *source {
                    let _ = engine.set_modulation(
                        &column,
                        *source,
                        target,
                        chain::Param::Depth,
                        Some(10.0),
                    );
                }
            }
        }
        for m in 0..8 {
            let name = engine.add_macro(&column, &format!("Macro {m}")).unwrap();
            engine
                .map_macro(
                    &column,
                    &name,
                    chain::MacroMapping {
                        device: ids[m * 2],
                        param: chain::Param::Spread,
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
