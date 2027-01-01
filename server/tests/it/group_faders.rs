// The fader of a group channel is a source like a Live fader (US-884), can be
// released and is a part of a scene (US-893; ADR-0185).
//
// The row of a group fader is found by its group and group channel; its name
// and kind are left to the implementation.

use crate::common;

use std::time::{Duration, Instant};

use common::fixture_type;
use dmx_studio::engine::{
    Attribute, ChannelRule, Engine, FixtureId, FlowChannel, FlowQuery, FlowSource, Percent,
    Processing, Quantise, ResponseCurve, RowKey, RowKind, RowState, Scene, ScenePart, SourceKind,
};
use dmx_studio::layouts::Layout;
use dmx_studio::projects::{self, Project};
use serde_json::{Value, json};

const INTENSITY: Attribute = Attribute::Intensity;
const RED: Attribute = Attribute::Red;
const SEC: Duration = Duration::from_secs(1);

/// The Live fader "Live" of the tests.
const LIVE: &str = "Live";

/// Three pars "PAR 1" to "PAR 3" with intensity and red at 1, 3 and 5; the
/// first two are the group "Front". An RGB batten without intensity at 7 is in
/// no group.
fn rig() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    engine
        .open_project(
            &Project {
                name: "Show".into(),
                ..Project::default()
            },
            Instant::now(),
            Duration::ZERO,
        )
        .unwrap();
    let par = fixture_type("Par", &[INTENSITY, RED]);
    let batten = fixture_type("Batten", &[RED, Attribute::Green, Attribute::Blue]);
    let mut ids: Vec<FixtureId> = (0..3u16)
        .map(|i| {
            engine
                .add_fixture(&format!("PAR {}", i + 1), &par, "Standard", 1, 1 + i * 2)
                .unwrap()
        })
        .collect();
    ids.push(
        engine
            .add_fixture("Batten", &batten, "Standard", 1, 7)
            .unwrap(),
    );
    engine.save_group("Front", &ids[..2]).unwrap();
    engine.set_quantise(Quantise::None);
    (engine, ids)
}

/// A scene "Look" with the pars of "Front" at `level` percent intensity.
fn scene_at(engine: &mut Engine, ids: &[FixtureId], level: f32) {
    engine.set(&ids[..2], INTENSITY, Percent(level));
    engine
        .save_scene("Look", &ids[..2], Duration::ZERO)
        .unwrap();
    engine.recall_scene("Look", Instant::now()).unwrap();
}

/// Links the Live fader to the group channel `channel` of "Front".
fn live_fader_on(engine: &mut Engine, channel: &str) {
    let layout: Layout = serde_json::from_value(json!({
        "name": "Desk", "columns": 8, "rows": 6,
        "pages": [{"name": "Main", "controls": [{
            "name": LIVE, "kind": "Fader", "x": 1, "y": 1, "w": 1, "h": 1,
            "targets": [{"type": "GroupChannel", "group": "Front", "channel": channel}],
        }]}],
    }))
    .unwrap();
    engine.set_layout(layout).unwrap();
}

fn live(engine: &mut Engine, channel: &str, level: f32) {
    engine
        .send_group_channel(LIVE, "Front", channel, Percent(level), Instant::now())
        .unwrap();
}

/// Moves the fader of a group channel.
fn group_fader(engine: &mut Engine, group: &str, channel: &str, level: f32) {
    engine
        .set_group_channel_by_hand(group, channel, Percent(level), Instant::now())
        .unwrap();
}

/// The level of the fader of a group channel; none while it is not sending.
fn level_of(engine: &Engine, group: &str, channel: &str) -> Option<f32> {
    engine
        .group_channels_by_hand()
        .iter()
        .find(|h| h.group == group && h.channel == channel)
        .map(|h| h.level)
}

fn output(engine: &Engine, address: usize) -> u8 {
    engine.frame_at(Instant::now()).universe(1)[address - 1]
}

fn dmx(level: f32) -> u8 {
    Percent(level).to_dmx()
}

fn assert_near(actual: u8, level: f32, what: &str) {
    assert!(
        actual.abs_diff(dmx(level)) <= 1,
        "{what}: {actual}, expected {}",
        dmx(level)
    );
}

fn channel(engine: &Engine, id: FixtureId, attribute: Attribute) -> FlowChannel {
    let report = engine.flow(&FlowQuery::Fixtures { fixtures: vec![id] }, Instant::now());
    report.fixtures[0]
        .channels
        .iter()
        .find(|c| c.attribute == attribute)
        .expect("the channel")
        .clone()
}

/// The source that the fader of the group channel `via` of `group` is.
fn fader_source<'a>(flow: &'a FlowChannel, group: &str, via: &str) -> Option<&'a FlowSource> {
    flow.sources.iter().find(|s| {
        s.group.as_deref() == Some(group) && s.channel.as_deref() == Some(via) && s.name != LIVE
    })
}

/// The row of the order that the group fader of "Front" has: an ordinary
/// source that can be moved, not a value set by hand.
#[track_caller]
fn fader_row(engine: &Engine, id: FixtureId, attribute: Attribute, via: &str) -> RowKey {
    let flow = channel(engine, id, attribute);
    let source = fader_source(&flow, "Front", via)
        .unwrap_or_else(|| panic!("no row of the group fader: {:?}", flow.sources));
    assert_ne!(source.kind, SourceKind::ByHand, "not a value set by hand");
    source
        .key
        .clone()
        .unwrap_or_else(|| panic!("the group fader has no row of its own: {source:?}"))
}

fn live_row(via: &str) -> RowKey {
    RowKey {
        kind: RowKind::Control,
        name: LIVE.into(),
        group: Some("Front".into()),
        channel: Some(via.into()),
    }
}

fn keys(engine: &Engine, id: FixtureId, attribute: Attribute) -> Vec<RowKey> {
    channel(engine, id, attribute)
        .sources
        .iter()
        .filter_map(|s| s.key.clone())
        .collect()
}

// @req US-884, FR-1584
#[test]
fn a_group_fader_below_a_scene_on_highest_wins_leaves_the_output_and_reports_it() {
    let (mut engine, ids) = rig();
    scene_at(&mut engine, &ids, 80.0);

    group_fader(&mut engine, "Front", "Intensity", 50.0);

    assert_near(output(&engine, 1), 80.0, "the scene is higher");
    assert_near(output(&engine, 3), 80.0, "the scene is higher");
    fader_row(&engine, ids[0], INTENSITY, "Intensity");
    let flow = channel(&engine, ids[0], INTENSITY);
    let source = fader_source(&flow, "Front", "Intensity").unwrap();
    assert_eq!(source.state, RowState::Lower);
    // What the fader shows: its own value and the higher one of the fixtures.
    assert_eq!(level_of(&engine, "Front", "Intensity"), Some(50.0));
    let report = engine.channels(1, Instant::now());
    let level = report
        .group_levels
        .iter()
        .find(|l| l.group == "Front" && l.channel == "Intensity")
        .expect("the level of the fixtures");
    assert!((level.low - 80.0).abs() < 0.5, "{level:?}");
    assert!((level.high - 80.0).abs() < 0.5, "{level:?}");

    group_fader(&mut engine, "Front", "Intensity", 90.0);

    assert_near(output(&engine, 1), 90.0, "the group fader is higher");
    assert_near(output(&engine, 3), 90.0, "the group fader is higher");
}

// @req US-884, FR-1584
#[test]
fn on_last_changed_wins_a_live_fader_moved_after_the_group_fader_counts_again() {
    let (mut engine, ids) = rig();
    live_fader_on(&mut engine, "Red");
    live(&mut engine, "Red", 60.0);

    group_fader(&mut engine, "Front", "Red", 30.0);
    assert_near(output(&engine, 2), 30.0, "the group fader changed last");

    live(&mut engine, "Red", 65.0);

    assert_near(output(&engine, 2), 65.0, "the Live fader changed last");
    assert_near(output(&engine, 4), 65.0, "PAR 2 too");
    fader_row(&engine, ids[0], RED, "Red");
}

// @req US-884, FR-1584
#[test]
fn on_add_up_a_group_fader_and_a_live_fader_on_its_group_channel_add_and_have_a_row_each() {
    let (mut engine, ids) = rig();
    live_fader_on(&mut engine, "Intensity");
    for &id in &ids[..2] {
        engine
            .set_channel_rule(id, INTENSITY, Some(ChannelRule::Add))
            .unwrap();
    }
    live(&mut engine, "Intensity", 30.0);

    group_fader(&mut engine, "Front", "Intensity", 20.0);

    assert_near(output(&engine, 1), 50.0, "the sum");
    assert_near(output(&engine, 3), 50.0, "the sum");
    let row = fader_row(&engine, ids[0], INTENSITY, "Intensity");
    assert_eq!(
        keys(&engine, ids[0], INTENSITY),
        [live_row("Intensity"), row],
        "a row each, the new one at the bottom"
    );
}

// @req US-884, FR-1584
#[test]
fn a_fixture_set_by_hand_wins_over_the_group_fader_which_the_others_follow() {
    let (mut engine, ids) = rig();
    engine.set_by_hand(&ids[..1], RED, Percent(10.0));

    group_fader(&mut engine, "Front", "Red", 100.0);

    assert_eq!(output(&engine, 2), dmx(10.0), "PAR 1 set by hand");
    assert_eq!(output(&engine, 4), 255, "PAR 2 follows the fader");
    let flow = channel(&engine, ids[0], RED);
    assert_eq!(flow.sources[0].kind, SourceKind::ByHand);
    fader_row(&engine, ids[0], RED, "Red");
    let source = fader_source(&flow, "Front", "Red").unwrap();
    assert_eq!(source.state, RowState::ByHandWins);
}

// @req US-884, FR-1584
#[test]
fn a_renamed_group_keeps_its_fader_which_follows_its_fixtures() {
    let (mut engine, ids) = rig();
    group_fader(&mut engine, "Front", "Red", 40.0);

    engine.rename_group("Front", "Stage").unwrap();
    engine
        .set_group_fixtures("Stage", &[ids[0], ids[2]])
        .unwrap();

    assert_eq!(level_of(&engine, "Stage", "Red"), Some(40.0));
    assert_eq!(output(&engine, 2), dmx(40.0), "PAR 1 stays");
    assert_eq!(output(&engine, 6), dmx(40.0), "PAR 3 joined");
    assert_eq!(output(&engine, 4), 0, "PAR 2 left");
    for id in [ids[0], ids[2]] {
        let flow = channel(&engine, id, RED);
        let source = fader_source(&flow, "Stage", "Red")
            .unwrap_or_else(|| panic!("no row of the group fader: {:?}", flow.sources));
        assert_ne!(source.kind, SourceKind::ByHand);
        assert!(source.key.is_some(), "a row of its own: {source:?}");
    }
    let former = channel(&engine, ids[1], RED);
    assert!(former.sources.is_empty(), "{:?}", former.sources);
}

// A fixture with an additive colour has a virtual Intensity (FR-1605) and
// follows the fader, so the one left alone here mixes cyan.
// @req US-884, FR-1584, FR-1607
#[test]
fn a_group_fader_of_an_attribute_of_some_fixtures_leaves_the_others_alone() {
    let (mut engine, ids) = rig();
    let mixer = fixture_type("CMY", &[Attribute::Cyan, Attribute::Magenta]);
    let cmy = engine
        .add_fixture("CMY", &mixer, "Standard", 1, 20)
        .unwrap();
    engine
        .set_group_fixtures("Front", &[ids[0], ids[3], cmy])
        .unwrap();
    engine.add_group_channel("Front", INTENSITY).unwrap();
    engine.set(&ids[3..], RED, Percent(70.0));
    engine.set(&[cmy], Attribute::Cyan, Percent(70.0));

    group_fader(&mut engine, "Front", "Intensity", 40.0);

    assert_eq!(output(&engine, 1), dmx(40.0), "PAR 1");
    assert_eq!(output(&engine, 20), dmx(70.0), "cyan is left alone");
    fader_row(&engine, ids[0], INTENSITY, "Intensity");
    let cyan = channel(&engine, cmy, Attribute::Cyan);
    assert!(fader_source(&cyan, "Front", "Intensity").is_none());
    assert_eq!(output(&engine, 7), dmx(28.0), "the batten is dimmed");
}

// @req US-884, FR-1584
#[test]
fn the_fader_of_an_own_group_channel_is_a_source_in_each_routed_channel() {
    let (mut engine, ids) = rig();
    let name = engine.create_group_channel("Front", "Warm").unwrap();
    let channels = engine.group_channels("Front").unwrap();
    let warm = channels.into_iter().find(|c| c.name == name).unwrap();
    for mut route in warm.routes {
        route.attribute = Some(RED);
        engine.set_channel_route("Front", &name, route).unwrap();
    }
    live_fader_on(&mut engine, &name);

    assert!(
        fader_source(&channel(&engine, ids[0], RED), "Front", &name).is_none(),
        "no row before the fader is moved"
    );
    live(&mut engine, &name, 60.0);
    group_fader(&mut engine, "Front", &name, 25.0);

    for (&id, address) in ids[..2].iter().zip([2, 4]) {
        assert_near(output(&engine, address), 25.0, "changed last");
        let row = fader_row(&engine, id, RED, &name);
        assert_eq!(keys(&engine, id, RED), [live_row(&name), row]);
    }
}

// @req US-893, FR-1593
#[test]
fn releasing_a_group_fader_lets_the_next_source_count_and_removes_its_row() {
    let (mut engine, ids) = rig();
    live_fader_on(&mut engine, "Red");
    live(&mut engine, "Red", 60.0);
    group_fader(&mut engine, "Front", "Red", 40.0);
    assert_near(output(&engine, 2), 40.0, "the group fader counts");
    fader_row(&engine, ids[0], RED, "Red");

    engine.release_group_channel("Front", "Red").unwrap();

    assert_near(output(&engine, 2), 60.0, "the Live fader counts");
    assert_eq!(keys(&engine, ids[0], RED), [live_row("Red")]);
    assert_eq!(channel(&engine, ids[0], RED).sources.len(), 1);
    assert_eq!(level_of(&engine, "Front", "Red"), None);
}

// @req US-893, FR-1593
#[test]
fn a_released_group_fader_takes_its_former_place_in_the_order_when_moved_again() {
    let (mut engine, ids) = rig();
    live_fader_on(&mut engine, "Red");
    engine
        .set_channel_rule(ids[0], RED, Some(ChannelRule::Top))
        .unwrap();
    live(&mut engine, "Red", 60.0);
    group_fader(&mut engine, "Front", "Red", 40.0);
    let row = fader_row(&engine, ids[0], RED, "Red");
    engine
        .move_source(ids[0], RED, &row, Some(&live_row("Red")))
        .unwrap();
    assert_near(output(&engine, 2), 40.0, "on top");

    engine.release_group_channel("Front", "Red").unwrap();
    assert_near(output(&engine, 2), 60.0, "released");
    group_fader(&mut engine, "Front", "Red", 20.0);

    assert_eq!(keys(&engine, ids[0], RED), [row, live_row("Red")]);
    assert_near(output(&engine, 2), 20.0, "on top again");
}

// @req US-893, FR-1593
#[test]
fn a_group_fader_is_a_source_only_between_its_first_move_and_its_release() {
    let (mut engine, ids) = rig();
    let sources = |engine: &Engine| channel(engine, ids[0], RED).sources.len();
    assert_eq!(sources(&engine), 0, "never moved");

    group_fader(&mut engine, "Front", "Red", 40.0);
    group_fader(&mut engine, "Front", "Red", 0.0);

    fader_row(&engine, ids[0], RED, "Red");
    assert_eq!(
        level_of(&engine, "Front", "Red"),
        Some(0.0),
        "0% sends zero"
    );
    engine.release_group_channel("Front", "Red").unwrap();
    assert_eq!(sources(&engine), 0, "released");
}

/// The default scene plus "Scene 1", saved while the fader Front Intensity
/// is at 70 %.
fn saved_at_70(engine: &mut Engine) {
    group_fader(engine, "Front", "Intensity", 70.0);
    engine.save_scene_as_new(Instant::now()).unwrap();
}

// @req US-893, FR-1594
#[test]
fn a_recall_sets_a_released_group_fader_to_the_level_the_scene_holds() {
    let (mut engine, _) = rig();
    saved_at_70(&mut engine);
    engine.release_group_channel("Front", "Intensity").unwrap();
    assert_eq!(output(&engine, 1), 0, "released");
    let now = Instant::now();

    engine.recall_scene("Scene 1", now).unwrap();
    engine.tick(now + 3 * SEC);

    assert_eq!(level_of(&engine, "Front", "Intensity"), Some(70.0));
    let frame = engine.frame_at(now + 3 * SEC);
    assert!(frame.universe(1)[0].abs_diff(dmx(70.0)) <= 1);
    assert!(frame.universe(1)[2].abs_diff(dmx(70.0)) <= 1);
}

// @req US-893, FR-1594
#[test]
fn the_level_of_a_group_fader_is_not_a_part_of_the_look_of_its_fixtures() {
    let (mut engine, ids) = rig();

    saved_at_70(&mut engine);

    let scene = engine
        .scenes()
        .iter()
        .find(|s| s.name == "Scene 1")
        .unwrap();
    for value in &scene.values {
        assert!(
            !(ids[..2].contains(&value.fixture)
                && value.attribute == INTENSITY
                && (value.level - 70.0).abs() < 0.5),
            "stored in the look: {value:?}"
        );
    }
}

// @req US-893, FR-1594
#[test]
fn a_recall_leaves_group_faders_that_were_not_sending_when_the_scene_was_saved() {
    let (mut engine, ids) = rig();
    engine.save_group("Back", &ids[2..3]).unwrap();
    saved_at_70(&mut engine);
    engine.release_group_channel("Front", "Intensity").unwrap();
    group_fader(&mut engine, "Back", "Intensity", 40.0);
    let now = Instant::now();

    engine.recall_scene("Scene 1", now).unwrap();
    engine.tick(now + 3 * SEC);

    assert_eq!(level_of(&engine, "Front", "Intensity"), Some(70.0));
    assert_eq!(level_of(&engine, "Back", "Intensity"), Some(40.0));
}

// @req US-893, FR-1594
#[test]
fn a_recall_with_a_fade_moves_the_group_fader_as_it_moves_a_live_fader() {
    let (mut engine, _) = rig();
    saved_at_70(&mut engine);
    engine
        .set_scene_fade("Scene 1", Duration::from_secs(2))
        .unwrap();
    group_fader(&mut engine, "Front", "Intensity", 20.0);
    let now = Instant::now();

    engine.recall_scene("Scene 1", now).unwrap();
    engine.tick(now + SEC);

    let half = level_of(&engine, "Front", "Intensity").expect("sending");
    assert!((half - 45.0).abs() < 1.0, "half way: {half}");
    engine.tick(now + 3 * SEC);
    assert_eq!(level_of(&engine, "Front", "Intensity"), Some(70.0));
}

// @req US-893, FR-1594
#[test]
fn a_saved_show_keeps_the_group_fader_part_of_a_scene() {
    let (mut engine, _) = rig();
    saved_at_70(&mut engine);
    let file = projects::to_file(&Project {
        name: "Show".into(),
        fixture_types: engine.fixture_types().to_vec(),
        fixtures: engine.fixtures().to_vec(),
        groups: engine.groups().to_vec(),
        scenes: engine.scenes().to_vec(),
        ..Project::default()
    })
    .unwrap();
    let mut reopened = Engine::new();
    reopened
        .load_project(
            &projects::from_file(&file).unwrap(),
            Instant::now(),
            Duration::ZERO,
        )
        .unwrap();
    reopened.set_quantise(Quantise::None);
    reopened
        .release_group_channel("Front", "Intensity")
        .unwrap();
    let now = Instant::now();

    reopened.recall_scene("Scene 1", now).unwrap();
    reopened.tick(now + 3 * SEC);

    assert_eq!(level_of(&reopened, "Front", "Intensity"), Some(70.0));
}

// @req US-893, FR-1594
#[test]
fn a_released_group_fader_fades_from_the_value_of_its_group_channel() {
    let (mut engine, _) = rig();
    live_fader_on(&mut engine, "Intensity");
    live(&mut engine, "Intensity", 20.0);
    saved_at_70(&mut engine);
    // The scene holds the group fader only, not the Live fader below it.
    let live_part = ScenePart::Control { name: LIVE.into() };
    engine
        .set_scene_part("Scene 1", &live_part, false, Instant::now())
        .unwrap();
    engine
        .set_scene_fade("Scene 1", Duration::from_secs(2))
        .unwrap();
    engine.release_group_channel("Front", "Intensity").unwrap();
    assert_near(output(&engine, 1), 20.0, "released");
    let now = Instant::now();

    engine.recall_scene("Scene 1", now).unwrap();
    engine.tick(now);

    let start = level_of(&engine, "Front", "Intensity").expect("sending");
    assert!((start - 20.0).abs() < 1.0, "starts at {start}");
    assert!(engine.frame_at(now).universe(1)[0].abs_diff(dmx(20.0)) <= 1);
    engine.tick(now + SEC);
    let half = level_of(&engine, "Front", "Intensity").expect("sending");
    assert!((half - 45.0).abs() < 1.0, "half way: {half}");
    engine.tick(now + 3 * SEC);
    assert_eq!(level_of(&engine, "Front", "Intensity"), Some(70.0));
}

/// The part of a scene that the fader of a group channel is, in the assumed
/// shape `{"type": "GroupFader", "group": .., "channel": ..}`.
fn part_json(group: &str, channel: &str) -> Value {
    json!({"type": "GroupFader", "group": group, "channel": channel})
}

#[track_caller]
fn group_part(group: &str, channel: &str) -> ScenePart {
    serde_json::from_value(part_json(group, channel)).expect("a scene part for a group fader")
}

fn scene<'a>(engine: &'a Engine, name: &str) -> &'a Scene {
    engine.scenes().iter().find(|s| s.name == name).unwrap()
}

/// The group faders a scene stores, in the assumed field `group_faders`.
fn stored(engine: &Engine, name: &str) -> Value {
    serde_json::to_value(scene(engine, name)).unwrap()["group_faders"].clone()
}

/// Releases `channel` of "Front", recalls `name` and gives the level the
/// fader has afterwards.
fn recalled(engine: &mut Engine, name: &str, channel: &str) -> Option<f32> {
    engine.release_group_channel("Front", channel).unwrap();
    let now = Instant::now();
    engine.recall_scene(name, now).unwrap();
    engine.tick(now + 3 * SEC);
    level_of(engine, "Front", channel)
}

// @req US-893, FR-1594, FR-1125
#[test]
fn moving_a_group_fader_that_the_current_scene_holds_marks_it_modified() {
    let (mut engine, _) = rig();
    saved_at_70(&mut engine);
    assert!(!engine.scene_modified(), "just saved");

    group_fader(&mut engine, "Front", "Intensity", 50.0);

    assert!(engine.scene_modified());
    engine.save_current_scene(&[], Instant::now()).unwrap();
    assert!(!engine.scene_modified(), "saved");
    assert_eq!(recalled(&mut engine, "Scene 1", "Intensity"), Some(50.0));
    assert!(!engine.scene_modified(), "the recall itself");
}

// @req US-893, FR-1594, FR-1130
#[test]
fn a_moved_group_fader_that_the_current_scene_does_not_hold_is_offered_on_save() {
    let (mut engine, ids) = rig();
    engine.save_group("Back", &ids[2..3]).unwrap();
    saved_at_70(&mut engine);

    group_fader(&mut engine, "Back", "Intensity", 30.0);

    assert!(!engine.scene_modified(), "not held");
    let changed = serde_json::to_value(engine.changed_parts()).unwrap();
    assert!(
        changed
            .as_array()
            .unwrap()
            .contains(&part_json("Back", "Intensity")),
        "offered: {changed}"
    );
    engine
        .save_current_scene(&[group_part("Back", "Intensity")], Instant::now())
        .unwrap();
    engine.release_group_channel("Back", "Intensity").unwrap();
    let now = Instant::now();
    engine.recall_scene("Scene 1", now).unwrap();
    engine.tick(now + 3 * SEC);
    assert_eq!(level_of(&engine, "Back", "Intensity"), Some(30.0));
}

// @req US-893, FR-1594, FR-1134
#[test]
fn a_scene_lists_each_group_fader_that_sent_when_it_was_saved_with_its_level() {
    let (mut engine, _) = rig();

    saved_at_70(&mut engine);

    // "Red" was never moved: it is no part.
    assert_eq!(
        stored(&engine, "Scene 1"),
        json!([{"group": "Front", "channel": "Intensity", "level": 70.0}])
    );
}

// @req US-893, FR-1594, FR-1134
#[test]
fn a_group_fader_is_unticked_and_ticked_as_a_part_of_a_scene() {
    let (mut engine, _) = rig();
    saved_at_70(&mut engine);
    let part = group_part("Front", "Intensity");

    engine
        .set_scene_part("Scene 1", &part, false, Instant::now())
        .unwrap();

    assert_eq!(recalled(&mut engine, "Scene 1", "Intensity"), None);
    group_fader(&mut engine, "Front", "Intensity", 40.0);
    engine
        .set_scene_part("Scene 1", &part, true, Instant::now())
        .unwrap();
    assert_eq!(recalled(&mut engine, "Scene 1", "Intensity"), Some(40.0));
}

// @req US-893, FR-1594, FR-1126
#[test]
fn the_default_scene_gets_a_group_fader_when_it_sends_and_keeps_it() {
    let (mut engine, _) = rig();

    group_fader(&mut engine, "Front", "Intensity", 70.0);

    // "Red" was never moved: it is no part.
    assert_eq!(
        stored(&engine, "Default"),
        json!([{"group": "Front", "channel": "Intensity", "level": 70.0}])
    );
    let part = group_part("Front", "Intensity");
    let unticked = engine.set_scene_part("Default", &part, false, Instant::now());
    assert!(unticked.is_err(), "Default holds every part");
    group_fader(&mut engine, "Front", "Intensity", 30.0);
    assert_eq!(recalled(&mut engine, "Default", "Intensity"), Some(70.0));
}

// @req US-884, FR-1584, FR-725
#[test]
fn picking_a_colour_on_a_group_makes_its_colour_faders_sources() {
    let mut engine = Engine::new();
    let par = fixture_type("RGB", &[RED, Attribute::Green, Attribute::Blue]);
    let id = engine.add_fixture("PAR 1", &par, "Standard", 1, 1).unwrap();
    engine.save_group("Front", &[id]).unwrap();

    // What picking a colour sends (`groupColourMessages`).
    for (channel, level) in [("Red", 100.0), ("Green", 40.0), ("Blue", 0.0)] {
        group_fader(&mut engine, "Front", channel, level);
    }

    assert_eq!((output(&engine, 1), output(&engine, 2)), (255, dmx(40.0)));
    assert!(engine.by_hand().is_empty());
    for (channel, attribute) in [
        ("Red", RED),
        ("Green", Attribute::Green),
        ("Blue", Attribute::Blue),
    ] {
        fader_row(&engine, id, attribute, channel);
    }
}

fn process(engine: &mut Engine, channel: &str, processing: Processing) {
    engine.set_processing("Front", channel, processing).unwrap();
}

/// The output of PAR 1, sampled every 25 ms while a recall fades the fader
/// Front Intensity from 0 to 100 % over 2 s; the fader is a Live fader or the
/// group fader.
fn recall_course(with_live: bool, processing: Processing) -> Vec<u8> {
    let (mut engine, _) = rig();
    if with_live {
        live_fader_on(&mut engine, "Intensity");
    }
    process(&mut engine, "Intensity", processing);
    let start = Instant::now();
    let move_to = |engine: &mut Engine, level: f32, now: Instant| {
        if with_live {
            engine.set_control_level(LIVE, level);
        } else {
            engine
                .set_group_channel_by_hand("Front", "Intensity", Percent(level), now)
                .unwrap();
        }
    };
    move_to(&mut engine, 100.0, start);
    engine.save_scene_as_new(start).unwrap();
    engine
        .set_scene_fade("Scene 1", Duration::from_secs(2))
        .unwrap();
    move_to(&mut engine, 0.0, start + SEC);
    // Long after any glide of the smoothing has ended.
    let recall = start + 5 * SEC;
    engine.recall_scene("Scene 1", recall).unwrap();
    (0..=120u32)
        .map(|step| {
            let now = recall + Duration::from_millis(25) * step;
            engine.tick(now);
            engine.frame_at(now).universe(1)[0]
        })
        .collect()
}

#[track_caller]
fn assert_same_course(group: &[u8], live: &[u8]) {
    for (step, (&g, &l)) in group.iter().zip(live).enumerate() {
        assert!(
            g.abs_diff(l) <= 5,
            "after {} ms the group fader gives {g}, a Live fader {l}",
            step * 25
        );
    }
}

fn smoothed_and_limited() -> Processing {
    Processing {
        limit: 50.0,
        smooth_ms: 500,
        ..Processing::default()
    }
}

// @req US-893, FR-1594, FR-362, FR-364, FR-1122
#[test]
fn a_recall_fade_of_a_group_fader_never_passes_the_limit_of_a_smoothed_channel() {
    let course = recall_course(false, smoothed_and_limited());

    let highest = course.iter().copied().max().unwrap();
    assert!(highest <= dmx(50.0), "limit {}: {course:?}", dmx(50.0));
    assert_eq!(course.last(), Some(&dmx(50.0)), "it arrives");
}

// @req US-893, FR-1594, FR-364, FR-1122
#[test]
fn a_recall_fade_of_a_group_fader_is_smoothed_as_that_of_a_live_fader() {
    let processing = smoothed_and_limited();

    let group = recall_course(false, processing);
    let live = recall_course(true, processing);

    assert_same_course(&group, &live);
}

// @req US-893, FR-1594, FR-363, FR-1122
#[test]
fn a_recall_fade_of_a_group_fader_follows_the_curve_as_that_of_a_live_fader() {
    let processing = Processing {
        curve: ResponseCurve::Square,
        ..Processing::default()
    };

    let group = recall_course(false, processing);
    let live = recall_course(true, processing);

    assert_eq!(group.last(), Some(&255), "it arrives");
    assert_same_course(&group, &live);
}

/// The level of the look of `scene` on one fixture channel.
fn look_level(engine: &Engine, name: &str, id: FixtureId, attribute: Attribute) -> Option<f32> {
    scene(engine, name)
        .values
        .iter()
        .find(|v| v.fixture == id && v.attribute == attribute)
        .map(|v| v.level)
}

/// PAR 1 Red set by hand to 10 %, the group fader Front Red at 100 %, saved
/// as "Scene 1".
fn saved_with_par_1_by_hand(engine: &mut Engine, ids: &[FixtureId]) {
    engine.set_by_hand(&ids[..1], RED, Percent(10.0));
    group_fader(engine, "Front", "Red", 100.0);
    engine.save_scene_as_new(Instant::now()).unwrap();
}

// @req US-893, FR-1594, FR-1141
#[test]
fn a_value_set_by_hand_on_a_channel_a_group_fader_reaches_is_saved_into_the_look() {
    let (mut engine, ids) = rig();

    saved_with_par_1_by_hand(&mut engine, &ids);

    let stored = look_level(&engine, "Scene 1", ids[0], RED);
    assert!(
        stored.is_some_and(|l| (l - 10.0).abs() < 0.5),
        "PAR 1 Red in the look: {stored:?}"
    );
    engine.release_by_hand(&ids[..1]);
    engine.release_group_channel("Front", "Red").unwrap();
    let now = Instant::now();
    engine.recall_scene("Scene 1", now).unwrap();
    engine.tick(now + 3 * SEC);
    let frame = engine.frame_at(now + 3 * SEC);
    assert_eq!(frame.universe(1)[1], dmx(10.0), "PAR 1");
    assert_eq!(frame.universe(1)[3], 255, "PAR 2");
}

// @req US-893, FR-1594, FR-1141
#[test]
fn the_level_a_group_fader_alone_gives_is_not_stored_in_the_look() {
    let (mut engine, ids) = rig();

    saved_with_par_1_by_hand(&mut engine, &ids);

    assert_eq!(look_level(&engine, "Scene 1", ids[1], RED), None);
    let first = look_level(&engine, "Scene 1", ids[0], RED);
    assert!(first.is_none_or(|l| (l - 100.0).abs() > 0.5), "{first:?}");
}

// @req US-893, FR-1594, FR-1141, FR-1125
#[test]
fn changing_a_hand_value_on_a_channel_a_group_fader_reaches_marks_the_scene_modified() {
    let (mut engine, ids) = rig();
    saved_with_par_1_by_hand(&mut engine, &ids);
    assert!(!engine.scene_modified(), "just saved");

    engine.set_by_hand(&ids[..1], RED, Percent(30.0));

    assert!(engine.scene_modified());
}

// @req US-893, FR-1594, FR-1129, FR-1141
#[test]
fn saving_keeps_a_look_value_on_a_channel_that_an_unticked_group_fader_reaches() {
    let (mut engine, ids) = rig();
    engine.set(&ids[..2], INTENSITY, Percent(80.0));
    engine.save_scene_as_new(Instant::now()).unwrap();
    assert_eq!(
        look_level(&engine, "Scene 1", ids[0], INTENSITY),
        Some(80.0)
    );
    group_fader(&mut engine, "Front", "Intensity", 30.0);
    engine.set(&ids[..2], RED, Percent(50.0));

    engine.save_current_scene(&[], Instant::now()).unwrap();

    assert_eq!(stored(&engine, "Scene 1"), Value::Null, "not ticked");
    for &id in &ids[..2] {
        assert_eq!(
            look_level(&engine, "Scene 1", id, INTENSITY),
            Some(80.0),
            "the stored look stays"
        );
    }
}

/// "Scene 1" with the group faders Back at 10 % and Front at 100 % as the next
/// scene of crossfader 1, picked while Front stands at 80 %.
fn crossfader_from_80(engine: &mut Engine, ids: &[FixtureId]) {
    engine.save_group("Back", &ids[2..3]).unwrap();
    group_fader(engine, "Back", "Intensity", 10.0);
    group_fader(engine, "Front", "Intensity", 100.0);
    engine.save_scene_as_new(Instant::now()).unwrap();
    group_fader(engine, "Front", "Intensity", 80.0);
    engine
        .set_next_scene(1, Some("Scene 1"), Instant::now())
        .unwrap();
}

#[track_caller]
fn assert_front_on_its_way_from_80(engine: &mut Engine) {
    engine
        .move_crossfader(1, Percent(10.0), Instant::now())
        .unwrap();
    let front = level_of(engine, "Front", "Intensity").expect("sending");
    assert!((front - 82.0).abs() < 1.0, "Front stands at {front}");
}

// @req US-893, FR-1594, FR-1145
#[test]
fn a_crossfader_keeps_the_start_of_each_group_fader_after_another_is_unticked() {
    let (mut engine, ids) = rig();
    crossfader_from_80(&mut engine, &ids);

    engine
        .set_scene_part(
            "Scene 1",
            &group_part("Back", "Intensity"),
            false,
            Instant::now(),
        )
        .unwrap();

    assert_front_on_its_way_from_80(&mut engine);
}

// @req US-893, FR-1594, FR-1145
#[test]
fn a_crossfader_keeps_the_start_of_each_group_fader_after_another_group_is_deleted() {
    let (mut engine, ids) = rig();
    crossfader_from_80(&mut engine, &ids);

    engine.delete_group("Back", true).unwrap();

    assert_front_on_its_way_from_80(&mut engine);
}

/// Recalls, with a fade, a scene that holds the released group fader Front Red
/// while `before` gives the output, and compares the output at the start of the
/// fade with the output before the recall. Red is on Last changed wins, so the
/// group fader counts from the start.
#[track_caller]
fn assert_fade_starts_at_the_output(
    processing: Processing,
    invert: bool,
    before: impl Fn(&mut Engine, &[FixtureId]),
    expected: u8,
) {
    let (mut engine, ids) = rig();
    live_fader_on(&mut engine, "Red");
    if invert {
        let channels = engine.group_channels("Front").unwrap();
        let red = channels.into_iter().find(|c| c.name == "Red").unwrap();
        for mut route in red.routes {
            route.invert = true;
            engine.set_channel_route("Front", "Red", route).unwrap();
        }
    }
    process(&mut engine, "Red", processing);
    group_fader(&mut engine, "Front", "Red", 90.0);
    engine.save_scene_as_new(Instant::now()).unwrap();
    let live_part = ScenePart::Control { name: LIVE.into() };
    engine
        .set_scene_part("Scene 1", &live_part, false, Instant::now())
        .unwrap();
    engine
        .set_scene_fade("Scene 1", Duration::from_secs(2))
        .unwrap();
    engine.release_group_channel("Front", "Red").unwrap();
    before(&mut engine, &ids);
    let shown = output(&engine, 2);
    assert!(shown.abs_diff(expected) <= 2, "before the recall: {shown}");
    let now = Instant::now();

    engine.recall_scene("Scene 1", now).unwrap();
    engine.tick(now);

    let start = engine.frame_at(now).universe(1)[1];
    assert!(
        start.abs_diff(shown) <= 2,
        "{shown} before the recall, {start} at the start of the fade"
    );
}

fn curve(curve: ResponseCurve) -> Processing {
    Processing {
        curve,
        ..Processing::default()
    }
}

fn live_red_at_70(engine: &mut Engine, _: &[FixtureId]) {
    engine.set_control_level(LIVE, 70.0);
}

// @req US-893, FR-1594, FR-1122, FR-363
#[test]
fn a_released_group_fader_on_a_square_curve_starts_its_fade_without_a_jump() {
    let square = curve(ResponseCurve::Square);
    assert_fade_starts_at_the_output(square, false, live_red_at_70, dmx(49.0));
}

// @req US-893, FR-1594, FR-1122, FR-363
#[test]
fn a_released_group_fader_on_a_root_curve_starts_its_fade_without_a_jump() {
    let root = curve(ResponseCurve::Root);
    assert_fade_starts_at_the_output(root, false, live_red_at_70, dmx(83.67));
}

// @req US-893, FR-1594, FR-1122, FR-362
#[test]
fn a_released_group_fader_on_a_limited_channel_starts_at_the_nearest_value() {
    let limit = Processing {
        limit: 50.0,
        ..Processing::default()
    };
    // Below the limit the start is the output itself.
    assert_fade_starts_at_the_output(
        limit,
        false,
        |engine, _| engine.set_control_level(LIVE, 40.0),
        dmx(40.0),
    );
    // Above it, which only another source can give, the limit is the nearest.
    let (mut engine, ids) = rig();
    process(&mut engine, "Red", limit);
    group_fader(&mut engine, "Front", "Red", 90.0);
    engine.save_scene_as_new(Instant::now()).unwrap();
    engine
        .set_scene_fade("Scene 1", Duration::from_secs(2))
        .unwrap();
    engine.release_group_channel("Front", "Red").unwrap();
    engine.set(&ids[..2], RED, Percent(80.0));
    let now = Instant::now();
    engine.recall_scene("Scene 1", now).unwrap();
    engine.tick(now);
    assert!(engine.frame_at(now).universe(1)[1].abs_diff(dmx(50.0)) <= 2);
}

// @req US-893, FR-1594, FR-1122, FR-359
#[test]
fn a_released_group_fader_on_an_inverted_route_starts_its_fade_without_a_jump() {
    assert_fade_starts_at_the_output(Processing::default(), true, live_red_at_70, dmx(30.0));
}

// @req US-893, FR-1594, FR-1122, FR-359, FR-363
#[test]
fn a_released_group_fader_on_an_inverted_route_with_a_curve_starts_its_fade_without_a_jump() {
    let square = curve(ResponseCurve::Square);
    assert_fade_starts_at_the_output(square, true, live_red_at_70, dmx(51.0));
}

// @req US-884, FR-338, FR-1584
#[test]
fn a_value_from_a_group_fader_is_reported_with_its_group_channel() {
    let (mut engine, _) = rig();
    group_fader(&mut engine, "Front", "Red", 60.0);

    let report = serde_json::to_value(engine.channels(1, Instant::now())).unwrap();

    let red = report["sources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["address"] == 2)
        .expect("the source of PAR 1 Red");
    assert_eq!(red["kind"], "GroupFader", "{red}");
    assert_eq!(red["group"], "Front", "{red}");
    assert_eq!(red["channel"], "Red", "{red}");
}
