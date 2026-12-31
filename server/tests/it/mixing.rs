// How sources meet on a fixture channel: set by hand, highest intensity,
// latest change (US-119, US-120; ADR-0060).

use crate::common;

use std::time::{Duration, Instant};

use common::effects::{on_group, sawtooth};
use common::fixture_type;
use dmx_studio::engine::{Attribute, Engine, FixtureId, Percent};
use dmx_studio::projects::Project;

/// Four pars with intensity, red, green and blue at addresses 1, 5, 9 and
/// 13 in the group "Front"; the scene "Look" stores them at 80 % intensity
/// and 80 % red, the scene "Dim" at 20 % intensity. The programmer is
/// cleared afterwards.
fn rig() -> (Engine, Vec<FixtureId>) {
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
    let ids: Vec<FixtureId> = (0..4u16)
        .map(|i| {
            engine
                .add_fixture(&format!("Par {}", i + 1), &par, "Standard", 1, 1 + i * 4)
                .unwrap()
        })
        .collect();
    engine.save_group("Front", &ids).unwrap();
    engine.set(&ids, Attribute::Intensity, Percent(80.0));
    engine.set(&ids, Attribute::Red, Percent(80.0));
    engine.save_scene("Look", &ids, Duration::ZERO).unwrap();
    engine.set(&ids, Attribute::Intensity, Percent(20.0));
    engine.save_scene("Dim", &ids, Duration::ZERO).unwrap();
    engine.set(&ids, Attribute::Intensity, Percent(0.0));
    engine.set(&ids, Attribute::Red, Percent(0.0));
    (engine, ids)
}

fn output(engine: &Engine, channel: usize) -> u8 {
    engine.frame_at(Instant::now()).universe(1)[channel - 1]
}

fn dmx(level: f32) -> u8 {
    Percent(level).to_dmx()
}

// @req US-119, FR-339, FR-371, FR-1148
#[test]
fn a_channel_set_by_hand_wins_until_it_is_released_or_a_recall_sets_it() {
    let (mut engine, ids) = rig();
    let now = Instant::now();
    engine.recall_scene("Look", now).unwrap();

    engine.set_channel(1, 1, dmx(20.0)).unwrap();
    engine.set(&ids[..1], Attribute::Intensity, Percent(50.0));

    assert_eq!(output(&engine, 1), dmx(20.0), "set by hand stays");
    assert_eq!(engine.set_channels(1), vec![1], "marked as set by hand");
    engine.release_channel(1, 1).unwrap();
    assert_eq!(output(&engine, 1), dmx(50.0), "follows the sources again");

    engine.set_channel(1, 1, dmx(20.0)).unwrap();
    engine.recall_scene("Look", now).unwrap();

    assert_eq!(
        output(&engine, 1),
        dmx(80.0),
        "the recall releases the hold"
    );
    assert!(engine.set_channels(1).is_empty());
}

// @req US-119, FR-371
#[test]
fn a_channel_set_by_hand_is_not_changed_by_an_effect() {
    let (mut engine, ids) = rig();
    let now = Instant::now();
    engine.recall_scene("Look", now).unwrap();
    engine.set_by_hand(&ids[..1], Attribute::Intensity, Percent(60.0));
    engine.save_group("All", &ids).unwrap();
    engine.set_effect_definition(sawtooth("Ramp", 1.0)).unwrap();
    engine
        .set_effect_instance(on_group("Ramp", "Ramp", "All", Attribute::Intensity))
        .unwrap();
    engine.start_effect("Ramp", now).unwrap();

    for step in 0..8 {
        let at = now + Duration::from_millis(125 * step);
        assert_eq!(engine.frame_at(at).universe(1)[0], dmx(60.0), "step {step}");
    }
}

// @req US-119, FR-535, FR-371, FR-1612
#[test]
fn a_value_set_by_hand_on_one_fixture_wins_over_scenes_and_controls() {
    let (mut engine, ids) = rig();
    let now = Instant::now();

    engine.recall_scene("Look", now).unwrap();
    engine.set_by_hand(&ids[..1], Attribute::Red, Percent(10.0));
    engine.set_from("Red fader", &ids, Attribute::Red, Percent(50.0));

    assert_eq!(output(&engine, 2), dmx(10.0), "set by hand");
    assert_eq!(output(&engine, 6), dmx(50.0), "latest change elsewhere");
    assert_eq!(engine.by_hand(), vec![(ids[0], Attribute::Red)]);
    engine.release_by_hand(&ids[..1]);
    // "Red fader" has no link, so the release ends its live send here too.
    assert_eq!(output(&engine, 2), dmx(80.0), "the look counts");
    assert_eq!(output(&engine, 6), dmx(50.0), "the send stays elsewhere");
    assert!(engine.by_hand().is_empty());
}

// @req US-119, FR-536
#[test]
fn opening_a_project_releases_every_channel_set_by_hand() {
    let (mut engine, ids) = rig();
    engine.set_by_hand(&ids, Attribute::Red, Percent(10.0));
    engine.set_channel(1, 1, 99).unwrap();
    let project = Project {
        name: "Other".into(),
        fixtures: engine.fixtures().to_vec(),
        ..Project::default()
    };

    engine
        .load_project(&project, Instant::now(), Duration::ZERO)
        .unwrap();

    assert!(engine.by_hand().is_empty());
    assert!(engine.set_channels(1).is_empty());
    assert_eq!(output(&engine, 1), 0);
    assert_eq!(output(&engine, 2), 0);
}

// @req US-119, US-884, FR-1584, FR-371
#[test]
fn a_group_channel_fader_is_mixed_with_the_scene_and_loses_to_a_value_set_by_hand() {
    let (mut engine, ids) = rig();
    let now = Instant::now();
    engine.recall_scene("Look", now).unwrap();
    engine.set_by_hand(&ids[..1], Attribute::Intensity, Percent(10.0));

    engine
        .set_group_channel_by_hand("Front", "Intensity", Percent(60.0), now)
        .unwrap();

    assert_eq!(output(&engine, 1), dmx(10.0), "fixture set by hand itself");
    for channel in [5, 9, 13] {
        assert_eq!(
            output(&engine, channel),
            dmx(80.0),
            "the scene is higher on channel {channel}"
        );
    }
    engine
        .set_group_channel_by_hand("Front", "Intensity", Percent(90.0), now)
        .unwrap();
    assert_eq!(output(&engine, 1), dmx(10.0), "still set by hand");
    assert_eq!(output(&engine, 5), dmx(90.0), "the fader is higher");
    engine.release_group_channel("Front", "Intensity").unwrap();
    assert_eq!(
        output(&engine, 1),
        dmx(10.0),
        "the hand value is not released"
    );
    assert_eq!(output(&engine, 5), dmx(80.0), "released: the scene again");
    engine.release_by_hand(&ids[..1]);
    assert_eq!(output(&engine, 1), dmx(80.0));
}

// @req US-120, FR-1037
#[test]
fn the_highest_intensity_of_a_scene_and_a_control_wins() {
    let (mut engine, _) = rig();
    let now = Instant::now();
    engine.recall_scene("Look", now).unwrap();

    engine
        .send_group_channel("Master", "Front", "Intensity", Percent(30.0), now)
        .unwrap();
    assert_eq!(output(&engine, 1), dmx(80.0), "the scene is higher");

    engine
        .send_group_channel("Master", "Front", "Intensity", Percent(90.0), now)
        .unwrap();
    assert_eq!(output(&engine, 1), dmx(90.0), "the control is higher");
}

// @req US-120, FR-1037
#[test]
fn the_latest_scene_wins_inside_the_scenes() {
    let (mut engine, _) = rig();
    let now = Instant::now();
    engine.recall_scene("Look", now).unwrap();
    engine.recall_scene("Dim", now).unwrap();
    assert_eq!(output(&engine, 1), dmx(20.0), "latest scene");
}

// @req US-120, FR-1037
#[test]
fn a_lower_control_change_does_not_take_a_higher_scene_down() {
    let (mut engine, ids) = rig();
    engine.recall_scene("Look", Instant::now()).unwrap();

    engine.set_from("Par fader", &ids[..1], Attribute::Intensity, Percent(10.0));

    assert_eq!(output(&engine, 1), dmx(80.0));
}

// @req US-120, FR-1040
#[test]
fn the_latest_change_wins_for_colour_through_a_group_channel_and_the_fixture() {
    let (mut engine, ids) = rig();
    let now = Instant::now();
    engine.recall_scene("Look", now).unwrap();

    engine
        .send_group_channel("Red", "Front", "Red", Percent(20.0), now)
        .unwrap();
    assert_eq!(output(&engine, 2), dmx(20.0), "group channel later");

    engine.recall_scene("Look", now).unwrap();
    assert_eq!(output(&engine, 2), dmx(80.0), "scene later");

    engine.set_from("Par red", &ids[..1], Attribute::Red, Percent(40.0));
    assert_eq!(output(&engine, 2), dmx(40.0), "fixture channel later");
    assert_eq!(output(&engine, 6), dmx(80.0), "others keep the scene");
}
