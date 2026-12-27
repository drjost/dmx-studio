//! Which library file a build embeds (ADR-0138, Q-659). `build.rs` uses it, and
//! the tests of US-710.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The file the variable `DMX_STUDIO_LIBRARY` names, else the committed library
/// of the server folder `server`. A relative path counts from that folder.
// @req FR-1313
pub fn library_file(variable: Option<OsString>, server: &Path) -> PathBuf {
    match variable {
        Some(file) if !file.is_empty() => server.join(file),
        _ => server.join("library/builtin.json.gz"),
    }
}
