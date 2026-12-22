// Built-in fixture types (US-001).

use dmx_studio::engine::Attribute::{Blue, Green, Intensity, Red, White};
use dmx_studio::library;

// @req US-001, FR-064
#[test]
fn the_library_contains_the_four_generic_types_with_their_channel_order() {
    let types = library::builtin();

    let channels = |name: &str| {
        let fixture_type = types
            .iter()
            .find(|t| t.name == name)
            .unwrap_or_else(|| panic!("{name} is built in"));
        assert_eq!(fixture_type.modes.len(), 1, "{name} has one mode");
        fixture_type.modes[0].channels.clone()
    };
    assert_eq!(channels("Generic dimmer"), vec![Intensity]);
    assert_eq!(channels("Generic RGB"), vec![Red, Green, Blue]);
    assert_eq!(channels("Generic RGBW"), vec![Red, Green, Blue, White]);
    assert_eq!(
        channels("Generic RGB with dimmer"),
        vec![Intensity, Red, Green, Blue]
    );
}
