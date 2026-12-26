// Instances start and stop like clips: from a button, a Session cell or a
// scene, on the beat, with fades, and scaled by the speed master (US-510).

use crate::common;

use std::time::{Duration, Instant};

use common::effects::*;
use common::fixture_type;
use dmx_studio::effects::{
    BuiltIn, EffectConnection, EffectDefinition, EffectInput, EffectInstance, EffectTarget,
    LaneType, StepKind,
};
use dmx_studio::engine::{Attribute, Cell, Engine, FixtureId, Quantise};

/// Two fixtures with intensity and red at addresses 1 and 3, in "Front".
/// The tempo is 120 beats per minute with beat 0 at `start`, so a bar lasts
/// two seconds.
fn rig(start: Instant) -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity, Attribute::Red]);
    let ids: Vec<FixtureId> = (0..2)
        .map(|i| {
            engine
                .add_fixture(&format!("Par {i}"), &par, "Standard", 1, 1 + 2 * i)
                .unwrap()
        })
        .collect();
    engine.save_group("Front", &ids).unwrap();
    engine.set_show_tempo(120.0, true, start);
    engine.set_effect_definition(level()).unwrap();
    (engine, ids)
}

fn level() -> EffectDefinition {
    definition(
        "Level",
        vec![input("Level", LaneType::Dmx8, 200.0)],
        Vec::new(),
        &["Level"],
    )
}

/// A ramp of 4 s from 0 to 255.
fn ramp() -> EffectDefinition {
    definition(
        "Ramp",
        Vec::new(),
        vec![step(
            7,
            StepKind::Clock,
            &[("cycle", 4.0), ("clock", 1.0)],
            &[add("Level")],
        )],
        &["Level"],
    )
}

fn instance(name: &str, definition: &str, attribute: Attribute, fade_ms: u32) -> EffectInstance {
    EffectInstance {
        name: name.into(),
        definition: definition.into(),
        group: "Front".into(),
        outputs: [("Level".into(), EffectTarget::Attribute { attribute })].into(),
        fade_ms,
        ..EffectInstance::default()
    }
}

fn holding(name: &str) -> Option<Cell> {
    Some(Cell::Effect {
        instance: name.into(),
    })
}

fn at(start: Instant, seconds: f32) -> Instant {
    start + Duration::from_secs_f32(seconds)
}

/// The DMX value of `channel` of universe 1 once everything due has happened.
fn dmx(engine: &mut Engine, now: Instant, channel: usize) -> u8 {
    engine.tick(now);
    engine.frame_at(now).universe(1)[channel - 1]
}

fn assert_near(engine: &mut Engine, now: Instant, channel: usize, expected: u8, what: &str) {
    let actual = dmx(engine, now, channel);
    assert!(
        actual.abs_diff(expected) <= 1,
        "{what}: channel {channel} is {actual}, expected {expected}"
    );
}

// @req FR-818
#[test]
fn a_launched_instance_starts_at_the_next_bar_and_fades_in_and_out() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    engine
        .set_effect_instance(instance("A", "Level", Attribute::Red, 1000))
        .unwrap();

    engine.launch_effect("A", at(start, 0.5)).unwrap();
    let queued = engine.queued_effects();
    assert_eq!((queued[0].name.as_str(), queued[0].start), ("A", true));
    assert!((queued[0].beat - 4.0).abs() < 1e-6, "the next bar");
    assert_near(&mut engine, at(start, 1.9), 2, 0, "waiting");
    assert!(engine.running_effects().is_empty());

    assert_near(&mut engine, at(start, 2.5), 2, 100, "half faded in");
    assert_eq!(engine.running_effects(), ["A"]);
    assert!(engine.queued_effects().is_empty());
    assert_near(&mut engine, at(start, 3.0), 2, 200, "faded in");

    engine.release_effect("A", at(start, 3.5)).unwrap();
    assert_near(&mut engine, at(start, 3.9), 2, 200, "waits for the bar");
    assert_near(&mut engine, at(start, 4.5), 2, 100, "half faded out");
    assert!(engine.running_effects().is_empty(), "it is stopping");
    assert_near(&mut engine, at(start, 5.0), 2, 0, "gone");
}

// @req FR-818
#[test]
fn releasing_a_waiting_instance_drops_its_start() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    engine
        .set_effect_instance(instance("A", "Level", Attribute::Red, 0))
        .unwrap();
    assert!(
        engine.release_effect("A", start).is_err(),
        "it does not run"
    );
    engine.launch_effect("A", at(start, 0.5)).unwrap();
    engine.release_effect("A", at(start, 0.6)).unwrap();
    assert!(engine.queued_effects().is_empty());
    assert_near(&mut engine, at(start, 2.5), 2, 0, "never started");
    assert!(engine.launch_effect("Nothing", start).is_err());
}

// @req FR-818
#[test]
fn a_fading_instance_blends_from_the_value_underneath() {
    let start = Instant::now();
    let (mut engine, ids) = rig(start);
    engine.set_quantise(Quantise::None);
    engine.set(&ids, Attribute::Red, dmx_studio::engine::Percent(20.0));
    engine
        .set_effect_instance(instance("A", "Level", Attribute::Red, 1000))
        .unwrap();
    engine.launch_effect("A", start).unwrap();
    assert_near(&mut engine, start, 2, 51, "the value underneath");
    assert_near(&mut engine, at(start, 0.5), 2, 126, "half way");
    assert_near(&mut engine, at(start, 1.0), 2, 200, "the instance");
}

// @req FR-837, FR-818
#[test]
fn a_cell_holds_one_instance_that_starts_and_stops_with_its_column() {
    let start = Instant::now();
    let (mut engine, ids) = rig(start);
    engine.set_quantise(Quantise::None);
    for (name, attribute) in [("A", Attribute::Red), ("B", Attribute::Intensity)] {
        engine
            .set_effect_instance(instance(name, "Level", attribute, 0))
            .unwrap();
    }
    engine.save_scene("One", &ids, Duration::ZERO).unwrap();
    engine.save_scene("Two", &ids, Duration::ZERO).unwrap();
    engine.add_column("FX").unwrap();
    assert!(engine.set_clip("One", "FX", holding("Nothing")).is_err());
    engine.set_clip("One", "FX", holding("A")).unwrap();
    engine.set_clip("Two", "FX", holding("B")).unwrap();

    engine.launch_clip("FX", "One", start).unwrap();
    assert_eq!(engine.running_effects(), ["A"]);
    assert_eq!(engine.playing("FX"), Some("One"));

    // Launching the row of Two stops the clip that played in the column.
    engine.launch_row("Two", at(start, 1.0)).unwrap();
    assert_eq!(engine.running_effects(), ["B"]);

    engine.stop_column("FX", at(start, 2.0)).unwrap();
    assert!(engine.running_effects().is_empty());

    engine.launch_clip("FX", "One", at(start, 3.0)).unwrap();
    engine.stop_all(at(start, 4.0));
    assert!(engine.running_effects().is_empty());

    engine.remove_effect_instance("A").unwrap();
    assert!(!engine.scenes()[0].clips.contains_key("FX"));
}

// @req FR-835, FR-837
#[test]
fn a_column_release_keeps_what_a_live_button_started_and_stop_all_does_not() {
    let start = Instant::now();
    let (mut engine, ids) = rig(start);
    engine.set_quantise(Quantise::None);
    for (name, attribute) in [("A", Attribute::Red), ("B", Attribute::Intensity)] {
        engine
            .set_effect_instance(instance(name, "Level", attribute, 0))
            .unwrap();
    }
    engine.save_scene("One", &ids, Duration::ZERO).unwrap();
    engine.add_column("FX").unwrap();
    engine.set_clip("One", "FX", holding("A")).unwrap();

    // The button started it, then the column took it too.
    engine.launch_effect("A", start).unwrap();
    engine.launch_clip("FX", "One", at(start, 0.5)).unwrap();
    engine.stop_column("FX", at(start, 1.0)).unwrap();
    assert_eq!(engine.running_effects(), ["A"]);
    // The column took it first, then the button.
    engine.release_effect("A", at(start, 1.5)).unwrap();
    assert!(
        engine.running_effects().is_empty(),
        "its button releases it"
    );
    engine.launch_clip("FX", "One", at(start, 2.0)).unwrap();
    engine.launch_effect("A", at(start, 2.5)).unwrap();
    engine.stop_column("FX", at(start, 3.0)).unwrap();
    assert_eq!(engine.running_effects(), ["A"]);

    // What only the column started goes with it.
    engine.release_effect("A", at(start, 3.5)).unwrap();
    engine.launch_clip("FX", "One", at(start, 4.0)).unwrap();
    engine.stop_column("FX", at(start, 4.5)).unwrap();
    assert!(engine.running_effects().is_empty());

    // Stop all stops what a button started as well.
    engine.launch_effect("B", at(start, 5.0)).unwrap();
    engine.stop_all(at(start, 5.5));
    assert!(engine.running_effects().is_empty());
}

// @req FR-819
#[test]
fn recalling_a_scene_crossfades_the_instances_and_keeps_those_of_both() {
    let start = Instant::now();
    let (mut engine, ids) = rig(start);
    engine.set_quantise(Quantise::None);
    engine.set_effect_definition(ramp()).unwrap();
    engine
        .set_effect_instance(instance("X", "Ramp", Attribute::Red, 1000))
        .unwrap();
    engine
        .set_effect_instance(instance("Y", "Level", Attribute::Intensity, 1000))
        .unwrap();
    for column in ["One", "Two"] {
        engine.add_column(column).unwrap();
    }
    for scene in ["A", "B", "C"] {
        engine.save_scene(scene, &ids, Duration::ZERO).unwrap();
    }
    engine.set_clip("A", "One", holding("X")).unwrap();
    engine.set_clip("A", "Two", holding("Y")).unwrap();
    // B holds X in another column.
    engine.set_clip("B", "Two", holding("X")).unwrap();

    engine.recall_scene("A", start).unwrap();
    assert_near(&mut engine, at(start, 0.5), 1, 100, "Y fades in");
    assert_near(&mut engine, at(start, 2.0), 2, 128, "half of the ramp");

    engine.recall_scene("B", at(start, 2.0)).unwrap();
    assert_near(&mut engine, at(start, 2.0), 2, 128, "X does not jump");
    assert_near(&mut engine, at(start, 2.5), 2, 159, "X runs on");
    assert_near(&mut engine, at(start, 2.5), 1, 100, "Y fades out");
    assert_eq!(engine.running_effects(), ["X"]);
    assert_near(&mut engine, at(start, 3.0), 1, 0, "Y is gone");

    engine.recall_scene("C", at(start, 3.0)).unwrap();
    assert!(engine.running_effects().is_empty());
}

// @req FR-820
#[test]
fn the_speed_master_scales_every_clock_without_a_jump() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    engine.set_quantise(Quantise::None);
    engine.set_effect_definition(ramp()).unwrap();
    engine
        .set_effect_instance(instance("X", "Ramp", Attribute::Red, 0))
        .unwrap();
    engine.launch_effect("X", start).unwrap();
    assert_near(&mut engine, at(start, 1.0), 2, 64, "at 100 %");
    engine.set_speed_master(50.0, at(start, 1.0));
    assert_near(&mut engine, at(start, 1.0), 2, 64, "no jump");
    assert_near(&mut engine, at(start, 2.0), 2, 96, "at half speed");
}

// @req FR-820
#[test]
fn the_speed_master_scales_the_built_in_tempo_input() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    engine.set_quantise(Quantise::None);
    let tempo = EffectInput {
        builtin: Some(BuiltIn::Tempo),
        ..input("Level", LaneType::Dmx8, 0.0)
    };
    engine
        .set_effect_definition(definition("Beat", vec![tempo], Vec::new(), &["Level"]))
        .unwrap();
    engine
        .set_effect_instance(instance("X", "Beat", Attribute::Red, 0))
        .unwrap();
    engine.launch_effect("X", start).unwrap();
    dmx(&mut engine, at(start, 0.5), 2);
    assert_near(&mut engine, at(start, 1.0), 2, 120, "at 100 %");
    engine.set_speed_master(50.0, at(start, 1.0));
    dmx(&mut engine, at(start, 1.5), 2);
    assert_near(&mut engine, at(start, 2.0), 2, 60, "at half speed");
}

// @req FR-818
#[test]
fn a_fixed_connection_and_the_fade_time_are_kept_with_the_instance() {
    let start = Instant::now();
    let (mut engine, _) = rig(start);
    let mut on = instance("A", "Level", Attribute::Red, 1500);
    on.inputs
        .insert("Level".into(), EffectConnection::Fixed { value: 10.0 });
    engine.set_effect_instance(on).unwrap();
    let json = serde_json::to_value(&engine.effects().instances[0]).unwrap();
    assert_eq!(json["fade_ms"], 1500);
}
