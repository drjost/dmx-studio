//! The Session page as show data on the engine (ADR-0061): one
//! column per group plus free columns, one row per scene, one clip per
//! column, launches quantised on the beat of the show tempo.

use std::collections::{BTreeSet, HashMap};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{
    Attribute, Curve, Engine, EngineError, Fade, FixtureId, PaletteChange, Percent, Scene, Split,
    Value, free_name, is_colour,
};

/// Beats in one bar (FR-381, FR-455).
const BEATS_PER_BAR: f64 = 4.0;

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
    /// Stops the column when the row is launched (FR-520).
    Stop,
    /// A clip that is an effect instance, which runs while it plays
    /// (FR-837).
    Effect { instance: String },
    /// A clip that makes a palette the master palette, with its Cut or Fade
    /// (FR-950).
    Palette {
        palette: String,
        change: PaletteChange,
    },
}

/// The settings of the Session page that the project keeps (ADR-0061).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Session {
    pub quantise: Quantise,
    /// The columns that belong to no group, in their order (FR-441).
    #[serde(default)]
    pub free_columns: Vec<String>,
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
}

impl Default for SessionState {
    fn default() -> Self {
        SessionState {
            quantise: Quantise::default(),
            beat: 0.0,
            at_ms: 0.0,
            columns: Vec::new(),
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

/// The value that a look clip replaced.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Prior {
    level: Option<f32>,
    /// Whether the operator had set it (FR-1633).
    by_operator: bool,
}

/// What runs in one column (ADR-0061).
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct ColumnRun {
    playing: Option<String>,
    /// The effect instance the column's clip runs (FR-837).
    instance: Option<String>,
    start: Option<Instant>,
    queued: Option<(Action, Instant)>,
    /// The values the look clips of the column replaced (FR-459).
    restore: HashMap<(FixtureId, Attribute), Prior>,
    /// The colour names the fixtures showed before the look clips.
    names: HashMap<FixtureId, Option<String>>,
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
    Clip,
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

/// Whether `scene` has values for one of `fixtures`: its look clip.
// @req FR-522
fn has_look(scene: &Scene, fixtures: &[FixtureId]) -> bool {
    scene.values.iter().any(|v| fixtures.contains(&v.fixture))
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
            Some(Cell::Effect { .. } | Cell::Palette { .. }) => Content::Clip,
            None if has_look(scene, &self.column_fixtures(column)) => Content::Clip,
            None => Content::Empty,
        }
    }

    // ---- tempo -------------------------------------------------------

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
        // @req FR-1074
        self.action_names(|named| {
            if let crate::layouts::Named::Column(column) = named
                && column == from
            {
                *column = to.to_string();
            }
        });
        for link in self.button_links_mut() {
            if let crate::layouts::Link::Clip { column, .. }
            | crate::layouts::Link::StopColumn { column } = link
                && column == from
            {
                *column = to.to_string();
            }
        }
        for scene in &mut self.scenes {
            if let Some(cell) = scene.clips.remove(from) {
                scene.clips.insert(to.to_string(), cell);
            }
        }
        if let Some(run) = self.columns.remove(from) {
            self.columns.insert(to.to_string(), run);
        }
    }

    /// Stops what plays in `column` and forgets its cells.
    pub(super) fn drop_column_data(&mut self, column: &str, now: Instant) {
        self.end_clip(column, now, false);
        self.columns.remove(column);
        for scene in &mut self.scenes {
            scene.clips.remove(column);
        }
    }

    /// Forgets the cells and what runs in the column of a deleted group.
    pub(super) fn forget_column(&mut self, column: &str) {
        self.hold_effect(column, None, false, Instant::now());
        self.columns.remove(column);
        for scene in &mut self.scenes {
            scene.clips.remove(column);
        }
    }

    /// Puts `cell` into the cell of `scene` in `column`, or empties it
    /// (FR-837, FR-520).
    // @req FR-837, FR-520
    pub fn set_clip(
        &mut self,
        scene: &str,
        column: &str,
        cell: Option<Cell>,
    ) -> Result<(), EngineError> {
        let index = self.scene_index(scene)?;
        self.check_column(column)?;
        match cell {
            Some(cell) => {
                // @req FR-837
                if let Cell::Effect { instance } = &cell {
                    self.instance_index(instance)?;
                }
                // @req FR-950
                if let Cell::Palette { palette, .. } = &cell
                    && !self.palettes().iter().any(|p| &p.name == palette)
                {
                    return Err(EngineError(format!("there is no palette '{palette}'")));
                }
                self.scenes[index].clips.insert(column.to_string(), cell);
            }
            None => {
                self.scenes[index].clips.remove(column);
            }
        }
        Ok(())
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
        if !matches!(found, Content::Clip) {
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
                Content::Clip => Action::Launch(row.name.clone()),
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

    /// Stops every clip and every effect at once and drops every
    /// waiting launch (FR-451, FR-991).
    // @req FR-451, FR-991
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
        // @req FR-991
        self.fade_out_all_effects(now);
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
        let mut recalled = changed;
        for (column, action, at) in due {
            if let Some(run) = self.columns.get_mut(&column) {
                run.queued = None;
            }
            match action {
                Action::Launch(scene) => {
                    self.start_clip(&column, &scene, at);
                    recalled = true;
                }
                Action::Stop => self.end_clip(&column, at, true),
            }
            changed = true;
        }
        // @req FR-1061: the row or clips that just started were the recall.
        if recalled {
            self.next_instant = false;
        }
        changed |= self.tick_effects(now);
        // @req FR-1122
        changed |= self.tick_controls(now);
        // @req FR-1128, FR-1139
        changed |= self.end_scene_fade(now);
        self.end_light_fades(now);
        self.settle_masters();
        changed
    }

    /// Switches the master palette as the cell of `scene` in `column` says.
    // @req FR-950
    fn switch_by_cell(&mut self, scene: &Scene, column: &str, at: Instant) {
        if let Some(Cell::Palette { palette, change }) = scene.clips.get(column) {
            // A palette that is gone leaves the master as it is.
            let _ = self.switch_master(palette, Some(*change), at);
        }
    }

    /// The effect instance of the cell of `scene` in `column`.
    fn cell_effect(scene: &Scene, column: &str) -> Option<String> {
        match scene.clips.get(column) {
            Some(Cell::Effect { instance }) => Some(instance.clone()),
            _ => None,
        }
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

    /// Keeps the clips and the columns' hold of a renamed instance.
    pub(super) fn rename_effect_clips(&mut self, from: &str, to: &str) {
        for cell in self.scenes.iter_mut().flat_map(|s| s.clips.values_mut()) {
            if let Cell::Effect { instance } = cell
                && instance == from
            {
                *instance = to.to_string();
            }
        }
        for run in self.columns.values_mut() {
            if run.instance.as_deref() == Some(from) {
                run.instance = Some(to.to_string());
            }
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
        self.start_look(&scene, |f| !grouped.contains(&f), at);
    }

    /// Fades the look of `scene` in on the fixtures that `keep` accepts; the
    /// order of its values.
    // @req FR-1123, FR-1634
    fn start_look(&mut self, scene: &Scene, keep: impl Fn(FixtureId) -> bool, at: Instant) -> u64 {
        let held = scene.values.iter().filter(|v| keep(v.fixture));
        let keys: Vec<_> = held.map(|v| (v.fixture, v.attribute)).collect();
        let split = self.look_split(scene, false);
        self.fade_clip(keys, split, scene.timing.curve, at, |engine| {
            engine.apply_values(scene, &keep, at, false)
        })
    }

    /// Starts the clip of `scene` in `column` at `at`: its look fades in over
    /// the fade time of the scene, and a clip that already plays restarts (FR-443,
    /// FR-523).
    // @req FR-443, FR-523, FR-1123
    fn start_clip(&mut self, column: &str, scene: &str, at: Instant) {
        let Ok(index) = self.scene_index(scene) else {
            return;
        };
        let scene = self.scenes[index].clone();
        let fixtures = self.column_fixtures(column);
        let priors: Vec<((FixtureId, Attribute), Prior)> = scene
            .values
            .iter()
            .filter(|v| fixtures.contains(&v.fixture))
            .map(|v| {
                let key = (v.fixture, v.attribute);
                let prior = Prior {
                    level: self.set_level(key),
                    by_operator: self.set_by_operator.contains(&key),
                };
                (key, prior)
            })
            .collect();
        let names: Vec<(FixtureId, Option<String>)> = fixtures
            .iter()
            .map(|id| (*id, self.showing.get(id).cloned()))
            .collect();
        let restart = self
            .columns
            .get(column)
            .is_some_and(|r| r.playing.as_deref() == Some(&scene.name));
        let order = self.start_look(&scene, |f| fixtures.contains(&f), at);
        let run = self.columns.entry(column.to_string()).or_default();
        for (key, prior) in priors {
            run.restore.entry(key).or_insert(prior);
        }
        for (id, name) in names {
            run.names.entry(id).or_insert(name);
        }
        if !fixtures.is_empty() {
            run.orders.push(order);
        }
        let instance = Self::cell_effect(&scene, column);
        let column_scene = &scene.name.clone();
        run.playing = Some(scene.name);
        run.start = Some(at);
        self.hold_effect(column, instance, restart, at);
        if let Ok(index) = self.scene_index(column_scene) {
            let scene = self.scenes[index].clone();
            self.switch_by_cell(&scene, column, at);
        }
    }

    /// Ends the clip of `column` at `at`: its effect stops and, with
    /// `restore`, the attributes its looks set
    /// return to the values before them over the scene's fade time (FR-459).
    // @req FR-459, FR-450
    fn end_clip(&mut self, column: &str, at: Instant, restore: bool) {
        let Some(run) = self.columns.get_mut(column) else {
            return;
        };
        let playing = run.playing.take();
        run.start = None;
        let replaced = std::mem::take(&mut run.restore);
        let orders = std::mem::take(&mut run.orders);
        let names = std::mem::take(&mut run.names);
        self.hold_effect(column, None, false, at);
        if !restore || replaced.is_empty() {
            return;
        }
        let fade = playing
            .and_then(|name| self.scenes.iter().find(|s| s.name == name))
            .map_or(Duration::ZERO, |s| {
                Duration::from_millis(u64::from(s.fade_ms))
            });
        let keys: Vec<_> = replaced.keys().copied().collect();
        let split = Split {
            delay: Duration::ZERO,
            fade,
        };
        self.fade_clip(keys, split, Curve::Linear, at, |engine| {
            engine.give_back(replaced, &orders, &names, fade, at);
        });
    }

    /// Returns the attributes that the looks of a clip set in `orders` to the
    /// values before them.
    // @req FR-459
    fn give_back(
        &mut self,
        replaced: HashMap<(FixtureId, Attribute), Prior>,
        orders: &[u64],
        names: &HashMap<FixtureId, Option<String>>,
        fade: Duration,
        at: Instant,
    ) {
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
            // A fixture that showed a colour name shows it again.
            if is_colour(key.1) {
                match names.get(&key.0).cloned().flatten() {
                    Some(name) => self.showing.insert(key.0, name),
                    None => self.showing.remove(&key.0),
                };
            }
            // No value stays no value (FR-1605).
            if prior.level.is_none() && self.is_virtual(key) {
                self.unset(key);
                continue;
            }
            if prior.by_operator {
                self.set_by_operator.insert(key);
            }
            let from = self.current(key, at);
            self.values.insert(
                key,
                Value {
                    level: Percent(prior.level.unwrap_or(0.0)),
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

    /// The clips of a recalled scene (FR-443): each column with a clip takes
    /// it over, a stop mark stops its column, and every other column goes on
    /// (FR-1121).
    // @req FR-443, FR-1121, FR-1123
    pub(super) fn recall_clips(&mut self, scene: &Scene, now: Instant) {
        for (column, _) in self.session_columns() {
            match self.content(scene, &column) {
                Content::Stop => self.end_clip(&column, now, false),
                Content::Clip => {
                    let instance = Self::cell_effect(scene, &column);
                    let run = self.columns.entry(column.clone()).or_default();
                    run.playing = Some(scene.name.clone());
                    run.start = Some(now);
                    run.restore.clear();
                    run.names.clear();
                    run.orders.clear();
                    if let Some(name) = instance {
                        run.instance = Some(name.clone());
                        // A full engine refuses it.
                        let _ = self.run_effect(&name, false, now);
                    }
                    // @req FR-950
                    self.switch_by_cell(scene, &column, now);
                }
                Content::Empty => {}
            }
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
        }
    }

    /// Loads the session settings of a project; nothing plays. The show
    /// tempo is loaded with the project (FR-381).
    pub(super) fn load_session(&mut self, session: &Session) {
        self.session = session.clone();
        self.columns.clear();
        self.pending_row = None;
        self.clock = Clock::default();
    }
}
