// Reset of the current scene (US-912, FR-1637) and the recall of a scene again
// while its own fade runs (FR-1122).
//
// Levels follow from the spec: Verse holds the fader "Front wash" at 80 % (DMX
// 204) and fades linearly over 3 s.

use crate::common;
use crate::scene_devices::{connect, send, start};

use std::time::{Duration, Instant};

use common::effects::{definition, drives, group, input};
use common::fixture_type;
use common::output::{dmx, to_dmx};
use dmx_studio::effects::{EffectInstance, LaneType};
use dmx_studio::engine::{
    self, Attribute, ChannelRule, Command, Engine, FixtureId, Percent, Quantise, ScenePart,
    SceneTiming, SceneValue, Split,
};
use dmx_studio::engine::{EffectRate, PaletteChange, PaletteColour, Rgb};
use dmx_studio::layouts::{
    COLUMNS, Control, ControlKind, Layout, Link, LinkRow, MixerMode, OutputValue, Page, ROWS,
    RowDrive, RowOutput,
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

// --- Effects that wait for their bar (review B1, S1) ---

/// The effect "A" sets the red of the dimmer on "Front wash" to 200 (DMX,
/// channel 2), fading in over `fade_ms`. The tempo is 120 beats per minute
/// with beat 0 at the returned instant, and starts and stops wait for the bar
/// of 2 s. "Verse" holds "A" as `running`.
fn verse_with_effect(running: bool, fade_ms: u32) -> (Engine, Instant) {
    let mut engine = show();
    let dimmer = fixture_type("Dimmer", &[Attribute::Intensity, Attribute::Red]);
    let id = engine
        .add_fixture("Spot", &dimmer, "Standard", 1, 1)
        .unwrap();
    engine.save_group(FRONT, &[id]).unwrap();
    let start = Instant::now();
    engine.set_show_tempo(120.0, true, start);
    engine
        .set_effect_definition(definition(
            "Level",
            vec![input("Level", LaneType::Dmx8, 200.0)],
            Vec::new(),
            &["Level"],
        ))
        .unwrap();
    engine
        .set_effect_instance(EffectInstance {
            name: "A".into(),
            definition: "Level".into(),
            targets: vec![group(FRONT)],
            channels: drives(&[("Level", Attribute::Red)]),
            fade_ms,
            ..EffectInstance::default()
        })
        .unwrap();
    if running {
        engine.start_effect("A", start).unwrap();
    }
    save_verse(&mut engine);
    engine.set_quantise(Quantise::Bar);
    (engine, start)
}

/// The red of the dimmer once everything due at `now` has happened.
fn red(engine: &mut Engine, now: Instant) -> u8 {
    engine.tick(now);
    engine.frame_at(now).universe(1)[1]
}

/// "A" runs with the stored level from `now` on, and nothing waits.
#[track_caller]
fn assert_effect_runs(engine: &mut Engine, now: Instant) {
    assert!(engine.queued_effects().is_empty(), "nothing waits");
    for later in [0, 2000, 6000] {
        assert_eq!(red(engine, now + ms(later)), 200, "after {later} ms");
        assert_eq!(engine.running_effects(), ["A"], "after {later} ms");
    }
    assert!(!engine.scene_modified(), "as saved");
}

// @req US-912, FR-1637, FR-818
#[test]
fn a_reset_drops_the_stop_that_waits_for_its_bar() {
    let (mut engine, start) = verse_with_effect(true, 0);
    engine.release_effect("A", start + ms(500)).unwrap();
    assert_eq!(engine.queued_effects().len(), 1, "the stop waits");

    engine.reset_scene(VERSE, start + ms(600)).unwrap();

    assert_effect_runs(&mut engine, start + ms(600));
}

// @req US-912, FR-1637, FR-818
#[test]
fn a_reset_starts_at_once_an_effect_whose_start_waits_for_its_bar() {
    let (mut engine, start) = verse_with_effect(true, 0);
    engine.stop_effect("A").unwrap();
    engine.launch_effect("A", start + ms(500)).unwrap();
    assert_eq!(engine.queued_effects().len(), 1, "the start waits");

    engine.reset_scene(VERSE, start + ms(600)).unwrap();

    assert_effect_runs(&mut engine, start + ms(600));
}

// @req US-912, FR-1637, FR-818
#[test]
fn a_reset_starts_at_once_an_effect_that_is_stopped() {
    let (mut engine, start) = verse_with_effect(true, 0);
    engine.stop_effect("A").unwrap();

    engine.reset_scene(VERSE, start + ms(600)).unwrap();

    assert_effect_runs(&mut engine, start + ms(600));
}

// @req US-912, FR-1637, FR-818, FR-1123
#[test]
fn an_effect_a_reset_starts_still_fades_in() {
    for waiting in [false, true] {
        let (mut engine, start) = verse_with_effect(true, 1000);
        engine.stop_effect("A").unwrap();
        // Long after its fade out.
        engine.tick(start + ms(5000));
        let now = start + ms(8500);
        if waiting {
            engine.launch_effect("A", now).unwrap();
        }

        engine.reset_scene(VERSE, now).unwrap();

        let half = red(&mut engine, now + ms(500));
        assert!(half.abs_diff(100) <= 2, "waiting {waiting}: {half}");
        assert_eq!(red(&mut engine, now + ms(1000)), 200, "waiting {waiting}");
    }
}

// @req US-912, FR-1637, FR-818
#[test]
fn a_reset_drops_the_waiting_start_of_an_effect_held_as_stopped() {
    let (mut engine, start) = verse_with_effect(false, 0);
    engine.launch_effect("A", start + ms(500)).unwrap();
    assert_eq!(engine.queued_effects().len(), 1, "the start waits");

    engine.reset_scene(VERSE, start + ms(600)).unwrap();

    assert!(engine.queued_effects().is_empty(), "the start is dropped");
    for later in [2500, 6000] {
        assert_eq!(red(&mut engine, start + ms(later)), 0, "after {later} ms");
        assert!(engine.running_effects().is_empty(), "after {later} ms");
    }
    assert!(!engine.scene_modified(), "as saved");
}

// @req US-912, FR-1637, FR-1123
#[test]
fn a_reset_of_a_waiting_effect_gives_it_the_stored_speed_and_size() {
    let (mut engine, start) = verse_with_effect(true, 0);
    engine.stop_effect("A").unwrap();
    engine.launch_effect("A", start + ms(500)).unwrap();
    engine
        .set_effect_rate("A", EffectRate::Speed, 150.0)
        .unwrap();
    engine.set_effect_rate("A", EffectRate::Size, 40.0).unwrap();

    engine.reset_scene(VERSE, start + ms(600)).unwrap();

    // The level of 200 at the stored size of 100 %.
    assert_effect_runs(&mut engine, start + ms(600));
}

// @req US-912, FR-1637, FR-1123
#[test]
fn a_reset_puts_speed_and_size_of_a_running_effect_back() {
    let (mut engine, start) = verse_with_effect(true, 0);
    engine
        .set_effect_rate("A", EffectRate::Speed, 150.0)
        .unwrap();
    engine.set_effect_rate("A", EffectRate::Size, 40.0).unwrap();
    assert!(engine.scene_modified());
    assert!(red(&mut engine, start + ms(100)) < 200, "smaller");

    engine.reset_scene(VERSE, start + ms(200)).unwrap();

    assert_effect_runs(&mut engine, start + ms(200));
}

// --- The master palette in mid-fade (review S3, M5) ---

const WARM: Rgb = Rgb {
    red: 100.0,
    green: 0.0,
    blue: 0.0,
};
const COLD: Rgb = Rgb {
    red: 0.0,
    green: 0.0,
    blue: 100.0,
};

/// A wash on channels 1 to 3 (red, green, blue) that shows the colour name
/// "Primary 1" of the master palette. "Verse" holds the master palette
/// `held` and not the look of the wash.
fn palette_rig(held: &str) -> Engine {
    let mut engine = show();
    let wash = fixture_type("Wash", &[Attribute::Red, Attribute::Green, Attribute::Blue]);
    let id = engine.add_fixture("Wash", &wash, "Standard", 1, 1).unwrap();
    for (name, colour) in [("Warm", WARM), ("Cold", COLD)] {
        let colours = [PaletteColour {
            name: "Primary 1".into(),
            colour,
        }];
        engine.save_palette(name, &colours).unwrap();
    }
    let cut = PaletteChange {
        fade: false,
        ..PaletteChange::default()
    };
    engine
        .switch_master(held, Some(cut), Instant::now())
        .unwrap();
    engine.apply_colour_name(&[id], "Primary 1").unwrap();
    save_verse(&mut engine);
    let look = ScenePart::Look { fixture: id };
    engine
        .set_scene_part(VERSE, &look, false, Instant::now())
        .unwrap();
    engine
}

fn fade_of_2_s() -> Option<PaletteChange> {
    Some(PaletteChange {
        fade: true,
        fade_ms: 2000,
    })
}

fn red_and_blue(engine: &mut Engine, now: Instant) -> [u8; 2] {
    engine.tick(now);
    [dmx(engine, now, 1), dmx(engine, now, 3)]
}

// @req US-912, FR-1637, FR-934
#[test]
fn a_reset_ends_the_fade_of_the_master_palette_the_scene_holds() {
    let mut engine = palette_rig("Warm");
    let start = Instant::now();
    let cut = PaletteChange {
        fade: false,
        ..PaletteChange::default()
    };
    engine.switch_master("Cold", Some(cut), start).unwrap();
    engine.switch_master("Warm", fade_of_2_s(), start).unwrap();
    engine.recall_scene(VERSE, start).unwrap();
    let mid = start + ms(1000);
    let [red, blue] = red_and_blue(&mut engine, mid);
    assert!(red < 250 && blue > 5, "in mid-fade: {red}, {blue}");

    engine.reset_scene(VERSE, mid).unwrap();

    for later in [0, 700, 5000] {
        let shown = red_and_blue(&mut engine, mid + ms(later));
        assert_eq!(shown, [255, 0], "after {later} ms");
    }
}

// @req US-912, FR-1637, FR-116, FR-934
#[test]
fn the_end_of_a_crossfader_leaves_the_fade_of_the_master_palette_running() {
    let mut engine = palette_rig("Cold");
    let cut = PaletteChange {
        fade: false,
        ..PaletteChange::default()
    };
    let start = Instant::now();
    engine.switch_master("Warm", Some(cut), start).unwrap();
    engine.set_next_scene(1, Some(VERSE), start).unwrap();
    engine.switch_master("Cold", fade_of_2_s(), start).unwrap();
    let mid = start + ms(1000);
    let half = red_and_blue(&mut engine, mid);
    assert_eq!(half, [128, 128], "in mid-fade");

    engine.move_crossfader(1, Percent(100.0), mid).unwrap();

    assert_eq!(red_and_blue(&mut engine, mid), half, "no jump");
    assert_eq!(red_and_blue(&mut engine, start + ms(2000)), [0, 255]);
}

// --- Outputs on their way that the recalled scene does not hold (review M1) ---

/// `Verse` holds the pad at X 40 % and Y 80 %, the second scene only X at
/// 20 %; both fade in 3 s. The pad stands at 0 % and `Verse` was recalled
/// 1.5 s ago.
fn pad_on_its_way_past_a_scene_with_x_only() -> (Engine, String, Instant) {
    let (mut engine, now) = pad_in_mid_fade();
    let other = engine.save_scene_as_new(now).unwrap();
    let mut scenes = engine.scenes().to_vec();
    let scene = scenes.iter_mut().find(|s| s.name == other).unwrap();
    let pad = scene.outputs.get_mut("Pad").unwrap();
    pad.remove(&RowOutput::Y);
    pad.insert(RowOutput::X, 20.0);
    engine.restore_scenes(scenes);
    // Saving has made the second scene current; the pad is on its way again.
    engine.recall_scene(VERSE, now - ms(1500)).unwrap();
    engine.tick(now);
    (engine, other, now)
}

#[track_caller]
fn assert_x_at_20_and_y_at_80(engine: &mut Engine, from: Instant) {
    for later in [4000, 6000, 20_000] {
        engine.tick(from + ms(later));
    }
    let at = from + ms(20_000);
    assert_eq!(dmx(engine, at, 1), to_dmx(20.0), "pan");
    assert_eq!(dmx(engine, at, 2), 204, "tilt, which is not held");
}

// @req US-912, FR-1122, FR-1521
#[test]
fn a_recall_lets_outputs_it_does_not_hold_arrive_where_they_were_going() {
    for recall_fade in [None, Some(Duration::ZERO)] {
        let (mut engine, other, now) = pad_on_its_way_past_a_scene_with_x_only();
        assert!(dmx(&engine, now, 2) < 204, "tilt in mid-fade");
        engine.set_recall_fade(recall_fade);

        engine.recall_scene(&other, now).unwrap();

        assert_x_at_20_and_y_at_80(&mut engine, now);
    }
}

// @req US-912, FR-1637, FR-1521
#[test]
fn a_reset_lets_outputs_it_does_not_hold_arrive_where_they_were_going() {
    let (mut engine, other, now) = pad_on_its_way_past_a_scene_with_x_only();
    engine.recall_scene(&other, now).unwrap();
    let mid = now + ms(500);
    engine.tick(mid);
    assert!(dmx(&engine, mid, 2) < 204, "tilt still on its way");

    engine.reset_scene(&other, mid).unwrap();

    assert_x_at_20_and_y_at_80(&mut engine, mid);
}

// --- A colour mixer with two fades of its outputs (review S4) ---

const AMBIENT: &str = "Scene 1";
const WHITE: &str = "Scene 2";

/// The colour mixer "Wash" on an RGB fixture on channels 1 to 3. `AMBIENT` was
/// saved while the mixer had red, green and blue only and holds red at 40 %.
/// `WHITE` was saved with white added and holds red at 20 % and white at 60 %.
/// Both fade in 3 s and hold no look. The mixer is dark and `WHITE` current.
fn mixer_rig() -> Engine {
    let mut engine = show();
    let par = fixture_type("Par", &[Attribute::Red, Attribute::Green, Attribute::Blue]);
    let id = engine.add_fixture("Par", &par, "Standard", 1, 1).unwrap();
    engine.save_group("Pars", &[id]).unwrap();
    let mut mixer = Control::new("Wash", ControlKind::ColourMixer, 1, 1, 2, 2);
    mixer.rows = [RowOutput::Red, RowOutput::Green, RowOutput::Blue]
        .map(|output| {
            LinkRow::new(
                Link::Group {
                    name: "Pars".into(),
                },
                RowDrive::Output {
                    output,
                    attribute: output.usual(),
                },
            )
        })
        .to_vec();
    engine.set_layout(layout(vec![mixer.clone()])).unwrap();
    let save = |engine: &mut Engine| {
        let now = Instant::now();
        let name = engine.save_scene_as_new(now).unwrap();
        engine.set_scene_fade(&name, FADE).unwrap();
        let look = ScenePart::Look { fixture: id };
        engine.set_scene_part(&name, &look, false, now).unwrap();
        name
    };
    move_mixer(&mut engine, &[40.0, 0.0, 0.0]);
    assert_eq!(save(&mut engine), AMBIENT);
    mixer.mixer = Some(MixerMode::Rgbw);
    engine.set_layout(layout(vec![mixer])).unwrap();
    move_mixer(&mut engine, &[20.0, 0.0, 0.0, 60.0]);
    assert_eq!(save(&mut engine), WHITE);
    assert_eq!(rgb(&mut engine, Instant::now()), [204, 153, 153]);
    move_mixer(&mut engine, &[0.0, 0.0, 0.0, 0.0]);
    engine
}

/// Sets red, green, blue and, where given, white of the mixer by hand.
fn move_mixer(engine: &mut Engine, levels: &[f32]) {
    let values: Vec<OutputValue> = [
        RowOutput::Red,
        RowOutput::Green,
        RowOutput::Blue,
        RowOutput::White,
    ]
    .into_iter()
    .zip(levels)
    .map(|(output, &level)| OutputValue { output, level })
    .collect();
    engine.set_control_outputs("Wash", &values).unwrap();
}

fn rgb(engine: &mut Engine, now: Instant) -> [u8; 3] {
    engine.tick(now);
    [1, 2, 3].map(|channel| dmx(engine, now, channel))
}

/// `WHITE` recalled at the returned instant and `AMBIENT` 1.5 s later, while
/// the white of `WHITE` is on its way.
fn mixer_with_two_fades() -> (Engine, Instant) {
    let mut engine = mixer_rig();
    let start = Instant::now();
    engine.recall_scene(WHITE, start).unwrap();
    engine.tick(start + ms(1500));
    engine.recall_scene(AMBIENT, start + ms(1500)).unwrap();
    (engine, start)
}

/// Runs from `from` to 6 s after `start`. White reaches its 60 % and no channel
/// drops on the way, and `AMBIENT` with that white shows at the end.
#[track_caller]
fn assert_ambient_with_white(engine: &mut Engine, start: Instant, from: u64) {
    let mut before = rgb(engine, start + ms(from));
    for moment in (from..=6000).step_by(100) {
        let now = rgb(engine, start + ms(moment));
        // Red goes from 20 % to 40 % while white rises: nothing ever falls.
        assert!(
            now.iter().zip(before).all(|(&now, before)| now >= before),
            "after {moment} ms the light drops from {before:?} to {now:?}"
        );
        before = now;
    }
    // 40 % red and 60 % white on a fixture without white.
    assert_eq!(before, [255, 153, 153], "at the end");
}

// @req FR-1122, FR-1521
#[test]
fn a_mixer_keeps_its_white_when_the_older_of_two_output_fades_ends() {
    let (mut engine, start) = mixer_with_two_fades();

    assert_ambient_with_white(&mut engine, start, 1500);
}

// @req US-912, FR-1637, FR-1521
#[test]
fn a_reset_of_a_mixer_during_an_older_fade_lets_its_white_arrive() {
    let (mut engine, start) = mixer_with_two_fades();
    let now = start + ms(1600);
    engine.tick(now);

    engine.reset_scene(AMBIENT, now).unwrap();

    // Red 40 %, no green, no blue, and the 32 % that white has reached.
    let light = rgb(&mut engine, now);
    assert!(
        light
            .iter()
            .zip([184_u8, 82, 82])
            .all(|(&is, expected)| is.abs_diff(expected) <= 2),
        "at the reset: {light:?}, expected about [184, 82, 82]"
    );
    assert_ambient_with_white(&mut engine, start, 1600);
}

// --- A crossfader past an output on its way (review M7) ---

// @req FR-1122, FR-1521, FR-1145
#[test]
fn a_crossfader_lets_outputs_its_scene_does_not_hold_arrive() {
    let (mut engine, other, now) = pad_on_its_way_past_a_scene_with_x_only();
    let scene = engine.scenes().iter().find(|s| s.name == other).unwrap();
    assert!(!scene.outputs["Pad"].contains_key(&RowOutput::Y));
    let mover = engine.fixtures()[0].id;
    let look = ScenePart::Look { fixture: mover };
    engine.set_scene_part(&other, &look, false, now).unwrap();
    assert!(dmx(&engine, now, 2) < 204, "tilt in mid-fade");
    engine.set_next_scene(1, Some(&other), now).unwrap();

    // Half way: at the end of its travel a crossfader is an ordinary recall.
    engine.move_crossfader(1, Percent(50.0), now).unwrap();

    for later in [4000, 6000, 20_000] {
        engine.tick(now + ms(later));
    }
    let at = now + ms(20_000);
    // Pan is the crossfader's: half way from 40 % to 20 %.
    let pan = dmx(&engine, at, 1);
    assert!(pan.abs_diff(to_dmx(30.0)) <= 1, "pan: {pan}");
    assert_eq!(dmx(&engine, at, 2), 204, "tilt, which is not held");
}
