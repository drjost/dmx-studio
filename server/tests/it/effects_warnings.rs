// Warnings about flashing effects (US-606) and damaged effect definitions
// that are refused one by one (US-607).

use crate::common;

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use common::effects::*;
use common::{fixture_type, temp_path};
use dmx_studio::effects::preview::Preview;
use dmx_studio::effects::{EffectDefinition, EffectInstance, EffectTarget, LaneType, StepKind};
use dmx_studio::engine::{Attribute, Engine};
use dmx_studio::projects::{Project, to_file};
use dmx_studio::store::ProjectStore;

/// An output "Value" that follows `text`, from 0 to 1.
fn scripted(name: &str, text: &str) -> EffectDefinition {
    let mut d = EffectDefinition::new(name);
    d.steps.push(step(
        1,
        StepKind::Script,
        &[],
        &[formula(change("Value"), text)],
    ));
    d
}

/// Switches between `low` and `high` (of 1) `rate` times per second.
fn square(rate: u32, low: f32, high: f32) -> EffectDefinition {
    let text = format!(
        "if((t * {rate}) % 1 < 0.5, {}, {})",
        high * 255.0,
        low * 255.0
    );
    scripted("Strobe", &text)
}

fn rig(definition: EffectDefinition, attribute: Attribute) -> (Engine, Instant) {
    let mut engine = Engine::new();
    let par = fixture_type(
        "Par",
        &[Attribute::Intensity, Attribute::Red, Attribute::Pan],
    );
    let id = engine.add_fixture("A", &par, "Standard", 1, 1).unwrap();
    engine.save_group("Front", &[id]).unwrap();
    let name = definition.name.clone();
    engine.set_effect_definition(definition).unwrap();
    engine
        .set_effect_instance(EffectInstance {
            name: "Beat".into(),
            definition: name,
            group: "Front".into(),
            outputs: [("Value".into(), EffectTarget::Attribute { attribute })].into(),
            ..EffectInstance::default()
        })
        .unwrap();
    let start = Instant::now();
    engine.start_effect("Beat", start).unwrap();
    (engine, start)
}

/// Sends frames every 25 ms from `from` to `to` milliseconds; tells whether
/// the engine reported a change on the way.
fn frames(engine: &mut Engine, start: Instant, from: u64, to: u64) -> bool {
    let mut changed = false;
    for ms in (from..=to).step_by(25) {
        let now = start + Duration::from_millis(ms);
        changed |= engine.tick(now);
        engine.frame_at(now);
    }
    changed
}

fn warned(definition: EffectDefinition, attribute: Attribute) -> Vec<String> {
    let (mut engine, start) = rig(definition, attribute);
    frames(&mut engine, start, 0, 3000);
    engine.flashing_effects()
}

// @req US-606, FR-838
#[test]
fn an_instance_that_switches_intensity_or_colour_fast_is_warned_about() {
    assert_eq!(warned(square(4, 0.0, 1.0), Attribute::Intensity), ["Beat"]);
    assert_eq!(warned(square(8, 0.0, 1.0), Attribute::Red), ["Beat"]);
}

// @req US-606, FR-838
#[test]
fn three_per_second_small_swings_and_movement_are_not_warned_about() {
    let none: [&str; 0] = [];
    assert_eq!(warned(square(3, 0.0, 1.0), Attribute::Intensity), none);
    assert_eq!(warned(square(10, 0.4, 0.6), Attribute::Intensity), none);
    assert_eq!(warned(square(4, 0.0, 1.0), Attribute::Pan), none);
}

// @req US-606, FR-838
#[test]
fn the_warning_is_reported_as_a_change_and_goes_when_the_instance_stops() {
    let (mut engine, start) = rig(square(4, 0.0, 1.0), Attribute::Intensity);
    assert!(frames(&mut engine, start, 0, 2000));
    assert_eq!(engine.flashing_effects(), ["Beat"]);
    engine.stop_effect("Beat").unwrap();
    frames(&mut engine, start, 2025, 2100);
    assert!(engine.flashing_effects().is_empty());
}

// @req US-606, FR-838
#[test]
fn the_warning_goes_when_the_instance_slows_down() {
    let (mut engine, start) = rig(square(4, 0.0, 1.0), Attribute::Intensity);
    frames(&mut engine, start, 0, 2000);
    engine.set_effect_definition(square(2, 0.0, 1.0)).unwrap();
    frames(&mut engine, start, 2025, 5000);
    assert!(engine.flashing_effects().is_empty());
}

fn previewed(definition: &EffectDefinition) -> bool {
    let mut preview = Preview::default();
    (0..60).fold(false, |_, _| {
        preview
            .report(definition, &[], 120.0, &BTreeMap::new(), 0.05)
            .unwrap()
            .flashing
    })
}

// @req US-606, FR-838
#[test]
fn a_test_preview_that_switches_fast_is_warned_about() {
    assert!(previewed(&square(4, 0.0, 1.0)));
    assert!(!previewed(&square(3, 0.0, 1.0)));
    let mut moving = square(4, 0.0, 1.0);
    moving.outputs[0].name = "Pan".into();
    assert!(!previewed(&moving));
}

fn damaged() -> Vec<EffectDefinition> {
    let mut long = EffectDefinition::new("Long");
    long.steps = (0..17)
        .map(|i| step(i, StepKind::Value, &[], &[add(&format!("L{i}"))]))
        .collect();
    let mut wide = EffectDefinition::new("Wide");
    wide.inputs = (0..25)
        .map(|i| input(&format!("I{i}"), LaneType::Dmx8, 0.0))
        .collect();
    wide.outputs.clear();
    let looped = definition(
        "Looped",
        Vec::new(),
        vec![
            step(1, StepKind::Wave, &[], &[add("A")]),
            step(2, StepKind::Value, &[], &[add("B")]),
        ],
        &["A"],
    );
    let mut looped = looped;
    looped.steps[0] = read(looped.steps[0].clone(), "phase", "B");
    vec![long, wide, looped]
}

fn load(engine: &mut Engine, definitions: Vec<EffectDefinition>) {
    let mut project = Project {
        name: "Show".into(),
        ..Project::default()
    };
    project.effects.definitions = definitions;
    engine
        .load_project(&project, Instant::now(), Duration::ZERO)
        .unwrap();
}

// @req US-607, NFR-072
#[test]
fn each_damaged_definition_of_a_project_is_refused_by_name_and_the_rest_loads() {
    let mut definitions = damaged();
    definitions.push(EffectDefinition::new("Good"));
    let mut engine = Engine::new();
    load(&mut engine, definitions);
    let loaded: Vec<_> = engine
        .effects()
        .definitions
        .iter()
        .map(|d| &d.name)
        .collect();
    assert_eq!(loaded, ["Good"]);
    let refused = engine.refused_effects();
    assert_eq!(refused.len(), 3);
    for (message, name) in refused.iter().zip(["Long", "Wide", "Looped"]) {
        assert!(message.contains(&format!("'{name}'")), "{message}");
    }
    load(&mut engine, vec![EffectDefinition::new("Good")]);
    assert!(engine.refused_effects().is_empty());
}

// @req US-607, NFR-072
#[test]
fn a_save_after_a_refused_load_no_longer_holds_the_refused_definitions() {
    let mut definitions = damaged();
    definitions.push(EffectDefinition::new("Good"));
    let mut engine = Engine::new();
    load(&mut engine, definitions);
    assert_eq!(engine.refused_effects().len(), 3);
    let saved = Project {
        name: "Show".into(),
        effects: engine.effects().clone(),
        ..Project::default()
    };
    let file = String::from_utf8(to_file(&saved).unwrap()).unwrap();
    assert!(file.contains("\"Good\""));
    for name in ["Long", "Wide", "Looped"] {
        assert!(!file.contains(&format!("\"{name}\"")), "{name}");
    }
}

// @req US-607, NFR-072, NFR-027
#[test]
fn a_huge_damaged_definition_is_refused_without_holding_up_the_output() {
    let mut steps = EffectDefinition::new("Steps");
    steps.steps = (0..20_000)
        .map(|i| step(i, StepKind::Value, &[], &[add(&format!("L{i}"))]))
        .collect();
    let mut outputs = EffectDefinition::new("Outputs");
    outputs.outputs = (0..20_000).map(|i| publish(&format!("O{i}"))).collect();
    let mut engine = Engine::new();
    let start = Instant::now();
    load(&mut engine, vec![steps, outputs]);
    // Generous for a debug build on a busy machine; comparing every step or
    // output with every other one takes many times longer.
    assert!(
        start.elapsed() < Duration::from_millis(1000),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(engine.refused_effects().len(), 2);
}

// @req US-607, NFR-072
#[test]
fn a_damaged_library_definition_is_refused_by_name_and_the_others_copy() {
    let mut store = ProjectStore::open(&temp_path("effects-damaged").with_extension("db")).unwrap();
    for definition in damaged() {
        store.save_effect(&definition).unwrap();
    }
    store.save_effect(&EffectDefinition::new("Good")).unwrap();
    for name in ["Long", "Wide", "Looped"] {
        let error = store.library_effect(name).unwrap_err().to_string();
        assert!(error.contains(&format!("'{name}'")), "{error}");
    }
    assert!(store.library_effect("Good").is_ok());
}
