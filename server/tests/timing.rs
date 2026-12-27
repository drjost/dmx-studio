// Timing of the running engine on the build machine (US-001, US-008).
// The full measurements on a Raspberry Pi 4 are TC-001, TC-002 and TC-082 in
// docs/test-plan.adoc.

mod common;

use std::collections::HashMap;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use common::effects::{on_group, sawtooth};
use common::{drain, fixture_type, node, receive_art_dmx};
use dmx_studio::engine::{
    self, Attribute, Command, Engine, FlowQuery, Percent, Processing, ResponseCurve,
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
        engine.set_effect_definition(sawtooth("Ramp", 2.0)).unwrap();
        for (name, attribute) in [("Chase", Attribute::Red), ("Breathe", Attribute::Intensity)] {
            let name = format!("{name} {universe}");
            engine
                .set_effect_instance(on_group(&name, "Ramp", &group, attribute))
                .unwrap();
            engine.start_effect(&name, now).unwrap();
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

// Five devices watching reports on the build machine. The measurement on a
// Raspberry Pi 4 (TC-130) is manual and still open.
// @req US-670, NFR-103, NFR-104
#[test]
#[ignore = "real-time test: needs an idle CPU; CI runs it with --ignored"]
fn five_watching_devices_leave_no_gap_and_see_a_change_within_250_ms() {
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
        ],
    );
    let mut output = Output::new().unwrap();
    let now = Instant::now();
    let mut ids = Vec::new();
    engine.set_effect_definition(sawtooth("Ramp", 2.0)).unwrap();
    for universe in 1..=4u16 {
        let members: Vec<_> = (0..25u16)
            .map(|i| {
                engine
                    .add_fixture(
                        &format!("Par {universe}.{i}"),
                        &par,
                        "Standard",
                        universe,
                        1 + i * 4,
                    )
                    .unwrap()
            })
            .collect();
        ids.extend_from_slice(&members);
        let group = format!("Universe {universe}");
        engine.save_group(&group, &members).unwrap();
        engine
            .set_effect_instance(on_group(&group, "Ramp", &group, Attribute::Red))
            .unwrap();
        engine.start_effect(&group, now).unwrap();
        output.assign(
            universe,
            Route::ArtNet {
                target,
                port_address: universe - 1,
            },
        );
    }
    let running = engine::spawn(engine, output);
    let handle = running.handle();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    // Three devices in Signal flow and one in Channels, ten times a second.
    for _ in 0..3 {
        let (handle, fixtures) = (handle.clone(), ids.clone());
        runtime.spawn(async move {
            let query = FlowQuery::Fixtures { fixtures };
            while handle.report(query.clone()).await.is_ok() {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        });
    }
    let channels = handle.clone();
    runtime.spawn(async move {
        while channels.channels(1).await.is_ok() {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    });
    // The fifth device measures how long a change takes to show.
    let measured = handle.clone();
    let id = ids[0];
    let shown = runtime.spawn(async move {
        let mut times = Vec::new();
        for sample in 0..20 {
            let level = if sample % 2 == 0 { 100.0 } else { 0.0 };
            let start = Instant::now();
            measured.send(Command::Set {
                fixtures: vec![id],
                attribute: Attribute::Intensity,
                level: Percent(level),
            });
            loop {
                let report = measured.channels(1).await.unwrap();
                if (report.output[0] == 255) == (level > 0.0) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            times.push(start.elapsed());
        }
        times
    });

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
    let mut times = runtime.block_on(shown).unwrap();
    running.stop();

    for (port_address, times) in arrivals {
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
    times.sort();
    let p95 = times[times.len() * 95 / 100 - 1];
    assert!(p95 <= Duration::from_millis(250), "95th percentile {p95:?}");
}
