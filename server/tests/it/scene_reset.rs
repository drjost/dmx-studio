// Reset of the current scene (US-912, FR-1637) and the recall of a scene again
// while its own fade runs (FR-1122).
//
// Levels follow from the spec: Verse holds the fader "Front wash" at 80 % (DMX
// 204) and fades linearly over 3 s.

use crate::common;
use crate::scene_devices::{connect, send, start};

use std::time::{Duration, Instant};

use common::fixture_type;
use common::output::{dmx, to_dmx};
use dmx_studio::engine::{
    self, Attribute, ChannelRule, Command, Engine, FixtureId, Percent, Quantise, ScenePart,
    SceneTiming, SceneValue, Split,
};
use dmx_studio::layouts::{
    COLUMNS, Control, ControlKind, Layout, Link, LinkRow, OutputValue, Page, ROWS, RowDrive,
    RowOutput,
};
use dmx_studio::output::Output;
use dmx_studio::projects::Project;
use serde_json::json;

const FRONT: &str = "Front wash";
/// The scene the story calls Verse, under the name that Save as new gives it.
const VERSE: &str = "Scene 1";
const FADE: Duration = Duration::from_secs(3);

/// Moments within the fade of 3 s, its start included.
const MOMENTS: [u64; 4] = [0, 100, 1500, 2900];

fn ms(milliseconds: u64) -> Duration {
    Duration::from_millis(milliseconds)
}

fn fader(name: &str, x: u8, group: &str) -> Control {
    let mut control = Control::new(name, ControlKind::Fader, x, 1, 1, 3);
    control.targets = vec![Link::Group { name: group.into() }];
    control
}

fn layout(controls: Vec<Control>) -> Layout {
    Layout {
        name: "Desk".into(),
        columns: COLUMNS,
        rows: ROWS,
        pages: vec![Page {
            columns: None,
            rows: None,
            name: "Show".into(),
            controls,
            left_out: Vec::new(),
        }],
    }
}

fn show() -> Engine {
    let mut engine = Engine::new();
    let project = Project {
        name: "Show".into(),
        ..Project::default()
    };
    engine
        .open_project(&project, Instant::now(), Duration::ZERO)
        .unwrap();
    engine.set_quantise(Quantise::None);
    engine
}

/// Saves the present setting as the scene VERSE with a fade of 3 s.
fn save_verse(engine: &mut Engine) {
    let now = Instant::now();
    let name = engine.save_scene_as_new(now).unwrap();
    assert_eq!(name, VERSE);
    engine.set_scene_fade(VERSE, FADE).unwrap();
}

fn leave_out(engine: &mut Engine, name: &str) {
    let part = ScenePart::Control { name: name.into() };
    engine
        .set_scene_part(VERSE, &part, false, Instant::now())
        .unwrap();
}

/// Two real dimmers with red: "Spot 1" on channels 1 and 2 under the fader
/// "Front wash", "Spot 2" on channels 3 and 4 under the fader "Haze". VERSE
/// is current, holds "Front wash" at 80 % and does not hold "Haze".
fn verse() -> (Engine, Vec<FixtureId>) {
    let mut engine = show();
    let dimmer = fixture_type("Dimmer", &[Attribute::Intensity, Attribute::Red]);
    let ids: Vec<FixtureId> = [("Spot 1", 1), ("Spot 2", 3)]
        .map(|(name, address)| {
            engine
                .add_fixture(name, &dimmer, "Standard", 1, address)
                .unwrap()
        })
        .to_vec();
    engine.save_group(FRONT, &ids[..1]).unwrap();
    engine.save_group("Haze", &ids[1..]).unwrap();
    engine
        .set_layout(layout(vec![
            fader(FRONT, 1, FRONT),
            fader("Haze", 2, "Haze"),
        ]))
        .unwrap();
    engine.set_control_level(FRONT, 80.0);
    engine.set_control_level("Haze", 40.0);
    save_verse(&mut engine);
    leave_out(&mut engine, "Haze");
    assert_eq!(engine.current_scene(), Some(VERSE));
    (engine, ids)
}

/// The fader "Front wash" stands at `level` and its dimmer gives it.
#[track_caller]
fn assert_front(engine: &mut Engine, at: Instant, level: f32, what: &str) {
    engine.tick(at);
    let position = engine.control_level(FRONT).expect("a position");
    assert!(
        (position - level).abs() <= 1.0,
        "{what}: the fader stands at {position} %, expected {level} %"
    );
    let light = dmx(engine, at, 1);
    assert!(
        light.abs_diff(to_dmx(level)) <= 2,
        "{what}: the light gives {light}, expected {}",
        to_dmx(level)
    );
}

/// `Verse` is at its stored setting at `at`, is not fading, and stays so.
#[track_caller]
fn assert_reset(engine: &mut Engine, at: Instant, what: &str) {
    assert_front(engine, at, 80.0, what);
    assert_eq!(engine.scene_fading(at), None, "{what}: not fading");
    assert!(!engine.scene_modified(), "{what}: as saved");
    assert_eq!(engine.current_scene(), Some(VERSE), "{what}");
    for later in [1, 700, 5000] {
        assert_front(engine, at + ms(later), 80.0, what);
    }
}

// @req US-912, FR-1637
#[test]
fn choosing_the_current_scene_again_puts_its_fader_and_light_back_at_once() {
    let (mut engine, _) = verse();
    engine.set_control_level(FRONT, 20.0);
    assert!(engine.scene_modified());
    let now = Instant::now();

    engine.reset_scene(VERSE, now).unwrap();

    assert_reset(&mut engine, now, "reset");
}

// @req US-912, FR-1637
#[test]
fn a_reset_ignores_the_fade_time_set_for_recalls() {
    let (mut engine, _) = verse();
    engine.set_control_level(FRONT, 20.0);
    engine.set_recall_fade(Some(Duration::from_secs(10)));
    let now = Instant::now();

    engine.reset_scene(VERSE, now).unwrap();

    assert_reset(&mut engine, now, "with a recall fade of 10 s");
    assert_eq!(
        engine.recall_fade(),
        Some(Duration::from_secs(10)),
        "the setting stays"
    );
}

// @req US-912, FR-1637
#[test]
fn a_reset_ignores_the_delays_and_fade_times_per_attribute() {
    let mut engine = show();
    let dimmer = fixture_type("Dimmer", &[Attribute::Intensity, Attribute::Red]);
    let id = engine
        .add_fixture("Spot", &dimmer, "Standard", 1, 1)
        .unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(80.0));
    engine.set(&[id], Attribute::Red, Percent(80.0));
    save_verse(&mut engine);
    let late = Split {
        delay: Duration::from_secs(2),
        fade: Duration::from_secs(4),
    };
    let timing = SceneTiming {
        intensity: Some(late),
        colour: Some(late),
        no_move_in_black: true,
        ..SceneTiming::default()
    };
    engine.set_scene_timing(VERSE, timing).unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(20.0));
    engine.set(&[id], Attribute::Red, Percent(20.0));
    let now = Instant::now();

    engine.reset_scene(VERSE, now).unwrap();

    for channel in [1, 2] {
        assert_eq!(dmx(&engine, now, channel), 204, "channel {channel}");
    }
    assert_eq!(engine.scene_fading(now), None);
    assert!(!engine.scene_modified());

    // The same while the values are on their way in.
    engine.set(&[id], Attribute::Intensity, Percent(20.0));
    engine.set(&[id], Attribute::Red, Percent(20.0));
    engine.recall_scene(VERSE, now).unwrap();
    let mid = now + ms(3000);
    engine.tick(mid);
    assert!(dmx(&engine, mid, 1) < 204, "in mid-fade");

    engine.reset_scene(VERSE, mid).unwrap();

    for later in [0, 700, 5000] {
        for channel in [1, 2] {
            let light = dmx(&engine, mid + ms(later), channel);
            assert_eq!(light, 204, "channel {channel} after {later} ms");
        }
    }
}

// @req US-912, FR-1637, FR-1121
#[test]
fn a_reset_leaves_what_the_scene_does_not_hold() {
    let (mut engine, _) = verse();
    engine.set_control_level(FRONT, 20.0);
    engine.set_control_level("Haze", 65.0);
    let now = Instant::now();

    engine.reset_scene(VERSE, now).unwrap();
    engine.tick(now + ms(5000));

    assert_eq!(engine.control_level("Haze"), Some(65.0));
    assert_eq!(dmx(&engine, now + ms(5000), 3), to_dmx(65.0), "its light");
    assert_reset(&mut engine, now, "reset");
}

// @req US-912, FR-1637
#[test]
fn a_scene_that_is_not_modified_can_be_reset_too() {
    let (mut engine, _) = verse();
    assert!(!engine.scene_modified());
    let now = Instant::now();

    engine.reset_scene(VERSE, now).unwrap();

    assert_reset(&mut engine, now, "not modified");
}

// @req US-912, FR-1637, FR-1122
#[test]
fn a_reset_during_the_fade_takes_fader_and_light_to_its_end_at_once() {
    for moment in MOMENTS {
        let (mut engine, _) = verse();
        engine.set_control_level(FRONT, 20.0);
        let start = Instant::now();
        engine.recall_scene(VERSE, start).unwrap();
        let now = start + ms(moment);
        engine.tick(now);

        engine.reset_scene(VERSE, now).unwrap();

        assert_reset(&mut engine, now, &format!("after {moment} ms"));
    }
}

// @req US-912, FR-1637
#[test]
fn a_reset_of_a_scene_that_is_no_longer_current_recalls_it_with_its_fade() {
    let (mut engine, _) = verse();
    // Another device has been faster.
    let chorus = engine.save_scene_as_new(Instant::now()).unwrap();
    engine.set_control_level(FRONT, 20.0);
    assert_eq!(engine.current_scene(), Some(chorus.as_str()));
    let now = Instant::now();

    engine.reset_scene(VERSE, now).unwrap();

    assert_eq!(engine.current_scene(), Some(VERSE));
    assert_eq!(engine.scene_fading(now), Some(FADE));
    assert_front(&mut engine, now + ms(1500), 50.0, "half way");
    assert_front(&mut engine, now + ms(3000), 80.0, "the end");
}

// @req US-912, FR-1637, FR-1419
#[test]
fn a_reset_while_no_scene_is_current_recalls_with_the_fade() {
    let (mut engine, _) = verse();
    engine.leave_scene();
    engine.set_control_level(FRONT, 20.0);
    let now = Instant::now();

    engine.reset_scene(VERSE, now).unwrap();

    assert_front(&mut engine, now + ms(1500), 50.0, "half way");
}

// @req US-912, FR-1637
#[test]
fn a_reset_of_an_unknown_scene_is_refused_as_its_recall_is() {
    let (mut engine, _) = verse();
    let now = Instant::now();

    let reset = engine.reset_scene("Ballad", now).unwrap_err();

    let recall = engine.recall_scene("Ballad", now).unwrap_err();
    assert_eq!(reset.0, recall.0);
    assert_eq!(engine.current_scene(), Some(VERSE));
}

// @req US-912, FR-1637, FR-1061
#[test]
fn a_reset_is_the_next_recall_that_next_instant_waits_for() {
    let (mut engine, _) = verse();
    engine.toggle_next_instant();

    engine.reset_scene(VERSE, Instant::now()).unwrap();

    assert!(!engine.next_instant());
}

// --- The same scene recalled again with its fade ---

// @req US-912, FR-1122
#[test]
fn a_recall_of_the_same_scene_during_its_fade_still_reaches_the_stored_level() {
    let mut failed = Vec::new();
    for moment in MOMENTS {
        let (mut engine, _) = verse();
        engine.set_control_level(FRONT, 20.0);
        let start = Instant::now();
        engine.recall_scene(VERSE, start).unwrap();
        let again = start + ms(moment);
        engine.tick(again);

        engine.recall_scene(VERSE, again).unwrap();

        for step in 1..=40 {
            engine.tick(again + ms(100 * step));
        }
        let end = again + ms(4000);
        let position = engine.control_level(FRONT);
        let light = dmx(&engine, end, 1);
        if position != Some(80.0) || light != 204 {
            failed.push((moment, position, light));
        }
    }
    assert!(
        failed.is_empty(),
        "(recalled again after ms, position, DMX), expected 80 % and 204: {failed:?}"
    );
}

// @req US-912, FR-1122
#[test]
fn a_recall_of_the_same_scene_during_its_fade_fades_on_from_the_present_level() {
    let (mut engine, _) = verse();
    engine.set_control_level(FRONT, 20.0);
    let start = Instant::now();
    engine.recall_scene(VERSE, start).unwrap();
    let again = start + ms(1500);
    assert_front(&mut engine, again, 50.0, "half of the first fade");

    engine.recall_scene(VERSE, again).unwrap();

    assert_front(&mut engine, again, 50.0, "no jump");
    assert_front(&mut engine, again + ms(1500), 65.0, "half way from 50 %");
    assert_front(&mut engine, again + ms(3000), 80.0, "the end");
}

// --- Group faders, control outputs and a virtual Intensity in mid-fade ---

/// The fader of the group channel Intensity of "Front wash" in VERSE at
/// 80 %, moved to 20 % and recalled 1.5 s ago.
fn group_fader_in_mid_fade() -> (Engine, Instant) {
    let mut engine = show();
    let dimmer = fixture_type("Dimmer", &[Attribute::Intensity]);
    let id = engine
        .add_fixture("Spot", &dimmer, "Standard", 1, 1)
        .unwrap();
    engine.save_group(FRONT, &[id]).unwrap();
    let now = Instant::now();
    let hand = |engine: &mut Engine, level: f32| {
        engine
            .set_group_channel_by_hand(FRONT, "Intensity", Percent(level), now)
            .unwrap();
    };
    hand(&mut engine, 80.0);
    save_verse(&mut engine);
    hand(&mut engine, 20.0);
    engine.recall_scene(VERSE, now).unwrap();
    engine.tick(now + ms(1500));
    assert_eq!(dmx(&engine, now + ms(1500), 1), 128, "in mid-fade");
    (engine, now + ms(1500))
}

#[track_caller]
fn assert_group_fader_at_80(engine: &mut Engine, from: Instant) {
    for later in [0, 700, 5000] {
        let at = from + ms(later);
        engine.tick(at);
        let level = engine
            .group_channels_by_hand()
            .iter()
            .find(|h| h.group == FRONT)
            .map(|h| h.level);
        assert_eq!(level, Some(80.0), "the fader after {later} ms");
        assert_eq!(dmx(engine, at, 1), 204, "the light after {later} ms");
    }
}

// @req US-912, FR-1637, FR-1594
#[test]
fn a_reset_takes_a_group_fader_to_the_end_of_its_fade() {
    let (mut engine, now) = group_fader_in_mid_fade();

    engine.reset_scene(VERSE, now).unwrap();

    assert_group_fader_at_80(&mut engine, now);
}

// @req US-912, FR-1122, FR-1594
#[test]
fn a_recall_again_during_the_fade_takes_a_group_fader_to_its_stored_level() {
    let (mut engine, now) = group_fader_in_mid_fade();

    engine.recall_scene(VERSE, now).unwrap();
    engine.tick(now + ms(1500));

    assert_group_fader_at_80(&mut engine, now + ms(3000));
}

/// A mover (Pan on channel 1, Tilt on 2) under the XY pad "Pad", which VERSE
/// holds at 40 % and 80 %, moved to 0 % and recalled 1.5 s ago.
fn pad_in_mid_fade() -> (Engine, Instant) {
    let mut engine = show();
    let mover = fixture_type("Mover", &[Attribute::Pan, Attribute::Tilt]);
    let id = engine
        .add_fixture("Mover", &mover, "Standard", 1, 1)
        .unwrap();
    engine.save_group("Movers", &[id]).unwrap();
    let mut pad = Control::new("Pad", ControlKind::PositionPad, 1, 1, 2, 2);
    pad.rows = [RowOutput::X, RowOutput::Y]
        .map(|output| {
            LinkRow::new(
                Link::Group {
                    name: "Movers".into(),
                },
                RowDrive::Output {
                    output,
                    attribute: output.usual(),
                },
            )
        })
        .to_vec();
    engine.set_layout(layout(vec![pad])).unwrap();
    let move_pad = |engine: &mut Engine, x: f32, y: f32| {
        let values = [(RowOutput::X, x), (RowOutput::Y, y)]
            .map(|(output, level)| OutputValue { output, level });
        engine.set_control_outputs("Pad", &values).unwrap();
    };
    move_pad(&mut engine, 40.0, 80.0);
    save_verse(&mut engine);
    move_pad(&mut engine, 0.0, 0.0);
    let now = Instant::now();
    engine.recall_scene(VERSE, now).unwrap();
    engine.tick(now + ms(1500));
    assert_eq!(dmx(&engine, now + ms(1500), 1), 51, "pan in mid-fade");
    (engine, now + ms(1500))
}

#[track_caller]
fn assert_pad_at_its_stored_place(engine: &mut Engine, from: Instant) {
    for later in [0, 700, 5000] {
        let at = from + ms(later);
        engine.tick(at);
        let shown: Vec<f32> = engine
            .control_outputs()
            .iter()
            .flat_map(|c| c.outputs.iter().map(|o| o.level))
            .collect();
        assert_eq!(shown, [40.0, 80.0], "the pad after {later} ms");
        assert_eq!(dmx(engine, at, 1), 102, "pan after {later} ms");
        assert_eq!(dmx(engine, at, 2), 204, "tilt after {later} ms");
    }
}

// @req US-912, FR-1637, FR-1521
#[test]
fn a_reset_takes_control_outputs_to_the_end_of_their_fade() {
    let (mut engine, now) = pad_in_mid_fade();

    engine.reset_scene(VERSE, now).unwrap();

    assert_pad_at_its_stored_place(&mut engine, now);
}

// @req US-912, FR-1122, FR-1521
#[test]
fn a_recall_again_during_the_fade_takes_control_outputs_to_their_stored_values() {
    let (mut engine, now) = pad_in_mid_fade();

    engine.recall_scene(VERSE, now).unwrap();
    engine.tick(now + ms(1500));

    assert_pad_at_its_stored_place(&mut engine, now + ms(3000));
}

// @req US-912, FR-1637, FR-1605
#[test]
fn a_reset_takes_a_virtual_intensity_to_the_end_of_its_fade() {
    let mut engine = show();
    let par = fixture_type("Par", &[Attribute::Red, Attribute::Green, Attribute::Blue]);
    let id = engine.add_fixture("PAR", &par, "Standard", 1, 1).unwrap();
    engine.set(&[id], Attribute::Red, Percent(100.0));
    engine
        .set_channel_rule(id, Attribute::Intensity, Some(ChannelRule::Latest))
        .unwrap();
    engine.save_scene(VERSE, &[id], FADE).unwrap();
    // The look of Verse stores a virtual Intensity of 40 %.
    let mut scenes = engine.scenes().to_vec();
    let verse = scenes.iter_mut().find(|s| s.name == VERSE).unwrap();
    verse.values.retain(|v| v.attribute != Attribute::Intensity);
    verse.values.push(SceneValue {
        fixture: id,
        attribute: Attribute::Intensity,
        level: 40.0,
    });
    engine.restore_scenes(scenes);
    let start = Instant::now();
    engine.recall_scene(VERSE, start).unwrap();
    let now = start + ms(1500);
    engine.tick(now);
    let mid = dmx(&engine, now, 1);
    assert!(mid > to_dmx(45.0) && mid < 250, "in mid-fade: {mid}");

    engine.reset_scene(VERSE, now).unwrap();

    for later in [0, 700, 5000] {
        let at = now + ms(later);
        engine.tick(at);
        let red = dmx(&engine, at, 1);
        assert!(red.abs_diff(to_dmx(40.0)) <= 1, "after {later} ms: {red}");
    }
}

// --- The request of a device ---

// @req US-912, FR-1637
#[tokio::test(flavor = "multi_thread")]
async fn a_device_resets_the_current_scene_with_its_message() {
    let (mut engine, _) = verse();
    engine.set_control_level(FRONT, 20.0);
    let (server, running) = start(engine, Output::new().unwrap());
    let mut states = running.handle().state();
    let mut socket = connect(&server).await;

    send(&mut socket, json!({"type": "ResetScene", "name": VERSE})).await;

    // Well within the fade of 3 s.
    let reset = tokio::time::timeout(
        Duration::from_secs(1),
        states.wait_for(|s| {
            s.control_levels
                .iter()
                .any(|c| c.control == FRONT && c.level == 80.0)
        }),
    )
    .await
    .map(|state| state.unwrap().scene_fading_ms);
    running.stop();
    assert_eq!(reset.ok(), Some(None), "at 80 % at once and not fading");
}

// @req US-912, FR-1637
#[tokio::test(flavor = "multi_thread")]
async fn the_engine_carries_out_the_reset_command() {
    let (mut engine, _) = verse();
    engine.set_control_level(FRONT, 20.0);
    let running = engine::spawn(engine, Output::new().unwrap());

    let result = running
        .handle()
        .execute(Command::ResetScene { name: VERSE.into() })
        .await;

    running.stop();
    assert!(result.is_ok(), "{result:?}");
}
