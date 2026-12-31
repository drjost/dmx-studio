// Scenes: save, maintain and recall them with a fade (US-006, US-007).

use crate::common;

use std::time::{Duration, Instant};

use common::fixture_type;
use dmx_studio::engine::{Attribute, Command, Engine, FixtureId, Percent, Scene};
use dmx_studio::output::Output;

const NO_FADE: Duration = Duration::ZERO;

/// Four spots with intensity, red and gobo at addresses 1, 4, 7 and 10.
fn rig() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let spot = fixture_type(
        "Spot",
        &[Attribute::Intensity, Attribute::Red, Attribute::Gobo],
    );
    let ids = (0..4u16)
        .map(|i| {
            engine
                .add_fixture(&format!("Spot {}", i + 1), &spot, "Standard", 1, 1 + i * 3)
                .unwrap()
        })
        .collect();
    (engine, ids)
}

fn scene<'a>(engine: &'a Engine, name: &str) -> &'a Scene {
    engine
        .scenes()
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("scene {name} exists"))
}

fn stored(scene: &Scene, fixture: FixtureId, attribute: Attribute) -> Option<f32> {
    scene
        .values
        .iter()
        .find(|v| v.fixture == fixture && v.attribute == attribute)
        .map(|v| v.level)
}

/// Output value of channel `channel` (1 to 512) of universe 1 at `at`.
fn output(engine: &Engine, at: Instant, channel: usize) -> u8 {
    engine.frame_at(at).universe(1)[channel - 1]
}

// @req US-006, FR-1147
#[test]
fn a_saved_scene_holds_the_values_of_exactly_the_selected_fixtures() {
    let (mut engine, ids) = rig();
    engine.set(&ids, Attribute::Intensity, Percent(80.0));
    engine.set(&ids, Attribute::Red, Percent(30.0));

    engine.save_scene("Ballad", &ids[..3], NO_FADE).unwrap();

    let ballad = scene(&engine, "Ballad");
    for &id in &ids[..3] {
        assert_eq!(stored(ballad, id, Attribute::Intensity), Some(80.0));
        assert_eq!(stored(ballad, id, Attribute::Red), Some(30.0));
    }
    assert!(ballad.values.iter().all(|v| v.fixture != ids[3]));
}

// @req FR-1147
#[test]
fn a_scene_stores_its_fade_time() {
    let (mut engine, ids) = rig();
    engine.set(&ids, Attribute::Intensity, Percent(50.0));

    engine
        .save_scene("Slow", &ids, Duration::from_millis(4000))
        .unwrap();

    assert_eq!(scene(&engine, "Slow").fade_ms, 4000);
}

// @req FR-1147
#[test]
fn saving_a_scene_without_selected_fixtures_is_refused() {
    let (mut engine, _) = rig();

    let error = engine.save_scene("Empty", &[], NO_FADE).unwrap_err();

    assert!(error.0.contains("fixture"), "{error}");
    assert!(engine.scenes().is_empty());
}

// @req FR-1147
#[test]
fn saving_a_scene_without_a_name_is_refused() {
    let (mut engine, ids) = rig();

    let error = engine.save_scene("  ", &ids, NO_FADE).unwrap_err();

    assert!(error.0.contains("name"), "{error}");
    assert!(engine.scenes().is_empty());
}

// @req US-006, FR-015
#[test]
fn overwriting_a_scene_replaces_its_values() {
    let (mut engine, ids) = rig();
    engine.set(&ids, Attribute::Intensity, Percent(80.0));
    engine.save_scene("Ballad", &ids, NO_FADE).unwrap();
    engine.set(&ids, Attribute::Intensity, Percent(20.0));

    engine.save_scene("Ballad", &ids[..1], NO_FADE).unwrap();

    assert_eq!(engine.scenes().len(), 1);
    let ballad = scene(&engine, "Ballad");
    assert_eq!(stored(ballad, ids[0], Attribute::Intensity), Some(20.0));
    assert!(ballad.values.iter().all(|v| v.fixture == ids[0]));
}

// @req US-006, FR-015
#[test]
fn renaming_a_scene_keeps_its_values() {
    let (mut engine, ids) = rig();
    engine.set(&ids, Attribute::Intensity, Percent(80.0));
    engine.save_scene("Ballad", &ids, NO_FADE).unwrap();

    engine.rename_scene("Ballad", "Finale").unwrap();

    let names: Vec<_> = engine.scenes().iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, vec!["Finale"]);
    assert_eq!(
        stored(scene(&engine, "Finale"), ids[0], Attribute::Intensity),
        Some(80.0)
    );
}

// @req FR-015
#[test]
fn renaming_a_scene_to_a_name_in_use_is_refused() {
    let (mut engine, ids) = rig();
    engine.set(&ids, Attribute::Intensity, Percent(80.0));
    engine.save_scene("Ballad", &ids, NO_FADE).unwrap();
    engine.save_scene("Finale", &ids, NO_FADE).unwrap();

    let error = engine.rename_scene("Ballad", "Finale").unwrap_err();

    assert!(error.0.contains("Finale"), "{error}");
    assert_eq!(engine.scenes().len(), 2);
}

// @req US-006, FR-015
#[test]
fn deleting_a_scene_removes_it() {
    let (mut engine, ids) = rig();
    engine.set(&ids, Attribute::Intensity, Percent(80.0));
    engine.save_scene("Ballad", &ids, NO_FADE).unwrap();

    engine.delete_scene("Ballad").unwrap();

    assert!(engine.scenes().is_empty());
}

// @req FR-015
#[test]
fn deleting_an_unknown_scene_is_refused() {
    let (mut engine, _) = rig();

    let error = engine.delete_scene("Ballad").unwrap_err();

    assert!(error.0.contains("Ballad"), "{error}");
}

// @req US-007, FR-013
#[test]
fn a_recalled_scene_fades_linearly_over_its_fade_time() {
    let (mut engine, ids) = rig();
    engine.set(&ids[..1], Attribute::Intensity, Percent(100.0));
    engine
        .save_scene("Full", &ids[..1], Duration::from_secs(4))
        .unwrap();
    engine.set(&ids[..1], Attribute::Intensity, Percent(0.0));
    let start = Instant::now();

    engine.recall_scene("Full", start).unwrap();

    assert_eq!(output(&engine, start, 1), 0);
    assert_eq!(output(&engine, start + Duration::from_secs(2), 1), 128);
    assert_eq!(output(&engine, start + Duration::from_secs(4), 1), 255);
    assert_eq!(output(&engine, start + Duration::from_secs(5), 1), 255);
}

// @req US-007, FR-014
#[test]
fn stepped_attributes_switch_at_the_start_of_the_fade() {
    let (mut engine, ids) = rig();
    engine.set(&ids[..1], Attribute::Intensity, Percent(100.0));
    engine.set(&ids[..1], Attribute::Gobo, Percent(50.0));
    engine
        .save_scene("Gobo", &ids[..1], Duration::from_secs(4))
        .unwrap();
    engine.set(&ids[..1], Attribute::Intensity, Percent(0.0));
    engine.set(&ids[..1], Attribute::Gobo, Percent(0.0));
    let start = Instant::now();

    engine.recall_scene("Gobo", start).unwrap();

    let early = start + Duration::from_millis(1);
    assert_eq!(output(&engine, early, 3), 128, "gobo at the start");
    assert!(output(&engine, early, 1) < 5, "intensity still fading");
}

// @req US-007, FR-1036, FR-013
#[test]
fn a_fader_moved_during_a_fade_takes_over_its_attribute() {
    let (mut engine, ids) = rig();
    engine.set(&ids[..1], Attribute::Intensity, Percent(100.0));
    engine.set(&ids[..1], Attribute::Red, Percent(100.0));
    engine
        .save_scene("Full", &ids[..1], Duration::from_secs(4))
        .unwrap();
    engine.set(&ids[..1], Attribute::Intensity, Percent(0.0));
    engine.set(&ids[..1], Attribute::Red, Percent(0.0));
    // Move in black is off, so that the dark spot fades its red too (FR-112).
    engine.set_move_in_black(false);
    let start = Instant::now();
    engine.recall_scene("Full", start).unwrap();

    engine.set(&ids[..1], Attribute::Intensity, Percent(10.0));

    let later = start + Duration::from_secs(2);
    assert_eq!(output(&engine, later, 1), 26, "intensity follows the fader");
    assert_eq!(output(&engine, later, 2), 128, "red keeps fading");
}

// @req US-007, FR-013
#[test]
fn a_scene_with_fade_time_zero_is_output_at_once() {
    let (mut engine, ids) = rig();
    engine.set(&ids, Attribute::Intensity, Percent(100.0));
    engine.save_scene("Snap", &ids, NO_FADE).unwrap();
    engine.set(&ids, Attribute::Intensity, Percent(0.0));
    let start = Instant::now();

    engine.recall_scene("Snap", start).unwrap();

    for channel in [1, 4, 7, 10] {
        assert_eq!(output(&engine, start, channel), 255);
    }
}

// @req FR-1037
#[test]
fn a_manual_change_after_a_recalled_scene_wins() {
    let (mut engine, ids) = rig();
    engine.set(&ids[..1], Attribute::Intensity, Percent(100.0));
    engine.save_scene("Full", &ids[..1], NO_FADE).unwrap();
    let start = Instant::now();
    engine.recall_scene("Full", start).unwrap();

    engine.set(&ids[..1], Attribute::Intensity, Percent(30.0));

    assert_eq!(output(&engine, start + Duration::from_secs(1), 1), 77);
}

// @req FR-013
#[test]
fn recalling_an_unknown_scene_is_refused() {
    let (mut engine, _) = rig();

    let error = engine.recall_scene("Ballad", Instant::now()).unwrap_err();

    assert!(error.0.contains("Ballad"), "{error}");
}

// --- the states a recall publishes ---------------------------------------

/// Recalls a scene with `fade` on a running engine. Returns, for every state
/// published from the recall until nothing has come for a second, whether it
/// says that the recall still fades.
async fn published_after_recall(fade: Duration) -> Vec<bool> {
    let (mut engine, ids) = rig();
    engine.set(&ids, Attribute::Intensity, Percent(80.0));
    engine.save_scene("Ballad", &ids, fade).unwrap();
    engine.set(&ids, Attribute::Intensity, Percent(20.0));
    let running = dmx_studio::engine::spawn(engine, Output::new().unwrap());
    let handle = running.handle();
    let mut states = handle.state();
    states.borrow_and_update();

    handle
        .execute(Command::RecallScene {
            name: "Ballad".into(),
        })
        .await
        .unwrap();

    let mut fading = Vec::new();
    // The first state may take long on a loaded machine; the end of the fade
    // is waited for as long, while it is missing.
    loop {
        let quiet = match fading.last() {
            Some(false) => Duration::from_secs(1),
            _ => Duration::from_secs(10),
        };
        match tokio::time::timeout(quiet, states.changed()).await {
            Ok(changed) => changed.unwrap(),
            Err(_) => break,
        }
        fading.push(states.borrow_and_update().scene_fading_ms.is_some());
        assert!(fading.len() < 10, "a state for every frame: {fading:?}");
    }
    running.stop();
    fading
}

// @req US-651, FR-1128
#[tokio::test(flavor = "multi_thread")]
async fn the_end_of_a_fade_publishes_one_state_without_the_time_left() {
    let fading = published_after_recall(Duration::from_secs(1)).await;

    assert_eq!(fading, [true, false], "the recall and the end of the fade");
}

// @req FR-1128
#[tokio::test(flavor = "multi_thread")]
async fn a_recall_without_a_fade_publishes_no_further_state() {
    let fading = published_after_recall(NO_FADE).await;

    assert_eq!(fading, [false], "the recall only");
}
