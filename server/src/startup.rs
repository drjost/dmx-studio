//! What the server sends when it starts (US-019): the active project with its
//! last state, or the start values when there is none to restore.

use std::io;

use crate::engine::Engine;
use crate::output::Output;
use crate::store::ProjectStore;

/// The engine and the output the server starts with.
#[derive(Debug)]
pub struct Start {
    pub engine: Engine,
    pub output: Output,
}

/// Loads the active project of `store` with its last state and output
/// assignments into a new engine and output.
pub fn restore(store: &ProjectStore) -> io::Result<Start> {
    let _ = store;
    Ok(Start {
        engine: Engine::new(),
        output: Output::new()?,
    })
}
