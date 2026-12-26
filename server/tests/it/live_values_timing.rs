// NFR-090: with 5 devices watching 96 fixtures and 16 faders while an effect
// changes them every frame, each value reaches every device within 200 ms
// (95th percentile), at most 10 reports a second, and each universe is still
// sent 40 times per second with no gap longer than 50 ms. The measurement on
// a Raspberry Pi 4 is still to be done; this checks the build machine.

use crate::common;

use std::collections::HashMap;
use std::thread;
use std::time::{Duration, Instant};

use common::effects::*;
use common::{fixture_type, node, receive_art_dmx};
use dmx_studio::effects::{EffectInstance, EffectTarget, StepKind};
use dmx_studio::engine::{self, Attribute, Engine};
use dmx_studio::output::{Output, Route};
use dmx_studio::web::{Assets, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

const MEASURE: Duration = Duration::from_secs(5);
const DEVICES: usize = 5;

/// 96 RGB pars with intensity on two universes in "Wash", with a running
/// effect that changes their intensity every frame.
fn rig() -> (Engine, Vec<u32>) {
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
    let ids: Vec<_> = (0..96u16)
        .map(|i| {
            engine
                .add_fixture(
                    &format!("P{i}"),
                    &par,
                    "Standard",
                    1 + i / 48,
                    1 + 4 * (i % 48),
                )
                .unwrap()
        })
        .collect();
    engine.save_group("Wash", &ids).unwrap();
    let steps = vec![
        step(1, StepKind::Clock, &[], &[add("p")]),
        step(
            2,
            StepKind::Script,
            &[],
            &[formula(add("x"), "0.5 + 0.5 * sin(2 * pi * (t + i / n))")],
        ),
    ];
    engine
        .set_effect_definition(definition("Wave", Vec::new(), steps, &["x"]))
        .unwrap();
    engine
        .set_effect_instance(EffectInstance {
            name: "Wave".into(),
            definition: "Wave".into(),
            group: "Wash".into(),
            outputs: [(
                "x".into(),
                EffectTarget::Attribute {
                    attribute: Attribute::Intensity,
                },
            )]
            .into(),
            ..EffectInstance::default()
        })
        .unwrap();
    engine.start_effect("Wave", Instant::now()).unwrap();
    (engine, ids.iter().map(|id| id.0).collect())
}

/// The times at which one device got a report.
async fn watch(url: String, ids: Vec<u32>, until: tokio::time::Instant) -> Vec<Instant> {
    let (mut socket, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    let channels: Vec<Value> = (0..16)
        .map(|i| json!({"universe": 1, "channel": 1 + 4 * i}))
        .collect();
    let query = json!({"type": "WatchValues", "query": {"fixtures": ids, "channels": channels}});
    socket
        .send(Message::Text(query.to_string().into()))
        .await
        .unwrap();
    let mut got = Vec::new();
    let mut ping = tokio::time::interval(Duration::from_secs(1));
    loop {
        tokio::select! {
            _ = tokio::time::sleep_until(until) => return got,
            _ = ping.tick() => {
                socket.send(Message::Text(json!({"type": "Ping"}).to_string().into())).await.unwrap();
            }
            message = socket.next() => {
                if let Message::Text(text) = message.unwrap().unwrap()
                    && text.starts_with("{\"type\":\"Values\"")
                {
                    got.push(Instant::now());
                }
            }
        }
    }
}

// @req US-600, NFR-090
#[tokio::test(flavor = "multi_thread")]
#[ignore = "real-time test: needs an idle CPU; run it with --ignored"]
async fn five_watching_devices_follow_an_effect_while_frames_go_out() {
    let (socket, target) = node();
    let (engine, ids) = rig();
    let mut output = Output::new().unwrap();
    for universe in 1..=2 {
        output.assign(
            universe,
            Route::ArtNet {
                target,
                port_address: universe - 1,
            },
        );
    }
    let running = engine::spawn(engine, output);
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let server = WebServer::start(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
    )
    .unwrap();
    let url = format!("ws://{}/ws", server.local_addr());
    let until = tokio::time::Instant::now() + MEASURE;
    let devices: Vec<_> = (0..DEVICES)
        .map(|_| tokio::spawn(watch(url.clone(), ids.clone(), until)))
        .collect();
    let receiver = thread::spawn(move || {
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
        arrivals
    });

    for device in devices {
        let times = device.await.unwrap();
        // A value is at most as old as the gap between two reports.
        let mut gaps: Vec<Duration> = times.windows(2).map(|w| w[1] - w[0]).collect();
        gaps.sort();
        assert!(gaps.len() > 20, "only {} reports", times.len());
        let p95 = gaps[gaps.len() * 95 / 100];
        println!("{} reports, 95th percentile {p95:?}", times.len());
        assert!(p95 < Duration::from_millis(200), "{p95:?}");
        assert!(times.len() <= 10 * MEASURE.as_secs() as usize + 2);
    }
    let arrivals = receiver.join().unwrap();
    drop(server);
    running.stop();
    for port_address in 0..2 {
        let times = &arrivals[&port_address];
        let gap = times.windows(2).map(|w| w[1] - w[0]).max().unwrap();
        println!("universe {port_address}: {} frames, {gap:?}", times.len());
        assert!(times.len() >= 39 * MEASURE.as_secs() as usize - 10);
        assert!(gap <= Duration::from_millis(50), "{gap:?}");
    }
}
