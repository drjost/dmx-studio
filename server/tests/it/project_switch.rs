// Switching the engine to another project (US-073).

use crate::common;

use std::collections::BTreeMap;

use std::time::{Duration, Instant};

use common::fixture_type;
use dmx_studio::engine::{
    Attribute, Engine, Fixture, FixtureId, Percent, Scene, SceneTiming, SceneValue,
};
use dmx_studio::projects::Project;

/// "Rehearsal": one fixture of its own type at universe 1, address 1, last
/// at full intensity, and the scene "Warm".
fn rehearsal() -> Project {
    let lamp = fixture_type("Rehearsal lamp", &[Attribute::Intensity]);
    Project {
        name: "Rehearsal".into(),
        fixtures: vec![Fixture {
            id: FixtureId(1),
            name: "Lamp".into(),
            type_name: lamp.name.clone(),
            mode: "Standard".into(),
            universe: 1,
            address: 1,
            channels: vec![Attribute::Intensity],
            invert_pan: false,
            invert_tilt: false,
            swap: false,
        }],
        fixture_types: vec![lamp],
        scenes: vec![Scene {
            name: "Warm".into(),
            fade_ms: 0,
            values: Vec::new(),
            colours: Vec::new(),
            clips: BTreeMap::new(),
            timing: SceneTiming::default(),
            ..Scene::default()
        }],
        levels: vec![SceneValue {
            fixture: FixtureId(1),
            attribute: Attribute::Intensity,
            level: 100.0,
        }],
        ..Project::default()
    }
}

/// An engine whose dimmer at universe 1, address 1 is dark.
fn dark_engine() -> Engine {
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    let id = engine.add_fixture("D", &dimmer, "Standard", 1, 1).unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(0.0));
    engine
}

// @req US-073, FR-160
#[test]
fn a_switch_fades_to_the_last_state_of_the_other_project() {
    let mut engine = dark_engine();
    let start = Instant::now();

    engine
        .load_project(&rehearsal(), start, Duration::from_secs(3))
        .expect("switch");

    let halfway = engine
        .frame_at(start + Duration::from_millis(1500))
        .universe(1)[0];
    assert!((126..=129).contains(&halfway), "halfway: {halfway}");
    assert_eq!(
        engine.frame_at(start + Duration::from_secs(3)).universe(1)[0],
        255
    );
}

// @req US-073, FR-160, FR-165
#[test]
fn a_switch_with_a_fade_of_zero_outputs_the_other_project_at_once() {
    let mut engine = dark_engine();
    let start = Instant::now();

    engine
        .load_project(&rehearsal(), start, Duration::ZERO)
        .expect("switch");

    assert_eq!(engine.frame_at(start).universe(1)[0], 255);
}

// @req US-073, FR-160
#[test]
fn after_a_switch_the_engine_holds_the_show_of_the_other_project() {
    let mut engine = dark_engine();

    engine
        .load_project(&rehearsal(), Instant::now(), Duration::ZERO)
        .expect("switch");

    let fixtures: Vec<_> = engine.fixtures().iter().map(|f| f.name.as_str()).collect();
    assert_eq!(fixtures, vec!["Lamp"]);
    let scenes: Vec<_> = engine.scenes().iter().map(|s| s.name.as_str()).collect();
    // Every show has a Default scene (FR-1126).
    assert_eq!(scenes, vec!["Default", "Warm"]);
    assert_eq!(engine.project_name(), Some("Rehearsal"));
}

// @req US-073, FR-160
#[test]
fn after_a_switch_the_fallback_look_is_that_of_the_other_project() {
    let mut engine = dark_engine();
    let project = Project {
        fallback: Some("Warm".into()),
        ..rehearsal()
    };

    engine
        .load_project(&project, Instant::now(), Duration::ZERO)
        .expect("switch");

    assert_eq!(engine.fallback(), Some("Warm"));
}
