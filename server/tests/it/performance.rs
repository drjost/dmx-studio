// Performance part 1 (US-670): the frame rate, Sparse send, a node that takes
// no packets, reports from the last finished frame and timing that follows the
// clock. The measurement on a Raspberry Pi 4 (TC-130) is manual and open.

use crate::common;

use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use common::effects::{on_group, sawtooth};
use common::{drain, fixture_type, node, receive_art_dmx, temp_path};
use dmx_studio::engine::{
    self, Attribute, Command, Engine, FixtureId, FlowQuery, Percent, Running,
};
use dmx_studio::output::{Output, OutputSettings, Route};
use dmx_studio::startup;
use dmx_studio::store::ProjectStore;

fn art_net(target: SocketAddr, port_address: u16) -> Route {
    Route::ArtNet {
        target,
        port_address,
    }
}

/// One dimmer on universe 1, sent to `target`.
fn dimmer(target: SocketAddr) -> (Engine, Output, FixtureId) {
    let mut engine = Engine::new();
    let kind = fixture_type("Dimmer", &[Attribute::Intensity]);
    let id = engine
        .add_fixture("Dimmer", &kind, "Standard", 1, 1)
        .unwrap();
    let mut output = Output::new().unwrap();
    output.assign(1, art_net(target, 0));
    (engine, output, id)
}

/// The arrival and first value of every packet during `time`.
fn packets(socket: &UdpSocket, time: Duration) -> Vec<(Instant, u8)> {
    drain(socket);
    let start = Instant::now();
    let mut seen = Vec::new();
    while start.elapsed() < time {
        if let Some((_, data)) = receive_art_dmx(socket) {
            seen.push((Instant::now(), data[0]));
        }
    }
    seen
}

async fn set_rate(running: &Running, frame_rate: u16) -> bool {
    running
        .handle()
        .execute(Command::SetFrameRate { frame_rate })
        .await
        .is_ok()
}

// @req US-670, FR-1180
#[tokio::test(flavor = "multi_thread")]
async fn a_new_server_sends_40_frames_per_second_and_every_universe() {
    let (socket, target) = node();
    let (engine, output, _) = dimmer(target);
    let running = engine::spawn(engine, output);
    let state = running.handle().state().borrow().clone();
    assert_eq!(state.frame_rate, 40);
    assert!(!state.sparse_send);
    let seen = packets(&socket, Duration::from_secs(2));
    assert!((74..=84).contains(&seen.len()), "{} packets", seen.len());
    running.stop();
}

// @req US-670, FR-1180
#[tokio::test(flavor = "multi_thread")]
async fn the_frames_are_sent_at_the_chosen_rate() {
    let (socket, target) = node();
    let (engine, output, _) = dimmer(target);
    let running = engine::spawn(engine, output);
    for (rate, expected) in [(25, 46..=54), (44, 80..=92)] {
        assert!(set_rate(&running, rate).await);
        std::thread::sleep(Duration::from_millis(100));
        let seen = packets(&socket, Duration::from_secs(2));
        assert!(
            expected.contains(&seen.len()),
            "{rate}: {} packets in 2 s",
            seen.len()
        );
    }
    assert!(!set_rate(&running, 33).await, "33 is not offered");
    running.stop();
}

// @req US-670, FR-1182
#[tokio::test(flavor = "multi_thread")]
async fn sparse_send_repeats_a_standing_look_about_once_a_second() {
    let (socket, target) = node();
    let (engine, output, id) = dimmer(target);
    let running = engine::spawn(engine, output);
    running
        .handle()
        .execute(Command::SetSparseSend { on: true })
        .await
        .unwrap();
    std::thread::sleep(Duration::from_millis(500));

    let seen = packets(&socket, Duration::from_millis(3000));
    assert!((2..=4).contains(&seen.len()), "{} packets", seen.len());
    for pair in seen.windows(2) {
        let gap = pair[1].0 - pair[0].0;
        assert!(
            (Duration::from_millis(750)..=Duration::from_millis(1050)).contains(&gap),
            "gap {gap:?}"
        );
    }

    drain(&socket);
    let changed = Instant::now();
    running.send(Command::Set {
        fixtures: vec![id],
        attribute: Attribute::Intensity,
        level: Percent(100.0),
    });
    while receive_art_dmx(&socket).expect("sent").1[0] != 255 {}
    assert!(changed.elapsed() < Duration::from_millis(150));
    running.stop();
}

// @req US-670, FR-1183
#[tokio::test(flavor = "multi_thread")]
async fn a_node_that_takes_no_packets_does_not_hold_the_others() {
    let (socket, target) = node();
    let (engine, mut output, _) = dimmer(target);
    // An IPv6 address cannot be reached from the IPv4 socket, so every
    // system refuses the packet.
    output.assign(2, art_net("[::1]:6454".parse().unwrap(), 1));
    let running = engine::spawn(engine, output);
    let seen = packets(&socket, Duration::from_secs(2));
    assert!((74..=84).contains(&seen.len()), "{} packets", seen.len());
    assert!(running.handle().performance().refused_packets > 0);
    running.stop();
}

// @req US-670, FR-1180, FR-1182
#[test]
fn the_output_settings_are_kept_in_the_show_file() {
    let path = temp_path("output-settings").with_extension("db");
    let mut store = ProjectStore::open(&path).unwrap();
    assert_eq!(store.output_settings(), OutputSettings::default());
    let chosen = OutputSettings {
        frame_rate: 30,
        sparse_send: true,
    };
    store.set_output_settings(&chosen).unwrap();
    drop(store);
    let store = ProjectStore::open(&path).unwrap();
    assert_eq!(store.output_settings(), chosen);
    assert_eq!(startup::restore(&store).unwrap().output.settings(), chosen);
}

/// Intensity of 8 fixtures driven by an effect instance.
fn effect_rig() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let kind = fixture_type("Dimmer", &[Attribute::Intensity]);
    let ids: Vec<_> = (0..8u16)
        .map(|i| {
            engine
                .add_fixture(&format!("D{i}"), &kind, "Standard", 1, 1 + i)
                .unwrap()
        })
        .collect();
    engine.save_group("All", &ids).unwrap();
    engine
        .set_effect_definition(sawtooth("Ramp", 2.0))
        .unwrap();
    engine
        .set_effect_instance(on_group("Run", "Ramp", "All", Attribute::Intensity))
        .unwrap();
    (engine, ids)
}

// Reports are built from a copy of the engine taken after a frame.
// @req US-670, FR-1184
#[test]
fn a_copy_of_the_engine_reports_the_values_its_frame_sent() {
    let (mut engine, ids) = effect_rig();
    let base = Instant::now();
    engine.start_effect("Run", base).unwrap();
    let at = base + Duration::from_millis(700);
    let sent = engine.frame_at(at);

    let copy = engine.clone();
    // The engine goes on with later frames and a change.
    engine.set_by_hand(&ids, Attribute::Intensity, Percent(5.0));
    engine.frame_at(base + Duration::from_millis(1400));

    let report = copy.flow(&FlowQuery::Fixtures { fixtures: ids }, at);
    for (i, fixture) in report.fixtures.iter().enumerate() {
        assert_eq!(fixture.channels[0].dmx, [sent.universe(1)[i]]);
    }
    assert_eq!(copy.channels(1, at).output, sent.universe(1).to_vec());
}

/// How long a fade of 2 s on channel 1 and one cycle of an effect of 2 s on
/// channel 2 take at `frame_rate`.
async fn timing(frame_rate: u16) -> (Duration, Duration) {
    let (socket, target) = node();
    let (mut engine, output, id) = dimmer(target);
    let kind = fixture_type("Dimmer", &[Attribute::Intensity]);
    let other = engine
        .add_fixture("Other", &kind, "Standard", 1, 2)
        .unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(100.0));
    engine
        .save_scene("Up", &[id], Duration::from_secs(2))
        .unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(0.0));
    engine.save_group("Ramped", &[other]).unwrap();
    engine
        .set_effect_definition(sawtooth("Ramp", 2.0))
        .unwrap();
    engine
        .set_effect_instance(on_group("Run", "Ramp", "Ramped", Attribute::Intensity))
        .unwrap();
    let running = engine::spawn(engine, output);
    assert!(set_rate(&running, frame_rate).await);
    std::thread::sleep(Duration::from_millis(100));
    let receive = || receive_art_dmx(&socket).expect("sent").1;

    drain(&socket);
    let start = Instant::now();
    running.send(Command::RecallScene { name: "Up".into() });
    while receive()[0] != 255 {
        assert!(start.elapsed() < Duration::from_secs(5), "the fade ends");
    }
    let fade = start.elapsed();

    running.send(Command::StartEffect { name: "Run".into() });
    // The times at which the ramp starts again.
    let mut wraps = Vec::new();
    let mut last = 0u8;
    let start = Instant::now();
    drain(&socket);
    while wraps.len() < 2 {
        let value = receive()[1];
        if last > 200 && value < 50 {
            wraps.push(Instant::now());
        }
        last = value;
        assert!(start.elapsed() < Duration::from_secs(10), "the ramp repeats");
    }
    running.stop();
    (fade, wraps[1] - wraps[0])
}

// @req US-670, FR-1181
#[tokio::test(flavor = "multi_thread")]
async fn a_fade_and_an_effect_cycle_take_as_long_at_25_as_at_44_frames_per_second() {
    let two_seconds = Duration::from_millis(1850)..=Duration::from_millis(2150);
    for rate in [25, 44] {
        let (fade, cycle) = timing(rate).await;
        assert!(two_seconds.contains(&fade), "fade at {rate}: {fade:?}");
        assert!(two_seconds.contains(&cycle), "cycle at {rate}: {cycle:?}");
    }
}
