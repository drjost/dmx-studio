//! Fixture descriptions (architecture: building block `library`).

use crate::engine::Attribute::{Blue, Green, Intensity, Red, White};
use crate::engine::{Attribute, FixtureKey, FixtureType, Mode, Source};
use std::io::Read;
use std::path::Path;
use std::sync::OnceLock;

use flate2::read::GzDecoder;
use serde::Serialize;
use ts_rs::TS;

use crate::engine::CHANNELS;

fn generic_type(name: &str, channels: &[Attribute]) -> FixtureType {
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

/// The built-in fixture library, compressed (ADR-0046): the committed
/// `library/builtin.json.gz` with dmx-studio's own types only, or in a local
/// build the file that `DMX_STUDIO_LIBRARY` names, chosen by `build.rs`
/// (ADR-0138).
// @req FR-1310, FR-1311, FR-1313, NFR-031
pub const BUILTIN_LIBRARY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/builtin.json.gz"));

/// The fixture types of [`BUILTIN_LIBRARY`], unpacked once.
fn unpacked() -> &'static [FixtureType] {
    static TYPES: OnceLock<Vec<FixtureType>> = OnceLock::new();
    TYPES.get_or_init(|| match unpack(BUILTIN_LIBRARY) {
        Ok(types) => types,
        Err(error) => {
            eprintln!("the built-in fixture library is damaged: {error}");
            Vec::new()
        }
    })
}

/// The fixture types of a compressed library file.
// @req FR-1310
pub fn unpack(bytes: &[u8]) -> Result<Vec<FixtureType>, String> {
    let mut json = String::new();
    GzDecoder::new(bytes)
        .read_to_string(&mut json)
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&json).map_err(|e| e.to_string())
}

/// Name of the library file next to the program or in the data folder.
pub const LIBRARY_FILE: &str = "fixture-library.json.gz";

/// The fixture types of the library file in the folder of the program, else
/// in the data folder, with the line for the console. The error is the line
/// for a file that cannot be read; then no file adds types. Types that
/// [`check`] refuses, as a hand-edited file may hold, are left out and
/// counted on the line (FR-182).
// @req US-881, FR-1580, FR-1581
pub fn read_file(program: &Path, data: &Path) -> Result<(Vec<FixtureType>, String), String> {
    for folder in [program, data] {
        let file = folder.join(LIBRARY_FILE);
        let read = match std::fs::read(&file) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            read => read.map_err(|e| e.to_string()),
        };
        return match read.and_then(|bytes| unpack(&bytes)) {
            Ok(types) => {
                let read = types.len();
                let types: Vec<FixtureType> =
                    types.into_iter().filter(|t| check(t).is_ok()).collect();
                let skipped = match read - types.len() {
                    0 => String::new(),
                    n => format!(", {n} invalid left out"),
                };
                let line = format!(
                    "Fixture library: loaded {} ({} type{}{skipped})",
                    file.display(),
                    types.len(),
                    if types.len() == 1 { "" } else { "s" }
                );
                Ok((types, line))
            }
            Err(error) => Err(format!(
                "Fixture library: built-in only ({} cannot be read: {error})",
                file.display()
            )),
        };
    }
    Ok((
        Vec::new(),
        format!(
            "Fixture library: built-in only (no {LIBRARY_FILE} in {} or {})",
            program.display(),
            data.display()
        ),
    ))
}

/// The generic fixture types, which need no unpacking.
// @req FR-064
pub fn generic() -> Vec<FixtureType> {
    vec![
        generic_type("Generic dimmer", &[Intensity]),
        generic_type("Generic RGB", &[Red, Green, Blue]),
        generic_type("Generic RGBW", &[Red, Green, Blue, White]),
        generic_type("Generic RGB with dimmer", &[Intensity, Red, Green, Blue]),
    ]
}

/// The fixture types that are available without an import: the generic
/// ones, then those of the built-in fixture library.
// @req FR-064, FR-1310
pub fn builtin() -> Vec<FixtureType> {
    let mut types = generic();
    types.extend_from_slice(unpacked());
    types
}

/// Why a fixture type cannot be saved, if it cannot (FR-182).
// @req FR-182
pub fn check(fixture_type: &FixtureType) -> Result<(), String> {
    let name = &fixture_type.name;
    if name.trim().is_empty() {
        return Err("a fixture type needs a name".into());
    }
    if fixture_type.modes.is_empty() {
        return Err(format!("'{name}' needs at least one mode"));
    }
    for mode in &fixture_type.modes {
        let count = mode.channels.len();
        if count == 0 {
            return Err(format!(
                "the mode '{}' of '{name}' has no channels",
                mode.name
            ));
        }
        if count > CHANNELS {
            return Err(format!(
                "the mode '{}' of '{name}' has {count} channels, at most 512 fit a universe",
                mode.name
            ));
        }
        if !mode.details.is_empty() && mode.details.len() != count {
            return Err(format!(
                "the mode '{}' of '{name}' describes {} of its {count} channels",
                mode.name,
                mode.details.len()
            ));
        }
        for (index, detail) in mode.details.iter().enumerate() {
            if let Some(coarse) = detail.fine_of {
                let coarse = usize::from(coarse);
                let valid = coarse != index
                    && mode.channels.get(coarse) == Some(&mode.channels[index])
                    && mode
                        .details
                        .get(coarse)
                        .is_some_and(|d| d.fine_of.is_none());
                if !valid {
                    return Err(format!(
                        "channel {} of the mode '{}' is a fine channel without its coarse channel",
                        index + 1,
                        mode.name
                    ));
                }
            }
            for range in &detail.ranges {
                if range.low > range.high || range.high > 255 {
                    return Err(format!(
                        "the range '{}' of channel {} of the mode '{}' is not within 0 to 255",
                        range.name,
                        index + 1,
                        mode.name
                    ));
                }
            }
        }
    }
    Ok(())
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

/// Fixture types to search and browse, sorted by key (ADR-0045).
#[derive(Clone, Debug, Default)]
pub struct Library {
    types: Vec<FixtureType>,
    /// Manufacturer, name, version and manufacturer with name of each type
    /// in lower case, one line each, in the order of `types` (FR-301).
    texts: Vec<String>,
}

fn summary(fixture_type: &FixtureType) -> TypeSummary {
    TypeSummary {
        key: fixture_type.key(),
        source: fixture_type.source.clone(),
        modes: fixture_type
            .modes
            .iter()
            .map(|m| ModeSummary {
                name: m.name.clone(),
                channels: u16::try_from(m.channels.len()).unwrap_or(u16::MAX),
            })
            .collect(),
    }
}

impl Library {
    pub fn new(mut types: Vec<FixtureType>) -> Self {
        types.sort_by_cached_key(FixtureType::key);
        let texts = types
            .iter()
            .map(|t| {
                format!(
                    "{}\n{}\n{}\n{} {}",
                    t.manufacturer,
                    t.name,
                    t.version.as_deref().unwrap_or(""),
                    t.manufacturer,
                    t.name
                )
                .to_lowercase()
            })
            .collect();
        Self { types, texts }
    }

    pub fn types(&self) -> &[FixtureType] {
        &self.types
    }

    fn found<'a>(&self, mut matching: impl Iterator<Item = &'a FixtureType>) -> Found {
        let types = matching.by_ref().take(MAX_FOUND).map(summary).collect();
        Found {
            types,
            more: matching.next().is_some(),
        }
    }

    /// The fixture types whose manufacturer, name, version or manufacturer
    /// and name together contain `text`, ignoring case.
    // @req FR-171, FR-173, FR-301, NFR-030
    pub fn search(&self, text: &str) -> Found {
        let text = text.to_lowercase();
        self.found(
            self.types
                .iter()
                .zip(&self.texts)
                .filter(|(_, t)| t.split('\n').any(|field| field.contains(&text)))
                .map(|(t, _)| t),
        )
    }

    /// The manufacturers of the fixture types, in alphabetical order.
    // @req FR-172
    pub fn manufacturers(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .types
            .iter()
            .filter(|t| !t.manufacturer.is_empty())
            .map(|t| t.manufacturer.clone())
            .collect();
        names.dedup();
        names
    }

    /// The fixture types of `manufacturer` in alphabetical order.
    // @req FR-172, FR-173
    pub fn of_manufacturer(&self, manufacturer: &str) -> Found {
        self.found(self.types.iter().filter(|t| t.manufacturer == manufacturer))
    }

    /// The whole fixture type `key`, if the library has it.
    // @req FR-174
    pub fn open(&self, key: &FixtureKey) -> Option<&FixtureType> {
        self.types
            .binary_search_by(|t| t.key().cmp(key))
            .ok()
            .map(|i| &self.types[i])
    }
}
