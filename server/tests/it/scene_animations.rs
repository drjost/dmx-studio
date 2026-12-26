// Animations stored in scenes and crossfaded between them (US-043).

use crate::common;

use std::time::{Duration, Instant};

use common::anim::{assert_period, depth, dimmers, percent, relative, secs};
use dmx_studio::engine::{Animation, Attribute, Engine, FixtureId, Percent, Shape};

/// A short square cycle, so that one cycle shows the size of the moment.
const CYCLE: Duration = Duration::from_millis(200);

/// Two dimmers at 100 %: "Verse" stores dimmer 1 with a pulse on it,
/// "Chorus" stores dimmer 2 with a wave on it and a fade time of `fade`.
fn verse_and_chorus(fade: Duration) -> (Engine, Vec<FixtureId>) {
    let (mut engine, ids) = dimmers(2);
    engine.set(&ids, Attribute::Intensity, Percent(100.0));
    engine
        .save_scene("Verse", &ids[..1], Duration::ZERO)
        .unwrap();
    engine.save_scene("Chorus", &ids[1..], fade).unwrap();
    let pulse = Animation {
        cycle: CYCLE,
        ..relative("Pulse", &ids[..1], Shape::Square)
    };
    let wave = Animation {
        cycle: CYCLE,
        ..relative("Wave", &ids[1..], Shape::Square)
    };
    engine.add_scene_animation("Verse", pulse).unwrap();
    engine.add_scene_animation("Chorus", wave).unwrap();
    (engine, ids)
}

/// The share of its size at which the animation on `channel` runs at `at`.
fn size(engine: &Engine, channel: usize, at: Instant) -> f32 {
    depth(engine, channel, at, CYCLE)
}

fn assert_size(engine: &Engine, channel: usize, at: Instant, expected: f32, what: &str) {
    let actual = size(engine, channel, at);
    assert!(
        (actual - expected).abs() <= 0.07,
        "{what}: channel {channel} runs at {actual} of its size, expected {expected}"
    );
}

// @req US-043, US-178, FR-521
#[test]
fn recalling_a_scene_starts_its_animations() {
    let (mut engine, _) = verse_and_chorus(Duration::ZERO);
    let start = Instant::now();

    engine.recall_scene("Verse", start).unwrap();

    assert_size(&engine, 1, start + secs(1.0), 1.0, "the pulse of Verse");
}

// @req US-043, FR-108
#[test]
fn a_scene_fade_crossfades_the_size_of_the_animations() {
    let (mut engine, _) = verse_and_chorus(Duration::from_secs(4));
    let start = Instant::now();
    engine.recall_scene("Verse", start).unwrap();
    let recall = start + Duration::from_secs(5);

    engine.recall_scene("Chorus", recall).unwrap();

    let half = recall + secs(2.0) - CYCLE / 2;
    assert_size(&engine, 1, half, 0.5, "Verse's pulse after 2 s");
    assert_size(&engine, 2, half, 0.5, "Chorus's wave after 2 s");
    let end = recall + secs(4.0);
    assert_size(&engine, 1, end, 0.0, "Verse's pulse after 4 s");
    assert_size(&engine, 2, end, 1.0, "Chorus's wave after 4 s");
}

// @req US-043, FR-108
#[test]
fn a_scene_without_fade_time_swaps_the_animations_at_once() {
    let (mut engine, _) = verse_and_chorus(Duration::ZERO);
    let start = Instant::now();
    engine.recall_scene("Verse", start).unwrap();
    let recall = start + Duration::from_secs(5);

    engine.recall_scene("Chorus", recall).unwrap();

    assert_size(&engine, 1, recall, 0.0, "Verse's pulse");
    assert_size(&engine, 2, recall, 1.0, "Chorus's wave");
}

// @req US-043, FR-109
#[test]
fn an_animation_in_both_scenes_takes_the_new_settings_without_restarting() {
    let (mut engine, ids) = dimmers(1);
    engine.set(&ids, Attribute::Intensity, Percent(100.0));
    engine.save_scene("Verse", &ids, Duration::ZERO).unwrap();
    engine
        .save_scene("Chorus", &ids, Duration::from_secs(4))
        .unwrap();
    let slow = Animation {
        cycle: Duration::from_secs(2),
        ..relative("Pulse", &ids, Shape::Sawtooth)
    };
    let fast = Animation {
        cycle: Duration::from_secs(1),
        ..slow.clone()
    };
    engine.add_scene_animation("Verse", slow).unwrap();
    engine.add_scene_animation("Chorus", fast).unwrap();
    let start = Instant::now();
    engine.recall_scene("Verse", start).unwrap();
    // Halfway through a cycle, far from the jump of the sawtooth.
    let recall = start + Duration::from_secs(11);
    let before = percent(&engine, recall, 1);

    engine.recall_scene("Chorus", recall).unwrap();

    let after = percent(&engine, recall + Duration::from_millis(25), 1);
    assert!(
        (after - before).abs() < 6.0,
        "the pulse goes on: {before} % before, {after} % after"
    );
    assert_period(&engine, 1, recall + secs(4.0), secs(1.0));
}

// @req US-178, FR-442, FR-522
#[test]
fn an_added_animation_is_stored_in_the_clip_of_its_column() {
    let (engine, ids) = verse_and_chorus(Duration::ZERO);

    let verse = engine.scenes().iter().find(|s| s.name == "Verse").unwrap();

    let expected = Animation {
        cycle: CYCLE,
        ..relative("Pulse", &ids[..1], Shape::Square)
    };
    // Animations on a fixture list go to the free column "Animations".
    assert_eq!(verse.clips["Animations"].animations(), [expected]);
}

// @req FR-442
#[test]
fn an_animation_for_an_unknown_scene_is_refused() {
    let (mut engine, ids) = dimmers(1);

    let result = engine.add_scene_animation("Nowhere", relative("Pulse", &ids, Shape::Sine));

    assert!(result.is_err());
}
