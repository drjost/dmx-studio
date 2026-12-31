// The Signal flow report: sources, rule, processing, masters and DMX output
// of fixture channels (US-121, US-122; ADR-0060).

use crate::common;

use std::time::{Duration, Instant};

use common::fixture_type;
use dmx_studio::engine::{
    self, Attribute, ChannelDetail, Engine, FixtureFlow, FixtureId, FixtureType, FlowChannel,
    FlowMaster, FlowQuery, MixRule, Mode, MuteTarget, Percent, Processing, SourceKind,
};
use dmx_studio::output::Output;
use dmx_studio::web::{Assets, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

/// Two pars with intensity and red at 1 and 3 in the group "Front" and a
/// 16-bit moving head at 10 that is in no group; the scene "Look" stores the
/// pars at 80 % intensity and is recalled.
fn rig() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity, Attribute::Red]);
    let head = FixtureType {
        name: "Head".into(),
        modes: vec![Mode {
            name: "16 bit".into(),
            channels: vec![Attribute::Intensity, Attribute::Pan, Attribute::Pan],
            details: vec![
                ChannelDetail::default(),
                ChannelDetail::default(),
                ChannelDetail {
                    fine_of: Some(1),
                    ..Default::default()
                },
            ],
        }],
        ..Default::default()
    };
    let ids = vec![
        engine.add_fixture("Par 1", &par, "Standard", 1, 1).unwrap(),
        engine.add_fixture("Par 2", &par, "Standard", 1, 3).unwrap(),
        engine.add_fixture("Head", &head, "16 bit", 1, 10).unwrap(),
    ];
    engine.save_group("Front", &ids[..2]).unwrap();
    engine.set(&ids[..2], Attribute::Intensity, Percent(80.0));
    engine
        .save_scene("Look", &ids[..2], Duration::ZERO)
        .unwrap();
    engine.set(&ids[..2], Attribute::Intensity, Percent(0.0));
    engine.recall_scene("Look", Instant::now()).unwrap();
    (engine, ids)
}

fn fixture_flow(engine: &Engine, id: FixtureId) -> FixtureFlow {
    let report = engine.flow(&FlowQuery::Fixtures { fixtures: vec![id] }, Instant::now());
    report.fixtures.into_iter().next().expect("the fixture")
}

fn channel(flow: &FixtureFlow, attribute: Attribute) -> &FlowChannel {
    flow.channels
        .iter()
        .find(|c| c.attribute == attribute)
        .expect("the channel")
}

// @req US-885, FR-374, FR-375
#[test]
fn the_intensity_of_a_fixture_lists_its_sources_and_the_highest_counts() {
    let (mut engine, ids) = rig();
    engine
        .send_group_channel(
            "Master",
            "Front",
            "Intensity",
            Percent(30.0),
            Instant::now(),
        )
        .unwrap();

    let flow = fixture_flow(&engine, ids[0]);
    let intensity = channel(&flow, Attribute::Intensity);

    assert_eq!(flow.name, "Par 1");
    assert_eq!(intensity.rule, MixRule::Highest);
    assert_eq!(intensity.sources.len(), 2);
    let scene = &intensity.sources[0];
    assert_eq!(scene.kind, SourceKind::Scene);
    assert_eq!(scene.name, "Look");
    assert_eq!(scene.level, 80.0);
    assert!(scene.counts);
    let control = &intensity.sources[1];
    assert_eq!(control.kind, SourceKind::Control);
    assert_eq!(control.name, "Master");
    assert_eq!(control.group.as_deref(), Some("Front"));
    assert_eq!(control.channel.as_deref(), Some("Intensity"));
    assert_eq!(control.level, 30.0);
    assert!(!control.counts, "overruled");
}

// @req US-885, FR-374, FR-375
#[test]
fn a_channel_without_sources_says_nothing_sends() {
    let (engine, ids) = rig();

    let flow = fixture_flow(&engine, ids[0]);
    let red = channel(&flow, Attribute::Red);

    assert_eq!(red.rule, MixRule::Nothing);
    assert!(red.sources.is_empty());
}

// @req US-885, FR-375
#[test]
fn the_rule_names_set_by_hand_latest_change_and_one_source() {
    let (mut engine, ids) = rig();
    let now = Instant::now();
    engine.set_from("Red fader", &ids[..1], Attribute::Red, Percent(40.0));
    assert_eq!(
        channel(&fixture_flow(&engine, ids[0]), Attribute::Red).rule,
        MixRule::OneSource
    );

    engine
        .send_group_channel("Red", "Front", "Red", Percent(20.0), now)
        .unwrap();
    let flow = fixture_flow(&engine, ids[0]);
    let red = channel(&flow, Attribute::Red);
    assert_eq!(red.rule, MixRule::Latest);
    assert!(red.sources.iter().any(|s| s.name == "Red" && s.counts));

    engine.set_by_hand(&ids[..1], Attribute::Red, Percent(5.0));
    let flow = fixture_flow(&engine, ids[0]);
    let red = channel(&flow, Attribute::Red);
    assert_eq!(red.rule, MixRule::ByHand);
    let winner = red.sources.iter().find(|s| s.counts).unwrap();
    assert_eq!(winner.kind, SourceKind::ByHand);
    assert_eq!(winner.level, 5.0);
}

// @req US-885, FR-1585
#[test]
fn processing_and_masters_are_shown_with_their_percentages() {
    let (mut engine, ids) = rig();
    let now = Instant::now();
    let limit = Processing {
        limit: 90.0,
        ..Processing::default()
    };
    engine.set_processing("Front", "Intensity", limit).unwrap();
    engine
        .send_group_channel("Master", "Front", "Intensity", Percent(100.0), now)
        .unwrap();
    engine.set_mute(
        MuteTarget::Group {
            name: "Front".into(),
        },
        true,
    );
    engine.set_grand_master(Percent(90.0));
    engine.set_blackout(true);

    let flow = fixture_flow(&engine, ids[0]);
    let intensity = channel(&flow, Attribute::Intensity);

    let processing = intensity.processing.as_ref().expect("processing");
    assert_eq!(processing.group, "Front");
    assert_eq!(processing.channel, "Intensity");
    assert_eq!(processing.processing, limit);
    let control = intensity
        .sources
        .iter()
        .find(|s| s.name == "Master")
        .unwrap();
    assert_eq!(control.sent, 100.0);
    assert_eq!(control.level, 90.0);
    assert!(control.counts, "higher than the scene");
    assert!(intensity.masters.contains(&FlowMaster::Muted));
    // @req US-885, FR-1585
    let order: Vec<_> = serde_json::to_value(&intensity.masters)
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["kind"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(order, ["Muted", "GrandMaster", "Blackout"]);
    assert!(
        intensity
            .masters
            .contains(&FlowMaster::GrandMaster { percent: 90.0 })
    );
    assert!(intensity.masters.contains(&FlowMaster::Blackout));
    assert_eq!(intensity.dmx, vec![0]);
}

// @req US-885, FR-377, NFR-044
#[test]
fn a_16_bit_channel_shows_both_addresses_and_the_values_sent() {
    let (mut engine, ids) = rig();
    engine.set_from("Pan", &ids[2..], Attribute::Pan, Percent(50.0));
    let now = Instant::now();

    let flow = fixture_flow(&engine, ids[2]);
    let pan = channel(&flow, Attribute::Pan);
    let frame = engine.frame_at(now).universe(1);

    assert_eq!(pan.universe, 1);
    assert_eq!(pan.addresses, vec![11, 12]);
    assert_eq!(pan.dmx, vec![frame[10], frame[11]]);
    assert_eq!(pan.dmx, vec![128, 0]);
}

// @req US-885, NFR-044
#[test]
fn the_report_shows_exactly_the_values_of_the_frame() {
    let (mut engine, ids) = rig();
    let now = Instant::now();
    let mut seed = 7u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) % 101
    };
    for round in 0..20 {
        let level = Percent(next() as f32);
        match round % 4 {
            0 => engine.set_from("A", &ids, Attribute::Intensity, level),
            1 => engine
                .send_group_channel("B", "Front", "Red", level, now)
                .unwrap(),
            2 => engine.recall_scene("Look", now).unwrap(),
            _ => engine.set(&ids[1..], Attribute::Red, level),
        }
        let frame = engine.frame_at(now).universe(1);
        let report = engine.flow(
            &FlowQuery::Fixtures {
                fixtures: ids.clone(),
            },
            now,
        );
        for fixture in &report.fixtures {
            for channel in &fixture.channels {
                for (address, value) in channel.addresses.iter().zip(&channel.dmx) {
                    assert_eq!(
                        frame[usize::from(*address) - 1],
                        *value,
                        "round {round}, {} {:?}",
                        fixture.name,
                        channel.attribute
                    );
                }
            }
        }
    }
}

// @req US-122, FR-378
#[test]
fn a_control_lists_every_fixture_channel_it_reaches_and_who_overrules_it() {
    let (mut engine, ids) = rig();
    let now = Instant::now();
    engine
        .send_group_channel("Master", "Front", "Intensity", Percent(50.0), now)
        .unwrap();
    engine.set_from("Par 2 up", &ids[1..2], Attribute::Intensity, Percent(20.0));
    engine.recall_scene("Look", now).unwrap();

    let report = engine.flow(
        &FlowQuery::Source {
            name: "Master".into(),
        },
        now,
    );

    assert_eq!(report.fixtures.len(), 2);
    for fixture in &report.fixtures {
        assert_eq!(fixture.channels.len(), 1);
        let intensity = &fixture.channels[0];
        assert_eq!(intensity.attribute, Attribute::Intensity);
        let control = intensity
            .sources
            .iter()
            .find(|s| s.name == "Master")
            .unwrap();
        assert_eq!(control.channel.as_deref(), Some("Intensity"));
        assert!(!control.counts);
        let winner = intensity.sources.iter().find(|s| s.counts).unwrap();
        assert_eq!(winner.name, "Look", "overruled by the scene");
    }
    assert!(
        engine
            .flow(
                &FlowQuery::Source {
                    name: "Nobody".into()
                },
                now
            )
            .fixtures
            .is_empty(),
        "reaches no fixture channel"
    );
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

// @req US-885, FR-374, FR-377
#[tokio::test(flavor = "multi_thread")]
async fn a_device_watching_a_fixture_gets_its_report_and_updates() {
    let (engine, ids) = rig();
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

    let watch = json!({"type": "WatchFlow", "query": {"Fixtures": {"fixtures": [ids[0].0]}}});
    socket
        .send(Message::Text(watch.to_string().into()))
        .await
        .unwrap();
    let flow = next_of(&mut socket, "Flow").await;
    let channels = flow["report"]["fixtures"][0]["channels"]
        .as_array()
        .unwrap();
    let intensity = channels
        .iter()
        .find(|c| c["attribute"] == "Intensity")
        .unwrap();
    assert_eq!(intensity["dmx"][0], 204);

    let set = json!({"type": "SetChannel", "universe": 1, "channel": 1, "value": 10});
    socket
        .send(Message::Text(set.to_string().into()))
        .await
        .unwrap();
    let updated = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let flow = next_of(&mut socket, "Flow").await;
            let channels = flow["report"]["fixtures"][0]["channels"].clone();
            let intensity = channels
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["attribute"] == "Intensity")
                .cloned()
                .unwrap();
            if intensity["dmx"][0] == 10 {
                return intensity;
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(updated["rule"], "ByHand");
    drop(server);
    running.stop();
}
