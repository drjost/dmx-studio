// A fader that fades a scene (US-051).

use crate::common;

use std::time::{Duration, Instant};

use common::fixture_type;
use dmx_studio::engine::{Attribute, Engine, FixtureId, Percent};

/// Two front fixtures with intensity and red at addresses 1 and 3; the scene
/// "Warm wash" stores them at 80 % intensity and 30 % red, then the
/// programmer is cleared so that only the fader brings the scene.
fn warm_wash() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity, Attribute::Red]);
    let ids: Vec<FixtureId> = (0..2u16)
        .map(|i| {
            engine
                .add_fixture(&format!("Front {}", i + 1), &par, "Standard", 1, 1 + i * 2)
                .unwrap()
        })
        .collect();
    engine.set(&ids, Attribute::Intensity, Percent(80.0));
    engine.set(&ids, Attribute::Red, Percent(30.0));
    engine
        .save_scene("Warm wash", &ids, Duration::ZERO)
        .unwrap();
    engine.set(&ids, Attribute::Intensity, Percent(0.0));
    engine.set(&ids, Attribute::Red, Percent(0.0));
    (engine, ids)
}

fn channel(engine: &Engine, channel: usize) -> u8 {
    engine.frame_at(Instant::now()).universe(1)[channel - 1]
}

// @req US-051, FR-130
#[test]
fn a_scene_fader_at_half_outputs_half_the_stored_intensity() {
    let (mut engine, _) = warm_wash();

    engine.set_scene_fader("Warm wash", Percent(50.0)).unwrap();

    assert_eq!(channel(&engine, 1), Percent(40.0).to_dmx());
    assert_eq!(channel(&engine, 3), Percent(40.0).to_dmx());
}

// @req US-051, FR-130
#[test]
fn a_scene_fader_outputs_the_other_attributes_at_their_stored_values() {
    let (mut engine, _) = warm_wash();

    engine.set_scene_fader("Warm wash", Percent(50.0)).unwrap();

    assert_eq!(channel(&engine, 2), Percent(30.0).to_dmx(), "red as stored");
    assert_eq!(channel(&engine, 4), Percent(30.0).to_dmx(), "red as stored");
}

// @req US-051, FR-130
#[test]
fn a_scene_fader_at_zero_adds_nothing_to_the_output() {
    let (mut engine, _) = warm_wash();
    engine.set_scene_fader("Warm wash", Percent(50.0)).unwrap();

    engine.set_scene_fader("Warm wash", Percent(0.0)).unwrap();

    assert_eq!(channel(&engine, 1), 0);
    assert_eq!(channel(&engine, 2), 0);
}

// @req US-051, FR-130
#[test]
fn a_fader_of_a_deleted_scene_changes_nothing_and_names_the_scene() {
    let (mut engine, _) = warm_wash();
    engine.delete_scene("Warm wash").unwrap();

    let error = engine
        .set_scene_fader("Warm wash", Percent(50.0))
        .unwrap_err();

    assert!(
        error.0.contains("Warm wash"),
        "message names the scene: {error}"
    );
    assert_eq!(channel(&engine, 1), 0);
}
