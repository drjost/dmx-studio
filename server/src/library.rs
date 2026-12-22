//! Fixture descriptions (architecture: building block `library`).

use crate::engine::Attribute::{Blue, Green, Intensity, Red, White};
use crate::engine::{Attribute, FixtureType, Mode};

fn generic(name: &str, channels: &[Attribute]) -> FixtureType {
    let count = channels.len();
    FixtureType {
        name: name.to_string(),
        modes: vec![Mode {
            name: format!("{count} channel{}", if count == 1 { "" } else { "s" }),
            channels: channels.to_vec(),
            details: Vec::new(),
        }],
    }
}

/// The fixture types that are available without an import.
// @req FR-064
pub fn builtin() -> Vec<FixtureType> {
    vec![
        generic("Generic dimmer", &[Intensity]),
        generic("Generic RGB", &[Red, Green, Blue]),
        generic("Generic RGBW", &[Red, Green, Blue, White]),
        generic("Generic RGB with dimmer", &[Intensity, Red, Green, Blue]),
    ]
}
