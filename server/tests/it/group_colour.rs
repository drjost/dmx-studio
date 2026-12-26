// The name of the automatic group channel Colour (FR-725).

use crate::common;

use common::fixture_type;
use dmx_studio::engine::{Attribute, Engine};

// @req FR-725
#[test]
fn no_own_group_channel_takes_the_name_of_the_colour() {
    let mut engine = Engine::new();
    let rgb = fixture_type("Par", &[Attribute::Red, Attribute::Green, Attribute::Blue]);
    let dim = fixture_type("Dim", &[Attribute::Intensity]);
    let a = engine.add_fixture("A", &rgb, "Standard", 1, 1).unwrap();
    let b = engine.add_fixture("B", &dim, "Standard", 1, 10).unwrap();
    engine.save_group("Colour", &[a]).unwrap();
    engine.save_group("Mixed", &[b]).unwrap();
    assert!(engine.create_group_channel("Colour", "Colour").is_err());
    assert!(engine.create_group_channel("Colour", "Warm").is_ok());
    assert!(
        engine
            .rename_group_channel("Colour", "Warm", "Colour")
            .is_err()
    );
    assert!(engine.create_group_channel("Mixed", "Colour").is_ok());
}
