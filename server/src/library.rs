//! Fixture descriptions (architecture: building block `library`).

use crate::engine::Attribute::{Blue, Green, Intensity, Red, White};
use crate::engine::{Attribute, FixtureKey, FixtureType, Mode, Source};
use serde::Serialize;
use ts_rs::TS;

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

/// Most fixture types in one answer to a search or a manufacturer
/// (ADR-0045).
pub const MAX_FOUND: usize = 200;

/// A mode as a list of found fixture types shows it.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct ModeSummary {
    pub name: String,
    /// Number of channels.
    pub channels: u16,
}

/// A fixture type as a list of found fixture types shows it.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct TypeSummary {
    pub key: FixtureKey,
    pub source: Source,
    pub modes: Vec<ModeSummary>,
}

/// The answer to a search or a manufacturer: at most [`MAX_FOUND`] fixture
/// types, sorted by key.
#[derive(Clone, Debug, Default, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Found {
    pub types: Vec<TypeSummary>,
    /// Whether more fixture types match than the answer lists.
    pub more: bool,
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
    pub fn search(&self, text: &str) -> Found {
        let _ = text;
        Found::default()
    }

    /// The manufacturers of the fixture types.
    pub fn manufacturers(&self) -> Vec<String> {
        Vec::new()
    }

    /// The fixture types of `manufacturer`.
    pub fn of_manufacturer(&self, manufacturer: &str) -> Found {
        let _ = manufacturer;
        Found::default()
    }

    /// The whole fixture type `key`, if the library has it.
    pub fn open(&self, key: &FixtureKey) -> Option<&FixtureType> {
        let _ = key;
        None
    }
}
