// The virtual Intensity of fixtures without an Intensity channel (US-897,
// ADR-0186): what has it, how it is mixed, how it scales the colours, and who
// can use it.
//
// The flow report shows it as the first channel, `Intensity` without
// addresses. The fields that are new in the report are read as JSON.

use std::time::{Duration, Instant};

use crate::common;
use crate::masters::{control_master, start};

use common::effects::{
    add, definition, drives, group as effect_group, input, on_group, read, sawtooth, steady, step,
};
use common::fixture_type;
use dmx_studio::effects::{BuiltIn, EffectInput, EffectInstance, LaneType, StepKind};
use dmx_studio::engine::Attribute::{Amber, Blue, Green, Intensity, Lime, Pan, Red, UV, White};
use dmx_studio::engine::{
    Attribute, ChannelDetail, ChannelRule, Engine, FixtureEdit, FixtureId, FixtureType,
    FlashTarget, FlowQuery, GroupChannelKind, MasterTarget, Mode, MuteTarget, Percent, Quantise,
    RowKey,
};
use dmx_studio::layouts::{
    COLUMNS, Control, ControlKind, Layout, Link, LinkRow, Page, ROWS, RowDrive,
};
use dmx_studio::projects::{self, FORMAT_VERSION, Project};
use serde_json::Value;

const RGB: [Attribute; 3] = [Red, Green, Blue];
const ADDITIVE: [Attribute; 7] = [Red, Green, Blue, White, Amber, Lime, UV];

fn one(channels: &[Attribute]) -> (Engine, FixtureId) {
    let mut engine = Engine::new();
    engine.set_quantise(Quantise::None);
    let id = engine
        .add_fixture("PAR", &fixture_type("Par", channels), "Standard", 1, 1)
        .unwrap();
    (engine, id)
}

/// Three RGB pars at 1, 4 and 7 in the group "Wash", at red 100 % and blue
/// 50 %.
fn wash() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    engine.set_quantise(Quantise::None);
    let par = fixture_type("Par", &RGB);
    let ids: Vec<FixtureId> = (0..3u16)
        .map(|i| {
            let name = format!("PAR {}", i + 1);
            engine
                .add_fixture(&name, &par, "Standard", 1, 1 + 3 * i)
                .unwrap()
        })
        .collect();
    engine.save_group("Wash", &ids).unwrap();
    engine.set(&ids, Red, Percent(100.0));
    engine.set(&ids, Blue, Percent(50.0));
    (engine, ids)
}

/// The values from address 1 on.
fn out(engine: &Engine, at: Instant, count: usize) -> Vec<u8> {
    engine.frame_at(at).universe(1)[..count].to_vec()
}

#[track_caller]
fn assert_levels(actual: &[u8], percent: &[f32], what: &str) {
    let expected: Vec<u8> = percent.iter().map(|&p| Percent(p).to_dmx()).collect();
    assert!(
        actual.len() == expected.len()
            && actual
                .iter()
                .zip(&expected)
                .all(|(a, b)| a.abs_diff(*b) <= 1),
        "{what}: {actual:?}, expected {expected:?}"
    );
}

#[track_caller]
fn assert_out(engine: &Engine, percent: &[f32], what: &str) {
    assert_levels(&out(engine, Instant::now(), percent.len()), percent, what);
}

/// The channels of a fixture in the flow report, as JSON.
fn flow(engine: &Engine, id: FixtureId) -> Vec<Value> {
    let report = engine.flow(&FlowQuery::Fixtures { fixtures: vec![id] }, Instant::now());
    let report = serde_json::to_value(report).unwrap();
    report["fixtures"][0]["channels"]
        .as_array()
        .unwrap()
        .clone()
}

fn reported(engine: &Engine, id: FixtureId, attribute: &str) -> Option<Value> {
    flow(engine, id)
        .into_iter()
        .find(|c| c["attribute"] == attribute)
}

/// The virtual Intensity in the flow report: Intensity without an address.
#[track_caller]
fn virtual_of(engine: &Engine, id: FixtureId) -> Value {
    let found = reported(engine, id, "Intensity").expect("a virtual Intensity");
    assert_eq!(found["addresses"], serde_json::json!([]), "{found}");
    found
}

fn kinds(channel: &Value) -> Vec<&str> {
    channel["masters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["kind"].as_str().unwrap())
        .collect()
}

#[track_caller]
fn assert_near(value: &Value, expected: f64, what: &str) {
    let number = value.as_f64();
    assert!(
        number.is_some_and(|n| (n - expected).abs() < 0.5),
        "{what}: {value}, expected {expected}"
    );
}

/// How much of the colour `channel` the virtual Intensity leaves, in percent.
fn factor(channel: &Value) -> Value {
    channel["masters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["kind"] == "Intensity")
        .map_or(Value::Null, |m| m["percent"].clone())
}

fn fader(rows: Vec<LinkRow>) -> Layout {
    let mut control = Control::new("Dim", ControlKind::Fader, 1, 1, 1, 3);
    control.rows = rows;
    Layout {
        name: "Desk".into(),
        columns: COLUMNS,
        rows: ROWS,
        pages: vec![Page {
            columns: None,
            rows: None,
            name: "Show".into(),
            controls: vec![control],
            left_out: Vec::new(),
        }],
    }
}

fn intensity_row(target: Link) -> LinkRow {
    LinkRow {
        target,
        drive: RowDrive::Attribute {
            attribute: Intensity,
        },
        send: 100.0,
    }
}

// --- FR-1605: which fixtures have it, and how it is mixed ---

// @req US-897, FR-1605
#[test]
fn each_additive_colour_alone_gives_a_virtual_intensity() {
    for colour in ADDITIVE {
        let (mut engine, id) = one(&[Pan, colour]);
        engine.set_by_hand(&[id], colour, Percent(100.0));

        engine.set_by_hand(&[id], Intensity, Percent(40.0));

        assert_out(&engine, &[0.0, 40.0], &format!("{colour:?}"));
        virtual_of(&engine, id);
    }
}

// @req US-897, FR-1605
#[test]
fn a_fixture_with_intensity_or_without_additive_colour_has_no_virtual_one() {
    let (mut engine, id) = one(&[Red, Intensity]);
    engine.set(&[id], Red, Percent(100.0));
    engine.set(&[id], Intensity, Percent(40.0));
    assert_out(&engine, &[100.0, 40.0], "the real one dims, not the server");
    let channels = flow(&engine, id);
    let intensity: Vec<&Value> = channels
        .iter()
        .filter(|c| c["attribute"] == "Intensity")
        .collect();
    assert_eq!(intensity.len(), 1, "{intensity:?}");
    assert_eq!(intensity[0]["addresses"], serde_json::json!([2]));
    assert!(intensity[0].get("virtual_output").is_none());
    let red = reported(&engine, id, "Red").unwrap();
    assert!(factor(&red).is_null(), "{red}");

    for channels in [
        &[Attribute::Cyan, Attribute::Magenta, Attribute::Yellow][..],
        &[Pan, Attribute::Tilt, Attribute::ColorWheel],
    ] {
        let (mut engine, id) = one(channels);
        engine.set(&[id], channels[0], Percent(100.0));
        engine.set_by_hand(&[id], Intensity, Percent(40.0));
        assert_out(&engine, &[100.0], "not scaled");
        assert!(reported(&engine, id, "Intensity").is_none());
        assert!(!engine.by_hand().contains(&(id, Intensity)));
    }
}

// @req US-897, FR-1605, FR-1606
#[test]
fn the_colours_are_as_before_while_nothing_sends_to_it() {
    let (engine, ids) = wash();

    assert_out(&engine, &[100.0, 0.0, 50.0, 100.0, 0.0, 50.0], "as set");

    let intensity = virtual_of(&engine, ids[0]);
    assert_eq!(intensity["sources"], serde_json::json!([]));
    assert_near(&intensity["virtual_output"], 100.0, "at rest");
}

// @req US-897, FR-1605
#[test]
fn it_takes_no_address_and_changes_no_neighbour() {
    let (mut engine, ids) = wash();
    assert_eq!(engine.fixtures()[0].channels, RGB);
    let dimmer = engine
        .add_fixture(
            "Next",
            &fixture_type("Dimmer", &[Intensity]),
            "Standard",
            1,
            10,
        )
        .expect("the address right behind the last colour is free");
    engine.set(&[dimmer], Intensity, Percent(70.0));
    let before = out(&engine, Instant::now(), 512);

    engine.set_by_hand(&ids[1..2], Intensity, Percent(40.0));

    let mut expected = before.clone();
    expected[3] = Percent(40.0).to_dmx();
    expected[5] = Percent(20.0).to_dmx();
    let now = out(&engine, Instant::now(), 512);
    for (i, (a, b)) in now.iter().zip(&expected).enumerate() {
        assert!(a.abs_diff(*b) <= 1, "channel {}: {a}, not {b}", i + 1);
    }
}

// @req US-897, FR-1605, FR-1612
#[test]
fn a_value_set_by_hand_wins_until_it_is_released() {
    let (mut engine, ids) = wash();
    engine
        .set_group_channel_by_hand("Wash", "Intensity", Percent(80.0), Instant::now())
        .expect("a group fader Intensity");

    engine.set_by_hand(&ids[..1], Intensity, Percent(40.0));
    assert_out(&engine, &[40.0, 0.0, 20.0, 80.0, 0.0, 40.0], "by hand");
    assert!(engine.by_hand().contains(&(ids[0], Intensity)));

    engine.release_by_hand(&ids[..1]);
    assert_out(&engine, &[80.0, 0.0, 40.0], "the group fader stays");

    // A value a fader sent live, without a link, ends with the release.
    let (mut engine, ids) = wash();
    engine.set_from("Fader", &ids[..1], Intensity, Percent(40.0));
    assert_out(&engine, &[40.0, 0.0, 20.0], "sent live");
    engine.release_by_hand(&ids[..1]);
    assert_out(&engine, &[100.0, 0.0, 50.0], "the live send ended");
}

// @req US-897, FR-1605
#[test]
fn its_mix_rule_decides_between_its_sources() {
    let (mut engine, ids) = wash();
    let id = ids[0];
    engine.set_from("A", &[id], Intensity, Percent(60.0));
    engine.set_from("B", &[id], Intensity, Percent(20.0));
    for (rule, expected) in [
        (ChannelRule::Highest, 60.0),
        (ChannelRule::Lowest, 20.0),
        (ChannelRule::Latest, 20.0),
        (ChannelRule::Add, 80.0),
        (ChannelRule::Average, 40.0),
    ] {
        engine
            .set_channel_rule(id, Intensity, Some(rule))
            .unwrap_or_else(|e| panic!("{rule:?}: {e}"));
        assert_out(
            &engine,
            &[expected, 0.0, expected / 2.0],
            &format!("{rule:?}"),
        );
    }
}

// @req US-897, FR-1605
#[test]
fn its_default_rule_is_that_of_a_real_intensity() {
    let (mut with, real) = one(&[Intensity]);
    with.set(&[real], Intensity, Percent(40.0));
    let real = reported(&with, real, "Intensity").unwrap();

    let (engine, ids) = wash();
    let found = virtual_of(&engine, ids[0]);

    for field in ["mix_rule", "default_rule", "channel_type"] {
        assert_eq!(found[field], real[field], "{field}");
    }
}

// @req US-897, FR-1605
#[test]
fn its_sources_have_an_order_that_can_be_changed() {
    let (mut engine, ids) = wash();
    let id = ids[0];
    engine.set_from("A", &[id], Intensity, Percent(60.0));
    engine.set_from("B", &[id], Intensity, Percent(20.0));
    engine
        .set_channel_rule(id, Intensity, Some(ChannelRule::Top))
        .expect("a mix rule");
    let rows = |engine: &Engine| -> Vec<(String, RowKey)> {
        let report = engine.flow(&FlowQuery::Fixtures { fixtures: vec![id] }, Instant::now());
        report.fixtures[0]
            .channels
            .iter()
            .find(|c| c.attribute == Intensity)
            .expect("a virtual Intensity")
            .sources
            .iter()
            .filter_map(|s| Some((s.name.clone(), s.key.clone()?)))
            .collect()
    };
    for _ in 0..2 {
        let order = rows(&engine);
        assert_eq!(order.len(), 2, "{order:?}");
        engine
            .move_source(id, Intensity, &order[1].1, Some(&order[0].1))
            .unwrap();
        let moved = rows(&engine);
        assert_eq!(moved[0].0, order[1].0, "the second source is on top");
        let level = if moved[0].0 == "A" { 60.0 } else { 20.0 };
        assert_out(&engine, &[level, 0.0, level / 2.0], "the top source counts");
    }
}

// --- FR-1606: it scales the colours, and each master counts once ---

// @req US-897, FR-1606, FR-1607
#[test]
fn a_group_fader_and_a_master_scale_every_colour() {
    let (mut engine, ids) = wash();
    let now = Instant::now();
    engine
        .set_group_channel_by_hand("Wash", "Intensity", Percent(40.0), now)
        .expect("a group fader Intensity");
    assert_out(&engine, &[40.0, 0.0, 20.0, 40.0, 0.0, 20.0], "at 40 %");

    engine.set_layout(fader(Vec::new())).unwrap();
    engine.set_control_level("Dim", 50.0);
    let target = MasterTarget::Group {
        group: "Wash".into(),
    };
    engine.add_master(control_master("Dim", target)).unwrap();
    engine.tick(Instant::now());
    assert_out(&engine, &[20.0, 0.0, 10.0, 20.0, 0.0, 10.0], "master 50 %");

    engine
        .release_group_channel("Wash", "Intensity")
        .expect("released");
    assert_out(&engine, &[50.0, 0.0, 25.0], "only the master");
    assert_near(
        &virtual_of(&engine, ids[0])["virtual_output"],
        50.0,
        "100 % at 50 %",
    );
}

// @req US-897, FR-1606, FR-1598
#[test]
fn a_master_on_a_colour_scales_it_besides_the_virtual_intensity() {
    let (mut engine, ids) = wash();
    engine.set_by_hand(&ids, Intensity, Percent(80.0));
    engine.set_layout(fader(Vec::new())).unwrap();
    engine.set_control_level("Dim", 50.0);
    let mut master = control_master("Dim", MasterTarget::Fixture { fixture: ids[0] });
    master.attribute = Red;
    engine.add_master(master).unwrap();
    engine.tick(Instant::now());

    assert_out(
        &engine,
        &[40.0, 0.0, 40.0, 80.0],
        "only red of the first is halved",
    );
}

// @req US-897, FR-1606
#[test]
fn the_grand_master_counts_once_and_reaches_every_colour() {
    let (mut engine, id) = one(&[Red, Green, Blue, White, Amber, Lime, UV, Pan]);
    for attribute in ADDITIVE {
        engine.set(&[id], attribute, Percent(80.0));
    }
    engine.set(&[id], Pan, Percent(80.0));
    let all = |colour: f32| {
        let mut all = [colour; 8];
        all[7] = 80.0;
        all
    };

    engine.set_grand_master(Percent(50.0));
    assert_out(&engine, &all(40.0), "50 % gives half, not a quarter");
    engine.set_by_hand(&[id], Intensity, Percent(50.0));
    assert_out(&engine, &all(20.0), "with the virtual Intensity at 50 %");
    engine.set_grand_master(Percent(0.0));
    assert_out(&engine, &all(0.0), "off, amber, lime and UV too");
}

// @req US-897, FR-1606
#[test]
fn mute_and_solo_darken_every_colour_once() {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Red, Amber, UV]);
    let a = engine.add_fixture("A", &par, "Standard", 1, 1).unwrap();
    let b = engine.add_fixture("B", &par, "Standard", 1, 4).unwrap();
    for attribute in [Red, Amber, UV] {
        engine.set(&[a, b], attribute, Percent(100.0));
    }

    engine.set_mute(MuteTarget::Fixture { id: a }, true);
    assert_out(&engine, &[0.0, 0.0, 0.0, 100.0, 100.0, 100.0], "A muted");
    engine.set_mute(MuteTarget::Fixture { id: a }, false);
    engine.set_solo(MuteTarget::Fixture { id: a }, true);
    assert_out(&engine, &[100.0, 100.0, 100.0, 0.0, 0.0, 0.0], "A soloed");
}

// @req US-897, FR-1606
#[test]
fn a_sixteen_bit_colour_keeps_its_precision() {
    let mut engine = Engine::new();
    let mut fine = fixture_type("Fine", &[]);
    fine.modes = vec![Mode {
        name: "Standard".into(),
        channels: vec![Red, Red],
        details: vec![
            ChannelDetail::default(),
            ChannelDetail {
                fine_of: Some(0),
                ..ChannelDetail::default()
            },
        ],
    }];
    let id = engine.add_fixture("Fine", &fine, "Standard", 1, 1).unwrap();
    let red = |engine: &Engine| {
        let data = out(engine, Instant::now(), 2);
        u16::from_be_bytes([data[0], data[1]])
    };
    engine.set(&[id], Red, Percent(101.0 * 100.0 / 65535.0));
    assert_eq!(red(&engine), 101, "before");

    engine.set_by_hand(&[id], Intensity, Percent(50.0));
    engine.set_grand_master(Percent(50.0));
    assert_eq!(red(&engine), 25, "round(101 x .5 x .5), rounded once");

    engine.set(&[id], Red, Percent(100.0));
    engine.set_grand_master(Percent(100.0));
    assert!(red(&engine).abs_diff(32768) <= 1, "{}", red(&engine));
}

// @req US-897, FR-1606
#[test]
fn an_eight_bit_colour_is_rounded_once() {
    let (mut engine, id) = one(&RGB);
    engine.set(&[id], Red, Percent(5.0 * 100.0 / 255.0));
    engine.set_by_hand(&[id], Intensity, Percent(50.0));
    engine.set_grand_master(Percent(50.0));

    assert_eq!(out(&engine, Instant::now(), 1), [1], "round(5 x .5 x .5)");
}

// @req US-897, FR-1606, FR-026
#[test]
fn blackout_is_dark_and_gives_the_dimmed_colour_back() {
    let (mut engine, ids) = wash();
    engine.set_by_hand(&ids, Intensity, Percent(40.0));

    engine.set_blackout(true);
    assert_out(&engine, &[0.0, 0.0, 0.0], "blackout");
    engine.set_blackout(false);

    assert_out(&engine, &[40.0, 0.0, 20.0], "after blackout");
}

// Amber, lime and UV are off in a blackout as they are at grand master 0 %.
// @req US-897, FR-1606, FR-026
#[test]
fn blackout_darkens_amber_lime_and_uv() {
    let (mut engine, id) = one(&[Red, Amber, Lime, UV]);
    for attribute in [Red, Amber, Lime, UV] {
        engine.set(&[id], attribute, Percent(100.0));
    }

    engine.set_blackout(true);

    assert_eq!(out(&engine, Instant::now(), 4), [0, 0, 0, 0]);
}

// @req US-897, FR-1606, FR-207
#[test]
fn a_fixture_flash_is_full_light_whatever_the_virtual_intensity() {
    let (mut engine, ids) = wash();
    engine.set_by_hand(&ids, Intensity, Percent(20.0));
    let target = FlashTarget::Fixtures {
        fixtures: ids[..1].to_vec(),
    };

    engine.press_flash(1, target.clone()).unwrap();
    assert_out(
        &engine,
        &[100.0, 100.0, 100.0, 20.0, 0.0, 10.0],
        "the first flashes, the second stays",
    );
    engine.release_flash(1, &target);

    assert_out(&engine, &[20.0, 0.0, 10.0], "released");
}

// @req US-897, FR-1606, FR-206
#[test]
fn a_scene_flash_shows_the_stored_intensity() {
    let (mut engine, ids) = wash();
    engine.set(&ids, Intensity, Percent(60.0));
    engine.save_scene("Hit", &ids, Duration::ZERO).unwrap();
    engine.set(&ids, Intensity, Percent(20.0));
    assert_out(&engine, &[20.0, 0.0, 10.0], "before");

    let target = FlashTarget::Scene { name: "Hit".into() };
    engine.press_flash(1, target.clone()).unwrap();
    assert_out(&engine, &[60.0, 0.0, 30.0], "as stored");
    engine.release_flash(1, &target);

    assert_out(&engine, &[20.0, 0.0, 10.0], "released");
}

// @req US-897, FR-1606
#[test]
fn freeze_holds_the_dimmed_colours() {
    let (mut engine, ids) = wash();
    engine.set_by_hand(&ids, Intensity, Percent(40.0));
    engine.set_freeze(true, Instant::now());

    engine.set_by_hand(&ids, Intensity, Percent(90.0));
    assert_out(&engine, &[40.0, 0.0, 20.0], "held");
    engine.set_freeze(false, Instant::now());

    assert_out(&engine, &[90.0, 0.0, 45.0], "unfrozen");
}

// @req US-897, FR-1606
#[test]
fn a_located_fixture_shines_at_full() {
    let (mut engine, ids) = wash();
    engine.set_by_hand(&ids, Intensity, Percent(20.0));

    engine.locate(&ids[..1]);

    assert_out(&engine, &[100.0, 100.0, 100.0, 20.0, 0.0, 10.0], "located");
}

// @req US-897, FR-1606, FR-1607
#[test]
fn the_fallback_scene_is_dimmed_by_its_stored_intensity() {
    let (mut engine, ids) = wash();
    engine.save_scene("Plain", &ids, Duration::ZERO).unwrap();
    engine.set(&ids, Intensity, Percent(40.0));
    engine.save_scene("Dimmed", &ids, Duration::ZERO).unwrap();

    engine.set_fallback(Some("Plain")).unwrap();
    let frame = engine.fallback_frame().unwrap();
    assert_levels(&frame.universe(1)[..3], &[100.0, 0.0, 50.0], "no value");
    engine.set_fallback(Some("Dimmed")).unwrap();
    let frame = engine.fallback_frame().unwrap();
    assert_levels(&frame.universe(1)[..3], &[40.0, 0.0, 20.0], "40 % stored");
}

// --- FR-1607: used as Intensity ---

// @req US-897, FR-1607, FR-350
#[test]
fn a_group_gets_the_automatic_channel_intensity() {
    let (mut engine, ids) = wash();
    let dimmer = engine
        .add_fixture(
            "Dimmer",
            &fixture_type("Dimmer", &[Intensity]),
            "Standard",
            1,
            20,
        )
        .unwrap();
    let pan = engine
        .add_fixture("Mirror", &fixture_type("Mirror", &[Pan]), "Standard", 1, 30)
        .unwrap();
    let mixed: Vec<FixtureId> = ids.iter().copied().chain([dimmer]).collect();
    let intensity = |engine: &Engine, group: &str| {
        let channels = engine.group_channels(group).unwrap();
        let found = channels.into_iter().find(|c| c.name == "Intensity")?;
        let routes = found
            .routes
            .iter()
            .filter(|r| r.attribute == Some(Intensity));
        Some((found.kind, routes.count()))
    };

    assert_eq!(
        intensity(&engine, "Wash"),
        Some((GroupChannelKind::Automatic, 3)),
        "all RGB"
    );
    engine.set_group_fixtures("Wash", &mixed).unwrap();
    assert_eq!(
        intensity(&engine, "Wash"),
        Some((GroupChannelKind::Automatic, 4)),
        "RGB and a dimmer"
    );
    let with_pan: Vec<FixtureId> = mixed.iter().copied().chain([pan]).collect();
    engine.set_group_fixtures("Wash", &with_pan).unwrap();
    assert_eq!(intensity(&engine, "Wash"), None, "not of the mirror");
    let offered = engine.offered_attributes("Wash").unwrap();
    let offer = offered.iter().find(|o| o.attribute == Intensity);
    let offer = offer.expect("offered, as some fixtures have it");
    assert_eq!((offer.fixtures, offer.of), (4, 5));
}

// @req US-897, FR-1607
#[test]
fn scene_and_group_fader_treat_both_kinds_of_a_mixed_group_alike() {
    let (mut engine, ids) = wash();
    let dimmer = engine
        .add_fixture(
            "Dimmer",
            &fixture_type("Dimmer", &[Intensity]),
            "Standard",
            1,
            10,
        )
        .unwrap();
    let all = [ids[0], dimmer];
    engine.save_group("Mixed", &all).unwrap();
    for id in all {
        engine
            .set_channel_rule(id, Intensity, Some(ChannelRule::Highest))
            .unwrap();
    }
    engine.set(&all, Intensity, Percent(80.0));
    engine.save_scene("Look", &all, Duration::ZERO).unwrap();
    let now = Instant::now();
    engine.recall_scene("Look", now).unwrap();
    let both = |engine: &Engine| {
        let data = out(engine, Instant::now(), 10);
        vec![data[0], data[9]]
    };

    engine
        .set_group_channel_by_hand("Mixed", "Intensity", Percent(40.0), now)
        .unwrap();
    assert_levels(&both(&engine), &[80.0, 80.0], "highest wins");
    engine
        .set_group_channel_by_hand("Mixed", "Intensity", Percent(90.0), now)
        .unwrap();
    assert_levels(&both(&engine), &[90.0, 90.0], "the fader is higher");
}

// @req US-897, FR-1607
#[test]
fn a_live_fader_with_an_intensity_row_dims_them() {
    let (mut engine, ids) = wash();
    for target in [
        Link::Group {
            name: "Wash".into(),
        },
        Link::Fixture { fixture: ids[0] },
    ] {
        engine
            .set_layout(fader(vec![intensity_row(target.clone())]))
            .unwrap();

        engine.set_control_level("Dim", 40.0);
        engine.tick(Instant::now());

        assert_out(&engine, &[40.0, 0.0, 20.0], &format!("{target:?}"));
    }
    let found = virtual_of(&engine, ids[0]);
    let source = found["sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == "Dim")
        .expect("the fader is a source of it");
    assert_eq!(source["counts"], true);
}

// @req US-897, FR-1607
#[test]
fn an_effect_on_intensity_pulses_the_light_and_keeps_the_colour() {
    let (mut engine, _) = wash();
    engine
        .set_effect_definition(sawtooth("Pulse", 1.0))
        .unwrap();
    engine
        .set_effect_instance(on_group("Beat", "Pulse", "Wash", Intensity))
        .unwrap();
    let base = Instant::now();
    engine.start_effect("Beat", base).unwrap();

    let mut seen = Vec::new();
    for quarter in 0..4u32 {
        let now = base + Duration::from_millis(125) + Duration::from_millis(250) * quarter;
        engine.tick(now);
        let data = out(&engine, now, 3);
        assert_eq!(data[1], 0, "no green");
        assert!(
            (i16::from(data[0]) - 2 * i16::from(data[2])).abs() <= 2,
            "red stays twice the blue: {data:?}"
        );
        seen.push(data[0]);
    }
    let (low, high) = (seen.iter().min().unwrap(), seen.iter().max().unwrap());
    assert!(*low < 70 && *high > 180, "red pulses: {seen:?}");
}

// @req US-897, FR-1607, FR-1605
#[test]
fn an_effect_fades_in_from_full_light() {
    let (mut engine, _) = wash();
    engine.set_effect_definition(steady("Off", 0.0)).unwrap();
    let mut instance = on_group("Dark", "Off", "Wash", Intensity);
    instance.fade_ms = 2000;
    engine.set_effect_instance(instance).unwrap();
    let base = Instant::now();
    engine.start_effect("Dark", base).unwrap();

    for (ms, red) in [(0, 100.0), (1000, 50.0), (2000, 0.0)] {
        let now = base + Duration::from_millis(ms);
        engine.tick(now);
        assert_levels(
            &out(&engine, now, 3),
            &[red, 0.0, red / 2.0],
            &format!("at {ms} ms"),
        );
    }
}

// @req US-897, FR-1607, FR-816
#[test]
fn an_effect_that_reads_the_value_before_it_reads_100_percent_at_rest() {
    let (mut engine, ids) = wash();
    let before = EffectInput {
        builtin: Some(BuiltIn::Before),
        ..input("Before", LaneType::Dmx8, 0.0)
    };
    let half = read(
        step(
            1,
            StepKind::Math,
            &[("b", 0.5), ("operation", 2.0)],
            &[add("Level")],
        ),
        "a",
        "Before",
    );
    engine
        .set_effect_definition(definition("Half", vec![before], vec![half], &["Level"]))
        .unwrap();
    engine
        .set_effect_instance(EffectInstance {
            name: "Halve".into(),
            definition: "Half".into(),
            targets: vec![effect_group("Wash")],
            channels: drives(&[("Level", Intensity)]),
            ..EffectInstance::default()
        })
        .unwrap();
    engine.start_effect("Halve", Instant::now()).unwrap();
    assert_out(&engine, &[50.0, 0.0, 25.0], "half of 100 %");

    engine.set_from("Fader", &ids, Intensity, Percent(60.0));
    assert_out(&engine, &[30.0, 0.0, 15.0], "half of 60 %");
}

// @req US-897, FR-1607
#[test]
fn a_scene_stores_recalls_and_fades_it() {
    let (mut engine, ids) = wash();
    engine.set(&ids, Intensity, Percent(40.0));
    engine
        .save_scene("Dimmed", &ids, Duration::from_secs(2))
        .unwrap();
    let scene = engine.scenes().iter().find(|s| s.name == "Dimmed").unwrap();
    let stored: Vec<f32> = scene
        .values
        .iter()
        .filter(|v| v.attribute == Intensity)
        .map(|v| v.level)
        .collect();
    assert_eq!(stored, [40.0; 3], "part of the look");

    engine.set(&ids, Intensity, Percent(80.0));
    let base = Instant::now();
    engine.recall_scene("Dimmed", base).unwrap();
    for (ms, red) in [(0, 80.0), (1000, 60.0), (2000, 40.0)] {
        let now = base + Duration::from_millis(ms);
        engine.tick(now);
        assert_levels(
            &out(&engine, now, 3),
            &[red, 0.0, red / 2.0],
            &format!("at {ms} ms"),
        );
    }
}

/// Another engine with the fixtures of `engine` and its scenes, in which
/// nothing was set.
fn reopened(project: &Project) -> Engine {
    let mut engine = Engine::new();
    engine
        .open_project(project, Instant::now(), Duration::ZERO)
        .unwrap();
    engine
}

// @req US-897, FR-1607, FR-1605
#[test]
fn a_fade_starts_at_100_percent_when_nothing_was_sent_before() {
    let (mut engine, ids) = wash();
    engine.set_by_hand(&ids, Red, Percent(100.0));
    engine.set_by_hand(&ids, Blue, Percent(50.0));
    // The value is stored while it is set by hand, which is then released,
    // so nothing sends to it.
    engine.set_by_hand(&ids, Intensity, Percent(40.0));
    let scene = engine.save_scene_as_new(Instant::now()).unwrap();
    engine
        .set_scene_fade(&scene, Duration::from_secs(2))
        .unwrap();
    engine.release_by_hand(&ids);
    assert_out(&engine, &[100.0, 0.0, 50.0], "released");

    let base = Instant::now();
    engine.recall_scene(&scene, base).unwrap();

    for (ms, red) in [(0, 100.0), (1000, 70.0), (2000, 40.0)] {
        let now = base + Duration::from_millis(ms);
        engine.tick(now);
        assert_levels(
            &out(&engine, now, 3),
            &[red, 0.0, red / 2.0],
            &format!("at {ms} ms"),
        );
    }
}

// @req US-897, FR-1607
#[test]
fn a_change_of_it_counts_as_a_change_of_the_scene() {
    let (mut engine, ids) = wash();
    let now = Instant::now();
    let scene = engine.save_scene_as_new(now).unwrap();
    engine.recall_scene(&scene, now).unwrap();
    engine.tick(now);
    assert!(!engine.scene_modified(), "as saved");

    engine.set_by_hand(&ids, Intensity, Percent(30.0));

    assert!(engine.scene_modified());
}

// @req US-897, FR-1607, FR-1598
#[test]
fn a_master_for_intensity_of_a_group_reaches_both_kinds() {
    let (mut engine, mut ids) = wash();
    let dimmer = fixture_type("Dimmer", &[Intensity]);
    ids.push(
        engine
            .add_fixture("Dimmer", &dimmer, "Standard", 1, 10)
            .unwrap(),
    );
    engine.save_group("All", &ids).unwrap();
    engine.set(&ids[3..], Intensity, Percent(100.0));
    let desk = start({
        engine.set_layout(fader(Vec::new())).unwrap();
        engine
    });
    desk.level("Dim", 50.0);

    desk.add(
        crate::masters::control("Dim"),
        serde_json::json!({"type": "Group", "group": "All"}),
        Intensity,
    );

    desk.assert_out(ids[0], Red, 50.0, "red of a PAR");
    desk.assert_out(ids[0], Blue, 25.0, "blue of a PAR");
    desk.assert_out(ids[3], Intensity, 50.0, "the dimmer");
    let rows = desk.inputs(ids[0], Intensity);
    assert_eq!(rows.len(), 1, "the master stands on it: {rows:?}");
    assert!(desk.inputs(ids[0], Red).is_empty(), "and not again on red");
}

// --- The report (FR-1608) ---

// @req US-897, FR-1608
#[test]
fn the_report_shows_it_first_without_an_address_and_as_a_factor() {
    let (mut engine, id) = one(&[Pan, Red, Amber]);
    engine.set(&[id], Red, Percent(100.0));
    engine.set_by_hand(&[id], Intensity, Percent(80.0));
    engine.set_grand_master(Percent(50.0));

    let channels = flow(&engine, id);

    let names: Vec<&str> = channels
        .iter()
        .map(|c| c["attribute"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Intensity", "Pan", "Red", "Amber"]);
    let [intensity, pan, red, amber] = &channels[..] else {
        unreachable!()
    };
    assert_eq!(intensity["addresses"], serde_json::json!([]));
    assert_eq!(intensity["dmx"], serde_json::json!([]));
    assert_near(&intensity["level"], 80.0, "before its masters");
    assert_near(&intensity["virtual_output"], 40.0, "after its masters");
    assert!(kinds(intensity).contains(&"GrandMaster"), "{intensity}");
    for colour in [red, amber] {
        assert_near(&factor(colour), 40.0, "the factor");
        assert!(!kinds(colour).contains(&"GrandMaster"), "once: {colour}");
        assert!(colour.get("virtual_output").is_none());
    }
    assert!(factor(pan).is_null(), "{pan}");
}

// @req US-897, FR-1608
#[test]
fn a_muted_fixture_reports_its_virtual_intensity_as_muted() {
    let (mut engine, ids) = wash();
    engine.set_mute(MuteTarget::Fixture { id: ids[0] }, true);

    let intensity = virtual_of(&engine, ids[0]);
    let red = reported(&engine, ids[0], "Red").unwrap();

    assert!(kinds(&intensity).contains(&"Muted"), "{intensity}");
    assert_near(&intensity["virtual_output"], 0.0, "muted");
    assert_near(&factor(&red), 0.0, "the factor of red");
    assert!(!kinds(&red).contains(&"Muted"), "once: {red}");
}

// The Channels view shows the value of a fader before the masters and a mark
// while the output is lower (FR-330).
// @req US-897, FR-1608, FR-330
#[test]
fn the_channels_report_keeps_the_mixed_colour_before_the_factor() {
    let (mut engine, ids) = wash();
    engine.set_by_hand(&ids, Intensity, Percent(40.0));

    let report = engine.channels(1, Instant::now());

    assert_levels(&report.before[..3], &[100.0, 0.0, 50.0], "before");
    assert_levels(&report.output[..3], &[40.0, 0.0, 20.0], "output");
}

// The Channels view has no address to read the virtual Intensity from, so the
// report names it per fixture, in percent, with the source that counts.
// @req US-897, FR-1608, FR-330, FR-338
#[test]
fn the_channels_report_gives_the_value_of_each_virtual_intensity() {
    let (mut engine, ids) = wash();
    let (dimmer, other) = (
        fixture_type("Dimmer", &[Intensity]),
        fixture_type("Par", &RGB),
    );
    engine
        .add_fixture("Real", &dimmer, "Standard", 1, 20)
        .unwrap();
    engine.add_fixture("Far", &other, "Standard", 2, 1).unwrap();
    engine.set_from("Fader", &ids[..1], Intensity, Percent(80.0));
    engine.set_grand_master(Percent(50.0));

    let report = serde_json::to_value(engine.channels(1, Instant::now())).unwrap();

    let found = report["virtual_intensity"]
        .as_array()
        .expect("the virtual Intensity of the fixtures of the universe");
    let fixtures: Vec<Value> = found.iter().map(|v| v["fixture"].clone()).collect();
    assert_eq!(serde_json::json!(fixtures), serde_json::json!(ids));
    assert_near(&found[0]["before"], 80.0, "before the masters");
    assert_near(&found[0]["output"], 40.0, "after them");
    assert_eq!(found[0]["source"]["kind"], "Control");
    assert_eq!(found[0]["source"]["name"], "Fader");
    assert_near(&found[1]["before"], 100.0, "nothing sends");
    assert_near(&found[1]["output"], 50.0, "the grand master");
    assert!(found[1].get("source").is_none(), "{}", found[1]);
}

// A fader with an address is released by its address (FR-341); the virtual one
// by its attribute, and the colours set by hand stay.
// @req US-897, FR-1605, FR-341
#[test]
fn releasing_the_virtual_intensity_keeps_the_colours_set_by_hand() {
    let (engine, ids) = wash();
    let desk = start(engine);
    let by_hand = |attribute: &str, level: f32| {
        desk.ok(
            serde_json::json!({"type": "SetByHand", "fixtures": ids[..1],
            "attribute": attribute, "level": level}),
        );
    };
    by_hand("Red", 80.0);
    by_hand("Intensity", 40.0);
    desk.published("both by hand", |state| state.by_hand.len() == 2);

    desk.ok(
        serde_json::json!({"type": "ReleaseByHand", "fixtures": ids[..1],
        "attribute": "Intensity"}),
    );

    desk.published("only red by hand", |state| {
        state.by_hand.len() == 1 && state.by_hand[0].attribute == Red
    });
}

// --- Life of a fixture and of a project ---

fn two_modes() -> FixtureType {
    let mode = |name: &str, channels: &[Attribute]| Mode {
        name: name.into(),
        channels: channels.to_vec(),
        ..Mode::default()
    };
    let mut kind = fixture_type("Par", &[]);
    kind.modes = vec![
        mode("RGB", &RGB),
        mode("Dimmer first", &[Intensity, Red, Green, Blue]),
    ];
    kind
}

// @req US-897, FR-1605, FR-1606
#[test]
fn a_mode_change_exchanges_the_virtual_for_the_real_intensity_and_back() {
    let kind = two_modes();
    let mut engine = Engine::new();
    let id = engine.add_fixture("PAR", &kind, "RGB", 1, 1).unwrap();
    let to = |engine: &mut Engine, mode: &str| {
        let edit = FixtureEdit {
            mode: Some(mode.into()),
            ..FixtureEdit::default()
        };
        engine
            .edit_fixtures(&[id], &edit, std::slice::from_ref(&kind), true)
            .unwrap();
    };
    let set = |engine: &mut Engine| {
        engine.set_by_hand(&[id], Red, Percent(100.0));
        engine.set_by_hand(&[id], Intensity, Percent(40.0));
    };
    set(&mut engine);
    assert_out(&engine, &[40.0, 0.0, 0.0], "virtual");

    to(&mut engine, "Dimmer first");
    set(&mut engine);
    assert_out(&engine, &[40.0, 100.0, 0.0, 0.0], "real");
    let real = reported(&engine, id, "Intensity").unwrap();
    assert_eq!(real["addresses"], serde_json::json!([1]));
    assert!(real.get("virtual_output").is_none());

    to(&mut engine, "RGB");
    set(&mut engine);
    assert_out(&engine, &[40.0, 0.0, 0.0, 0.0], "virtual again");
    virtual_of(&engine, id);
}

// @req US-897, FR-1605
#[test]
fn a_corrected_type_gains_and_loses_the_virtual_intensity() {
    let kind = |channels: &[Attribute]| fixture_type("Par", channels);
    let mut engine = Engine::new();
    let id = engine
        .add_fixture("PAR", &kind(&RGB), "Standard", 1, 1)
        .unwrap();
    virtual_of(&engine, id);

    // The type now has an Intensity in place of blue.
    engine
        .correct_fixture_type(kind(&[Red, Green, Intensity]), true)
        .unwrap();
    engine.set_by_hand(&[id], Red, Percent(100.0));
    engine.set_by_hand(&[id], Intensity, Percent(40.0));
    assert_out(&engine, &[100.0, 0.0, 40.0], "a real one");

    engine.correct_fixture_type(kind(&RGB), true).unwrap();
    engine.set_by_hand(&[id], Red, Percent(100.0));
    engine.set_by_hand(&[id], Intensity, Percent(40.0));
    assert_out(&engine, &[40.0, 0.0, 0.0], "a virtual one");
}

// @req US-897, FR-1605
#[test]
fn a_deleted_fixture_leaves_nothing_of_it_behind() {
    let (mut engine, ids) = wash();
    engine.set_by_hand(&ids, Intensity, Percent(40.0));
    engine
        .set_channel_rule(ids[0], Intensity, Some(ChannelRule::Lowest))
        .unwrap();

    engine.remove_fixtures(&ids[..1], true).unwrap();

    assert_out(
        &engine,
        &[0.0, 0.0, 0.0, 40.0, 0.0, 20.0],
        "only the others",
    );
    assert_eq!(engine.by_hand().iter().filter(|k| k.0 == ids[0]).count(), 0);
    let par = fixture_type("Par", &RGB);
    let new = engine.add_fixture("New", &par, "Standard", 1, 1).unwrap();
    engine.set(&[new], Red, Percent(100.0));
    assert_out(&engine, &[100.0, 0.0, 0.0], "a new one starts at 100 %");
}

// @req US-897, FR-1605, FR-1607
#[test]
fn a_saved_project_opens_with_the_same_light_in_format_6() {
    let (mut engine, ids) = wash();
    engine.set(&ids, Intensity, Percent(40.0));
    engine
        .set_channel_rule(ids[0], Intensity, Some(ChannelRule::Lowest))
        .unwrap();
    engine.save_scene("Look", &ids, Duration::ZERO).unwrap();
    let desk = start(engine);
    let state = desk.published("the scene", |s| s.scenes.iter().any(|s| s.name == "Look"));
    let bytes = projects::to_file(&Project::from_state("Gala", &state)).unwrap();

    let file: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!((&file["version"], FORMAT_VERSION), (&Value::from(6), 6));
    for fixture in file["fixtures"].as_array().unwrap() {
        assert!(
            !fixture.to_string().contains("Intensity"),
            "no channel of the fixture: {fixture}"
        );
    }
    let mut engine = reopened(&projects::from_file(&bytes).unwrap());
    engine.recall_scene("Look", Instant::now()).unwrap();
    assert_out(&engine, &[40.0, 0.0, 20.0], "the scene");
    assert_eq!(
        virtual_of(&engine, ids[0])["mix_rule"],
        "Lowest",
        "the mix rule is saved"
    );
}

/// A project saved by 0.2.0, with a dimmer at 1 and an RGB fixture at 10.
// @req US-897, FR-1605
#[test]
fn a_project_of_0_2_0_opens_with_the_light_it_had() {
    let bytes = include_bytes!("../data/projects/v5-gala.dmxstudio.json");
    let project = projects::from_file(bytes).unwrap();
    let mut engine = Engine::new();
    engine
        .load_project(&project, Instant::now(), Duration::ZERO)
        .unwrap();
    let wash = project.fixtures[1].id;
    engine.set(&[wash], Red, Percent(100.0));

    let data = out(&engine, Instant::now(), 12);

    assert_eq!(data[0], Percent(50.0).to_dmx(), "the stored level");
    assert_eq!(data[9..12], [255, 0, 0], "not dimmed");
}
