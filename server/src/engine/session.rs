//! The Session page as show data on the animation engine (ADR-0061): one
//! column per group plus free columns, one row per scene, one clip per
//! column, launches quantised on the beat of the show tempo.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::chain::{Chain, DevicePhase, SavedChain, settle_formula};
use super::{
    Animation, Attribute, Curve, Engine, EngineError, Fade, FixtureId, Group, Percent, Scene,
    Target, Value, check_animation, cycle_rate, free_name,
};
use crate::animation::Ramp;

/// Beats in one bar (FR-381, FR-455).
const BEATS_PER_BAR: f64 = 4.0;
/// The free column that takes the scene animations of older projects whose
/// target is a list of fixtures (FR-522).
pub const FREE_ANIMATIONS: &str = "Animations";

/// When a launch or stop of the Session page takes effect (FR-444).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Quantise {
    /// At once.
    None,
    /// At the start of the next beat.
    Beat,
    /// At the start of the next bar.
    #[default]
    Bar,
    /// At the start of the next pair of bars, counted from bar 1.
    TwoBars,
}

impl Quantise {
    /// The beats between two moments at which a launch may start.
    fn beats(self) -> Option<f64> {
        match self {
            Quantise::None => None,
            Quantise::Beat => Some(1.0),
            Quantise::Bar => Some(BEATS_PER_BAR),
            Quantise::TwoBars => Some(2.0 * BEATS_PER_BAR),
        }
    }
}

/// A cell of the session grid that is not empty (ADR-0061).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type")]
#[ts(export)]
pub enum Cell {
    /// A clip: the animations it starts, beside the look of the scene for
    /// the fixtures of the column's group (FR-442).
    Clip {
        /// Length in beats; 0 for a clip that holds (FR-453).
        #[serde(default)]
        length_beats: u32,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[ts(optional, as = "Option<Vec<Animation>>")]
        animations: Vec<Animation>,
        /// A script: a formula that drives one attribute of the fixtures
        /// of the column while the clip plays (FR-442, Q-310).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        script: Option<Script>,
    },
    /// Stops the column when the row is launched (FR-520).
    Stop,
    /// A clip that is an effect instance, which runs while it plays
    /// (FR-837).
    Effect { instance: String },
}

impl Cell {
    /// The animations of the clip; none for a stop mark.
    pub fn animations(&self) -> &[Animation] {
        match self {
            Cell::Clip { animations, .. } => animations,
            Cell::Stop | Cell::Effect { .. } => &[],
        }
    }

    /// The animations of the clip, to change them.
    pub fn animations_mut(&mut self) -> &mut [Animation] {
        match self {
            Cell::Clip { animations, .. } => animations,
            Cell::Stop | Cell::Effect { .. } => &mut [],
        }
    }
}

/// The script of a clip (FR-442): one formula for one attribute of the
/// fixtures of the column (ADR-0062).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Script {
    /// The text the operator typed; it may be refused (FR-551).
    pub formula: String,
    /// The last formula that was valid; it runs while the text is refused
    /// (FR-495).
    #[serde(default)]
    pub last_valid: String,
    pub attribute: Attribute,
    /// Absolute replaces the value, relative changes it by the result
    /// minus 0.5 (FR-498).
    pub layer: super::Layer,
}

/// The settings of the Session page that the project keeps (ADR-0061).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Session {
    pub quantise: Quantise,
    /// The columns that belong to no group, in their order (FR-441).
    #[serde(default)]
    pub free_columns: Vec<String>,
    /// The device chain of each column that has one (FR-460).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[ts(optional, as = "Option<BTreeMap<String, Chain>>")]
    pub chains: BTreeMap<String, Chain>,
    /// The saved chains of the device browser (FR-546).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<SavedChain>>")]
    pub presets: Vec<SavedChain>,
}

/// What a column waits for (FR-446).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Queued {
    /// The scene whose clip starts; none for a stop.
    pub scene: Option<String>,
    /// The beat at which it happens.
    pub beat: f64,
}

/// A column of the Session page as devices show it.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct ColumnState {
    pub name: String,
    /// Whether the column is the column of a group.
    pub group: bool,
    /// The scene whose clip plays.
    pub playing: Option<String>,
    /// The beat at which the playing clip started.
    pub started_beat: Option<f64>,
    pub queued: Option<Queued>,
}

/// The Session page as devices show it. Devices count the beat on from
/// `beat` at `at_ms` (ADR-0061), so no state is sent per beat.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct SessionState {
    pub quantise: Quantise,
    /// The beat at `at_ms`, counted from 0 at bar 1.
    pub beat: f64,
    /// Milliseconds since 1970 at which the beat was `beat`.
    pub at_ms: f64,
    pub columns: Vec<ColumnState>,
    /// The device chain of each column that has one (FR-460).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[ts(optional, as = "Option<BTreeMap<String, Chain>>")]
    pub chains: BTreeMap<String, Chain>,
    /// The saved chains of the device browser (FR-546).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<SavedChain>>")]
    pub presets: Vec<SavedChain>,
    /// Where each device stands in its cycle at `at_ms` (FR-469).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<DevicePhase>>")]
    pub phases: Vec<DevicePhase>,
}

impl Default for SessionState {
    fn default() -> Self {
        SessionState {
            quantise: Quantise::default(),
            beat: 0.0,
            at_ms: 0.0,
            columns: Vec::new(),
            chains: BTreeMap::new(),
            presets: Vec::new(),
            phases: Vec::new(),
        }
    }
}

/// Where the beat count of the Session page starts while no beat 1 was
/// tapped: the first launch (ADR-0061).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Clock {
    anchor: Option<Instant>,
}

#[derive(Clone, Debug, PartialEq)]
enum Action {
    Launch(String),
    Stop,
}

/// What runs in one column (ADR-0061).
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct ColumnRun {
    playing: Option<String>,
    /// The effect instance the column's clip runs (FR-837).
    instance: Option<String>,
    start: Option<Instant>,
    /// When the last clip of the column stopped (FR-524).
    ended: Option<Instant>,
    queued: Option<(Action, Instant)>,
    /// The values the look clips of the column replaced (FR-459).
    restore: HashMap<(FixtureId, Attribute), Option<f32>>,
    /// The orders of the values the look clips set.
    orders: Vec<u64>,
}

impl ColumnRun {
    /// The scene whose clip plays.
    pub(super) fn playing(&self) -> Option<&str> {
        self.playing.as_deref()
    }
}

/// What a cell holds, with the look counted as a clip.
enum Content {
    Empty,
    Clip(Vec<Animation>),
    Stop,
}

/// Seconds from `from` to `to`, negative if `to` is earlier.
pub(super) fn seconds(from: Instant, to: Instant) -> f64 {
    if to >= from {
        (to - from).as_secs_f64()
    } else {
        -(from - to).as_secs_f64()
    }
}

/// `at` moved by `secs` seconds.
fn shifted(at: Instant, secs: f64) -> Instant {
    if secs >= 0.0 {
        at + Duration::from_secs_f64(secs)
    } else {
        at.checked_sub(Duration::from_secs_f64(-secs)).unwrap_or(at)
    }
}

/// The column that takes a scene animation of an older project: the column
/// of its group, or the free column for animations on fixtures (FR-522).
pub(super) fn column_of(target: &Target, groups: &[Group]) -> String {
    match target {
        Target::Group(name) if groups.iter().any(|g| &g.name == name) => name.clone(),
        _ => FREE_ANIMATIONS.to_string(),
    }
}

/// Length in beats of a clip with `animations` at `bpm`: its longest cycle,
/// at least one beat.
fn clip_length(animations: &[Animation], bpm: f32) -> u32 {
    let longest = animations
        .iter()
        .map(|a| a.cycle.as_secs_f64())
        .fold(0.0, f64::max);
    let beats = (longest * f64::from(bpm) / 60.0).round();
    if beats.is_finite() && beats >= 1.0 {
        beats.min(f64::from(u16::MAX)) as u32
    } else {
        1
    }
}

/// Whether `scene` has values for one of `fixtures`.
fn has_look(scene: &Scene, fixtures: &[FixtureId]) -> bool {
    scene.values.iter().any(|v| fixtures.contains(&v.fixture))
}

/// Turns the animations of the scenes of an older project into clips of
/// their columns and puts a stop mark in every column that another scene
/// uses and a scene does not, so that a recall behaves as before (FR-522).
// @req FR-522
pub fn migrate_scene_animations(
    scenes: &mut [Scene],
    animations: Vec<Vec<Animation>>,
    groups: &[Group],
    session: &mut Session,
    bpm: f32,
) {
    let mut used = BTreeSet::new();
    for (scene, list) in scenes.iter_mut().zip(animations) {
        for animation in list {
            let column = column_of(&animation.target, groups);
            used.insert(column.clone());
            if let Cell::Clip { animations, .. } = scene.clips.entry(column).or_insert(Cell::Clip {
                length_beats: 0,
                animations: Vec::new(),
                script: None,
            }) {
                animations.push(animation);
            }
        }
        for cell in scene.clips.values_mut() {
            if let Cell::Clip {
                length_beats: length @ 0,
                animations,
                ..
            } = cell
            {
                *length = clip_length(animations, bpm);
            }
        }
    }
    for column in &used {
        let group = groups.iter().any(|g| &g.name == column);
        if !group && !session.free_columns.contains(column) {
            session.free_columns.push(column.clone());
        }
    }
    for scene in scenes.iter_mut() {
        for column in &used {
            let fixtures = groups
                .iter()
                .find(|g| &g.name == column)
                .map_or(&[][..], |g| &g.fixtures);
            if !scene.clips.contains_key(column) && !has_look(scene, fixtures) {
                scene.clips.insert(column.clone(), Cell::Stop);
            }
        }
    }
}

impl Engine {
    /// The settings of the Session page.
    pub fn session(&self) -> &Session {
        &self.session
    }

    /// The columns of the Session page with whether each is a group column:
    /// the groups in their order, then the free columns (FR-441).
    // @req FR-441
    pub fn session_columns(&self) -> Vec<(String, bool)> {
        self.groups
            .iter()
            .map(|g| (g.name.clone(), true))
            .chain(
                self.session
                    .free_columns
                    .iter()
                    .filter(|c| !self.groups.iter().any(|g| &&g.name == c))
                    .map(|c| (c.clone(), false)),
            )
            .collect()
    }

    fn check_column(&self, column: &str) -> Result<(), EngineError> {
        if self.session_columns().iter().any(|(c, _)| c == column) {
            Ok(())
        } else {
            Err(EngineError(format!("there is no column '{column}'")))
        }
    }

    /// The fixtures of the group of `column`; none for a free column.
    fn column_fixtures(&self, column: &str) -> Vec<FixtureId> {
        self.groups
            .iter()
            .find(|g| g.name == column)
            .map(|g| g.fixtures.clone())
            .unwrap_or_default()
    }

    fn content(&self, scene: &Scene, column: &str) -> Content {
        match scene.clips.get(column) {
            Some(Cell::Stop) => Content::Stop,
            Some(Cell::Clip { animations, .. }) => Content::Clip(animations.clone()),
            Some(Cell::Effect { .. }) => Content::Clip(Vec::new()),
            None if has_look(scene, &self.column_fixtures(column)) => Content::Clip(Vec::new()),
            None => Content::Empty,
        }
    }

    // ---- tempo -------------------------------------------------------

    /// Whether the beat count of the Session page has a start.
    pub(super) fn session_counting(&self) -> bool {
        self.count_from().is_some()
    }

    /// When the clip of `column` started, or when its last clip stopped.
    pub(super) fn column_times(&self, column: &str) -> (Option<Instant>, Option<Instant>) {
        self.columns
            .get(column)
            .map_or((None, None), |r| (r.start, r.ended))
    }

    /// Where the beat count starts: the last beat 1, or the first launch.
    fn count_from(&self) -> Option<Instant> {
        self.show_tempo.beat_one.or(self.clock.anchor)
    }

    /// Whether the show counts beats yet.
    pub(super) fn has_beat(&self) -> bool {
        self.count_from().is_some()
    }

    /// The beat at `now`, counted from 0 at a beat 1 (FR-445, FR-455).
    // @req FR-445, FR-455
    pub fn beat_at(&self, now: Instant) -> f64 {
        self.count_from().map_or(0.0, |from| {
            seconds(from, now) * f64::from(self.show_tempo.bpm) / 60.0
        })
    }

    fn ensure_anchor(&mut self, now: Instant) {
        if self.count_from().is_none() {
            self.clock.anchor = Some(now);
        }
    }

    /// The instant of `beat`; the count must have a start.
    fn instant_of(&self, beat: f64) -> Instant {
        let from = self.count_from().expect("the beat count has a start");
        shifted(from, beat * 60.0 / f64::from(self.show_tempo.bpm))
    }

    /// Sets when launches of the Session page take effect (FR-444).
    // @req FR-444
    pub fn set_quantise(&mut self, quantise: Quantise) {
        self.session.quantise = quantise;
    }

    /// The next moment at or after `now` that the launch quantisation
    /// allows (FR-445).
    // @req FR-445
    pub(super) fn boundary(&mut self, now: Instant) -> Instant {
        self.ensure_anchor(now);
        let Some(step) = self.session.quantise.beats() else {
            return now;
        };
        let beat = self.beat_at(now);
        let next = ((beat - 1e-6) / step).ceil() * step;
        self.instant_of(next).max(now)
    }

    // ---- columns and cells --------------------------------------------

    /// Adds a free column (FR-441).
    // @req FR-441
    pub fn add_column(&mut self, name: &str) -> Result<(), EngineError> {
        let columns = self.session_columns();
        let names: Vec<&str> = columns.iter().map(|(c, _)| c.as_str()).collect();
        let name = free_name("column", &names, name, None)?;
        self.session.free_columns.push(name);
        Ok(())
    }

    /// Renames a free column with its cells (FR-441).
    pub fn rename_column(&mut self, from: &str, to: &str) -> Result<(), EngineError> {
        if !self.session.free_columns.iter().any(|c| c == from) {
            return Err(EngineError(format!("there is no free column '{from}'")));
        }
        let columns = self.session_columns();
        let names: Vec<&str> = columns.iter().map(|(c, _)| c.as_str()).collect();
        let to = free_name("column", &names, to, Some(from))?;
        for column in &mut self.session.free_columns {
            if column == from {
                column.clone_from(&to);
            }
        }
        self.rename_column_data(from, &to);
        Ok(())
    }

    /// Deletes a free column and its cells; what plays in it stops at once.
    pub fn delete_column(&mut self, name: &str, now: Instant) -> Result<(), EngineError> {
        if !self.session.free_columns.iter().any(|c| c == name) {
            return Err(EngineError(format!("there is no free column '{name}'")));
        }
        self.session.free_columns.retain(|c| c != name);
        self.drop_column_data(name, now);
        Ok(())
    }

    /// Moves the cells and what runs from column `from` to `to`.
    pub(super) fn rename_column_data(&mut self, from: &str, to: &str) {
        for scene in &mut self.scenes {
            if let Some(cell) = scene.clips.remove(from) {
                scene.clips.insert(to.to_string(), cell);
            }
        }
        if let Some(run) = self.columns.remove(from) {
            self.columns.insert(to.to_string(), run);
        }
        for running in &mut self.animations {
            if running.column.as_deref() == Some(from) {
                running.column = Some(to.to_string());
            }
        }
        self.rename_chain(from, to);
    }

    /// Stops what plays in `column` and forgets its cells.
    pub(super) fn drop_column_data(&mut self, column: &str, now: Instant) {
        self.end_clip(column, now, false);
        self.columns.remove(column);
        for scene in &mut self.scenes {
            scene.clips.remove(column);
        }
        self.forget_chain(column);
    }

    /// Forgets the cells and what runs in the column of a deleted group.
    pub(super) fn forget_column(&mut self, column: &str) {
        self.hold_effect(column, None, false, Instant::now());
        self.columns.remove(column);
        for scene in &mut self.scenes {
            scene.clips.remove(column);
        }
        for running in &mut self.animations {
            if running.column.as_deref() == Some(column) {
                running.column = None;
            }
        }
        self.forget_chain(column);
    }

    /// Puts `cell` into the cell of `scene` in `column`, or empties it
    /// (FR-442, FR-520).
    // @req FR-442, FR-520
    pub fn set_clip(
        &mut self,
        scene: &str,
        column: &str,
        cell: Option<Cell>,
    ) -> Result<(), EngineError> {
        let index = self.scene_index(scene)?;
        self.check_column(column)?;
        match cell {
            Some(mut cell) => {
                // @req FR-837
                if let Cell::Effect { instance } = &cell {
                    self.instance_index(instance)?;
                }
                for animation in cell.animations() {
                    check_animation(animation)?;
                }
                if let Cell::Clip {
                    script: Some(script),
                    ..
                } = &mut cell
                {
                    let (valid, _) = settle_formula(&script.formula, &script.last_valid, None)?;
                    script.last_valid = valid;
                }
                self.scenes[index].clips.insert(column.to_string(), cell);
            }
            None => {
                self.scenes[index].clips.remove(column);
            }
        }
        Ok(())
    }

    /// Adds `animation` to the clip of `scene` in the column of its target,
    /// replacing one of the same name (FR-442, FR-522).
    // @req FR-442, FR-522
    pub fn add_scene_animation(
        &mut self,
        scene: &str,
        animation: Animation,
    ) -> Result<(), EngineError> {
        check_animation(&animation)?;
        let index = self.scene_index(scene)?;
        let column = column_of(&animation.target, &self.groups);
        if !self.session_columns().iter().any(|(c, _)| c == &column) {
            self.session.free_columns.push(column.clone());
        }
        let bpm = self.show_tempo.bpm;
        let cell = self.scenes[index]
            .clips
            .entry(column)
            .or_insert(Cell::Clip {
                length_beats: 0,
                animations: Vec::new(),
                script: None,
            });
        if !matches!(cell, Cell::Clip { .. }) {
            *cell = Cell::Clip {
                length_beats: 0,
                animations: Vec::new(),
                script: None,
            };
        }
        if let Cell::Clip {
            length_beats,
            animations,
            ..
        } = cell
        {
            match animations.iter_mut().find(|a| a.name == animation.name) {
                Some(existing) => *existing = animation,
                None => animations.push(animation),
            }
            if *length_beats == 0 {
                *length_beats = clip_length(animations, bpm);
            }
        }
        Ok(())
    }

    /// Removes the animation `name` from the clips of the scene `scene`.
    // @req FR-442
    pub fn remove_scene_animation(&mut self, scene: &str, name: &str) -> Result<(), EngineError> {
        let index = self.scene_index(scene)?;
        let clips = &mut self.scenes[index].clips;
        for cell in clips.values_mut() {
            if let Cell::Clip { animations, .. } = cell
                && let Some(position) = animations.iter().position(|a| a.name == name)
            {
                animations.remove(position);
                return Ok(());
            }
        }
        Err(EngineError(format!(
            "the scene '{scene}' has no animation '{name}'"
        )))
    }

    // ---- launches --------------------------------------------------------

    /// Launches the clip of `scene` in `column` at the next moment the
    /// launch quantisation allows; a waiting launch or stop of the column
    /// gives way to it (FR-445, FR-447, FR-523).
    // @req FR-445, FR-447, FR-523, NFR-050
    pub fn launch_clip(
        &mut self,
        column: &str,
        scene: &str,
        now: Instant,
    ) -> Result<(), EngineError> {
        self.check_column(column)?;
        let index = self.scene_index(scene)?;
        let found = self.content(&self.scenes[index], column);
        if !matches!(found, Content::Clip(_)) {
            return Err(EngineError(format!(
                "the scene '{scene}' has no clip in the column '{column}'"
            )));
        }
        let at = self.boundary(now);
        self.columns.entry(column.to_string()).or_default().queued =
            Some((Action::Launch(scene.to_string()), at));
        self.tick(now);
        Ok(())
    }

    /// Launches the row of `scene`: every clip of the row starts and every
    /// stop mark stops its column at the same quantised moment; an empty
    /// cell keeps its column running (FR-448, FR-449, FR-520).
    // @req FR-448, FR-449, FR-520
    pub fn launch_row(&mut self, scene: &str, now: Instant) -> Result<(), EngineError> {
        let index = self.scene_index(scene)?;
        let at = self.boundary(now);
        let row = self.scenes[index].clone();
        for (column, _) in self.session_columns() {
            let action = match self.content(&row, &column) {
                Content::Clip(_) => Action::Launch(row.name.clone()),
                Content::Stop => Action::Stop,
                Content::Empty => continue,
            };
            self.columns.entry(column).or_default().queued = Some((action, at));
        }
        self.pending_row = Some((row.name.clone(), at));
        self.tick(now);
        Ok(())
    }

    /// Stops the clip of `column` at the next moment the launch
    /// quantisation allows (FR-450, FR-447).
    // @req FR-450, FR-447
    pub fn stop_column(&mut self, column: &str, now: Instant) -> Result<(), EngineError> {
        self.check_column(column)?;
        let idle = self
            .columns
            .get(column)
            .is_none_or(|r| r.playing.is_none() && r.queued.is_none());
        if idle {
            return Err(EngineError(format!(
                "nothing plays in the column '{column}'"
            )));
        }
        let at = self.boundary(now);
        self.columns.entry(column.to_string()).or_default().queued = Some((Action::Stop, at));
        self.tick(now);
        Ok(())
    }

    /// Stops every clip and every running animation at once and drops every
    /// waiting launch (FR-451, FR-142).
    // @req FR-451, FR-142
    pub fn stop_all(&mut self, now: Instant) {
        self.pending_row = None;
        // @req FR-913
        self.status_recall = None;
        self.drop_queued_effects();
        let columns: Vec<String> = self.columns.keys().cloned().collect();
        for column in columns {
            if let Some(run) = self.columns.get_mut(&column) {
                run.queued = None;
            }
            self.end_clip(&column, now, true);
        }
        // Stop all also stops what a button started (Q-502).
        // @req FR-835
        self.fade_out_all_effects(now);
        self.prune_animations(now);
        for running in &mut self.animations {
            if !running.stopping {
                running.level = running.level.towards(0.0, now, running.animation.fade_out);
                running.stopping = true;
            }
        }
        self.prune_animations(now);
    }

    /// Carries out the launches and stops that are due at `now`, each at its
    /// own quantised moment; whether one was due.
    // @req FR-445, NFR-050
    pub fn tick(&mut self, now: Instant) -> bool {
        let mut changed = false;
        if let Some((scene, at)) = self.pending_row.clone()
            && at <= now
        {
            self.pending_row = None;
            self.start_row_rest(&scene, at);
            // @req FR-913
            self.status_recall = Some(scene.clone());
            changed = true;
        }
        let due: Vec<(String, Action, Instant)> = self
            .columns
            .iter()
            .filter_map(|(column, run)| match &run.queued {
                Some((action, at)) if *at <= now => Some((column.clone(), action.clone(), *at)),
                _ => None,
            })
            .collect();
        for (column, action, at) in due {
            if let Some(run) = self.columns.get_mut(&column) {
                run.queued = None;
            }
            match action {
                Action::Launch(scene) => self.start_clip(&column, &scene, at),
                Action::Stop => self.end_clip(&column, at, true),
            }
            changed = true;
        }
        changed |= self.tick_effects(now);
        self.sync_chains(now);
        changed
    }

    /// The effect instance of the cell of `scene` in `column`.
    fn cell_effect(scene: &Scene, column: &str) -> Option<String> {
        match scene.clips.get(column) {
            Some(Cell::Effect { instance }) => Some(instance.clone()),
            _ => None,
        }
    }

    /// The effect instances of the row of `scene`.
    fn row_effects(&self, scene: &Scene) -> Vec<String> {
        self.session_columns()
            .iter()
            .filter_map(|(column, _)| Self::cell_effect(scene, column))
            .collect()
    }

    /// Lets the clip of `column` hold `instance`: it starts, or goes on, and
    /// the one held before stops unless another column holds it. A clip
    /// that is launched again restarts.
    // @req FR-837, FR-818
    fn hold_effect(&mut self, column: &str, instance: Option<String>, restart: bool, at: Instant) {
        let run = self.columns.entry(column.to_string()).or_default();
        let before = std::mem::replace(&mut run.instance, instance.clone());
        if let Some(before) = before
            && instance.as_deref() != Some(before.as_str())
            && !self
                .columns
                .values()
                .any(|r| r.instance.as_deref() == Some(before.as_str()))
        {
            self.drop_effect(&before, at);
        }
        if let Some(instance) = instance {
            // A full engine refuses it; the clip then plays without it.
            let _ = self.run_effect(&instance, restart, at);
        }
    }

    /// Drops the columns' hold of the deleted instance `name`.
    pub(super) fn forget_effect_clips(&mut self, name: &str) {
        for scene in &mut self.scenes {
            scene
                .clips
                .retain(|_, cell| !matches!(cell, Cell::Effect { instance } if instance == name));
        }
        for run in self.columns.values_mut() {
            if run.instance.as_deref() == Some(name) {
                run.instance = None;
            }
        }
    }

    /// The values of the row `scene` on fixtures of no group column.
    fn start_row_rest(&mut self, scene: &str, at: Instant) {
        let Ok(index) = self.scene_index(scene) else {
            return;
        };
        let scene = self.scenes[index].clone();
        let grouped: BTreeSet<FixtureId> = self
            .session_columns()
            .iter()
            .flat_map(|(c, _)| self.column_fixtures(c))
            .collect();
        self.apply_values(&scene, |f| !grouped.contains(&f), at, false);
    }

    /// Starts the clip of `scene` in `column` at `at`: its look fades in over
    /// the fade time of the scene, its animations take over from those of
    /// the clip before, and a clip that already plays restarts (FR-443,
    /// FR-523).
    // @req FR-443, FR-523, FR-108, FR-109
    fn start_clip(&mut self, column: &str, scene: &str, at: Instant) {
        let Ok(index) = self.scene_index(scene) else {
            return;
        };
        let scene = self.scenes[index].clone();
        let fixtures = self.column_fixtures(column);
        let priors: Vec<((FixtureId, Attribute), Option<f32>)> = scene
            .values
            .iter()
            .filter(|v| fixtures.contains(&v.fixture))
            .map(|v| {
                let key = (v.fixture, v.attribute);
                (key, self.values.get(&key).map(|value| value.level.0))
            })
            .collect();
        let restart = self
            .columns
            .get(column)
            .is_some_and(|r| r.playing.as_deref() == Some(&scene.name));
        let order = self.apply_values(&scene, |f| fixtures.contains(&f), at, false);
        let animations = scene
            .clips
            .get(column)
            .map(|c| c.animations().to_vec())
            .unwrap_or_default();
        let fade = Duration::from_millis(u64::from(scene.fade_ms));
        self.take_over_column(column, &animations, &scene.name, fade, at);
        if restart {
            for running in &mut self.animations {
                if running.column.as_deref() == Some(column) && !running.stopping {
                    running.phase = 0.0;
                    running.anchor = at;
                }
            }
        }
        let run = self.columns.entry(column.to_string()).or_default();
        for (key, prior) in priors {
            run.restore.entry(key).or_insert(prior);
        }
        if !fixtures.is_empty() {
            run.orders.push(order);
        }
        let instance = Self::cell_effect(&scene, column);
        run.playing = Some(scene.name);
        run.start = Some(at);
        run.ended = None;
        self.hold_effect(column, instance, restart, at);
    }

    /// Ends the clip of `column` at `at`: its animations fade out over their
    /// fade-out time and, with `restore`, the attributes its looks set
    /// return to the values before them over the scene's fade time (FR-459).
    // @req FR-459, FR-450
    fn end_clip(&mut self, column: &str, at: Instant, restore: bool) {
        let Some(run) = self.columns.get_mut(column) else {
            return;
        };
        let playing = run.playing.take();
        if playing.is_some() {
            run.ended = Some(at);
        }
        run.start = None;
        let replaced = std::mem::take(&mut run.restore);
        let orders = std::mem::take(&mut run.orders);
        self.hold_effect(column, None, false, at);
        for running in &mut self.animations {
            if running.column.as_deref() == Some(column) && !running.stopping {
                running.level = running.level.towards(0.0, at, running.animation.fade_out);
                running.stopping = true;
            }
        }
        if !restore || replaced.is_empty() {
            return;
        }
        let fade = playing
            .and_then(|name| self.scenes.iter().find(|s| s.name == name))
            .map_or(Duration::ZERO, |s| {
                Duration::from_millis(u64::from(s.fade_ms))
            });
        self.order += 1;
        let order = self.order;
        for (key, prior) in replaced {
            let ours = self
                .values
                .get(&key)
                .is_some_and(|v| orders.contains(&v.order));
            if !ours {
                continue;
            }
            let from = self.current(key, at);
            self.values.insert(
                key,
                Value {
                    level: Percent(prior.unwrap_or(0.0)),
                    order,
                },
            );
            self.origins.remove(&key);
            if fade.is_zero() || key.1.is_stepped() {
                self.fades.remove(&key);
            } else {
                self.fades.insert(
                    key,
                    Fade {
                        from,
                        start: at,
                        delay: Duration::ZERO,
                        duration: fade,
                        curve: Curve::Linear,
                        order,
                    },
                );
            }
        }
    }

    /// Lets `animations` take over the column from the clip before over
    /// `fade`: animations only in the old clip fade out, those only in the
    /// new one fade in, and those in both keep their phase (FR-443).
    // @req FR-443, FR-108, FR-109
    fn take_over_column(
        &mut self,
        column: &str,
        animations: &[Animation],
        scene: &str,
        fade: Duration,
        at: Instant,
    ) {
        for running in &mut self.animations {
            let kept = animations.iter().any(|a| a.name == running.animation.name);
            if running.column.as_deref() == Some(column) && !running.stopping && !kept {
                running.level = running.level.towards(0.0, at, fade);
                running.stopping = true;
            }
        }
        let speed = self.speed_master.0;
        for animation in animations {
            let index = self.animations.iter().position(|r| {
                !r.stopping
                    && r.column.as_deref() == Some(column)
                    && r.animation.name == animation.name
            });
            match index {
                Some(index) => {
                    self.order += 1;
                    let order = self.order;
                    let running = &mut self.animations[index];
                    running.set_rate(cycle_rate(animation, speed), at);
                    running.size = running.size.towards(animation.size, at, fade);
                    running.animation = animation.clone();
                    running.order = order;
                    running.scene = Some(scene.to_string());
                }
                None => {
                    let level = Ramp {
                        from: 0.0,
                        to: 1.0,
                        start: at,
                        duration: fade,
                    };
                    self.launch(
                        animation.clone(),
                        level,
                        Some(scene.to_string()),
                        Some(column.to_string()),
                        at,
                    );
                }
            }
        }
    }

    /// The clips of a scene recalled from a scene button or crossfader:
    /// each column with a clip takes it over, and what only the scene
    /// before holds fades out over `fade` (FR-521, FR-108, FR-109).
    // @req FR-521, FR-108, FR-109
    pub(super) fn recall_clips(&mut self, scene: &Scene, fade: Duration, now: Instant) {
        self.prune_animations(now);
        // The instances of the scene that is replaced and those of the clips
        // that play; `current_scene` is still the one before.
        // @req FR-819
        let mut before: Vec<String> = self
            .columns
            .values()
            .filter_map(|r| r.instance.clone())
            .collect();
        if let Some(current) = &self.current_scene
            && let Ok(index) = self.scene_index(current)
        {
            before.extend(self.row_effects(&self.scenes[index]));
        }
        let after = self.row_effects(scene);
        for (column, _) in self.session_columns() {
            let instance = Self::cell_effect(scene, &column);
            self.columns.entry(column.clone()).or_default().instance = instance;
            match self.content(scene, &column) {
                Content::Clip(animations) => {
                    self.take_over_column(&column, &animations, &scene.name, fade, now);
                    let run = self.columns.entry(column).or_default();
                    run.playing = Some(scene.name.clone());
                    run.start = Some(now);
                    run.ended = None;
                    run.restore.clear();
                    run.orders.clear();
                }
                Content::Stop | Content::Empty => {
                    self.take_over_column(&column, &[], &scene.name, fade, now);
                    if let Some(run) = self.columns.get_mut(&column) {
                        if run.playing.take().is_some() {
                            run.ended = Some(now);
                        }
                        run.start = None;
                        run.restore.clear();
                        run.orders.clear();
                    }
                }
            }
        }
        self.prune_animations(now);
        for name in before.iter().filter(|n| !after.contains(n)) {
            self.drop_effect(name, now);
        }
        // Those of both scenes go on; they count as changed now, so that
        // they win over the values the scene sets.
        for name in &after {
            let _ = self.run_effect(name, false, now);
        }
    }

    /// The scene whose clip plays in `column`.
    pub fn playing(&self, column: &str) -> Option<&str> {
        self.columns.get(column)?.playing.as_deref()
    }

    /// The Session page as devices show it at `now`.
    // @req FR-446, FR-452, FR-454, FR-455
    pub fn session_state(&self, now: Instant) -> SessionState {
        let at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64() * 1000.0);
        let columns = self
            .session_columns()
            .into_iter()
            .map(|(name, group)| {
                let run = self.columns.get(&name);
                ColumnState {
                    playing: run.and_then(|r| r.playing.clone()),
                    started_beat: run.and_then(|r| r.start).map(|t| self.beat_at(t)),
                    queued: run
                        .and_then(|r| r.queued.as_ref())
                        .map(|(action, at)| Queued {
                            scene: match action {
                                Action::Launch(scene) => Some(scene.clone()),
                                Action::Stop => None,
                            },
                            beat: self.beat_at(*at),
                        }),
                    name,
                    group,
                }
            })
            .collect();
        SessionState {
            quantise: self.session.quantise,
            beat: self.beat_at(now),
            at_ms,
            columns,
            chains: self.session.chains.clone(),
            presets: self.session.presets.clone(),
            phases: self.device_phases(now),
        }
    }

    /// Loads the session settings of a project; nothing plays. The show
    /// tempo is loaded with the project (FR-381).
    pub(super) fn load_session(&mut self, session: &Session) {
        self.session = session.clone();
        self.columns.clear();
        self.pending_row = None;
        self.clock = Clock::default();
        self.chain_runs.clear();
        self.chain_epoch = None;
        if let Ok(mut glides) = self.glides.lock() {
            glides.clear();
        }
    }
}
