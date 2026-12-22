//! Saves and restores the show (architecture: building block `store`,
//! ADR-0013).

use std::io;
use std::path::Path;
use std::sync::Arc;

use tokio::sync::watch;

use crate::engine::{Scene, State};

/// What a show file holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Saved {
    pub scenes: Vec<Scene>,
}

/// Watches the published state and commits its changes to the show file.
#[derive(Debug)]
pub struct Saver;

impl Saver {
    /// Starts saving every change of `state` to the show file at `path`.
    pub fn start(_path: &Path, _state: watch::Receiver<Arc<State>>) -> io::Result<Saver> {
        Err(io::Error::other("not implemented yet"))
    }
}

impl Drop for Saver {
    /// Commits the last changes and stops saving.
    fn drop(&mut self) {}
}

/// Reads the show file at `path`.
pub fn load(_path: &Path) -> io::Result<Saved> {
    Err(io::Error::other("not implemented yet"))
}
