//! Saves and restores the projects (architecture: building block `store`,
//! ADR-0013, ADR-0035).
//!
//! The show file is an SQLite database in write-ahead-log mode with
//! `synchronous=FULL`, so every committed change survives a power cut. It
//! holds several projects, the active project, the fixture types added to the
//! library and the settings of the server. A saver thread commits the changes
//! of the published state to the active project every 500 ms and never delays
//! the output.
//!
//! Each project row holds the project in the project file format, so the
//! database and the files share one mapping and one upgrade path.

use std::collections::HashSet;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use crate::discovery::SavedNodes;
use crate::effects::EffectDefinition;
use crate::engine::{
    ControlLevel, FixtureKey, FixtureType, MuteSolo, Percent, Scene, SceneTiming, SceneValue,
    Source, State,
};
use crate::hotspot::{self, HotspotSettings};
use crate::library;
use crate::mdns::{DEFAULT_HOST_NAME, check_host_name};
use crate::network::NetworkSettings;
use crate::output::OutputSettings;
use crate::projects::{self, DEFAULT_SWITCH_FADE, OnClash, Outputs, Project, ProjectError};

/// Time between two commits.
pub const COMMIT_PERIOD: Duration = Duration::from_millis(500);

/// Version of the show file layout; raised when the tables change.
/// 1: one show (scenes only); 2: several projects.
const SCHEMA_VERSION: i64 = 2;

/// Name of the project that a new or older show file starts with.
const FIRST_PROJECT: &str = "Show";

const ACTIVE: &str = "active";
const SWITCH_FADE_MS: &str = "switch_fade_ms";
const HOTSPOT_PASSWORD: &str = "hotspot_password";
const OUTPUT: &str = "output";
const GRAND_MASTER: &str = "grand_master";
const MUTE_SOLO: &str = "mute_solo";
const MASTER_POSITIONS: &str = "master_positions";
const MASTER_DEVICE: &str = "master_device";
const NODES: &str = "nodes";
const NETWORK: &str = "network";
const HOST_NAME: &str = "host_name";

/// The example project that every program holds (FR-1631).
const DEMO_VENUE: &[u8] = include_bytes!("../../examples/demo-venue.dmxstudio.json");

/// Where the master faders and knobs of a project stand (FR-1611). The name
/// tells the positions of a project that was open before from its own.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct MasterPositions {
    project: String,
    controls: Vec<ControlLevel>,
}

/// What the active project of a show file holds of the show.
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
    /// Starts saving every change of `state` to its project in the show file
    /// at `path`.
    // @req NFR-006, FR-029
    pub fn start(path: &Path, mut state: watch::Receiver<Arc<State>>) -> io::Result<Saver> {
        let mut store = ProjectStore::open(path).map_err(|e| io::Error::other(e.to_string()))?;
        let (stop, stopped) = mpsc::channel::<()>();
        let thread = thread::Builder::new().name("store".into()).spawn(move || {
            // @req NFR-106
            crate::threads::lower_priority();
            let mut written: Option<Arc<State>> = None;
            loop {
                let stopping = !matches!(
                    stopped.recv_timeout(COMMIT_PERIOD),
                    Err(mpsc::RecvTimeoutError::Timeout)
                );
                let current = state.borrow_and_update().clone();
                if written.as_ref() != Some(&current) {
                    match store.save_state(&current) {
                        Ok(()) => written = Some(current),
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

/// Reads the active project of the show file at `path`; a missing file is an
/// empty show.
pub fn load(path: &Path) -> io::Result<Saved> {
    if !path.exists() {
        return Ok(Saved::default());
    }
    let to_io = |e: ProjectError| io::Error::other(e.to_string());
    let store = ProjectStore::open(path).map_err(to_io)?;
    let project = match store.active() {
        Some(name) => store.load(&name).map_err(to_io)?,
        None => Project::default(),
    };
    Ok(Saved {
        scenes: project.scenes,
    })
}

fn db(error: rusqlite::Error) -> ProjectError {
    ProjectError::Io(format!("show file: {error}"))
}

fn millis(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn encode(project: &Project) -> Result<String, ProjectError> {
    String::from_utf8(projects::to_file(project)?).map_err(|e| ProjectError::Io(e.to_string()))
}

/// Opens or creates the show file and brings its tables up to date; the show
/// of a file of layout 1 becomes the first project (R-25).
// @req FR-029
fn open(path: &Path) -> Result<Connection, ProjectError> {
    let mut connection = Connection::open(path).map_err(db)?;
    connection
        .execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = FULL;")
        .map_err(db)?;
    connection
        .busy_timeout(Duration::from_secs(5))
        .map_err(db)?;
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .optional()
        .map_err(db)?
        .unwrap_or(0);
    if version > SCHEMA_VERSION {
        return Err(ProjectError::Io(format!(
            "the show file was written by a newer version of dmx-studio (layout {version})"
        )));
    }
    // The effect library (ADR-0113) came within layout 2: an older server
    // opens the file as before and leaves the table alone.
    // @req FR-821
    let effects = "CREATE TABLE IF NOT EXISTS effect_library (
                       name TEXT PRIMARY KEY,
                       data TEXT NOT NULL
                   );";
    if version == SCHEMA_VERSION {
        connection.execute_batch(effects).map_err(db)?;
        return Ok(connection);
    }
    let transaction = connection.transaction().map_err(db)?;
    // A new show file starts with a new show; the show of a file of layout 1
    // keeps what it had (FR-1414).
    let mut first = if version == 0 {
        Project::new_show(FIRST_PROJECT)
    } else {
        Project {
            name: FIRST_PROJECT.into(),
            ..Project::default()
        }
    };
    if version == 1 {
        let mut statement = transaction
            .prepare("SELECT name, fade_ms, scene_values FROM scenes ORDER BY position")
            .map_err(db)?;
        first.scenes = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, u32>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(db)?
            .map(|row| {
                let (name, fade_ms, values) = row.map_err(db)?;
                let values: Vec<SceneValue> = serde_json::from_str(&values)
                    .map_err(|e| ProjectError::Io(format!("show file: {e}")))?;
                Ok(Scene {
                    name,
                    fade_ms,
                    values,
                    colours: Vec::new(),
                    clips: std::collections::BTreeMap::new(),
                    timing: SceneTiming::default(),
                    ..Scene::default()
                })
            })
            .collect::<Result<Vec<_>, ProjectError>>()?;
        drop(statement);
        transaction
            .execute_batch("DROP TABLE scenes;")
            .map_err(db)?;
    }
    transaction
        .execute_batch(
            "CREATE TABLE projects (
                 name TEXT PRIMARY KEY,
                 data TEXT NOT NULL,
                 changed_ms INTEGER NOT NULL
             );
             CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE library (
                 position INTEGER NOT NULL,
                 name TEXT PRIMARY KEY,
                 data TEXT NOT NULL
             );
             PRAGMA user_version = 2;",
        )
        .map_err(db)?;
    transaction.execute_batch(effects).map_err(db)?;
    transaction
        .execute(
            "INSERT INTO projects (name, data, changed_ms) VALUES (?1, ?2, ?3)",
            params![first.name, encode(&first)?, millis(SystemTime::now())],
        )
        .map_err(db)?;
    transaction
        .execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)",
            params![ACTIVE, first.name],
        )
        .map_err(db)?;
    transaction.commit().map_err(db)?;
    Ok(connection)
}

/// A project kept by the server.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredProject {
    pub name: String,
    /// When the project was changed last.
    pub changed: SystemTime,
}

/// The projects of the server, the active project, the library and the
/// settings of the server, kept in the show file (ADR-0035).
#[derive(Debug)]
pub struct ProjectStore {
    path: PathBuf,
    connection: Connection,
    /// The fixture types of the library file (FR-1580).
    file_types: Vec<FixtureType>,
}

/// The trimmed project name, or an error if it is empty.
fn project_name(name: &str) -> Result<String, ProjectError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(ProjectError::NoName);
    }
    Ok(name.to_string())
}

impl ProjectStore {
    /// Opens or creates the show file at `path`; a new show file starts with
    /// one active, empty project and an older one with its show as the first
    /// project.
    // @req FR-029, FR-161
    pub fn open(path: &Path) -> Result<ProjectStore, ProjectError> {
        Ok(ProjectStore {
            path: path.to_path_buf(),
            connection: open(path)?,
            file_types: Vec::new(),
        })
    }

    /// The show file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The projects in the order of their names.
    // @req FR-152
    pub fn list(&self) -> Vec<StoredProject> {
        let rows = self
            .connection
            .prepare("SELECT name, changed_ms FROM projects ORDER BY name")
            .and_then(|mut statement| {
                statement
                    .query_map([], |row| {
                        let changed: i64 = row.get(1)?;
                        Ok(StoredProject {
                            name: row.get(0)?,
                            changed: UNIX_EPOCH
                                + Duration::from_millis(u64::try_from(changed).unwrap_or(0)),
                        })
                    })?
                    .collect::<Result<Vec<_>, _>>()
            });
        rows.unwrap_or_else(|error| {
            eprintln!("listing the projects failed: {error}");
            Vec::new()
        })
    }

    fn setting(&self, key: &str) -> Option<String> {
        self.connection
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten()
    }

    fn set_setting(&self, key: &str, value: &str) -> Result<(), ProjectError> {
        self.connection
            .execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map_err(db)?;
        Ok(())
    }

    fn exists(&self, name: &str) -> Result<bool, ProjectError> {
        self.connection
            .query_row(
                "SELECT 1 FROM projects WHERE name = ?1",
                params![name],
                |_| Ok(()),
            )
            .optional()
            .map(|row| row.is_some())
            .map_err(db)
    }

    /// Adds `project` or replaces the project of the same name.
    fn write(&self, project: &Project) -> Result<(), ProjectError> {
        self.connection
            .execute(
                "INSERT INTO projects (name, data, changed_ms) VALUES (?1, ?2, ?3)
                 ON CONFLICT (name) DO UPDATE SET data = excluded.data,
                                                  changed_ms = excluded.changed_ms",
                params![project.name, encode(project)?, millis(SystemTime::now())],
            )
            .map_err(db)?;
        Ok(())
    }

    /// The name of the active project.
    pub fn active(&self) -> Option<String> {
        self.setting(ACTIVE)
    }

    /// The project `name` with its own fixture types and last state.
    pub fn load(&self, name: &str) -> Result<Project, ProjectError> {
        let data = self.data(name)?;
        let mut project = projects::from_file(data.as_bytes())?;
        project.name = name.to_string();
        Ok(project)
    }

    /// The project `name` without its last levels, for when those cannot be
    /// read (FR-080).
    // @req FR-080
    pub fn load_without_levels(&self, name: &str) -> Result<Project, ProjectError> {
        let data = self.data(name)?;
        let mut file: serde_json::Value = serde_json::from_str(&data)
            .map_err(|e| ProjectError::Io(format!("project {name}: {e}")))?;
        if let Some(fields) = file.as_object_mut() {
            fields.insert("levels".into(), serde_json::Value::Array(Vec::new()));
        }
        let bytes = serde_json::to_vec(&file).map_err(|e| ProjectError::Io(e.to_string()))?;
        let mut project = projects::from_file(&bytes)?;
        project.name = name.to_string();
        Ok(project)
    }

    /// The stored project file of the project `name`.
    fn data(&self, name: &str) -> Result<String, ProjectError> {
        let data: Option<String> = self
            .connection
            .query_row(
                "SELECT data FROM projects WHERE name = ?1",
                params![name],
                |row| row.get(0),
            )
            .optional()
            .map_err(db)?;
        data.ok_or_else(|| ProjectError::Unknown { name: name.into() })
    }

    /// Adds an empty project.
    // @req FR-161
    pub fn create(&mut self, name: &str) -> Result<(), ProjectError> {
        let name = project_name(name)?;
        if self.exists(&name)? {
            return Err(ProjectError::NameExists { name });
        }
        // @req FR-1414
        self.write(&Project::new_show(&name))
    }

    /// Adds a fresh copy of the example project that is built into the
    /// program, as "Demo Venue" or the first free "Demo Venue 2", "3" and so
    /// on.
    // @req FR-1631, US-909
    pub fn add_demo(&mut self) -> Result<(), ProjectError> {
        let mut project = projects::from_file(DEMO_VENUE)?;
        let name = project.name.clone();
        let mut number = 2;
        while self.exists(&project.name)? {
            project.name = format!("{name} {number}");
            number += 1;
        }
        self.write(&project)
    }

    /// Gives the project `from` the name `to`; the active project stays
    /// active.
    // @req FR-161
    pub fn rename(&mut self, from: &str, to: &str) -> Result<(), ProjectError> {
        let to = project_name(to)?;
        let mut project = self.load(from)?;
        if to == from {
            return Ok(());
        }
        if self.exists(&to)? {
            return Err(ProjectError::NameExists { name: to });
        }
        project.name = to.clone();
        let mut positions = self.kept_master_positions();
        let transaction = self.connection.transaction().map_err(db)?;
        transaction
            .execute(
                "UPDATE projects SET name = ?1, data = ?2, changed_ms = ?3 WHERE name = ?4",
                params![to, encode(&project)?, millis(SystemTime::now()), from],
            )
            .map_err(db)?;
        transaction
            .execute(
                "UPDATE settings SET value = ?1 WHERE key = ?2 AND value = ?3",
                params![to, ACTIVE, from],
            )
            .map_err(db)?;
        // @req FR-1611
        if positions.project == from {
            positions.project = to;
            let value =
                serde_json::to_string(&positions).map_err(|e| ProjectError::Io(e.to_string()))?;
            transaction
                .execute(
                    "UPDATE settings SET value = ?1 WHERE key = ?2",
                    params![value, MASTER_POSITIONS],
                )
                .map_err(db)?;
        }
        transaction.commit().map_err(db)
    }

    /// Deletes a project that is not active.
    // @req FR-161, FR-162
    pub fn delete(&mut self, name: &str) -> Result<(), ProjectError> {
        if self.active().as_deref() == Some(name) {
            return Err(ProjectError::Active { name: name.into() });
        }
        let deleted = self
            .connection
            .execute("DELETE FROM projects WHERE name = ?1", params![name])
            .map_err(db)?;
        if deleted == 0 {
            return Err(ProjectError::Unknown { name: name.into() });
        }
        Ok(())
    }

    /// Adds an imported project and returns the name it was stored under.
    // @req FR-153, FR-154, FR-155
    pub fn import(
        &mut self,
        mut project: Project,
        outputs: Outputs,
        on_clash: Option<OnClash>,
    ) -> Result<String, ProjectError> {
        let name = project_name(&project.name)?;
        project.name = match (self.exists(&name)?, on_clash) {
            (false, _) | (true, Some(OnClash::Replace)) => name,
            (true, None) => return Err(ProjectError::NameExists { name }),
            (true, Some(OnClash::Copy)) => {
                let mut number = 2;
                loop {
                    let candidate = format!("{name} ({number})");
                    if !self.exists(&candidate)? {
                        break candidate;
                    }
                    number += 1;
                }
            }
        };
        if outputs == Outputs::FromActive {
            project.outputs = match self.active().map(|active| self.load(&active)) {
                // An active project of an older format has no say (FR-1075).
                None | Some(Err(ProjectError::OlderVersion { .. })) => Default::default(),
                Some(active) => active?.outputs,
            };
        }
        self.write(&project)?;
        Ok(project.name)
    }

    /// Makes `name` the active project and returns it.
    // @req FR-160, FR-029
    pub fn set_active(&mut self, name: &str) -> Result<Project, ProjectError> {
        let project = self.load(name)?;
        self.set_setting(ACTIVE, name)?;
        Ok(project)
    }

    /// Keeps the state that the engine publishes as the last state of its
    /// project, or of the active project if the engine names none; a project
    /// that no longer exists is not created again.
    // @req NFR-006, FR-029
    pub fn save_state(&mut self, state: &State) -> Result<(), ProjectError> {
        // @req FR-204
        if self.grand_master().0 != state.grand_master {
            self.set_setting(GRAND_MASTER, &state.grand_master.to_string())?;
        }
        // @req FR-540
        if self.mute_solo() != state.mute_solo {
            let kept = serde_json::to_string(&state.mute_solo)
                .map_err(|e| ProjectError::Io(e.to_string()))?;
            self.set_setting(MUTE_SOLO, &kept)?;
        }
        let Some(name) = state.project.clone().or_else(|| self.active()) else {
            return Ok(());
        };
        // @req FR-1611
        self.keep_master_positions(MasterPositions {
            project: name.clone(),
            controls: state.master_positions(),
        })?;
        let data = encode(&Project::from_state(&name, state))?;
        let stored: Option<String> = self
            .connection
            .query_row(
                "SELECT data FROM projects WHERE name = ?1",
                params![name],
                |row| row.get(0),
            )
            .optional()
            .map_err(db)?;
        // A project the server cannot open for its format version stays as
        // it is (FR-1075).
        if stored.is_none_or(|stored| stored == data || projects::of_other_version(&stored)) {
            return Ok(());
        }
        self.connection
            .execute(
                "UPDATE projects SET data = ?1, changed_ms = ?2 WHERE name = ?3",
                params![data, millis(SystemTime::now()), name],
            )
            .map_err(db)?;
        Ok(())
    }

    /// The own fixture types of the library, with the text that identifies
    /// each in the table (its key as JSON).
    fn own_types(&self) -> Vec<(String, FixtureType)> {
        self.connection
            .prepare("SELECT name, data FROM library ORDER BY position")
            .and_then(|mut statement| {
                statement
                    .query_map([], |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                    })?
                    .collect::<Result<Vec<_>, _>>()
            })
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(id, data)| Some((id, serde_json::from_str(&data).ok()?)))
            .collect()
    }

    /// Adds the fixture types of the library file to the library, beside the
    /// built-in ones, which win over those of their key. They are not stored.
    // @req US-881, FR-1580
    pub fn set_library_file(&mut self, types: Vec<FixtureType>) {
        let mut keys: HashSet<FixtureKey> =
            library::builtin().iter().map(FixtureType::key).collect();
        self.file_types = types.into_iter().filter(|t| keys.insert(t.key())).collect();
    }

    /// The fixture types of the library of the server: the built-in ones,
    /// those of the library file and the own ones, which replace others of
    /// their key (ADR-0043).
    // @req FR-176, FR-177
    pub fn library(&self) -> Vec<FixtureType> {
        let mut types = library::builtin();
        types.extend_from_slice(&self.file_types);
        for (_, own) in self.own_types() {
            match types.iter_mut().find(|t| t.key() == own.key()) {
                Some(existing) => *existing = own,
                None => types.push(own),
            }
        }
        types
    }

    /// Writes `fixture_type` to the library table, replacing the one of its
    /// key.
    fn put(&mut self, fixture_type: &FixtureType) -> Result<(), ProjectError> {
        let id = serde_json::to_string(&fixture_type.key())
            .map_err(|e| ProjectError::Io(e.to_string()))?;
        let data =
            serde_json::to_string(fixture_type).map_err(|e| ProjectError::Io(e.to_string()))?;
        self.connection
            .execute(
                "INSERT INTO library (position, name, data)
                 VALUES ((SELECT COALESCE(MAX(position), 0) + 1 FROM library), ?1, ?2)
                 ON CONFLICT (name) DO UPDATE SET data = excluded.data",
                params![id, data],
            )
            .map_err(db)?;
        Ok(())
    }

    /// The names of the effect definitions of the library, in alphabetical
    /// order.
    // @req FR-821
    pub fn effect_library(&self) -> Result<Vec<String>, ProjectError> {
        self.connection
            .prepare("SELECT name FROM effect_library ORDER BY name")
            .and_then(|mut statement| {
                statement
                    .query_map([], |row| row.get(0))?
                    .collect::<Result<Vec<_>, _>>()
            })
            .map_err(db)
    }

    /// Stores a definition in the library, replacing the one of its name.
    // @req FR-821
    pub fn save_effect(&mut self, definition: &EffectDefinition) -> Result<(), ProjectError> {
        let data =
            serde_json::to_string(definition).map_err(|e| ProjectError::Io(e.to_string()))?;
        self.connection
            .execute(
                "INSERT INTO effect_library (name, data) VALUES (?1, ?2)
                 ON CONFLICT (name) DO UPDATE SET data = excluded.data",
                params![definition.name, data],
            )
            .map_err(db)?;
        Ok(())
    }

    /// Removes a definition from the library; the shows that copied it keep
    /// theirs.
    // @req FR-845
    pub fn delete_effect(&mut self, name: &str) -> Result<(), ProjectError> {
        let removed = self
            .connection
            .execute("DELETE FROM effect_library WHERE name = ?1", params![name])
            .map_err(db)?;
        if removed == 0 {
            return Err(ProjectError::Unknown { name: name.into() });
        }
        Ok(())
    }

    /// The definition of the library with this name; a damaged one is refused.
    // @req FR-821
    pub fn library_effect(&self, name: &str) -> Result<EffectDefinition, ProjectError> {
        let data: String = self
            .connection
            .query_row(
                "SELECT data FROM effect_library WHERE name = ?1",
                params![name],
                |row| row.get(0),
            )
            .optional()
            .map_err(db)?
            .ok_or_else(|| ProjectError::Unknown { name: name.into() })?;
        let refused = |why: String| {
            ProjectError::Refused(format!("the library effect '{name}' is damaged: {why}"))
        };
        let definition: EffectDefinition =
            serde_json::from_str(&data).map_err(|e| refused(e.to_string()))?;
        definition.check().map_err(|e| refused(e.0))?;
        Ok(definition)
    }

    /// Copies a fixture type of a project to the library.
    // @req FR-164
    pub fn add_to_library(&mut self, project: &str, type_name: &str) -> Result<(), ProjectError> {
        let fixture_type = self
            .load(project)?
            .fixture_types
            .into_iter()
            .find(|t| t.name == type_name)
            .ok_or_else(|| ProjectError::Unknown {
                name: type_name.into(),
            })?;
        self.put(&fixture_type)
    }

    /// Adds a fixture type described in dmx-studio to the library.
    // @req FR-177, FR-178, FR-179, FR-182
    pub fn save_fixture_type(&mut self, fixture_type: &FixtureType) -> Result<(), ProjectError> {
        library::check(fixture_type).map_err(ProjectError::Refused)?;
        let key = fixture_type.key();
        if self.library().iter().any(|t| t.key() == key) {
            return Err(ProjectError::Refused(format!(
                "the library already has '{}' by '{}'{}; give it another name or version",
                key.name,
                key.manufacturer,
                key.version
                    .map(|v| format!(" in version '{v}'"))
                    .unwrap_or_default()
            )));
        }
        self.put(fixture_type)
    }

    /// Adds an imported fixture type to the library; it replaces a built-in
    /// or imported type of its key, never one created in dmx-studio (Q-286).
    // @req FR-021, FR-022, FR-023, FR-024, FR-025
    pub fn import_fixture_type(&mut self, fixture_type: &FixtureType) -> Result<(), ProjectError> {
        library::check(fixture_type).map_err(ProjectError::Refused)?;
        let key = fixture_type.key();
        let created = self
            .library()
            .into_iter()
            .any(|t| t.key() == key && t.source == Source::Created);
        if created {
            return Err(ProjectError::Refused(format!(
                "the library already has '{}' by '{}', created in dmx-studio; it is kept",
                key.name, key.manufacturer
            )));
        }
        self.put(fixture_type)
    }

    /// Stores a corrected fixture type in the library as an own version
    /// beside the original; replaces an earlier own version of the same
    /// original (ADR-0043).
    // @req FR-184
    pub fn save_own_version(&mut self, fixture_type: &FixtureType) -> Result<(), ProjectError> {
        library::check(fixture_type).map_err(ProjectError::Refused)?;
        self.put(&FixtureType {
            changed: true,
            ..fixture_type.clone()
        })
    }

    /// Removes the own fixture type `key` from the library; refused while a
    /// fixture of the active project uses it.
    // @req FR-183
    pub fn delete_fixture_type(&mut self, key: &FixtureKey) -> Result<(), ProjectError> {
        let Some((id, _)) = self.own_types().into_iter().find(|(_, t)| t.key() == *key) else {
            return Err(ProjectError::Refused(format!(
                "'{}' is not an own fixture type; built-in types cannot be deleted",
                key.name
            )));
        };
        if let Some(active) = self.active()
            // A project of an older format cannot be opened any more, so it
            // holds no type back (FR-1075).
            && !matches!(self.load(&active), Err(ProjectError::OlderVersion { .. }))
        {
            let project = self.load(&active)?;
            let used = project
                .fixture_types
                .iter()
                .any(|t| t.key() == *key && project.fixtures.iter().any(|f| f.type_name == t.name));
            if used {
                return Err(ProjectError::Refused(format!(
                    "fixtures of the project '{active}' use '{}'; remove them first",
                    key.name
                )));
            }
        }
        self.connection
            .execute("DELETE FROM library WHERE name = ?1", params![id])
            .map_err(db)?;
        Ok(())
    }

    /// Time a project switch takes.
    // @req FR-165
    pub fn switch_fade(&self) -> Duration {
        self.setting(SWITCH_FADE_MS)
            .and_then(|ms| ms.parse().ok())
            .map_or(DEFAULT_SWITCH_FADE, Duration::from_millis)
    }

    // @req FR-165
    pub fn set_switch_fade(&mut self, fade: Duration) -> Result<(), ProjectError> {
        self.set_setting(SWITCH_FADE_MS, &fade.as_millis().to_string())
    }

    /// The hotspot settings of this device; `None` before a password was
    /// generated or set, or while the old default is saved.
    // @req FR-1318, FR-1319, FR-1551
    pub fn hotspot(&self) -> Option<HotspotSettings> {
        self.setting(HOTSPOT_PASSWORD)
            .filter(|password| password != hotspot::OLD_DEFAULT_PASSWORD)
            .and_then(|password| HotspotSettings::new(&password).ok())
    }

    /// The hotspot settings of this device; if there are none, a password read
    /// from `random` is generated and kept.
    // @req FR-1318
    pub fn hotspot_or_generate(
        &mut self,
        random: &mut impl Read,
    ) -> Result<HotspotSettings, ProjectError> {
        if let Some(settings) = self.hotspot() {
            return Ok(settings);
        }
        let failed = |e: String| ProjectError::Io(format!("no hotspot password: {e}"));
        let password = hotspot::generate_password(random).map_err(|e| failed(e.to_string()))?;
        let settings = HotspotSettings::new(&password).map_err(|e| failed(e.0))?;
        self.set_hotspot(&settings)?;
        Ok(settings)
    }

    // @req FR-1318
    pub fn set_hotspot(&mut self, settings: &HotspotSettings) -> Result<(), ProjectError> {
        self.set_setting(HOTSPOT_PASSWORD, settings.password())
    }

    /// The mute and solo the server had when it stopped; none if none was
    /// kept (FR-540).
    // @req FR-540
    pub fn mute_solo(&self) -> MuteSolo {
        self.setting(MUTE_SOLO)
            .and_then(|value| serde_json::from_str(&value).ok())
            .unwrap_or_default()
    }

    /// Where the master faders and knobs of the project `name` stood when the
    /// server stopped; none if none were kept for it.
    // @req FR-1611
    pub fn master_positions(&self, name: &str) -> Vec<ControlLevel> {
        let kept = self.kept_master_positions();
        if kept.project == name {
            kept.controls
        } else {
            Vec::new()
        }
    }

    fn kept_master_positions(&self) -> MasterPositions {
        self.setting(MASTER_POSITIONS)
            .and_then(|value| serde_json::from_str(&value).ok())
            .unwrap_or_default()
    }

    /// Writes `positions` if they changed.
    fn keep_master_positions(&self, positions: MasterPositions) -> Result<(), ProjectError> {
        let kept = self.kept_master_positions();
        let none = kept.controls.is_empty() && positions.controls.is_empty();
        if none || kept == positions {
            return Ok(());
        }
        let value =
            serde_json::to_string(&positions).map_err(|e| ProjectError::Io(e.to_string()))?;
        self.set_setting(MASTER_POSITIONS, &value)
    }

    /// The device ID of the master device, kept over a restart.
    // @req FR-079
    pub fn master_device(&self) -> Option<String> {
        self.setting(MASTER_DEVICE).filter(|id| !id.is_empty())
    }

    /// Keeps `device_id` as the device ID of the master device.
    // @req FR-079
    pub fn set_master_device(&mut self, device_id: &str) -> Result<(), ProjectError> {
        self.set_setting(MASTER_DEVICE, device_id)
    }

    /// The nodes added by address and the confirmed nodes (FR-091).
    // @req FR-091
    pub fn nodes(&self) -> SavedNodes {
        self.setting(NODES)
            .and_then(|value| serde_json::from_str(&value).ok())
            .unwrap_or_default()
    }

    // @req FR-091
    pub fn set_nodes(&mut self, nodes: &SavedNodes) -> Result<(), ProjectError> {
        let value = serde_json::to_string(nodes).map_err(|e| ProjectError::Io(e.to_string()))?;
        self.set_setting(NODES, &value)
    }

    /// How the frames are sent; 40 per second and every universe until the
    /// operator changes it.
    // @req FR-1180, FR-1182
    pub fn output_settings(&self) -> OutputSettings {
        self.setting(OUTPUT)
            .and_then(|value| serde_json::from_str(&value).ok())
            .unwrap_or_default()
    }

    // @req FR-1180, FR-1182
    pub fn set_output_settings(&mut self, settings: &OutputSettings) -> Result<(), ProjectError> {
        let value = serde_json::to_string(settings).map_err(|e| ProjectError::Io(e.to_string()))?;
        self.set_setting(OUTPUT, &value)
    }

    /// The network settings that were kept; the defaults if none were.
    // @req FR-045
    pub fn network(&self) -> NetworkSettings {
        self.setting(NETWORK)
            .and_then(|value| serde_json::from_str(&value).ok())
            .unwrap_or_default()
    }

    // @req FR-045
    pub fn set_network(&mut self, settings: &NetworkSettings) -> Result<(), ProjectError> {
        let value = serde_json::to_string(settings).map_err(|e| ProjectError::Io(e.to_string()))?;
        self.set_setting(NETWORK, &value)
    }

    /// The host name the server announces itself under (FR-050).
    // @req FR-050
    pub fn host_name(&self) -> String {
        self.setting(HOST_NAME)
            .and_then(|name| check_host_name(&name).ok())
            .unwrap_or_else(|| DEFAULT_HOST_NAME.to_string())
    }

    // @req FR-050
    pub fn set_host_name(&mut self, name: &str) -> Result<(), ProjectError> {
        self.set_setting(HOST_NAME, name)
    }

    /// The grand master the server had when it stopped; full if none was kept.
    // @req FR-204
    pub fn grand_master(&self) -> Percent {
        let level = self
            .setting(GRAND_MASTER)
            .and_then(|value| value.parse::<f32>().ok())
            .filter(|level| level.is_finite())
            .map_or(100.0, |level| level.clamp(0.0, 100.0));
        Percent(level)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // @req FR-1611
    #[test]
    fn master_positions_belong_to_a_project_and_follow_its_new_name() {
        let path =
            std::env::temp_dir().join(format!("dmx-studio-positions-{}.db", std::process::id()));
        let mut store = ProjectStore::open(&path).unwrap();
        let at = |project: &str, level: f32| MasterPositions {
            project: project.into(),
            controls: vec![ControlLevel {
                control: "Dim".into(),
                level,
            }],
        };
        let changes = |store: &ProjectStore| store.connection.total_changes();
        let start = changes(&store);
        store
            .keep_master_positions(MasterPositions::default())
            .unwrap();
        assert_eq!(changes(&store), start, "nothing to keep");

        store
            .keep_master_positions(at(FIRST_PROJECT, 60.0))
            .unwrap();
        let written = changes(&store);
        store
            .keep_master_positions(at(FIRST_PROJECT, 60.0))
            .unwrap();
        assert_eq!(changes(&store), written, "nothing changed");
        assert!(store.master_positions("Other").is_empty());

        store.rename(FIRST_PROJECT, "Tour").unwrap();

        assert_eq!(store.master_positions("Tour"), at("Tour", 60.0).controls);
        assert!(store.master_positions(FIRST_PROJECT).is_empty());
        drop(store);
        let _ = std::fs::remove_file(&path);
    }
}
