// What the definition editor needs from the server: the Map step, the
// built-in inputs, the settings catalogue the client mirrors, and the test
// run of a definition that reaches no light.

use crate::common;

use std::time::Duration;

use common::effects::*;
use common::fixture_type;
use dmx_studio::effects::preview::Preview;
use dmx_studio::effects::steps::{self, SettingRange};
use dmx_studio::effects::{BuiltIn, EffectInput, LaneType, Runner, StepKind};
use dmx_studio::engine::{self, Attribute, Engine};
use dmx_studio::expression::{Vars, compile_script};
use dmx_studio::output::Output;
use dmx_studio::web::{Assets, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

fn data(file: &str) -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/data")
        .join(file);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn f(value: &Value) -> f32 {
    value.as_f64().unwrap() as f32
}

fn builtin(name: &str, kind: LaneType, source: BuiltIn) -> EffectInput {
    EffectInput {
        builtin: Some(source),
        ..input(name, kind, 0.0)
    }
}

// @req FR-805, FR-827
#[test]
fn the_settings_of_every_step_match_the_table_the_client_reads() {
    let table = data("effect-steps.json");
    for (name, entry) in table.as_object().unwrap() {
        let kind: StepKind = serde_json::from_value(json!(name)).unwrap();
        assert_eq!(
            steps::writes(kind),
            entry["writes"].as_u64().map(|w| w as usize),
            "{name}"
        );
        let specs = steps::settings(kind);
        let listed = entry["settings"].as_array().unwrap();
        assert_eq!(specs.len(), listed.len(), "{name}");
        for (spec, expected) in specs.iter().zip(listed) {
            assert_eq!(spec.name, expected["name"], "{name}");
            assert_eq!(spec.default, f(&expected["default"]), "{name}");
            match spec.range {
                SettingRange::Number(low, high) | SettingRange::Time(low, high) => {
                    let time = matches!(spec.range, SettingRange::Time(..));
                    assert_eq!(expected["range"], if time { "Time" } else { "Number" });
                    assert_eq!((low, high), (f(&expected["low"]), f(&expected["high"])));
                }
                SettingRange::Switch => assert_eq!(expected["range"], "Switch"),
                SettingRange::Choice(names) => {
                    assert_eq!(expected["choices"], json!(names), "{name}");
                }
            }
        }
    }
}

// @req FR-827
#[test]
fn the_map_curve_follows_the_shared_cases() {
    for case in data("effect-map-cases.json").as_array().unwrap() {
        let points: Vec<[f32; 2]> = serde_json::from_value(case["points"].clone()).unwrap();
        let mode = match case["mode"].as_str().unwrap() {
            "Smooth" => 0,
            "Linear" => 1,
            _ => 2,
        };
        let got = steps::map(&points, mode, f(&case["x"]));
        assert!((got - f(&case["y"])).abs() < 1e-4, "{case}: {got}");
    }
}

// @req FR-827
#[test]
fn a_map_step_writes_its_input_or_a_new_lane_through_the_curve() {
    let mut map = read(
        step(1, StepKind::Map, &[("mode", 1.0)], &[add("Level")]),
        "in",
        "Drive",
    );
    map.points = vec![[0.0, 1.0], [1.0, 0.0]];
    let definition = definition(
        "Invert",
        vec![input("Drive", LaneType::Dmx8, 0.0)],
        vec![map.clone()],
        &["Level"],
    );
    definition.check().unwrap();
    let mut runner = Runner::new(&definition, 1, &[]).unwrap();
    runner.input("Drive", 51.0);
    runner.step(0.025);
    // A new lane takes the type of the lane it reads: 255 - 51.
    assert!((runner.output(0, "Level").unwrap() - 204.0).abs() < 0.01);

    // The points are on the plane, from 0 to 1 and in order.
    for bad in [
        vec![[0.0, 0.0]],
        vec![[0.0, 0.0], [0.5, 2.0], [1.0, 1.0]],
        vec![[0.0, 0.0], [0.6, 0.5], [0.4, 0.5], [1.0, 1.0]],
        vec![[0.1, 0.0], [1.0, 1.0]],
    ] {
        let mut definition = definition.clone();
        definition.steps[0].points = bad;
        assert!(definition.check().is_err());
    }
}

// @req FR-979
#[test]
fn built_in_inputs_are_filled_for_every_fixture() {
    let definition = definition(
        "Built in",
        vec![
            builtin(
                "Tempo",
                LaneType::Number {
                    low: 40.0,
                    high: 240.0,
                },
                BuiltIn::Tempo,
            ),
            builtin(
                "Fixture",
                LaneType::Number {
                    low: 0.0,
                    high: 255.0,
                },
                BuiltIn::Fixture,
            ),
            builtin(
                "Count",
                LaneType::Number {
                    low: 0.0,
                    high: 255.0,
                },
                BuiltIn::Count,
            ),
            builtin(
                "Position",
                LaneType::Number {
                    low: 0.0,
                    high: 1.0,
                },
                BuiltIn::Position,
            ),
        ],
        vec![],
        &["Tempo", "Fixture", "Count", "Position"],
    );
    definition.check().unwrap();
    let mut runner = Runner::new(&definition, 6, &[]).unwrap();
    runner.tempo(90.0);
    runner.step(0.025);
    for i in 0..6 {
        assert!((runner.output(i, "Tempo").unwrap() - 90.0).abs() < 0.01);
        assert_eq!(runner.output(i, "Fixture"), Some(i as f32));
        assert_eq!(runner.output(i, "Count"), Some(6.0));
        let position = runner.output(i, "Position").unwrap();
        assert!((position - i as f32 / 5.0).abs() < 0.001);
    }
}

// @req FR-833
#[test]
fn the_script_cases_shared_with_the_client_hold() {
    let table = data("effect-script-cases.json");
    let lanes: Vec<String> = serde_json::from_value(table["lanes"].clone()).unwrap();
    let values: Vec<f64> = serde_json::from_value(table["values"].clone()).unwrap();
    for case in table["valid"].as_array().unwrap() {
        let vars = Vars {
            beat: case[2].as_f64().unwrap(),
            ..Vars::default()
        };
        let text = case[0].as_str().unwrap();
        let got = compile_script(text, &lanes)
            .unwrap_or_else(|e| panic!("{text}: {e}"))
            .eval_with(&vars, &values);
        assert!(
            (got - case[1].as_f64().unwrap()).abs() < 1e-9,
            "{text}: {got}"
        );
    }
    for text in table["invalid"].as_array().unwrap() {
        assert!(
            compile_script(text.as_str().unwrap(), &lanes).is_err(),
            "{text}"
        );
    }
}

// @req FR-812
#[test]
fn a_test_run_gives_six_fixtures_and_the_value_each_step_writes() {
    let definition = definition(
        "Levels",
        vec![input("Size", LaneType::Dmx8, 0.0)],
        vec![
            read(
                step(7, StepKind::Range, &[("high", 0.5)], &[add("Half")]),
                "in",
                "Size",
            ),
            read(
                step(
                    8,
                    StepKind::Range,
                    &[("low", 1.0), ("high", 0.0)],
                    &[change("Half")],
                ),
                "in",
                "Half",
            ),
        ],
        &["Half"],
    );
    let mut preview = Preview::default();
    let inputs = [("Size".to_string(), 255.0)].into_iter().collect();
    let report = preview
        .report(&definition, &[], 120.0, &inputs, 0.05)
        .unwrap();
    assert_eq!(report.definition, "Levels");
    assert_eq!(report.lanes, ["Size", "Half"]);
    assert_eq!(report.values.len(), 6);
    assert_eq!(report.values[0][0], 255.0);
    // The first step writes a half, the second turns it round.
    let written: Vec<(u32, f32)> = report.writes.iter().map(|w| (w.step, w.value)).collect();
    assert_eq!(written.len(), 2);
    assert_eq!(written[0].0, 7);
    assert!((written[0].1 - 127.5).abs() < 0.01);
    assert!((written[1].1 - 127.5).abs() < 0.01);
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn next(socket: &mut Socket, kind: &str) -> Value {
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
    .unwrap_or_else(|_| panic!("no {kind}"))
}

async fn send(socket: &mut Socket, message: Value) {
    socket
        .send(Message::Text(message.to_string().into()))
        .await
        .unwrap();
}

// @req FR-812
#[tokio::test(flavor = "multi_thread")]
async fn a_watched_test_run_reports_without_sending_to_the_lights() {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity]);
    engine.add_fixture("A", &par, "Standard", 1, 1).unwrap();
    let running = engine::spawn(engine, Output::new().unwrap());
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let server = WebServer::start(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
    )
    .unwrap();
    let url = format!("ws://{}/ws", server.local_addr());
    let mut socket = tokio_tungstenite::connect_async(&url).await.unwrap().0;
    let before = next(&mut socket, "State").await;

    send(
        &mut socket,
        json!({"type": "NewEffectDefinition", "name": "Level"}),
    )
    .await;
    next(&mut socket, "State").await;
    send(
        &mut socket,
        json!({"type": "WatchEffect", "preview": {"definition": "Level", "inputs": {"Value": 99.0}}}),
    )
    .await;
    let report = next(&mut socket, "EffectPreview").await;
    assert_eq!(report["report"]["values"][5][0], 99.0);
    // A new test value shows in a later report.
    send(
        &mut socket,
        json!({"type": "WatchEffect", "preview": {"definition": "Level", "inputs": {"Value": 7.0}}}),
    )
    .await;
    loop {
        let report = next(&mut socket, "EffectPreview").await;
        if report["report"]["values"][0][0] == 7.0 {
            break;
        }
    }
    // Nothing runs and the show is as it was, but for the new definition.
    send(
        &mut socket,
        json!({"type": "NewEffectDefinition", "name": "Other"}),
    )
    .await;
    let after = next(&mut socket, "State").await;
    assert_eq!(after["state"]["universes"], before["state"]["universes"]);
    assert!(after["state"]["running_effects"].is_null());
}
