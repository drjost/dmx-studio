//! Importers of fixture files (architecture: building block `library`).

use std::fmt;

use crate::engine::FixtureType;

/// Why a fixture file was not imported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    pub file: String,
    pub reason: String,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.file, self.reason)
    }
}

/// Reads the fixture file `file` with the content `bytes`.
pub fn read(file: &str, _bytes: &[u8]) -> Result<FixtureType, Refused> {
    Err(Refused {
        file: file.into(),
        reason: "not yet".into(),
    })
}
