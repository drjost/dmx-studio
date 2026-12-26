// The fallback look when the output values stop being updated (US-030,
// ADR-0024). `Command::Stall` blocks the engine thread as a hang does.

use crate::common;

use std::net::UdpSocket;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use common::{drain, fixture_type, node, receive_art_dmx, receive_sacn};
use dmx_studio::engine::{self, Attribute, Command, Engine, HangOutput, Percent, Running};
use dmx_studio::output::{Output, Route};

/// The hang tests measure the output in real time; one at a time, so that
/// they do not compete for the processor.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn one_at_a_time() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// DMX value of 80 %, the level of "Work light".
const WORK_LIGHT: u8 = 204;
/// DMX value of 20 %, the level the show computes.
const SHOW: u8 = 51;

/// Dimmers at address 1 of universes 1 and 2 at 20 %, the scene
/// "Work light" with both at 80 %, both universes sent to a test node.
fn rig(fallback: bool) -> (Running, UdpSocket) {
    let (socket, target) = node();
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    let ids = [
        engine.add_fixture("D1", &dimmer, "Standard", 1, 1).unwrap(),
        engine.add_fixture("D2", &dimmer, "Standard", 2, 1).unwrap(),
    ];
    engine.set(&ids, Attribute::Intensity, Percent(80.0));
    engine
        .save_scene("Work light", &ids, Duration::ZERO)
        .unwrap();
    engine.set(&ids, Attribute::Intensity, Percent(20.0));
    let mut output = Output::new().unwrap();
    for universe in [1u16, 2] {
        output.assign(
            universe,
            Route::ArtNet {
                target,
                port_address: universe - 1,
            },
        );
    }
    let running = engine::spawn(engine, output);
    if fallback {
        running.send(Command::SetFallback {
            scene: Some("Work light".into()),
        });
    }
    std::thread::sleep(Duration::from_millis(200));
    drain(&socket);
    (running, socket)
}

/// Channel 1 of each packet received during `duration`, with the time since
/// the start and the port-address.
fn record(socket: &UdpSocket, duration: Duration) -> Vec<(Duration, u16, u8)> {
    let start = Instant::now();
    let mut packets = Vec::new();
    while start.elapsed() < duration {
        if let Some((port_address, data)) = receive_art_dmx(socket) {
            packets.push((start.elapsed(), port_address, data[0]));
        }
    }
    packets
}

/// When channel 1 of `port_address` first carried `value`.
fn first(packets: &[(Duration, u16, u8)], port_address: u16, value: u8) -> Option<Duration> {
    packets
        .iter()
        .find(|&&(_, p, v)| p == port_address && v == value)
        .map(|&(t, _, _)| t)
}

// @req US-030, FR-070, NFR-013
#[test]
fn the_fallback_look_is_sent_on_every_universe_within_a_second_of_a_hang() {
    let _serial = one_at_a_time();
    let (running, socket) = rig(true);

    running.send(Command::Stall {
        duration: Duration::from_secs(2),
    });
    let packets = record(&socket, Duration::from_millis(1800));

    for port_address in [0, 1] {
        let at = first(&packets, port_address, WORK_LIGHT);
        assert!(
            at.is_some_and(|t| t <= Duration::from_secs(1)),
            "universe {}: fallback look at {at:?}",
            port_address + 1
        );
    }
    running.stop();
}

// @req US-030, FR-071
#[test]
fn the_computed_values_return_after_a_hang() {
    let _serial = one_at_a_time();
    let (running, socket) = rig(true);

    running.send(Command::Stall {
        duration: Duration::from_millis(1500),
    });
    let packets = record(&socket, Duration::from_millis(2500));

    for port_address in [0, 1] {
        let fallback =
            first(&packets, port_address, WORK_LIGHT).expect("fallback look during the hang");
        let back = packets
            .iter()
            .filter(|&&(t, p, _)| t > fallback && p == port_address)
            .find(|&&(_, _, v)| v == SHOW)
            .map(|&(t, _, _)| t);
        assert!(
            back.is_some_and(|t| t <= Duration::from_millis(2200)),
            "universe {}: computed values again at {back:?}",
            port_address + 1
        );
    }
    running.stop();
}

/// Packets of the middle of a hang of 1.5 s: from 0.6 s to 1.4 s.
fn during_hang(packets: &[(Duration, u16, u8)]) -> Vec<(Duration, u16, u8)> {
    packets
        .iter()
        .copied()
        .filter(|&(t, _, _)| t >= Duration::from_millis(600) && t <= Duration::from_millis(1400))
        .collect()
}

// @req US-030, FR-083
#[test]
fn without_a_fallback_look_the_last_values_continue_during_a_hang() {
    let _serial = one_at_a_time();
    let (running, socket) = rig(false);

    running.send(Command::Stall {
        duration: Duration::from_millis(1500),
    });
    let packets = during_hang(&record(&socket, Duration::from_millis(1500)));

    for port_address in [0, 1] {
        let values: Vec<u8> = packets
            .iter()
            .filter(|&&(_, p, _)| p == port_address)
            .map(|&(_, _, v)| v)
            .collect();
        assert!(
            values.len() >= 16,
            "universe {}: {} packets in 0.8 s of the hang",
            port_address + 1,
            values.len()
        );
        assert!(values.iter().all(|&v| v == SHOW), "{values:?}");
    }
    running.stop();
}

// @req US-030, FR-083
#[test]
fn with_zero_chosen_a_hang_without_fallback_look_sends_zero() {
    let _serial = one_at_a_time();
    let (running, socket) = rig(false);
    running.send(Command::SetHangOutput {
        output: HangOutput::Zero,
    });

    running.send(Command::Stall {
        duration: Duration::from_millis(1500),
    });
    let packets = during_hang(&record(&socket, Duration::from_millis(1500)));

    for port_address in [0, 1] {
        let values: Vec<u8> = packets
            .iter()
            .filter(|&&(_, p, _)| p == port_address)
            .map(|&(_, _, v)| v)
            .collect();
        assert!(!values.is_empty(), "universe {}", port_address + 1);
        assert!(values.iter().all(|&v| v == 0), "{values:?}");
    }
    running.stop();
}

// @req FR-070
#[test]
fn a_short_stall_does_not_switch_to_the_fallback_look() {
    let _serial = one_at_a_time();
    let (running, socket) = rig(true);

    running.send(Command::Stall {
        duration: Duration::from_millis(200),
    });
    let packets = record(&socket, Duration::from_millis(1000));

    assert!(!packets.is_empty());
    assert_eq!(first(&packets, 0, WORK_LIGHT), None);
    running.stop();
}

/// A dimmer at address 1 of universe 1 at 20 %, sent as sACN with
/// `priority` to a test node; "Work light" (80 %) is the fallback look.
fn sacn_rig(priority: u8) -> (Running, UdpSocket) {
    let (socket, target) = node();
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    let ids = [engine.add_fixture("D1", &dimmer, "Standard", 1, 1).unwrap()];
    engine.set(&ids, Attribute::Intensity, Percent(80.0));
    engine
        .save_scene("Work light", &ids, Duration::ZERO)
        .unwrap();
    engine.set(&ids, Attribute::Intensity, Percent(20.0));
    let mut output = Output::new().unwrap();
    output.assign(
        1,
        Route::Sacn {
            universe: 1,
            priority,
            target: Some(target),
        },
    );
    let running = engine::spawn(engine, output);
    running.send(Command::SetFallback {
        scene: Some("Work light".into()),
    });
    std::thread::sleep(Duration::from_millis(200));
    drain(&socket);
    (running, socket)
}

/// Priority and channel 1 of each sACN packet received during `duration`,
/// with the time since the start.
fn record_sacn(socket: &UdpSocket, duration: Duration) -> Vec<(Duration, u8, u8)> {
    let start = Instant::now();
    let mut packets = Vec::new();
    while start.elapsed() < duration {
        if let Some((_, priority, data)) = receive_sacn(socket) {
            packets.push((start.elapsed(), priority, data[0]));
        }
    }
    packets
}

/// The priorities of the packets that carried `value` on channel 1.
fn priorities_with(packets: &[(Duration, u8, u8)], value: u8) -> Vec<u8> {
    let mut priorities: Vec<u8> = packets
        .iter()
        .filter(|&&(_, _, v)| v == value)
        .map(|&(_, p, _)| p)
        .collect();
    priorities.dedup();
    priorities
}

// @req US-030, FR-093
#[test]
fn the_fallback_look_is_sent_with_sacn_priority_one_higher() {
    let _serial = one_at_a_time();
    let (running, socket) = sacn_rig(100);

    running.send(Command::Stall {
        duration: Duration::from_millis(1500),
    });
    let packets = record_sacn(&socket, Duration::from_millis(2500));

    assert_eq!(
        priorities_with(&packets, WORK_LIGHT),
        [101],
        "the fallback look"
    );
    assert_eq!(
        priorities_with(&packets, SHOW),
        [100],
        "the computed values"
    );
    running.stop();
}

// @req US-030, FR-093
#[test]
fn the_sacn_priority_of_the_fallback_look_is_at_most_200() {
    let _serial = one_at_a_time();
    let (running, socket) = sacn_rig(200);

    running.send(Command::Stall {
        duration: Duration::from_millis(1500),
    });
    let packets = record_sacn(&socket, Duration::from_millis(1800));

    assert_eq!(
        priorities_with(&packets, WORK_LIGHT),
        [200],
        "the fallback look"
    );
    running.stop();
}
