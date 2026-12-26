// The values a Live page watches for its displays and fader stripes
// (US-600, US-601; ADR-0120).

use crate::common;

use std::time::{Duration, Instant};

use common::effects::*;
use common::fixture_type;
use dmx_studio::effects::{EffectConnection, EffectInstance, EffectTarget, LaneType};
use dmx_studio::engine::{
    self, Attribute, Command, Engine, FixtureId, Percent, SourceKind, ValuesQuery, ValuesReport,
    WatchedChannel, WatchedGroupChannel, WatchedOutput,
};
use dmx_studio::layouts::{Control, ControlKind, Display, Indicator, Layout, MeterSource, Page};
use dmx_studio::output::Output;
use dmx_studio::projects::{self, Project};
use dmx_studio::web::{Assets, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

/// Two pars with intensity and red at 1 and 3 in "Front", at 80 % and 40 %
/// intensity, and an instance "Glow" of a level effect that does not run.
fn rig() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity, Attribute::Red]);
    let ids = vec![
        engine.add_fixture("Par 1", &par, "Standard", 1, 1).unwrap(),
        engine.add_fixture("Par 2", &par, "Standard", 1, 3).unwrap(),
    ];
    engine.save_group("Front", &ids).unwrap();
    engine.set(&ids[..1], Attribute::Intensity, Percent(80.0));
    engine.set(&ids[1..], Attribute::Intensity, Percent(40.0));
    engine
        .set_effect_definition(definition(
            "Level",
            vec![input("Level", LaneType::Dmx8, 255.0)],
            Vec::new(),
            &["Level"],
        ))
        .unwrap();
    let mut glow = EffectInstance {
        name: "Glow".into(),
        definition: "Level".into(),
        group: "Front".into(),
        outputs: [(
            "Level".into(),
            EffectTarget::Attribute {
                attribute: Attribute::Red,
            },
        )]
        .into(),
        ..EffectInstance::default()
    };
    glow.inputs
        .insert("Level".into(), EffectConnection::Fixed { value: 76.5 });
    engine.set_effect_instance(glow).unwrap();
    (engine, ids)
}

fn everything(ids: &[FixtureId]) -> ValuesQuery {
    ValuesQuery {
        fixtures: ids.to_vec(),
        channels: vec![WatchedChannel {
            universe: 1,
            channel: 3,
        }],
        group_channels: vec![WatchedGroupChannel {
            group: "Front".into(),
            channel: "Intensity".into(),
        }],
        outputs: vec![WatchedOutput {
            instance: "Glow".into(),
            output: "Level".into(),
        }],
        sources: false,
    }
}

fn report(engine: &Engine, query: &ValuesQuery) -> ValuesReport {
    engine.values(query, Instant::now())
}

// @req FR-902, FR-900
#[test]
fn a_fixture_is_reported_before_and_after_the_masters() {
    let (mut engine, ids) = rig();
    engine.set_grand_master(Percent(50.0));

    let report = report(&engine, &everything(&ids));

    let first = &report.fixtures[0];
    assert_eq!(first.fixture, ids[0]);
    assert_eq!(first.before, vec![204, 0]);
    assert_eq!(first.output, vec![102, 0]);
    assert_eq!(report.channels[0].before, 102);
    assert_eq!(report.channels[0].output, 51);
}

// @req FR-902
#[test]
fn blackout_darkens_the_output_but_not_the_values_before_the_masters() {
    let (mut engine, ids) = rig();
    engine.set_blackout(true);

    let report = report(&engine, &everything(&ids));

    assert_eq!(report.fixtures[0].output, vec![0, 0]);
    assert_eq!(report.fixtures[0].before, vec![204, 0]);
}

// @req FR-904
#[test]
fn a_group_channel_is_the_highest_of_its_fixtures_and_an_output_its_level() {
    let (mut engine, ids) = rig();
    let now = Instant::now();
    assert_eq!(
        engine.values(&everything(&ids), now).outputs[0].level,
        0.0,
        "an instance that does not run publishes nothing"
    );
    engine.start_effect("Glow", now).unwrap();

    let report = engine.values(&everything(&ids), now);

    assert_eq!(report.group_channels[0].before, 204);
    assert_eq!(report.group_channels[0].output, 204);
    let level = report.outputs[0].level;
    assert!((level - 30.0).abs() < 0.5, "{level}");
    assert_eq!(report.fixtures[0].output[1], 77, "the effect drives red");
}

// @req FR-902
#[test]
fn the_sources_of_a_fixture_are_reported_only_when_asked() {
    let (engine, ids) = rig();
    let mut query = everything(&ids);
    assert!(report(&engine, &query).fixtures[0].sources.is_empty());

    query.sources = true;
    let report = report(&engine, &query);

    let source = &report.fixtures[0].sources[0];
    assert_eq!(source.address, 1);
    assert_eq!(source.kind, SourceKind::Programmer);
}

// @req FR-903
#[test]
fn what_does_not_exist_is_left_out_of_the_report() {
    let (engine, _) = rig();
    let query = ValuesQuery {
        fixtures: vec![FixtureId(999)],
        group_channels: vec![WatchedGroupChannel {
            group: "Back".into(),
            channel: "Intensity".into(),
        }],
        outputs: vec![WatchedOutput {
            instance: "Gone".into(),
            output: "Level".into(),
        }],
        ..ValuesQuery::default()
    };

    assert_eq!(report(&engine, &query), ValuesReport::default());
}

// ---- The indicator of a fader in the project and on deletion ----

fn page_with(indicators: &[Option<Indicator>]) -> Layout {
    let controls = indicators
        .iter()
        .enumerate()
        .map(|(i, indicator)| {
            let mut c = Control::new(&format!("F{i}"), ControlKind::Fader, i as u8 + 1, 1, 1, 3);
            c.indicator = indicator.clone();
            c
        })
        .collect();
    Layout {
        name: "Show".into(),
        columns: 8,
        rows: 6,
        pages: vec![Page {
            name: "One".into(),
            controls,
            left_out: Vec::new(),
        }],
    }
}

fn every_kind(ids: &[FixtureId]) -> Vec<Option<Indicator>> {
    vec![
        None,
        Some(Indicator::Off),
        Some(Indicator::GroupColour {
            group: "Front".into(),
        }),
        Some(Indicator::Fixture { fixture: ids[1] }),
        Some(Indicator::Channel {
            universe: 1,
            channel: 3,
        }),
        Some(Indicator::GroupChannel {
            group: "Front".into(),
            channel: "Intensity".into(),
        }),
        Some(Indicator::Output {
            instance: "Glow".into(),
            output: "Level".into(),
        }),
    ]
}

// @req FR-915
#[test]
fn indicators_stay_with_the_project_and_its_file() {
    let (mut engine, ids) = rig();
    let layout = page_with(&every_kind(&ids));
    engine.set_layout(layout.clone()).unwrap();
    let running = engine::spawn(engine, Output::new().unwrap());
    let state = running.handle().state().borrow().clone();
    running.stop();

    let project = Project::from_state("Gala", &state);
    let imported = projects::from_file(&projects::to_file(&project).unwrap()).unwrap();

    assert_eq!(imported.layouts, vec![layout]);
}

// @req FR-915
#[test]
fn a_project_saved_before_indicators_loads_with_every_fader_automatic() {
    let state = dmx_studio::engine::State {
        layouts: vec![page_with(&[None])],
        ..Default::default()
    };
    let file = projects::to_file(&Project::from_state("Old", &state)).unwrap();
    assert!(!String::from_utf8_lossy(&file).contains("indicator"));

    let imported = projects::from_file(&file).unwrap();

    assert_eq!(imported.layouts[0].pages[0].controls[0].indicator, None);
}

fn indicators(layouts: &[Layout]) -> Vec<Option<Indicator>> {
    layouts[0].pages[0]
        .controls
        .iter()
        .map(|c| c.indicator.clone())
        .collect()
}

// @req FR-904
#[tokio::test(flavor = "multi_thread")]
async fn an_indicator_whose_source_is_deleted_returns_to_automatic() {
    let (mut engine, ids) = rig();
    let rgb = fixture_type("Rgb", &[Attribute::Red, Attribute::Green, Attribute::Blue]);
    let wash = engine.add_fixture("Wash", &rgb, "Standard", 1, 10).unwrap();
    engine.save_group("Washes", &[wash]).unwrap();
    let mut kinds = every_kind(&ids);
    kinds.push(Some(Indicator::GroupColour {
        group: "Washes".into(),
    }));
    engine.set_layout(page_with(&kinds)).unwrap();
    let running = engine::spawn(engine, Output::new().unwrap());
    let handle = running.handle();

    handle
        .execute(Command::RemoveEffectInstance {
            name: "Glow".into(),
        })
        .await
        .unwrap();
    handle
        .execute(Command::RemoveFixtures {
            fixtures: vec![ids[1]],
            confirmed: true,
        })
        .await
        .unwrap();
    let state = handle.state();
    let after = loop {
        let now = indicators(&state.borrow().layouts);
        if now[3].is_none() {
            break now;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    };

    assert_eq!(after[1], Some(Indicator::Off), "None is no source");
    assert_eq!(after[2], None, "Front has no red, green and blue");
    assert!(after[5].is_some() && after[7].is_some(), "the groups stay");
    assert_eq!(after[4], None, "the channel went with its fixture");
    assert_eq!(after[6], None, "the instance is gone");
    running.stop();
}

// @req FR-904, FR-915
#[test]
fn renaming_an_own_group_channel_keeps_the_indicators_on_it() {
    let (mut engine, _) = rig();
    let name = engine.create_group_channel("Front", "Warm").unwrap();
    let bar = |channel: &str| MeterSource::GroupChannel {
        group: "Front".into(),
        channel: channel.into(),
    };
    let mut layout = page_with(&[Some(Indicator::GroupChannel {
        group: "Front".into(),
        channel: name.clone(),
    })]);
    let mut meter = Control::new("Levels", ControlKind::LevelMeter, 3, 1, 2, 2);
    meter.display = Some(Display {
        meters: vec![bar(&name)],
        ..Display::default()
    });
    layout.pages[0].controls.push(meter);
    engine.set_layout(layout).unwrap();

    engine
        .rename_group_channel("Front", "Warm", "Amber")
        .unwrap();

    assert_eq!(
        indicators(engine.layouts())[0],
        Some(Indicator::GroupChannel {
            group: "Front".into(),
            channel: "Amber".into()
        })
    );
    let meter = &engine.layouts()[0].pages[0].controls[1];
    assert_eq!(meter.display.as_ref().unwrap().meters, vec![bar("Amber")]);
}

// @req FR-904
#[test]
fn renaming_a_group_keeps_the_indicators_on_it() {
    let (mut engine, ids) = rig();
    engine.set_layout(page_with(&every_kind(&ids))).unwrap();

    engine.rename_group("Front", "Stage").unwrap();

    let after = indicators(engine.layouts());
    assert_eq!(
        after[2],
        Some(Indicator::GroupColour {
            group: "Stage".into()
        })
    );
    assert_eq!(
        after[5],
        Some(Indicator::GroupChannel {
            group: "Stage".into(),
            channel: "Intensity".into()
        })
    );
}

// ---- The watch over the WebSocket ----

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn next_values(socket: &mut Socket, limit: Duration) -> Option<Value> {
    tokio::time::timeout(limit, async {
        loop {
            if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                let value: Value = serde_json::from_str(&text).unwrap();
                if value["type"] == "Values" {
                    return value["report"].clone();
                }
            }
        }
    })
    .await
    .ok()
}

async fn send(socket: &mut Socket, message: Value) {
    socket
        .send(Message::Text(message.to_string().into()))
        .await
        .unwrap();
}

fn serve(engine: Engine) -> (engine::Running, WebServer, String) {
    let running = engine::spawn(engine, Output::new().unwrap());
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let server = WebServer::start(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
    )
    .unwrap();
    let url = format!("ws://{}/ws", server.local_addr());
    (running, server, url)
}

// @req FR-902, NFR-090
#[tokio::test(flavor = "multi_thread")]
async fn a_watching_device_gets_values_only_when_they_change() {
    let (engine, ids) = rig();
    let (running, server, url) = serve(engine);
    let (mut socket, _) = tokio_tungstenite::connect_async(url).await.unwrap();

    send(
        &mut socket,
        json!({"type": "WatchValues", "query": {"fixtures": [ids[0]]}}),
    )
    .await;
    let first = next_values(&mut socket, Duration::from_secs(3))
        .await
        .unwrap();
    assert_eq!(first["fixtures"][0]["output"][0], 204);
    assert!(
        next_values(&mut socket, Duration::from_millis(350))
            .await
            .is_none(),
        "nothing changed, so nothing is sent"
    );

    let sent = Instant::now();
    send(
        &mut socket,
        json!({"type": "SetGrandMaster", "level": 50.0}),
    )
    .await;
    let next = next_values(&mut socket, Duration::from_secs(3))
        .await
        .unwrap();
    assert_eq!(next["fixtures"][0]["output"][0], 102);
    assert!(
        sent.elapsed() < Duration::from_millis(200),
        "took {:?}",
        sent.elapsed()
    );

    send(&mut socket, json!({"type": "WatchValues", "query": null})).await;
    send(
        &mut socket,
        json!({"type": "SetGrandMaster", "level": 25.0}),
    )
    .await;
    assert!(
        next_values(&mut socket, Duration::from_millis(350))
            .await
            .is_none()
    );
    drop(server);
    running.stop();
}
