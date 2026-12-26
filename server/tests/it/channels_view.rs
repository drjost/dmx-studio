// The live values of a universe for the Channels view: values before and
// after the masters and the source of each channel (US-145, US-146;
// ADR-0072).

use crate::common;

use std::time::{Duration, Instant};

use common::fixture_type;
use dmx_studio::engine::{self, Attribute, ChannelsReport, Engine, FixtureId, Percent, SourceKind};
use dmx_studio::output::Output;
use dmx_studio::web::{Assets, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

/// Two pars with intensity and red at 1 and 3 in the group "Front"; the
/// scene "Look" gives them 80 % intensity and is recalled.
fn rig() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity, Attribute::Red]);
    let ids = vec![
        engine.add_fixture("Par 1", &par, "Standard", 1, 1).unwrap(),
        engine.add_fixture("Par 2", &par, "Standard", 1, 3).unwrap(),
    ];
    engine.save_group("Front", &ids).unwrap();
    engine.set(&ids, Attribute::Intensity, Percent(80.0));
    engine.save_scene("Look", &ids, Duration::ZERO).unwrap();
    engine.set(&ids, Attribute::Intensity, Percent(0.0));
    engine.recall_scene("Look", Instant::now()).unwrap();
    (engine, ids)
}

fn source(report: &ChannelsReport, address: u16) -> Option<(SourceKind, String)> {
    report
        .sources
        .iter()
        .find(|s| s.address == address)
        .map(|s| (s.kind, s.name.clone()))
}

// @req US-145, FR-330
#[test]
fn the_report_gives_the_values_before_and_after_the_masters() {
    let (mut engine, _) = rig();
    engine.set_grand_master(Percent(50.0));

    let report = engine.channels(1, Instant::now());

    assert_eq!(report.universe, 1);
    assert_eq!(report.before.len(), 512);
    assert_eq!(report.output.len(), 512);
    assert_eq!(report.before[0], 204, "80 % before the grand master");
    assert_eq!(report.output[0], 102, "the grand master halves the output");
    assert_eq!(report.before[2], 204);
}

// @req US-146, FR-338
#[test]
fn each_used_channel_names_the_source_that_gives_its_value() {
    let (mut engine, _) = rig();
    engine.set_channel(1, 3, 10).unwrap();
    engine.set_channel(1, 100, 7).unwrap();

    let report = engine.channels(1, Instant::now());

    assert_eq!(source(&report, 1), Some((SourceKind::Scene, "Look".into())));
    assert_eq!(source(&report, 3).map(|s| s.0), Some(SourceKind::ByHand));
    assert_eq!(
        source(&report, 100).map(|s| s.0),
        Some(SourceKind::ByHand),
        "a free channel set by hand"
    );
    assert_eq!(source(&report, 2), None, "nothing sends to red");
    assert_eq!(report.before[2], 10);
    assert_eq!(report.before[99], 7);
}

// @req US-146, FR-338
#[test]
fn a_group_channel_set_by_hand_names_its_group() {
    let (mut engine, _) = rig();
    engine
        .set_group_channel_by_hand("Front", "Red", Percent(60.0), Instant::now())
        .unwrap();

    let report = engine.channels(1, Instant::now());

    let red = report.sources.iter().find(|s| s.address == 2).unwrap();
    assert_eq!(red.group.as_deref(), Some("Front"));
}

// @req US-146, FR-337
#[test]
fn the_values_follow_a_running_fade_without_a_command() {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity]);
    let id = engine.add_fixture("Par", &par, "Standard", 1, 1).unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(100.0));
    engine
        .save_scene("Up", &[id], Duration::from_secs(2))
        .unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(0.0));
    let start = Instant::now();
    engine.recall_scene("Up", start).unwrap();

    let early = engine
        .channels(1, start + Duration::from_millis(200))
        .before[0];
    let later = engine
        .channels(1, start + Duration::from_millis(1500))
        .before[0];

    assert!(early < later, "{early} then {later}");
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn next_of(socket: &mut Socket, kind: &str) -> Value {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                let value: Value = serde_json::from_str(&text).unwrap();
                if value["type"] == kind {
                    return value;
                }
            }
        }
    })
    .await
    .unwrap()
}

// @req US-146, FR-337, NFR-042
#[tokio::test(flavor = "multi_thread")]
async fn a_device_watching_a_universe_gets_its_values_within_200_ms_of_a_change() {
    let (engine, _) = rig();
    let running = engine::spawn(engine, Output::new().unwrap());
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let server = WebServer::start(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
    )
    .unwrap();
    let url = format!("ws://{}/ws", server.local_addr());
    let (mut socket, _) = tokio_tungstenite::connect_async(url).await.unwrap();

    let watch = json!({"type": "WatchChannels", "universe": 1});
    socket
        .send(Message::Text(watch.to_string().into()))
        .await
        .unwrap();
    let report = next_of(&mut socket, "Channels").await;
    assert_eq!(report["report"]["universe"], 1);
    assert_eq!(report["report"]["before"][0], 204);

    let set = json!({"type": "SetChannel", "universe": 1, "channel": 1, "value": 10});
    let sent = Instant::now();
    socket
        .send(Message::Text(set.to_string().into()))
        .await
        .unwrap();
    loop {
        let report = next_of(&mut socket, "Channels").await;
        if report["report"]["before"][0] == 10 {
            break;
        }
    }
    assert!(
        sent.elapsed() < Duration::from_millis(200),
        "took {:?}",
        sent.elapsed()
    );

    let stop = json!({"type": "WatchChannels", "universe": null});
    socket
        .send(Message::Text(stop.to_string().into()))
        .await
        .unwrap();
    drop(server);
    running.stop();
}
