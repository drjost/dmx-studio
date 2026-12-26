// Definitions and instances in the project file (ADR-0113, US-511).

use crate::common;

use common::effects::*;
use common::fixture_type;
use dmx_studio::effects::{EffectDefinition, EffectInstance, StepKind};
use dmx_studio::engine::{Attribute, Engine};
use dmx_studio::projects::{Project, from_file, to_file};
use std::time::{Duration, Instant};

fn definition_with_formula() -> EffectDefinition {
    let mut d = EffectDefinition::new("Flash");
    d.steps.push(step(
        1,
        StepKind::Script,
        &[],
        &[formula(change("Value"), "if(beat % 1 < 0.5, 1, 0)")],
    ));
    d
}

// @req FR-814, FR-832, FR-800, FR-821
#[test]
fn a_project_file_keeps_the_definitions_and_instances() {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity]);
    let a = engine.add_fixture("A", &par, "Standard", 1, 1).unwrap();
    engine.save_group("Front", &[a]).unwrap();
    engine
        .set_effect_definition(definition_with_formula())
        .unwrap();
    let instance = EffectInstance {
        name: "Beat".into(),
        definition: "Flash".into(),
        targets: vec![group("Front")],
        channels: drives(&[("Value", Attribute::Intensity)]),
        ..EffectInstance::default()
    };
    engine.set_effect_instance(instance).unwrap();

    let project = Project {
        name: "Show".into(),
        fixtures: engine.fixtures().to_vec(),
        fixture_types: engine.fixture_types().to_vec(),
        groups: engine.groups().to_vec(),
        effects: engine.effects().clone(),
        ..Project::default()
    };
    let bytes = to_file(&project).unwrap();
    let read = from_file(&bytes).unwrap();
    assert_eq!(read.effects, project.effects);
    let empty = to_file(&Project::default()).unwrap();
    assert!(!String::from_utf8(empty).unwrap().contains("\"effects\""));

    let mut other = Engine::new();
    other
        .load_project(&read, Instant::now(), Duration::ZERO)
        .unwrap();
    assert_eq!(other.effects(), engine.effects());
    assert!(
        other.running_effects().is_empty(),
        "nothing runs after a load"
    );
}

// @req FR-822
#[test]
fn a_definition_beyond_a_limit_is_left_out_of_a_loaded_project() {
    let mut big = EffectDefinition::new("Big");
    big.steps = (0..17)
        .map(|i| step(i, StepKind::Value, &[], &[add(&format!("L{i}"))]))
        .collect();
    let mut project = Project {
        name: "Show".into(),
        ..Project::default()
    };
    project.effects.definitions = vec![big, EffectDefinition::new("Small")];
    let mut engine = Engine::new();
    engine
        .load_project(&project, Instant::now(), Duration::ZERO)
        .unwrap();
    assert_eq!(engine.effects().definitions.len(), 1);
    assert_eq!(engine.effects().definitions[0].name, "Small");
}

// @req FR-811, FR-821
#[test]
fn a_project_file_keeps_that_the_lanes_of_a_definition_are_collapsed() {
    let mut engine = Engine::new();
    let mut definition = definition_with_formula();
    definition.collapsed = true;
    engine.set_effect_definition(definition).unwrap();
    engine.rename_effect_definition("Flash", "Strobe").unwrap();
    let project = Project {
        name: "Show".into(),
        effects: engine.effects().clone(),
        ..Project::default()
    };
    let read = from_file(&to_file(&project).unwrap()).unwrap();
    assert!(read.effects.definitions[0].collapsed);
    assert_eq!(read.effects.definitions[0].name, "Strobe");
}
