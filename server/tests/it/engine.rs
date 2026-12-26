// Fixtures in the show and the channel values they produce (US-001).

use crate::common;

use common::fixture_type;
use dmx_studio::engine::{Attribute, Engine, Percent};

// @req FR-001
#[test]
fn an_added_fixture_is_part_of_the_show() {
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);

    let id = engine
        .add_fixture("Front left", &dimmer, "Standard", 1, 10)
        .expect("fixture added");

    let fixtures = engine.fixtures();
    assert_eq!(fixtures.len(), 1);
    let fixture = &fixtures[0];
    assert_eq!(fixture.id, id);
    assert_eq!(fixture.name, "Front left");
    assert_eq!(fixture.type_name, "Generic dimmer");
    assert_eq!(fixture.mode, "Standard");
    assert_eq!(fixture.universe, 1);
    assert_eq!(fixture.address, 10);
}

// @req FR-001
#[test]
fn fixtures_keep_the_order_in_which_they_were_added() {
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);

    let first = engine.add_fixture("A", &dimmer, "Standard", 1, 1).unwrap();
    let second = engine.add_fixture("B", &dimmer, "Standard", 2, 1).unwrap();

    let ids: Vec<_> = engine.fixtures().iter().map(|f| f.id).collect();
    assert_eq!(ids, vec![first, second]);
    assert_ne!(first, second);
}

// @req US-001, FR-004
#[test]
fn full_intensity_on_a_fixture_at_address_10_sets_channel_10_to_255() {
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    let id = engine
        .add_fixture("Front left", &dimmer, "Standard", 1, 10)
        .unwrap();

    engine.set(&[id], Attribute::Intensity, Percent(100.0));

    let universe = engine.frame().universe(1);
    assert_eq!(universe[9], 255, "channel 10");
    assert!(
        universe.iter().enumerate().all(|(i, &v)| i == 9 || v == 0),
        "all other channels stay at 0"
    );
}

// @req US-001, FR-004
#[test]
fn an_attribute_changes_only_the_selected_fixtures_that_have_it() {
    let mut engine = Engine::new();
    let spot = fixture_type("Spot", &[Attribute::Intensity, Attribute::Zoom]);
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    let with_zoom = engine.add_fixture("Spot", &spot, "Standard", 1, 1).unwrap();
    let without_zoom = engine
        .add_fixture("Dimmer", &dimmer, "Standard", 1, 10)
        .unwrap();
    let before = engine.frame().universe(1);

    engine.set(&[with_zoom, without_zoom], Attribute::Zoom, Percent(50.0));

    let after = engine.frame().universe(1);
    assert!(
        (127..=128).contains(&after[1]),
        "zoom channel of the spot is at 50 %, got {}",
        after[1]
    );
    for channel in (0..after.len()).filter(|&i| i != 1) {
        assert_eq!(
            after[channel],
            before[channel],
            "channel {} must not change",
            channel + 1
        );
    }
}

// @req FR-004
#[test]
fn unselected_fixtures_keep_their_values() {
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    let selected = engine.add_fixture("A", &dimmer, "Standard", 1, 1).unwrap();
    engine.add_fixture("B", &dimmer, "Standard", 1, 2).unwrap();

    engine.set(&[selected], Attribute::Intensity, Percent(100.0));

    let universe = engine.frame().universe(1);
    assert_eq!(universe[0], 255);
    assert_eq!(universe[1], 0);
}

// @req FR-004
#[test]
fn a_frame_lists_the_universes_that_carry_fixtures() {
    let mut engine = Engine::new();
    let dimmer = fixture_type("Generic dimmer", &[Attribute::Intensity]);
    engine.add_fixture("A", &dimmer, "Standard", 3, 1).unwrap();
    engine.add_fixture("B", &dimmer, "Standard", 1, 1).unwrap();

    assert_eq!(engine.frame().universes(), vec![1, 3]);
    assert_eq!(engine.frame().universe(2), [0u8; 512]);
}
