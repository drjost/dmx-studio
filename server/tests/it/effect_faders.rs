// Faders and knobs with the behaviour Speed or Size drive the effect
// instances among their targets while they run (FR-916).

use crate::common;

use std::time::{Duration, Instant};

use common::effects::*;
use common::output::{dimmers, dmx, pars, percent, secs};
use dmx_studio::effects::{BuiltIn, EffectDefinition, EffectInput, LaneType};
use dmx_studio::engine::{Attribute, Engine};
use dmx_studio::layouts::{Behaviour, COLUMNS, Control, ControlKind, Layout, Link, Page, ROWS};
use dmx_studio::projects::Project;

/// The time between two frames.
const FRAME: Duration = Duration::from_millis(25);

/// Ticks every frame after `from` up to and including `to`, in seconds after
/// `start`: effects move forward with the ticks.
fn play(engine: &mut Engine, start: Instant, from: f32, to: f32) {
    let mut at = start + secs(from);
    while at < start + secs(to) {
        at += FRAME;
        engine.tick(at);
    }
}

/// A page with the fader "Tempo" (Speed) and the knob "Amount" (Size), both
/// on the instances `targets`.
fn faders(engine: &mut Engine, targets: &[&str]) {
    let control = |name: &str, kind, x, behaviour| {
        let mut c = Control::new(name, kind, x, 1, 1, 2);
        c.behaviour = Some(behaviour);
        c.targets = targets
            .iter()
            .map(|&name| Link::Effect { name: name.into() })
            .collect();
        c
    };
    engine
        .set_layout(Layout {
            name: "Desk".into(),
            columns: COLUMNS,
            rows: ROWS,
            pages: vec![Page {
                columns: None,
                rows: None,
                name: "Show".into(),
                controls: vec![
                    control("Tempo", ControlKind::Fader, 1, Behaviour::Speed),
                    control("Amount", ControlKind::Knob, 2, Behaviour::Size),
                ],
                left_out: Vec::new(),
            }],
        })
        .unwrap();
}

/// Makes the instance `name` of `definition` on `group` and starts it.
fn run(
    engine: &mut Engine,
    name: &str,
    definition: EffectDefinition,
    group: &str,
    attribute: Attribute,
    now: Instant,
) {
    let of = definition.name.clone();
    engine.set_effect_definition(definition).unwrap();
    engine
        .set_effect_instance(on_group(name, &of, group, attribute))
        .unwrap();
    engine.start_effect(name, now).unwrap();
}

/// Two dimmers with a ramp of 4 s each: "Wave" on the first, "Other" on the
/// second; the faders drive "Wave" only.
fn two_ramps() -> (Engine, Instant) {
    let (mut engine, ids) = dimmers(2);
    engine.save_group("Front", &ids[..1]).unwrap();
    engine.save_group("Back", &ids[1..]).unwrap();
    let start = Instant::now();
    for (name, group) in [("Wave", "Front"), ("Other", "Back")] {
        let ramp = sawtooth("Ramp", 4.0);
        run(&mut engine, name, ramp, group, Attribute::Intensity, start);
    }
    faders(&mut engine, &["Wave"]);
    (engine, start)
}

#[track_caller]
fn assert_percent(engine: &Engine, at: Instant, channel: usize, expected: f32) {
    let actual = percent(engine, at, channel);
    assert!(
        (actual - expected).abs() < 2.0,
        "channel {channel}: {actual} % instead of {expected} %"
    );
}

// @req FR-916
#[test]
fn a_speed_fader_changes_the_speed_of_its_instances_without_a_restart() {
    let (mut engine, start) = two_ramps();
    play(&mut engine, start, 0.0, 1.0);
    assert_percent(&engine, start + secs(1.0), 1, 25.0);

    engine.set_control_level("Tempo", 100.0);
    assert_percent(&engine, start + secs(1.0), 1, 25.0);
    play(&mut engine, start, 1.0, 2.0);
    assert_percent(&engine, start + secs(2.0), 1, 75.0);
    assert_percent(&engine, start + secs(2.0), 2, 50.0);

    engine.set_control_level("Tempo", 0.0);
    play(&mut engine, start, 2.0, 3.0);
    assert_percent(&engine, start + secs(3.0), 1, 75.0);
    assert_percent(&engine, start + secs(3.0), 2, 75.0);
}

// @req FR-916, FR-820
#[test]
fn a_speed_fader_counts_on_top_of_the_speed_master() {
    let (mut engine, start) = two_ramps();
    engine.set_speed_master(200.0, start);
    engine.set_control_level("Tempo", 25.0);
    play(&mut engine, start, 0.0, 1.0);
    assert_percent(&engine, start + secs(1.0), 1, 25.0);
    assert_percent(&engine, start + secs(1.0), 2, 50.0);
}

// @req FR-916
#[test]
fn a_speed_fader_scales_the_built_in_tempo_input() {
    let (mut engine, ids) = dimmers(1);
    engine.save_group("Front", &ids).unwrap();
    let tempo = EffectInput {
        builtin: Some(BuiltIn::Tempo),
        ..input("Level", LaneType::Dmx8, 0.0)
    };
    let beat = definition("Beat", vec![tempo], Vec::new(), &["Level"]);
    let start = Instant::now();
    run(
        &mut engine,
        "Wave",
        beat,
        "Front",
        Attribute::Intensity,
        start,
    );
    faders(&mut engine, &["Wave"]);
    play(&mut engine, start, 0.0, 0.5);
    assert_eq!(dmx(&engine, start + secs(0.5), 1), 120);

    engine.set_control_level("Tempo", 25.0);
    play(&mut engine, start, 0.5, 1.0);
    assert_eq!(dmx(&engine, start + secs(1.0), 1), 60);
}

// @req FR-916
#[test]
fn a_size_knob_sets_the_share_with_which_an_intensity_counts() {
    let (mut engine, ids) = dimmers(2);
    engine.save_group("Front", &ids[..1]).unwrap();
    engine.save_group("Back", &ids[1..]).unwrap();
    let start = Instant::now();
    for (name, group) in [("Wave", "Front"), ("Other", "Back")] {
        let level = steady("Flat", 200.0);
        run(&mut engine, name, level, group, Attribute::Intensity, start);
    }
    faders(&mut engine, &["Wave"]);
    for (size, expected) in [(50.0, 100), (0.0, 0), (100.0, 200)] {
        engine.set_control_level("Amount", size);
        engine.tick(start + FRAME);
        assert_eq!(dmx(&engine, start + FRAME, 1), expected, "size {size}");
        assert_eq!(dmx(&engine, start + FRAME, 2), 200, "not a target");
    }
}

// @req FR-916
#[test]
fn the_values_underneath_show_through_a_smaller_size() {
    let (mut engine, ids) = pars(1);
    engine.save_group("Front", &ids).unwrap();
    let start = Instant::now();
    let under = steady("Under", 100.0);
    run(&mut engine, "Below", under, "Front", Attribute::Red, start);
    let over = steady("Over", 200.0);
    run(&mut engine, "Wave", over, "Front", Attribute::Red, start);
    faders(&mut engine, &["Wave"]);
    for (size, expected) in [(50.0, 150), (0.0, 100), (100.0, 200)] {
        engine.set_control_level("Amount", size);
        engine.tick(start + FRAME);
        assert_eq!(dmx(&engine, start + FRAME, 2), expected, "size {size}");
    }
}

// @req FR-916
#[test]
fn speed_and_size_end_with_the_run_and_with_a_loaded_project() {
    let (mut engine, start) = two_ramps();
    engine.set_control_level("Amount", 50.0);
    engine.set_control_level("Tempo", 0.0);
    engine.stop_effect("Wave").unwrap();
    engine.start_effect("Wave", start).unwrap();
    play(&mut engine, start, 0.0, 1.0);
    assert_percent(&engine, start + secs(1.0), 1, 25.0);

    engine.set_control_level("Amount", 50.0);
    engine.set_control_level("Tempo", 0.0);
    let project = Project {
        name: "Show".into(),
        fixture_types: engine.fixture_types().to_vec(),
        fixtures: engine.fixtures().to_vec(),
        groups: engine.groups().to_vec(),
        effects: engine.effects().clone(),
        ..Project::default()
    };
    engine
        .load_project(&project, start + secs(1.0), Duration::ZERO)
        .unwrap();
    engine.start_effect("Wave", start + secs(1.0)).unwrap();
    play(&mut engine, start, 1.0, 2.0);
    assert_percent(&engine, start + secs(2.0), 1, 25.0);
}

// @req FR-916
#[test]
fn a_fader_with_another_behaviour_leaves_the_instances_alone() {
    let (mut engine, start) = two_ramps();
    engine.set_control_level("Unknown", 0.0);
    play(&mut engine, start, 0.0, 1.0);
    assert_percent(&engine, start + secs(1.0), 1, 25.0);
}
