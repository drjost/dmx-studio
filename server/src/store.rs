//! Saves and restores the show (architecture: building block `store`,
//! ADR-0013).
//!
//! The show file is an SQLite database in write-ahead-log mode with
//! `synchronous=FULL`, so every committed change survives a power cut. A
//! saver thread commits the changes of the published state every 500 ms and
//! never delays the output.

use std::io;
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, params};
use tokio::sync::watch;

use crate::engine::{FixtureType, Scene, SceneValue, State};
use crate::projects::{OnClash, Outputs, Project, ProjectError};

/// Time between two commits.
pub const COMMIT_PERIOD: Duration = Duration::from_millis(500);

/// Version of the show file layout; raised when the tables change.
const SCHEMA_VERSION: i64 = 1;

/// What a show file holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Saved {
    pub scenes: Vec<Scene>,
}

/// Watches the published state and commits its changes to the show file.
#[derive(Debug)]
pub struct Saver {
    stop: Option<mpsc::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Saver {
    /// Starts saving every change of `state` to the show file at `path`.
    // @req NFR-006
    pub fn start(path: &Path, mut state: watch::Receiver<Arc<State>>) -> io::Result<Saver> {
        let mut connection = open(path)?;
        let (stop, stopped) = mpsc::channel::<()>();
        let thread = thread::Builder::new().name("store".into()).spawn(move || {
            let mut written: Option<Vec<Scene>> = None;
            loop {
                let stopping = !matches!(
                    stopped.recv_timeout(COMMIT_PERIOD),
                    Err(mpsc::RecvTimeoutError::Timeout)
                );
                let scenes = state.borrow_and_update().scenes.clone();
                if written.as_ref() != Some(&scenes) {
                    match write_scenes(&mut connection, &scenes) {
                        Ok(()) => written = Some(scenes),
                        Err(error) => eprintln!("saving the show failed: {error}"),
                    }
                }
                if stopping {
                    return;
                }
            }
        })?;
        Ok(Saver {
            stop: Some(stop),
            thread: Some(thread),
        })
    }
}

impl Drop for Saver {
    /// Commits the last changes and stops saving.
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Reads the show file at `path`; a missing file is an empty show.
pub fn load(path: &Path) -> io::Result<Saved> {
    if !path.exists() {
        return Ok(Saved::default());
    }
    let connection = open(path)?;
    let mut statement = connection
        .prepare("SELECT name, fade_ms, scene_values FROM scenes ORDER BY position")
        .map_err(to_io)?;
    let scenes = statement
        .query_map([], |row| {
            let values: String = row.get(2)?;
            Ok((row.get::<_, String>(0)?, row.get::<_, u32>(1)?, values))
        })
        .map_err(to_io)?
        .map(|row| {
            let (name, fade_ms, values) = row.map_err(to_io)?;
            let values: Vec<SceneValue> = serde_json::from_str(&values)?;
            Ok(Scene {
                name,
                fade_ms,
                values,
            })
        })
        .collect::<io::Result<Vec<_>>>()?;
    Ok(Saved { scenes })
}

/// Opens or creates the show file and brings its tables up to date.
fn open(path: &Path) -> io::Result<Connection> {
    let connection = Connection::open(path).map_err(to_io)?;
    connection
        .execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = FULL;")
        .map_err(to_io)?;
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .optional()
        .map_err(to_io)?
        .unwrap_or(0);
    if version > SCHEMA_VERSION {
        return Err(io::Error::other(format!(
            "the show file was written by a newer version of dmx-studio (layout {version})"
        )));
    }
    if version < 1 {
        connection
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS scenes (
                     position INTEGER NOT NULL,
                     name TEXT PRIMARY KEY,
                     fade_ms INTEGER NOT NULL,
                     scene_values TEXT NOT NULL
                 );
                 PRAGMA user_version = 1;",
            )
            .map_err(to_io)?;
    }
    Ok(connection)
}

/// Replaces the stored scenes in one transaction.
fn write_scenes(connection: &mut Connection, scenes: &[Scene]) -> io::Result<()> {
    let transaction = connection.transaction().map_err(to_io)?;
    transaction
        .execute("DELETE FROM scenes", [])
        .map_err(to_io)?;
    for (position, scene) in scenes.iter().enumerate() {
        transaction
            .execute(
                "INSERT INTO scenes (position, name, fade_ms, scene_values) VALUES (?1, ?2, ?3, ?4)",
                params![
                    position as i64,
                    scene.name,
                    scene.fade_ms,
                    serde_json::to_string(&scene.values)?
                ],
            )
            .map_err(to_io)?;
    }
    transaction.commit().map_err(to_io)
}

fn to_io(error: rusqlite::Error) -> io::Error {
    io::Error::other(error)
}

/// A project kept by the server.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredProject {
    pub name: String,
    /// When the project was changed last.
    pub changed: std::time::SystemTime,
}

/// The projects of the server, the active project, the library and the
/// settings of the server, kept in the show file (ADR-0035).
#[derive(Debug)]
pub struct ProjectStore {
    path: std::path::PathBuf,
}

impl ProjectStore {
    /// Opens or creates the show file at `path`; an older show file becomes
    /// the first project.
    // @req FR-029, FR-161
    pub fn open(_path: &Path) -> Result<ProjectStore, ProjectError> {
        Err(ProjectError::NotImplemented)
    }

    /// The show file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The projects in the order of their names.
    // @req FR-152
    pub fn list(&self) -> Vec<StoredProject> {
        Vec::new()
    }

    /// The name of the active project.
    // @req FR-029
    pub fn active(&self) -> Option<String> {
        None
    }

    /// The project `name` with its own fixture types and last state.
    // @req FR-150
    pub fn load(&self, _name: &str) -> Result<Project, ProjectError> {
        Err(ProjectError::NotImplemented)
    }

    /// Adds an empty project.
    // @req FR-161
    pub fn create(&mut self, _name: &str) -> Result<(), ProjectError> {
        Err(ProjectError::NotImplemented)
    }

    // @req FR-161
    pub fn rename(&mut self, _from: &str, _to: &str) -> Result<(), ProjectError> {
        Err(ProjectError::NotImplemented)
    }

    /// Deletes a project that is not active.
    // @req FR-161, FR-162
    pub fn delete(&mut self, _name: &str) -> Result<(), ProjectError> {
        Err(ProjectError::NotImplemented)
    }

    /// Adds an imported project and returns the name it was stored under.
    // @req FR-153, FR-154, FR-155
    pub fn import(
        &mut self,
        _project: Project,
        _outputs: Outputs,
        _on_clash: Option<OnClash>,
    ) -> Result<String, ProjectError> {
        Err(ProjectError::NotImplemented)
    }

    /// Makes `name` the active project and returns it.
    // @req FR-029, FR-160
    pub fn set_active(&mut self, _name: &str) -> Result<Project, ProjectError> {
        Err(ProjectError::NotImplemented)
    }

    /// The fixture types of the library of the server.
    pub fn library(&self) -> Vec<FixtureType> {
        Vec::new()
    }

    /// Copies a fixture type of a project to the library.
    // @req FR-164
    pub fn add_to_library(&mut self, _project: &str, _type_name: &str) -> Result<(), ProjectError> {
        Err(ProjectError::NotImplemented)
    }

    /// Time a project switch takes.
    // @req FR-165
    pub fn switch_fade(&self) -> Duration {
        Duration::ZERO
    }

    // @req FR-165
    pub fn set_switch_fade(&mut self, _fade: Duration) -> Result<(), ProjectError> {
        Err(ProjectError::NotImplemented)
    }
}
