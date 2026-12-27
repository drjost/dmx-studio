// The priority order of the sources of each output channel and its mix rule
// (US-639, US-640; ADR-0124), with the order of the channels of a fixture
// type (FR-1020).

use crate::common;

use std::time::{Duration, Instant};

use common::effects::{on_group, sawtooth, steady, through};
use common::fixture_type;
use dmx_studio::effects::EffectInstance;
use dmx_studio::engine::{
    self, Attribute, ChannelRule, ChannelType, Engine, FixtureId, FlowChannel, FlowQuery,
    FlowSource, MixDefaults, MixRule, Percent, RowKey, RowKind, RowState, SourceKind,
};
use dmx_studio::layouts::Layout;
use dmx_studio::output::Output;
use dmx_studio::projects::{self, Project};
use dmx_studio::web::{Assets, WebServer};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

const INTENSITY: Attribute = Attribute::Intensity;
const RED: Attribute = Attribute::Red;

/// Two pars "Wash 1" and "Wash 2" with intensity and red at 1 and 3 in the
/// group "Front", and a dimmer of another type at 10.
fn rig() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[INTENSITY, RED]);
    let dimmer = fixture_type("Dimmer", &[INTENSITY]);
    let ids = vec![
        engine
            .add_fixture("Wash 1", &par, "Standard", 1, 1)
            .unwrap(),
        engine
            .add_fixture("Wash 2", &par, "Standard", 1, 3)
            .unwrap(),
        engine
            .add_fixture("Spot", &dimmer, "Standard", 1, 10)
            .unwrap(),
    ];
    engine.save_group("Front", &ids[..2]).unwrap();
    (engine, ids)
}

/// A layout "Desk" of faders, each with its name and its one target.
fn layout(faders: &[(&str, Value)]) -> Layout {
    let controls: Vec<Value> = faders
        .iter()
        .enumerate()
        .map(|(i, (name, target))| {
            json!({"name": name, "kind": "Fader", "x": i + 1, "y": 1, "w": 1, "h": 1,
                   "targets": [target]})
        })
        .collect();
    serde_json::from_value(json!({
        "name": "Desk", "columns": 8, "rows": 6,
        "pages": [{"name": "Main", "controls": controls}],
    }))
    .unwrap()
}

/// Faders that set red of one fixture.
fn red_faders(names: &[&str], id: FixtureId) -> Layout {
    let targets: Vec<(&str, Value)> = names.iter().map(|&n| (n, on_fixture(id))).collect();
    let mut desk = layout(&targets);
    for control in &mut desk.pages[0].controls {
        control.attribute = Some(RED);
    }
    desk
}

fn on_fixture(id: FixtureId) -> Value {
    json!({"type": "Fixture", "fixture": id.0})
}

fn on_front(channel: &str) -> Value {
    json!({"type": "GroupChannel", "group": "Front", "channel": channel})
}

fn row(name: &str) -> RowKey {
    RowKey {
        kind: RowKind::Control,
        name: name.into(),
        group: None,
        channel: None,
    }
}

fn row_via(name: &str, channel: &str) -> RowKey {
    RowKey {
        group: Some("Front".into()),
        channel: Some(channel.into()),
        ..row(name)
    }
}

fn scenes_row() -> RowKey {
    RowKey {
        kind: RowKind::Scenes,
        ..row("")
    }
}

fn effect_row(name: &str) -> RowKey {
    RowKey {
        kind: RowKind::Effect,
        ..row(name)
    }
}

fn channel_at(engine: &Engine, id: FixtureId, attribute: Attribute, now: Instant) -> FlowChannel {
    let report = engine.flow(&FlowQuery::Fixtures { fixtures: vec![id] }, now);
    report.fixtures[0]
        .channels
        .iter()
        .find(|c| c.attribute == attribute)
        .expect("the channel")
        .clone()
}

fn channel(engine: &Engine, id: FixtureId, attribute: Attribute) -> FlowChannel {
    channel_at(engine, id, attribute, Instant::now())
}

/// The rows of a channel from the top.
fn keys(engine: &Engine, id: FixtureId, attribute: Attribute) -> Vec<RowKey> {
    channel(engine, id, attribute)
        .sources
        .iter()
        .filter_map(|s| s.key.clone())
        .collect()
}

fn states(channel: &FlowChannel) -> Vec<(String, RowState)> {
    channel
        .sources
        .iter()
        .map(|s| (s.name.clone(), s.state))
        .collect()
}

/// The DMX value of `address` of universe 1.
fn dmx(engine: &Engine, address: usize) -> u8 {
    engine.frame_at(Instant::now()).universe(1)[address - 1]
}

fn byte(percent: f32) -> u8 {
    Percent(percent).to_dmx()
}

fn assert_near(actual: u8, percent: f32, what: &str) {
    assert!(
        actual.abs_diff(byte(percent)) <= 1,
        "{what}: {actual}, expected {}",
        byte(percent)
    );
}

/// Red of Wash 1 (address 2) driven by the faders "A" at 70 % and "B" at
/// 50 %, linked in this order; B changed last.
fn two_faders() -> (Engine, Vec<FixtureId>) {
    let (mut engine, ids) = rig();
    engine.set_layout(red_faders(&["A", "B"], ids[0])).unwrap();
    engine.set_from("A", &ids[..1], RED, Percent(70.0));
    engine.set_from("B", &ids[..1], RED, Percent(50.0));
    (engine, ids)
}

fn rule_of(engine: &mut Engine, id: FixtureId, rule: ChannelRule) {
    engine.set_channel_rule(id, RED, Some(rule)).unwrap();
}

// @req US-639, FR-1033
#[test]
fn a_source_through_a_group_channel_is_a_row_of_its_own_below_set_by_hand() {
    let (mut engine, ids) = rig();
    engine
        .set_layout(layout(&[
            ("Fader 1", on_front("Intensity")),
            ("Fader 9", on_fixture(ids[1])),
        ]))
        .unwrap();
    engine.set_by_hand(&ids[1..2], INTENSITY, Percent(20.0));

    let flow = channel(&engine, ids[1], INTENSITY);
    assert_eq!(flow.sources[0].kind, SourceKind::ByHand);
    assert_eq!(flow.sources[0].key, None, "pinned, not a row that moves");
    assert_eq!(flow.sources[1].key, Some(row_via("Fader 1", "Intensity")));
    assert_eq!(flow.sources[1].group.as_deref(), Some("Front"));
    assert_eq!(flow.sources[2].key, Some(row("Fader 9")));
    assert_eq!(flow.sources.len(), 3);
}

// @req US-639, FR-1034
#[test]
fn a_new_source_joins_at_the_bottom_whatever_its_name() {
    let (mut engine, ids) = rig();
    let start = Instant::now();
    engine
        .set_layout(layout(&[("Zulu", on_fixture(ids[0]))]))
        .unwrap();
    engine
        .set_layout(layout(&[
            ("Zulu", on_fixture(ids[0])),
            ("Alpha", on_front("Intensity")),
        ]))
        .unwrap();
    assert_eq!(
        keys(&engine, ids[0], INTENSITY),
        [row("Zulu"), row_via("Alpha", "Intensity")]
    );

    // The first scene that holds the channel.
    engine.set(&ids[..1], INTENSITY, Percent(30.0));
    engine
        .save_scene("Look", &ids[..1], Duration::ZERO)
        .unwrap();
    // An effect instance that targets it.
    engine.set_effect_definition(sawtooth("Ramp", 2.0)).unwrap();
    engine
        .set_effect_instance(on_group("Breathe", "Ramp", "Front", INTENSITY))
        .unwrap();
    // A control that no page shows sends to it.
    engine.set_from("Programmer", &ids[..1], INTENSITY, Percent(5.0));
    engine.start_effect("Breathe", start).unwrap();

    assert_eq!(
        keys(&engine, ids[0], INTENSITY),
        [
            row("Zulu"),
            row_via("Alpha", "Intensity"),
            scenes_row(),
            effect_row("Breathe"),
            row("Programmer"),
        ]
    );
}

// @req US-639, FR-1035
#[test]
fn top_of_list_latest_highest_and_lowest_pick_one_source() {
    let (mut engine, ids) = two_faders();
    assert_eq!(channel(&engine, ids[0], RED).mix_rule, ChannelRule::Latest);
    assert_eq!(dmx(&engine, 2), byte(50.0), "B changed last");

    rule_of(&mut engine, ids[0], ChannelRule::Top);
    assert_eq!(dmx(&engine, 2), byte(70.0), "A is the higher row");
    engine.set_from("B", &ids[..1], RED, Percent(60.0));
    assert_eq!(dmx(&engine, 2), byte(70.0), "a change below does not count");

    rule_of(&mut engine, ids[0], ChannelRule::Highest);
    assert_eq!(dmx(&engine, 2), byte(70.0));
    rule_of(&mut engine, ids[0], ChannelRule::Lowest);
    assert_eq!(dmx(&engine, 2), byte(60.0));
    engine.set_from("B", &ids[..1], RED, Percent(0.0));
    assert_eq!(dmx(&engine, 2), 0, "a fader at zero sends");
}

// @req US-639, FR-1035
#[test]
fn between_equal_sources_the_higher_row_wins() {
    let (mut engine, ids) = two_faders();
    engine.set_from("A", &ids[..1], RED, Percent(40.0));
    engine.set_from("B", &ids[..1], RED, Percent(40.0));

    for rule in [ChannelRule::Highest, ChannelRule::Lowest] {
        rule_of(&mut engine, ids[0], rule);
        let flow = channel(&engine, ids[0], RED);
        assert!(flow.sources[0].counts, "{rule:?}: A counts");
        assert!(!flow.sources[1].counts, "{rule:?}: B does not");
    }
}

// @req US-639, FR-1035
#[test]
fn a_source_that_sends_nothing_does_not_take_part() {
    let (mut engine, ids) = two_faders();
    engine
        .set_layout(red_faders(&["A", "B", "Unmoved"], ids[0]))
        .unwrap();
    rule_of(&mut engine, ids[0], ChannelRule::Lowest);

    assert_eq!(dmx(&engine, 2), byte(50.0));
    let flow = channel(&engine, ids[0], RED);
    assert_eq!(flow.sources[2].state, RowState::NotSending);
}

// @req US-639, FR-1036
#[test]
fn add_up_is_capped_and_average_takes_the_mean_whatever_the_order() {
    let (mut engine, ids) = two_faders();
    for order in [None, Some(row("A"))] {
        engine
            .move_source(ids[0], RED, &row("B"), order.as_ref())
            .unwrap();
        rule_of(&mut engine, ids[0], ChannelRule::Add);
        assert_eq!(dmx(&engine, 2), 255, "70 % and 50 % are 100 %");
        rule_of(&mut engine, ids[0], ChannelRule::Average);
        assert_eq!(dmx(&engine, 2), byte(60.0));
    }
    engine.set_from("A", &ids[..1], RED, Percent(20.0));
    engine.set_from("B", &ids[..1], RED, Percent(30.0));
    rule_of(&mut engine, ids[0], ChannelRule::Add);
    assert_eq!(dmx(&engine, 2), byte(50.0));
}

// @req US-640, FR-1037
#[test]
fn a_new_show_takes_the_highest_intensity_and_the_latest_change_of_the_rest() {
    let (engine, _) = rig();
    let defaults = engine.mix_defaults();
    assert_eq!(defaults, MixDefaults::default());
    assert_eq!(defaults.intensity, ChannelRule::Highest);
    for rule in [
        defaults.colour,
        defaults.position,
        defaults.beam,
        defaults.other,
    ] {
        assert_eq!(rule, ChannelRule::Latest);
    }
    assert_eq!(ChannelType::of(Attribute::Amber), ChannelType::Colour);
    assert_eq!(ChannelType::of(Attribute::Tilt), ChannelType::Position);
    assert_eq!(ChannelType::of(Attribute::Gobo), ChannelType::Beam);
    assert_eq!(ChannelType::of(Attribute::Raw(3)), ChannelType::Other);
}

// @req US-640, FR-1037
#[test]
fn a_changed_default_applies_at_once_to_channels_without_their_own_rule() {
    let (mut engine, ids) = two_faders();
    engine.set_from("A", &ids[1..2], RED, Percent(70.0));
    engine.set_from("B", &ids[1..2], RED, Percent(50.0));
    rule_of(&mut engine, ids[1], ChannelRule::Latest);

    engine.set_mix_default(ChannelType::Colour, ChannelRule::Top);

    assert_eq!(dmx(&engine, 2), byte(70.0));
    assert_eq!(dmx(&engine, 4), byte(50.0), "a rule of its own stays");
}

// @req US-640, FR-1038
#[test]
fn a_channel_keeps_its_own_rule_until_back_to_default() {
    let (mut engine, ids) = two_faders();
    rule_of(&mut engine, ids[0], ChannelRule::Lowest);
    let flow = channel(&engine, ids[0], RED);
    assert_eq!(flow.mix_rule, ChannelRule::Lowest);
    assert!(!flow.default_rule);
    assert_eq!(flow.channel_type, ChannelType::Colour);

    engine.set_channel_rule(ids[0], RED, None).unwrap();

    let flow = channel(&engine, ids[0], RED);
    assert_eq!(flow.mix_rule, ChannelRule::Latest);
    assert!(flow.default_rule);
    assert!(
        engine
            .set_channel_rule(ids[2], RED, Some(ChannelRule::Add))
            .is_err(),
        "the dimmer has no red"
    );
}

// @req US-640, FR-1039
#[test]
fn apply_to_all_copies_the_rule_to_the_fixtures_of_the_type_only() {
    let (mut engine, ids) = two_faders();
    engine
        .move_source(ids[0], RED, &row("B"), Some(&row("A")))
        .unwrap();
    engine
        .set_channel_rule(ids[0], INTENSITY, Some(ChannelRule::Add))
        .unwrap();

    engine.apply_rule_to_type(ids[0], INTENSITY).unwrap();

    assert_eq!(
        channel(&engine, ids[1], INTENSITY).mix_rule,
        ChannelRule::Add
    );
    assert_eq!(channel(&engine, ids[1], RED).mix_rule, ChannelRule::Latest);
    assert_eq!(
        channel(&engine, ids[2], INTENSITY).mix_rule,
        ChannelRule::Highest,
        "another type"
    );
    assert_eq!(keys(&engine, ids[0], RED), [row("B"), row("A")]);

    engine.set_channel_rule(ids[0], INTENSITY, None).unwrap();
    engine.apply_rule_to_type(ids[0], INTENSITY).unwrap();
    assert!(channel(&engine, ids[1], INTENSITY).default_rule);
}

// @req US-639, FR-1040
#[test]
fn a_recall_and_a_move_are_changes_but_a_running_effect_is_not() {
    let (mut engine, ids) = rig();
    let start = Instant::now();
    engine.set(&ids[..2], RED, Percent(20.0));
    engine
        .save_scene("Look", &ids[..2], Duration::ZERO)
        .unwrap();
    engine
        .set_effect_definition(steady("Level", 255.0))
        .unwrap();
    engine
        .set_effect_instance(on_group("Full", "Level", "Front", RED))
        .unwrap();
    engine.recall_scene("Look", start).unwrap();
    engine.start_effect("Full", start).unwrap();
    assert_eq!(dmx(&engine, 2), 255, "started last");

    engine.set_from("A", &ids[..1], RED, Percent(40.0));
    for later in [0, 500, 5_000] {
        let frame = engine.frame_at(start + Duration::from_millis(later));
        assert_eq!(frame.universe(1)[1], byte(40.0), "the effect runs on");
    }

    engine.recall_scene("Look", Instant::now()).unwrap();
    assert_eq!(dmx(&engine, 2), byte(20.0), "recalled last");
}

/// A fader "A" at 40 % on red of Wash 1 and the instance "Fade" of the value
/// `level` (DMX), fading in over 2 s from the returned time.
fn fading(level: f32) -> (Engine, Vec<FixtureId>, Instant) {
    let (mut engine, ids) = rig();
    let start = Instant::now();
    engine.set_from("A", &ids[..1], RED, Percent(40.0));
    engine.set_from("A", &ids[..1], INTENSITY, Percent(40.0));
    engine
        .set_effect_definition(steady("Level", level))
        .unwrap();
    let mut instance: EffectInstance = on_group("Fade", "Level", "Front", RED);
    instance.fade_ms = 2000;
    instance.channels = common::effects::drives(&[("Level", RED)]);
    engine.set_effect_instance(instance.clone()).unwrap();
    instance.name = "Dim".into();
    instance.channels = common::effects::drives(&[("Level", INTENSITY)]);
    engine.set_effect_instance(instance).unwrap();
    engine.start_effect("Fade", start).unwrap();
    engine.start_effect("Dim", start).unwrap();
    (engine, ids, start)
}

/// Red of Wash 1 half way through the fade, mixed by `rule`.
fn half_way(level: f32, rule: ChannelRule, effect_on_top: bool) -> u8 {
    let (mut engine, ids, start) = fading(level);
    rule_of(&mut engine, ids[0], rule);
    if effect_on_top {
        engine
            .move_source(ids[0], RED, &effect_row("Fade"), Some(&row("A")))
            .unwrap();
    }
    engine.frame_at(start + Duration::from_secs(1)).universe(1)[1]
}

// @req US-639, FR-1041
#[test]
fn a_fading_source_scales_in_add_up_and_is_weighted_in_the_average() {
    assert_near(
        half_way(255.0, ChannelRule::Add, false),
        90.0,
        "40 + half of 100",
    );
    assert_near(
        half_way(255.0, ChannelRule::Average, false),
        60.0,
        "(40 + 50) / 1.5",
    );
}

// @req US-639, FR-1041
#[test]
fn a_fading_source_blends_the_output_under_the_rules_that_pick_one() {
    assert_near(half_way(255.0, ChannelRule::Latest, false), 70.0, "latest");
    assert_near(
        half_way(255.0, ChannelRule::Highest, false),
        70.0,
        "highest",
    );
    assert_near(half_way(51.0, ChannelRule::Lowest, false), 30.0, "lowest");
    assert_near(half_way(255.0, ChannelRule::Top, true), 70.0, "top");
    assert_near(half_way(255.0, ChannelRule::Top, false), 40.0, "below");
    assert_near(half_way(51.0, ChannelRule::Highest, false), 40.0, "lower");
}

// @req US-639, FR-1041
#[test]
fn a_fading_intensity_blends_under_the_default_rule_without_a_jump() {
    let (engine, _, start) = fading(255.0);
    for (millis, percent) in [(0, 40.0), (1000, 70.0), (2000, 100.0)] {
        let frame = engine.frame_at(start + Duration::from_millis(millis));
        assert_near(frame.universe(1)[0], percent, "intensity");
    }
}

// @req US-639, FR-1042
#[test]
fn masters_act_after_the_mix_and_are_no_rows() {
    let (mut engine, ids) = rig();
    engine.set_from("A", &ids[..1], INTENSITY, Percent(70.0));
    engine.set_from("B", &ids[..1], INTENSITY, Percent(50.0));
    engine
        .set_channel_rule(ids[0], INTENSITY, Some(ChannelRule::Add))
        .unwrap();
    engine.set_grand_master(Percent(50.0));

    assert_eq!(dmx(&engine, 1), byte(50.0), "half of the capped sum");
    assert_eq!(keys(&engine, ids[0], INTENSITY), [row("A"), row("B")]);
}

// @req US-639, FR-1043
#[test]
fn a_moved_source_counts_from_the_next_frame_and_keeps_its_place_in_the_project() {
    let (mut engine, ids) = two_faders();
    rule_of(&mut engine, ids[0], ChannelRule::Top);
    assert_eq!(dmx(&engine, 2), byte(70.0));

    engine
        .move_source(ids[0], RED, &row("B"), Some(&row("A")))
        .unwrap();

    assert_eq!(dmx(&engine, 2), byte(50.0));
    engine.move_source(ids[0], RED, &row("B"), None).unwrap();
    assert_eq!(keys(&engine, ids[0], RED), [row("A"), row("B")]);
    engine
        .move_source(ids[0], RED, &row("B"), Some(&row("A")))
        .unwrap();

    let reopened = reopen(&engine, &ids);
    assert_eq!(keys(&reopened, ids[0], RED), [row("B"), row("A")]);
    assert_eq!(channel(&reopened, ids[0], RED).mix_rule, ChannelRule::Top);
}

// @req US-639, FR-1043
#[test]
fn a_source_cannot_be_moved_into_another_channel() {
    let (mut engine, ids) = two_faders();

    let moved = engine.move_source(ids[1], RED, &row("A"), None);
    assert!(moved.is_err(), "A does not drive Wash 2");
    let moved = engine.move_source(ids[0], RED, &row("A"), Some(&row("Nobody")));
    assert!(moved.is_err());
    assert_eq!(keys(&engine, ids[0], RED), [row("A"), row("B")]);
}

/// What the engine keeps, written to a project file and opened again.
fn reopen(engine: &Engine, ids: &[FixtureId]) -> Engine {
    let project = Project {
        name: "Show".into(),
        fixture_types: engine.fixture_types().to_vec(),
        fixtures: engine
            .fixtures()
            .iter()
            .filter(|f| ids.contains(&f.id))
            .cloned()
            .collect(),
        groups: engine.groups().to_vec(),
        scenes: engine.scenes().to_vec(),
        layouts: engine.layouts().to_vec(),
        effects: engine.effects().clone(),
        channel_mix: engine.channel_mix(),
        mix_defaults: engine.mix_defaults(),
        channel_orders: engine.channel_orders().clone(),
        ..Project::default()
    };
    let file = projects::to_file(&project).unwrap();
    let mut reopened = Engine::new();
    reopened
        .load_project(
            &projects::from_file(&file).unwrap(),
            Instant::now(),
            Duration::ZERO,
        )
        .unwrap();
    reopened
}

/// A show as older versions wrote it, without orders and rules: a scene and
/// its fader, two controls (one through the group channel) and an effect.
fn older_show() -> (Engine, Vec<FixtureId>) {
    let (mut engine, ids) = rig();
    engine.set(&ids[..2], INTENSITY, Percent(35.0));
    engine.set(&ids[..2], RED, Percent(80.0));
    engine
        .save_scene("Look", &ids[..2], Duration::ZERO)
        .unwrap();
    engine.set_effect_definition(sawtooth("Ramp", 2.0)).unwrap();
    let mut breathe = on_group("Breathe", "Ramp", "Front", INTENSITY);
    through(&mut breathe, "Level", "Front", "Intensity");
    engine.set_effect_instance(breathe).unwrap();
    engine
        .set_layout(layout(&[
            ("zeta", on_fixture(ids[0])),
            ("Beta", on_front("Intensity")),
            ("Look fader", json!({"type": "Scene", "name": "Look"})),
        ]))
        .unwrap();
    (engine, ids)
}

// @req US-639, FR-1044
#[test]
fn an_older_show_gets_the_order_of_kind_and_name_with_default_rules() {
    let (engine, ids) = older_show();
    let mut project = projects::from_file(
        &projects::to_file(&Project {
            name: "Old".into(),
            fixture_types: engine.fixture_types().to_vec(),
            fixtures: engine.fixtures().to_vec(),
            groups: engine.groups().to_vec(),
            scenes: engine.scenes().to_vec(),
            layouts: engine.layouts().to_vec(),
            effects: engine.effects().clone(),
            ..Project::default()
        })
        .unwrap(),
    )
    .unwrap();
    assert!(project.channel_mix.is_empty());
    project.levels.clear();
    let mut opened = Engine::new();
    opened
        .load_project(&project, Instant::now(), Duration::ZERO)
        .unwrap();

    let fader = RowKey {
        kind: RowKind::Fader,
        ..row("Look")
    };
    let through_group = RowKey {
        kind: RowKind::Effect,
        ..row_via("Breathe", "Intensity")
    };
    assert_eq!(
        keys(&opened, ids[0], INTENSITY),
        [
            scenes_row(),
            fader,
            row_via("Beta", "Intensity"),
            row("zeta"),
            through_group,
        ]
    );
    assert!(channel(&opened, ids[0], INTENSITY).default_rule);
    assert_eq!(opened.mix_defaults(), MixDefaults::default());
    // Kept when the show is saved.
    assert!(!opened.channel_mix().is_empty());
}

// @req US-639, FR-1044
#[test]
fn an_older_show_keeps_its_output() {
    let (mut engine, ids) = older_show();
    let start = Instant::now();
    let play = |engine: &mut Engine| {
        engine.recall_scene("Look", start).unwrap();
        engine
            .send_group_channel("Beta", "Front", "Intensity", Percent(20.0), start)
            .unwrap();
        engine.set_from("zeta", &ids[..1], RED, Percent(10.0));
        engine.set_scene_fader("Look", Percent(50.0)).unwrap();
        engine.start_effect("Breathe", start).unwrap();
    };
    // The values that the fixed rule of ADR-0060 gives: the highest
    // intensity, else the latest change.
    play(&mut engine);
    let mut reopened = reopen(&engine, &ids);
    play(&mut reopened);

    for millis in [0, 400, 900, 1500] {
        let now = start + Duration::from_millis(millis);
        let frame = reopened.frame_at(now);
        assert_eq!(engine.frame_at(now), frame, "at {millis}");
        if millis == 0 {
            assert_eq!(frame.universe(1)[0], byte(35.0), "the highest intensity");
            assert_eq!(frame.universe(1)[1], byte(80.0), "the fader changed last");
        }
    }
}

// @req US-636, US-639, FR-1023
#[test]
fn the_report_gives_each_row_its_state_under_each_rule() {
    let (mut engine, ids) = two_faders();
    let state_of = |engine: &Engine| states(&channel(engine, ids[0], RED));
    let named = |a, b| vec![("A".to_string(), a), ("B".to_string(), b)];
    use RowState::*;

    assert_eq!(state_of(&engine), named(Older, Counts));
    for (rule, a, b) in [
        (ChannelRule::Top, Counts, Below),
        (ChannelRule::Highest, Counts, Lower),
        (ChannelRule::Lowest, Higher, Counts),
        (ChannelRule::Add, Adds, Adds),
        (ChannelRule::Average, InAverage, InAverage),
    ] {
        rule_of(&mut engine, ids[0], rule);
        assert_eq!(state_of(&engine), named(a, b), "{rule:?}");
    }

    engine.set_by_hand(&ids[..1], RED, Percent(10.0));
    assert_eq!(
        state_of(&engine),
        [
            (String::new(), Counts),
            ("A".to_string(), ByHandWins),
            ("B".to_string(), ByHandWins),
        ]
    );
}

// @req US-636, FR-1023
#[test]
fn the_report_carries_rule_kind_levels_and_the_order_of_changes() {
    let (mut engine, ids) = two_faders();
    rule_of(&mut engine, ids[0], ChannelRule::Add);
    let flow = channel(&engine, ids[0], RED);

    assert_eq!(flow.rule, MixRule::Add);
    assert_eq!(flow.level, Some(100.0));
    assert_eq!(flow.dmx, [255]);
    let [a, b]: [FlowSource; 2] = flow.sources.try_into().unwrap();
    assert_eq!(
        (a.kind, a.name.as_str(), a.sent, a.level, a.counts),
        (SourceKind::Control, "A", 70.0, 70.0, true)
    );
    assert!(a.changed.unwrap() < b.changed.unwrap(), "B changed later");
    assert!(!a.after_mix);
}

// @req US-636, FR-1023
#[test]
fn a_connected_source_that_sends_nothing_keeps_its_row() {
    let (mut engine, ids) = rig();
    engine.set(&ids[..1], RED, Percent(30.0));
    engine
        .save_scene("Look", &ids[..1], Duration::ZERO)
        .unwrap();
    engine
        .set_layout(layout(&[("A", on_front("Red"))]))
        .unwrap();

    let flow = channel(&engine, ids[1], RED);

    let [a]: [FlowSource; 1] = flow.sources.try_into().unwrap();
    assert_eq!(a.state, RowState::NotSending);
    assert_eq!(
        (a.sent, a.level, a.counts, a.changed),
        (0.0, 0.0, false, None)
    );
    assert_eq!(a.group.as_deref(), Some("Front"));
    assert_eq!(flow.rule, MixRule::Nothing);
}

// @req US-639, FR-1033
#[test]
fn renamed_sources_keep_their_place() {
    let (mut engine, ids) = rig();
    engine.set_effect_definition(sawtooth("Ramp", 2.0)).unwrap();
    engine
        .set_effect_instance(on_group("Breathe", "Ramp", "Front", INTENSITY))
        .unwrap();
    engine
        .set_layout(layout(&[("A", on_front("Intensity"))]))
        .unwrap();
    engine.rename_effect_instance("Breathe", "Pulse").unwrap();
    engine.rename_group("Front", "Back").unwrap();

    let found = keys(&engine, ids[0], INTENSITY);

    let through_back = RowKey {
        group: Some("Back".into()),
        ..row_via("A", "Intensity")
    };
    assert_eq!(found, [effect_row("Pulse"), through_back]);
}

// @req US-637, FR-1020
#[test]
fn the_display_order_of_a_fixture_type_is_kept_and_changes_no_output() {
    let (mut engine, ids) = two_faders();
    let before = engine.frame_at(Instant::now());

    engine
        .set_channel_order("Par", vec![RED, INTENSITY])
        .unwrap();

    assert_eq!(engine.frame_at(Instant::now()), before);
    assert_eq!(engine.channel_orders()["Par"], [RED, INTENSITY]);
    assert_eq!(
        reopen(&engine, &ids).channel_orders()["Par"],
        [RED, INTENSITY]
    );
    assert!(engine.set_channel_order("Nothing", vec![RED]).is_err());
    assert!(engine.set_channel_order("Par", vec![RED, RED]).is_err());
    engine.set_channel_order("Par", Vec::new()).unwrap();
    assert!(engine.channel_orders().is_empty());
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn next_where(socket: &mut Socket, wanted: impl Fn(&Value) -> bool) -> Value {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Message::Text(text) = socket.next().await.unwrap().unwrap() {
                let value: Value = serde_json::from_str(&text).unwrap();
                if wanted(&value) {
                    return value;
                }
            }
        }
    })
    .await
    .expect("the expected message")
}

async fn say(socket: &mut Socket, message: Value) {
    socket
        .send(Message::Text(message.to_string().into()))
        .await
        .unwrap();
}

/// The red channel of the first watched fixture of a `Flow` message.
fn red_of(message: &Value) -> Option<&Value> {
    message["report"]["fixtures"][0]["channels"]
        .as_array()?
        .iter()
        .find(|c| c["attribute"] == "Red")
}

// @req US-636, US-639, US-640, FR-1023, FR-1037, FR-1038, FR-1039, FR-1043, FR-1020
#[tokio::test(flavor = "multi_thread")]
async fn a_device_changes_orders_and_rules_and_watches_them() {
    let (engine, ids) = two_faders();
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
    let id = ids[0].0;
    let query = json!({"Fixtures": {"fixtures": [id]}});
    say(&mut socket, json!({"type": "WatchFlow", "query": query})).await;

    say(
        &mut socket,
        json!({"type": "SetChannelRule", "fixture": id, "attribute": "Red", "rule": "Top"}),
    )
    .await;
    say(
        &mut socket,
        json!({"type": "MoveSource", "fixture": id, "attribute": "Red",
               "source": {"kind": "Control", "name": "B"},
               "before": {"kind": "Control", "name": "A"}}),
    )
    .await;
    let flow = next_where(&mut socket, |m| {
        red_of(m).is_some_and(|c| c["sources"][0]["name"] == "B" && c["mix_rule"] == "Top")
    })
    .await;
    let red = red_of(&flow).unwrap();
    assert_eq!(red["default_rule"], false);
    assert_eq!(red["channel_type"], "Colour");
    assert_eq!(red["sources"][0]["state"], "Counts");
    assert_eq!(red["sources"][1]["state"], "Below");
    assert_eq!(
        red["sources"][0]["key"],
        json!({"kind": "Control", "name": "B"})
    );

    say(
        &mut socket,
        json!({"type": "ApplyRuleToType", "fixture": id, "attribute": "Red"}),
    )
    .await;
    say(
        &mut socket,
        json!({"type": "SetMixDefault", "channel_type": "Intensity", "rule": "Add"}),
    )
    .await;
    say(
        &mut socket,
        json!({"type": "SetChannelOrder", "fixture_type": "Par",
               "channels": ["Red", "Intensity"]}),
    )
    .await;
    let state = next_where(&mut socket, |m| {
        m["type"] == "State" && m["state"]["channel_orders"]["Par"].is_array()
    })
    .await;
    assert_eq!(state["state"]["mix_defaults"]["intensity"], "Add");
    assert!(state["state"].get("channel_mix").is_none());

    say(
        &mut socket,
        json!({"type": "SetChannelRule", "fixture": id, "attribute": "Red", "rule": null}),
    )
    .await;
    next_where(&mut socket, |m| {
        red_of(m).is_some_and(|c| c["default_rule"] == true)
    })
    .await;
    drop(server);
    running.stop();
}
