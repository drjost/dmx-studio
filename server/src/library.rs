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
            ..Default::default()
        }],
        ..Default::default()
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

/// Fixture types to search and browse.
#[derive(Clone, Debug, Default)]
pub struct Library {
    types: Vec<FixtureType>,
}

impl Library {
    pub fn new(types: Vec<FixtureType>) -> Self {
        Self { types }
    }

    pub fn types(&self) -> &[FixtureType] {
        &self.types
    }

    /// The fixture types whose manufacturer, name or version contains `text`.
    pub fn search(&self, text: &str) -> Vec<&FixtureType> {
        let _ = text;
        Vec::new()
    }

    /// The manufacturers of the fixture types.
    pub fn manufacturers(&self) -> Vec<String> {
        Vec::new()
    }

    /// The fixture types of `manufacturer`.
    pub fn of_manufacturer(&self, manufacturer: &str) -> Vec<&FixtureType> {
        let _ = manufacturer;
        Vec::new()
    }
}
