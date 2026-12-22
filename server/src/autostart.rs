//! Starting the server with the computer, without a login (US-019).

use std::path::{Path, PathBuf};

/// The operating systems the server runs on (NFR-007).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Linux,
    MacOs,
    Windows,
}

/// A file that makes the operating system start the server when it starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceFile {
    /// Where the file is installed, or from where it is registered.
    pub path: PathBuf,
    pub contents: String,
}

/// The service file that starts `program` with the show file `show_file`.
pub fn service_file(system: System, program: &Path, show_file: &Path) -> ServiceFile {
    let _ = (system, program, show_file);
    ServiceFile {
        path: PathBuf::new(),
        contents: String::new(),
    }
}
