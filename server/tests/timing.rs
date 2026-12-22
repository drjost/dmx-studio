// Timing of the running engine on the build machine (US-001).
// The full measurements on a Raspberry Pi 4 are TC-001 and TC-002 in
// docs/test-plan.adoc.

mod common;

use std::collections::HashMap;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use common::{fixture_type, node, receive_art_dmx};
use dmx_studio::engine::{self, Attribute, Command, Engine, Percent};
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
