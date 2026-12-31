//! What the server sends when it starts (US-019): the active project with its
//! last state, or the start values when there is none to restore.

use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use crate::engine::Engine;
use crate::output::{Output, Route, artnet};
use crate::projects::Project;
use crate::store::ProjectStore;

/// The engine and the output the server starts with.
#[derive(Debug)]
pub struct Start {
    pub engine: Engine,
    pub output: Output,
}

/// Loads the active project of `store` with its last state and output
/// assignments into a new engine and output. Without a restorable state the
/// engine starts with the fallback look, or zero on every channel; without
/// any output assignment universe 1 is sent by Art-Net broadcast.
// @req FR-029, FR-080, FR-1611, FR-1632, NFR-005
pub fn restore(store: &ProjectStore) -> io::Result<Start> {
    let mut engine = Engine::new();
    let mut output = Output::new()?;
    // @req FR-1180, FR-1182
    output.set_settings(store.output_settings());
    if let Some(project) = active_project(store) {
        let _ = engine.load_project(&project, Instant::now(), Duration::ZERO);
        engine.restore_master_positions(&store.master_positions(&project.name));
        // Before any route, so that nothing is sent while it is off.
        // @req FR-1632
        output.set_enabled(project.output_enabled);
        for (&universe, setting) in &project.outputs {
            match Route::try_from(setting.clone()) {
                Ok(route) => output.assign(universe, route),
                Err(error) => eprintln!("output of universe {universe}: {error}"),
            }
        }
        println!("project: {}", project.name);
    }
    if output.routes().is_empty() {
        output.assign(
            1,
            Route::ArtNet {
                target: SocketAddr::from((Ipv4Addr::BROADCAST, artnet::PORT)),
                port_address: 0,
            },
        );
    }
    Ok(Start { engine, output })
}

/// The active project with its last levels; if those cannot be read, with
/// the levels of its fallback look instead, or none.
fn active_project(store: &ProjectStore) -> Option<Project> {
    let name = store.active()?;
    let error = match store.load(&name) {
        Ok(project) => return Some(project),
        Err(error) => error,
    };
    eprintln!("the active project cannot be read: {error}");
    let mut project = store.load_without_levels(&name).ok()?;
    eprintln!("its last values are dropped; it starts with the fallback look");
    project.levels = project
        .fallback
        .as_ref()
        .and_then(|name| project.scenes.iter().find(|s| &s.name == name))
        .map(|scene| scene.values.clone())
        .unwrap_or_default();
    Some(project)
}
