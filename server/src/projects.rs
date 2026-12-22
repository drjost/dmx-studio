//! Project files and the project folder (architecture: building block
//! `projects`, ADR-0035, ADR-0036, ADR-0037).
//!
//! A project travels as one versioned JSON file. The file has its own types
//! per format version; this module maps them to and from [`Project`], the
//! show model the server works with.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::engine::{Fixture, FixtureType, Scene, SceneValue};
use crate::output::RouteSetting;

/// Value of the `format` field of every project file.
pub const FORMAT: &str = "dmx-studio-project";

/// The format version this server writes and the newest it reads.
pub const FORMAT_VERSION: u32 = 1;

/// Largest project file the server accepts (NFR-011).
pub const MAX_FILE_BYTES: usize = 50 * 1024 * 1024;

/// End of the name of every project file.
pub const FILE_SUFFIX: &str = ".dmxstudio.json";

/// Time a project switch takes until the operator sets another (Q-108).
pub const DEFAULT_SWITCH_FADE: Duration = Duration::from_secs(3);

/// Everything of one show that a project file carries.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Project {
    pub name: String,
    /// The project's own copies of the fixture types it uses (Q-103).
    pub fixture_types: Vec<FixtureType>,
    pub fixtures: Vec<Fixture>,
    pub scenes: Vec<Scene>,
    /// Output assignment per universe.
    pub outputs: BTreeMap<u16, RouteSetting>,
    /// The levels that were set when the project was last active.
    pub levels: Vec<SceneValue>,
}

/// Which output assignments an imported project uses (FR-154).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Outputs {
    /// Those of the project file.
    FromFile,
    /// Those of the active project.
    FromActive,
}

/// What an import does when a project of the same name exists (FR-155).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum OnClash {
    Replace,
    /// Adds the import under a new name, such as "Gala (2)".
    Copy,
}

/// Why a project or project file was refused.
#[derive(Clone, Debug, PartialEq)]
pub enum ProjectError {
    /// The file is larger than [`MAX_FILE_BYTES`].
    TooLarge {
        bytes: usize,
    },
    /// The file was written by a newer dmx-studio.
    NewerVersion {
        file: u32,
        server: u32,
    },
    /// The file is damaged, incomplete or not a project file.
    Unreadable {
        file: Option<String>,
        reason: String,
    },
    /// A project of this name exists and no choice was made (FR-155).
    NameExists {
        name: String,
    },
    /// The active project cannot be deleted (FR-162).
    Active {
        name: String,
    },
    /// No project or fixture type of this name.
    Unknown {
        name: String,
    },
    Io(String),
    NotImplemented,
}

impl std::fmt::Display for ProjectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProjectError::NotImplemented => f.write_str("not implemented yet"),
            other => write!(f, "{other:?}"),
        }
    }
}

impl std::error::Error for ProjectError {}

/// Writes `project` as a project file of the current format version.
// @req FR-150
pub fn to_file(_project: &Project) -> Result<Vec<u8>, ProjectError> {
    Err(ProjectError::NotImplemented)
}

/// Reads a project file of this or an older format version.
// @req FR-153, FR-156, FR-157, FR-158, NFR-011
pub fn from_file(_bytes: &[u8]) -> Result<Project, ProjectError> {
    Err(ProjectError::NotImplemented)
}

/// A file in the project folder.
#[derive(Clone, Debug, PartialEq)]
pub struct FileEntry {
    pub file_name: String,
    pub modified: SystemTime,
}

/// The folder where project files are dropped and uploads are kept.
#[derive(Clone, Debug)]
pub struct Folder {
    root: PathBuf,
}

impl Folder {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The project files in the folder at this moment.
    // @req FR-152
    pub fn list(&self) -> io::Result<Vec<FileEntry>> {
        Ok(Vec::new())
    }

    /// Checks an uploaded project file and stores it under a name built from
    /// its project name, inside the folder.
    // @req FR-151, NFR-026
    pub fn store_upload(&self, _bytes: &[u8]) -> Result<FileEntry, ProjectError> {
        Err(ProjectError::NotImplemented)
    }

    /// Reads the project file `file_name` of the folder.
    // @req FR-153, FR-158
    pub fn read(&self, _file_name: &str) -> Result<Project, ProjectError> {
        Err(ProjectError::NotImplemented)
    }
}

/// Which of two copies of a project was changed last (FR-163).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Newer {
    Stored,
    File,
    Same,
}

/// One line of the project list.
#[derive(Clone, Debug, PartialEq)]
pub struct ListEntry {
    pub name: String,
    /// When the project of the server was changed last, if there is one.
    pub stored: Option<SystemTime>,
    /// The project file of the same name in the folder, if there is one.
    pub file: Option<String>,
    /// Set when both exist.
    pub newer: Option<Newer>,
}

/// The project list: the projects of the server and the files of the folder.
// @req FR-152, FR-163
pub fn listing(_stored: &[(String, SystemTime)], _files: &[FileEntry]) -> Vec<ListEntry> {
    Vec::new()
}

/// One line of the project list, as devices show it.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct ProjectRow {
    pub name: String,
    /// Whether the server keeps a project of this name.
    pub stored: bool,
    /// The project file of the same name in the folder.
    pub file: Option<String>,
    /// Set when both exist.
    pub newer: Option<Newer>,
}
