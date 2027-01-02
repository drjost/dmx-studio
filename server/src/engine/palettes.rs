//! Colour palettes (ADR-0121): a list of colour names that all palettes
//! share, one master palette that resolves them, and the references to names
//! in scenes, fixtures and effect steps.

use std::collections::{BTreeSet, HashMap};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{
    Cell, Curve, Engine, EngineError, Fade, Fixture, FixtureId, Palette, PaletteColour, Percent,
    Rgb, Step, Value, colour_levels, fade_point, free_name, is_colour,
};
use crate::layouts::{Control, Link};

/// The colour names of a new show (FR-930).
pub const DEFAULT_COLOUR_NAMES: [&str; 6] = [
    "Primary 1",
    "Primary 2",
    "Secondary",
    "Accent",
    "Highlight",
    "Background",
];

/// The fade time of a switch while the show has none of its own (FR-934).
pub const DEFAULT_FADE_MS: u32 = 2000;

/// The shortest and longest fade time of a switch (FR-934).
const FADE_MS: (u32, u32) = (100, 30_000);

/// The colour a new colour name gets.
const NEW_COLOUR: Rgb = Rgb {
    red: 100.0,
    green: 100.0,
    blue: 100.0,
};

/// How a switch of the master palette changes the colours (FR-934).
// @req FR-934
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PaletteChange {
    /// Fade over `fade_ms` if set, else cut.
    pub fade: bool,
    /// The fade time in milliseconds, 100 to 30000.
    pub fade_ms: u32,
}

impl Default for PaletteChange {
    fn default() -> Self {
        PaletteChange {
            fade: true,
            fade_ms: DEFAULT_FADE_MS,
        }
    }
}

impl PaletteChange {
    /// The time the change takes.
    fn duration(self) -> Duration {
        if self.fade {
            Duration::from_millis(u64::from(self.fade_ms))
        } else {
            Duration::ZERO
        }
    }

    fn check(self) -> Result<Self, EngineError> {
        if self.fade && !(FADE_MS.0..=FADE_MS.1).contains(&self.fade_ms) {
            return Err(EngineError(
                "the fade time of a palette switch must be from 0.1 to 30 seconds".into(),
            ));
        }
        Ok(self)
    }
}

/// The colour names, the palettes and what each name shows.
#[derive(Clone, Debug, Default)]
pub(super) struct Palettes {
    /// The colour names all palettes share, in their order (FR-930).
    pub(super) names: Vec<String>,
    /// The colours of each palette, in the order of `names`.
    pub(super) list: Vec<Palette>,
    /// The master palette; some while there is a palette (FR-931).
    pub(super) master: Option<String>,
    /// The panel's Cut or Fade (FR-934).
    pub(super) change: PaletteChange,
    /// The colour each name shows: that of the master palette, or the one
    /// it showed before the master lacked it (FR-935).
    pub(super) shown: HashMap<String, Rgb>,
    /// The fade of the last switch.
    blend: Option<Blend>,
}

#[derive(Clone, Debug)]
struct Blend {
    start: Instant,
    duration: Duration,
    /// The colour each changing name showed when the switch began.
    from: HashMap<String, Rgb>,
}

impl Palettes {
    /// A show without palettes: the default names (FR-930).
    pub(super) fn new() -> Self {
        Palettes {
            names: DEFAULT_COLOUR_NAMES.map(str::to_string).to_vec(),
            ..Palettes::default()
        }
    }

    /// The palettes of a loaded show, in order (FR-931, FR-952).
    pub(super) fn load(
        names: &[String],
        palettes: &[Palette],
        master: Option<&str>,
        change: PaletteChange,
        kept: &[PaletteColour],
    ) -> Self {
        let mut all: Vec<String> = Vec::new();
        let listed = palettes.iter().flat_map(|p| &p.colours).map(|c| &c.name);
        for name in names.iter().chain(listed) {
            if !all.contains(name) {
                all.push(name.clone());
            }
        }
        if all.is_empty() && palettes.is_empty() {
            all = DEFAULT_COLOUR_NAMES.map(str::to_string).to_vec();
        }
        let master = palettes
            .iter()
            .find(|p| Some(p.name.as_str()) == master)
            .or_else(|| palettes.first())
            .map(|p| p.name.clone());
        let mut loaded = Palettes {
            names: all,
            list: palettes.to_vec(),
            master,
            change: change.check().unwrap_or_default(),
            shown: kept.iter().map(|c| (c.name.clone(), c.colour)).collect(),
            blend: None,
        };
        loaded.sort();
        let master: Vec<PaletteColour> = loaded
            .master_palette()
            .map(|p| p.colours.clone())
            .unwrap_or_default();
        loaded
            .shown
            .extend(master.into_iter().map(|c| (c.name, c.colour)));
        loaded
    }

    fn master_palette(&self) -> Option<&Palette> {
        self.list
            .iter()
            .find(|p| Some(&p.name) == self.master.as_ref())
    }

    /// Puts the colours of every palette into the order of the names.
    fn sort(&mut self) {
        let names = &self.names;
        for palette in &mut self.list {
            palette
                .colours
                .sort_by_key(|c| names.iter().position(|n| *n == c.name));
        }
    }

    /// The colour `name` shows at `now`, on its way through a fade.
    fn colour_at(&self, name: &str, now: Instant) -> Option<Rgb> {
        let target = *self.shown.get(name)?;
        let Some((blend, from)) = self.blending(name, now) else {
            return Some(target);
        };
        let point = |from: f32, to: f32| blend.point(from, to, now);
        Some(Rgb {
            red: point(from.red, target.red),
            green: point(from.green, target.green),
            blue: point(from.blue, target.blue),
        })
    }

    /// The fade `name` is in at `now`, with the colour it comes from.
    fn blending(&self, name: &str, now: Instant) -> Option<(&Blend, Rgb)> {
        let blend = self.blend.as_ref()?;
        if now.saturating_duration_since(blend.start) >= blend.duration {
            return None;
        }
        blend.from.get(name).map(|&from| (blend, from))
    }
}

impl Blend {
    fn point(&self, from: f32, to: f32, now: Instant) -> f32 {
        fade_point(
            from,
            to,
            Duration::ZERO,
            self.duration,
            Curve::Linear,
            now.saturating_duration_since(self.start),
        )
    }
}

/// The first of "`stem` N", "`stem` N+1", ... that is not in `taken`.
fn numbered(stem: &str, from: usize, taken: &[&str]) -> String {
    (from..)
        .map(|n| format!("{stem} {n}"))
        .find(|name| !taken.contains(&name.as_str()))
        .expect("there is always a free number")
}

fn no_palette(name: &str) -> EngineError {
    EngineError(format!("there is no palette '{name}'"))
}

fn no_name(name: &str) -> EngineError {
    EngineError(format!("there is no colour name '{name}'"))
}

/// Whether `step` of a colour list refers to the colour name `name`.
fn step_names(step: &Step, name: &str) -> bool {
    match step {
        Step::Name(n) => n == name,
        Step::Palette(reference) => reference.colour == name,
        Step::Colour(_) => false,
    }
}

impl Engine {
    /// The palettes of the show.
    pub fn palettes(&self) -> &[Palette] {
        &self.palettes.list
    }

    /// The colour names all palettes share, in their order.
    // @req FR-930
    pub fn colour_names(&self) -> &[String] {
        &self.palettes.names
    }

    /// The name of the master palette; none while there is no palette.
    // @req FR-931
    pub fn master_palette(&self) -> Option<&str> {
        self.palettes.master.as_deref()
    }

    /// The panel's Cut or Fade.
    pub fn palette_change(&self) -> PaletteChange {
        self.palettes.change
    }

    /// The colour each name shows, in the order of the names; during a
    /// fade, the colour it is heading to.
    // @req FR-932, FR-935
    pub fn shown_colours(&self) -> Vec<PaletteColour> {
        self.table(None)
    }

    /// The colour of each name at `now`, or the colour it is heading to.
    pub(super) fn table(&self, now: Option<Instant>) -> Vec<PaletteColour> {
        let palettes = &self.palettes;
        palettes
            .names
            .iter()
            .filter_map(|name| {
                let colour = match now {
                    Some(now) => palettes.colour_at(name, now),
                    None => palettes.shown.get(name).copied(),
                };
                colour.map(|colour| PaletteColour {
                    name: name.clone(),
                    colour,
                })
            })
            .collect()
    }

    /// The level of a stored colour value of a scene during a fade of the
    /// master palette: a fixture that refers to a name is on its way.
    // @req FR-933, FR-934
    pub(super) fn blended(
        &self,
        colours: &[super::SceneColour],
        fixture: FixtureId,
        attribute: super::Attribute,
        stored: f32,
        now: Instant,
    ) -> f32 {
        if self.palettes.blend.is_none() || !is_colour(attribute) {
            return stored;
        }
        let Some((blend, from)) = colours
            .iter()
            .find(|c| c.fixture == fixture)
            .and_then(|c| self.palettes.blending(&c.colour, now))
        else {
            return stored;
        };
        self.fixtures
            .iter()
            .find(|f| f.id == fixture)
            .and_then(|f| {
                colour_levels(f, from)
                    .into_iter()
                    .find(|(a, _)| *a == attribute)
            })
            .map_or(stored, |(_, level)| blend.point(level, stored, now))
    }

    /// The colour the name shows, for a new reference to it.
    fn shown_colour(&self, name: &str) -> Result<Rgb, EngineError> {
        if !self.palettes.names.iter().any(|n| n == name) {
            return Err(no_name(name));
        }
        self.palettes
            .shown
            .get(name)
            .copied()
            .ok_or_else(|| EngineError(format!("the master palette has no colour for '{name}'")))
    }

    fn palette_index(&self, name: &str) -> Result<usize, EngineError> {
        self.palettes
            .list
            .iter()
            .position(|p| p.name == name)
            .ok_or_else(|| no_palette(name))
    }

    fn name_index(&self, name: &str) -> Result<usize, EngineError> {
        self.palettes
            .names
            .iter()
            .position(|n| n == name)
            .ok_or_else(|| no_name(name))
    }

    /// The position of `colour` in the palette `palette`.
    fn colour_index(&self, palette: &str, colour: &str) -> Result<(usize, usize), EngineError> {
        let p = self.palette_index(palette)?;
        let c = self.palettes.list[p]
            .colours
            .iter()
            .position(|c| c.name == colour)
            .ok_or_else(|| EngineError(format!("palette '{palette}' has no colour '{colour}'")))?;
        Ok((p, c))
    }

    /// The trimmed palette name, if no other palette has it.
    // @req FR-226, FR-940
    fn free_palette_name(&self, name: &str, current: Option<&str>) -> Result<String, EngineError> {
        let names: Vec<&str> = self.palettes.list.iter().map(|p| p.name.as_str()).collect();
        free_name("palette", &names, name, current)
    }

    /// The trimmed colour name, if no other colour name is it.
    // @req FR-940
    fn free_colour_name(&self, name: &str, current: Option<&str>) -> Result<String, EngineError> {
        let names: Vec<&str> = self.palettes.names.iter().map(String::as_str).collect();
        free_name("colour", &names, name, current)
    }

    /// Adds `palette` behind the others; the first becomes the master.
    // @req FR-931
    fn push_palette(&mut self, palette: Palette) {
        let first = self.palettes.list.is_empty();
        let name = palette.name.clone();
        self.palettes.list.push(palette);
        self.palettes.sort();
        if first {
            self.palettes.master = Some(name);
            self.follow_master(Duration::ZERO, Instant::now());
        }
    }

    /// Stores the colours `colours` as the palette `name`; new colour names
    /// are added to the shared names.
    // @req FR-930, FR-946, FR-226
    pub fn save_palette(
        &mut self,
        name: &str,
        colours: &[PaletteColour],
    ) -> Result<(), EngineError> {
        let name = self.free_palette_name(name, None)?;
        let mut checked: Vec<PaletteColour> = Vec::new();
        for colour in colours {
            let names: Vec<&str> = checked.iter().map(|c| c.name.as_str()).collect();
            checked.push(PaletteColour {
                name: free_name("colour", &names, &colour.name, None)?,
                colour: colour.colour,
            });
        }
        for colour in &checked {
            if !self.palettes.names.contains(&colour.name) {
                self.palettes.names.push(colour.name.clone());
            }
        }
        self.push_palette(Palette {
            name,
            colours: checked,
        });
        self.sync_default();
        Ok(())
    }

    /// Adds a palette with a free name and the colours of the master
    /// palette; returns its name.
    // @req FR-946
    pub fn new_palette(&mut self) -> String {
        let taken: Vec<&str> = self.palettes.list.iter().map(|p| p.name.as_str()).collect();
        let name = numbered("Palette", taken.len() + 1, &taken);
        let colours = self
            .palettes
            .master_palette()
            .map(|p| p.colours.clone())
            .unwrap_or_default();
        self.push_palette(Palette {
            name: name.clone(),
            colours,
        });
        name
    }

    /// Adds a copy of the palette `name` with a free name; returns it.
    // @req FR-947
    pub fn duplicate_palette(&mut self, name: &str) -> Result<String, EngineError> {
        let index = self.palette_index(name)?;
        let copy = format!("{name} copy");
        let taken: Vec<&str> = self.palettes.list.iter().map(|p| p.name.as_str()).collect();
        let copy = if taken.contains(&copy.as_str()) {
            numbered(&copy, 2, &taken)
        } else {
            copy
        };
        let colours = self.palettes.list[index].colours.clone();
        self.push_palette(Palette {
            name: copy.clone(),
            colours,
        });
        Ok(copy)
    }

    /// Gives the palette `from` the name `to` and renames it in every
    /// button and Session cell that switches to it.
    // @req FR-940, FR-226
    pub fn rename_palette(&mut self, from: &str, to: &str) -> Result<(), EngineError> {
        let index = self.palette_index(from)?;
        let to = self.free_palette_name(to, Some(from))?;
        for link in self.links_mut() {
            if let Link::Palette { palette, .. } | Link::MasterPalette { palette, .. } = link
                && palette == from
            {
                palette.clone_from(&to);
            }
        }
        // @req FR-1074
        self.action_names(|named| {
            if let crate::layouts::Named::Palette(palette) = named
                && palette == from
            {
                palette.clone_from(&to);
            }
        });
        for cell in self.scenes.iter_mut().flat_map(|s| s.clips.values_mut()) {
            if let Cell::Palette { palette, .. } = cell
                && palette == from
            {
                palette.clone_from(&to);
            }
        }
        if self.palettes.master.as_deref() == Some(from) {
            self.palettes.master = Some(to.clone());
        }
        self.rename_palette_parts(from, Some(&to));
        self.palettes.list[index].name = to;
        Ok(())
    }

    /// The controls and Session cells that switch to the palette `name`.
    fn palette_users(&self, name: &str) -> Vec<String> {
        let switches = |c: &&Control| {
            c.link
                .iter()
                .chain(&c.targets)
                .any(|l| matches!(l, Link::MasterPalette { palette, .. } if palette == name))
                // @req FR-1074
                || c.press.iter().chain(&c.release).any(|a| {
                    matches!(a, crate::layouts::Action::MasterPalette { palette, .. } if palette == name)
                })
        };
        let controls = self
            .layouts
            .iter()
            .flat_map(|l| &l.pages)
            .flat_map(|p| &p.controls)
            .filter(switches)
            .map(|c| format!("the control '{}'", c.name));
        let cells = self.scenes.iter().flat_map(|scene| {
            scene
                .clips
                .iter()
                .filter(|(_, c)| matches!(c, Cell::Palette { palette, .. } if palette == name))
                .map(|(column, _)| format!("the Session cell of '{}' in '{column}'", scene.name))
        });
        controls.chain(cells).collect()
    }

    /// Deletes the palette `name`. The master palette, and one that a
    /// control or a Session cell switches to, only if `confirmed` is set;
    /// otherwise the error names these uses.
    // @req FR-948
    pub fn delete_palette(
        &mut self,
        name: &str,
        confirmed: bool,
        now: Instant,
    ) -> Result<(), EngineError> {
        let index = self.palette_index(name)?;
        let is_master = self.palettes.master.as_deref() == Some(name);
        if !confirmed {
            let mut users = self.palette_users(name);
            if is_master {
                users.insert(0, "the show as its master palette".into());
            }
            if !users.is_empty() {
                return Err(EngineError(format!(
                    "palette '{name}' is used by {}; confirm to delete it",
                    users.join(", ")
                )));
            }
        }
        self.palettes.list.remove(index);
        let next = self.palettes.list.first().map(|p| p.name.clone());
        if is_master {
            self.palettes.master.clone_from(&next);
            self.follow_master(self.palettes.change.duration(), now);
        }
        for control in self
            .layouts
            .iter_mut()
            .flat_map(|l| &mut l.pages)
            .flat_map(|p| &mut p.controls)
        {
            let gone =
                |l: &Link| matches!(l, Link::MasterPalette { palette, .. } if palette == name);
            control.targets.retain(|l| !gone(l));
            if control.link.as_ref().is_some_and(gone) {
                control.link = None;
            }
        }
        for scene in &mut self.scenes {
            scene
                .clips
                .retain(|_, c| !matches!(c, Cell::Palette { palette, .. } if palette == name));
        }
        self.rename_palette_parts(name, None);
        self.sync_default();
        // A colour row of an older client names a palette; keep it on one.
        let master = self.palettes.master.clone().unwrap_or_default();
        for link in self.links_mut() {
            if let Link::Palette { palette, .. } = link
                && palette == name
            {
                palette.clone_from(&master);
            }
        }
        Ok(())
    }

    /// Stores the panel's Cut or Fade.
    // @req FR-934
    pub fn set_palette_change(&mut self, change: PaletteChange) -> Result<(), EngineError> {
        self.palettes.change = change.check()?;
        Ok(())
    }

    /// Makes `palette` the master palette at `now`, with `change` or the
    /// panel's Cut or Fade: every reference to a colour name shows the
    /// colour of that name in it.
    // @req FR-933, FR-934, FR-950
    pub fn switch_master(
        &mut self,
        palette: &str,
        change: Option<PaletteChange>,
        now: Instant,
    ) -> Result<(), EngineError> {
        self.palette_index(palette)?;
        let change = change.unwrap_or(self.palettes.change).check()?;
        if self.palettes.master.as_deref() == Some(palette) {
            return Ok(());
        }
        self.end_fallback();
        self.palettes.master = Some(palette.to_string());
        self.follow_master(change.duration(), now);
        Ok(())
    }

    /// Takes the change to the master palette that is still fading to its end.
    // @req FR-1637
    pub(super) fn end_master_blend(&mut self, now: Instant) {
        if self.palettes.blend.is_some() {
            self.follow_master(Duration::ZERO, now);
        }
    }

    /// Lets every name show the colour of the master palette; a name it
    /// lacks keeps its colour (FR-935).
    // @req FR-933, FR-935
    fn follow_master(&mut self, duration: Duration, now: Instant) {
        let colours = self
            .palettes
            .master_palette()
            .map(|p| p.colours.clone())
            .unwrap_or_default();
        // Names still on their way start from where they are.
        let now_shown = self.table(Some(now));
        let mut from: HashMap<String, Rgb> =
            now_shown.into_iter().map(|c| (c.name, c.colour)).collect();
        let mut changed = BTreeSet::new();
        for c in colours {
            let before = self.palettes.shown.insert(c.name.clone(), c.colour);
            if before != Some(c.colour) || from.get(&c.name) != Some(&c.colour) {
                changed.insert(c.name);
            }
        }
        // A name the master lacks that is still fading ends where it headed.
        let still: Vec<String> = self
            .palettes
            .blend
            .iter()
            .flat_map(|b| b.from.keys())
            .filter(|n| self.palettes.blending(n, now).is_some())
            .cloned()
            .collect();
        changed.extend(still);
        from.retain(|name, _| changed.contains(name));
        self.palettes.blend = (!duration.is_zero()).then_some(super::palettes::Blend {
            start: now,
            duration,
            from,
        });
        self.repaint(&changed, duration, now);
    }

    /// Writes the colours of the names `changed` into the scenes and into
    /// the fixtures that show them, without changing which source wins.
    // @req FR-933, FR-934
    fn repaint(&mut self, changed: &BTreeSet<String>, duration: Duration, now: Instant) {
        let shown = &self.palettes.shown;
        let levels = |fixtures: &[Fixture], id: FixtureId, name: &str| {
            let fixture = fixtures.iter().find(|f| f.id == id)?;
            changed
                .contains(name)
                .then(|| shown.get(name))
                .flatten()
                .map(|&value| colour_levels(fixture, value))
        };
        for scene in &mut self.scenes {
            for reference in &scene.colours {
                let Some(levels) = levels(&self.fixtures, reference.fixture, &reference.colour)
                else {
                    continue;
                };
                for (attribute, level) in levels {
                    match scene
                        .values
                        .iter_mut()
                        .find(|v| v.fixture == reference.fixture && v.attribute == attribute)
                    {
                        Some(stored) => stored.level = level,
                        None => scene.values.push(super::SceneValue {
                            fixture: reference.fixture,
                            attribute,
                            level,
                        }),
                    }
                }
            }
        }
        let following: Vec<(FixtureId, Vec<_>)> = self
            .showing
            .iter()
            .filter_map(|(&id, name)| levels(&self.fixtures, id, name).map(|l| (id, l)))
            .collect();
        for (id, levels) in following {
            for (attribute, level) in levels {
                let key = (id, attribute);
                let from = self.current(key, now);
                let order = self.values.get(&key).map_or(self.order, |v| v.order);
                self.values.insert(
                    key,
                    Value {
                        level: Percent(level),
                        order,
                    },
                );
                if duration.is_zero() {
                    self.fades.remove(&key);
                } else {
                    self.fades.insert(
                        key,
                        Fade {
                            from,
                            start: now,
                            delay: Duration::ZERO,
                            duration,
                            curve: Curve::Linear,
                            order,
                        },
                    );
                }
            }
        }
    }

    /// Changes the colour of the name `colour` in the palette `palette`, or
    /// gives it one; in the master palette it is output at once.
    // @req FR-932, FR-933
    pub fn set_palette_colour(
        &mut self,
        palette: &str,
        colour: &str,
        value: Rgb,
    ) -> Result<(), EngineError> {
        let p = self.palette_index(palette)?;
        self.name_index(colour)?;
        let colours = &mut self.palettes.list[p].colours;
        match colours.iter_mut().find(|c| c.name == colour) {
            Some(stored) => stored.colour = value,
            None => {
                colours.push(PaletteColour {
                    name: colour.to_string(),
                    colour: value,
                });
                self.palettes.sort();
            }
        }
        if self.palettes.master.as_deref() == Some(palette) {
            self.palettes.shown.insert(colour.to_string(), value);
            if let Some(blend) = &mut self.palettes.blend {
                blend.from.remove(colour);
            }
            let changed = BTreeSet::from([colour.to_string()]);
            self.repaint(&changed, Duration::ZERO, Instant::now());
        }
        Ok(())
    }

    /// Adds a new colour name with a free name to every palette, with a
    /// colour in `palette` only; returns the name.
    // @req FR-944
    pub fn add_colour_name(&mut self, palette: &str) -> Result<String, EngineError> {
        self.palette_index(palette)?;
        let taken: Vec<&str> = self.palettes.names.iter().map(String::as_str).collect();
        let name = numbered("Colour", taken.len() + 1, &taken);
        self.palettes.names.push(name.clone());
        self.set_palette_colour(palette, &name, NEW_COLOUR)?;
        Ok(name)
    }

    /// Adds `colour` to the palette `palette`, adding its name to the shared
    /// names if it is new.
    // @req FR-930, FR-226
    pub fn add_palette_colour(
        &mut self,
        palette: &str,
        colour: PaletteColour,
    ) -> Result<(), EngineError> {
        let p = self.palette_index(palette)?;
        let has: Vec<&str> = self.palettes.list[p]
            .colours
            .iter()
            .map(|c| c.name.as_str())
            .collect();
        let name = free_name("colour", &has, &colour.name, None)?;
        if !self.palettes.names.contains(&name) {
            self.palettes.names.push(name.clone());
        }
        self.set_palette_colour(palette, &name, colour.colour)
    }

    /// Gives the colour name `from` the name `to` in every palette and every
    /// reference, without changing any output.
    // @req FR-941, FR-940
    pub fn rename_colour_name(&mut self, from: &str, to: &str) -> Result<(), EngineError> {
        let index = self.name_index(from)?;
        let to = self.free_colour_name(to, Some(from))?;
        let rename = |name: &mut String| {
            if name == from {
                name.clone_from(&to);
            }
        };
        self.palettes.names[index].clone_from(&to);
        for colour in self.palettes.list.iter_mut().flat_map(|p| &mut p.colours) {
            rename(&mut colour.name);
        }
        if let Some(colour) = self.palettes.shown.remove(from) {
            self.palettes.shown.insert(to.clone(), colour);
        }
        if let Some(blend) = &mut self.palettes.blend
            && let Some(colour) = blend.from.remove(from)
        {
            blend.from.insert(to.clone(), colour);
        }
        for scene in &mut self.scenes {
            for reference in &mut scene.colours {
                rename(&mut reference.colour);
            }
        }
        self.showing.values_mut().for_each(rename);
        for step in self.effect_colour_steps() {
            if let Step::Name(name) = step {
                rename(name);
            }
        }
        self.recompile_effects();
        Ok(())
    }

    /// [`Engine::rename_colour_name`], refused if `palette` lacks `from`.
    pub fn rename_palette_colour(
        &mut self,
        palette: &str,
        from: &str,
        to: &str,
    ) -> Result<(), EngineError> {
        self.colour_index(palette, from)?;
        self.rename_colour_name(from, to)
    }

    /// Moves the colour name `name` to position `index` (from 0) in every
    /// palette; a position beyond the end moves it to the end.
    // @req FR-943
    pub fn move_colour_name(&mut self, name: &str, index: usize) -> Result<(), EngineError> {
        let at = self.name_index(name)?;
        let moved = self.palettes.names.remove(at);
        let index = index.min(self.palettes.names.len());
        self.palettes.names.insert(index, moved);
        self.palettes.sort();
        Ok(())
    }

    /// Moves `colour` to the position of the colour at `index` of `palette`.
    pub fn move_palette_colour(
        &mut self,
        palette: &str,
        colour: &str,
        index: usize,
    ) -> Result<(), EngineError> {
        let (p, _) = self.colour_index(palette, colour)?;
        let target = self.palettes.list[p]
            .colours
            .get(index)
            .map(|c| c.name.clone());
        let at = match target {
            Some(name) => self.name_index(&name)?,
            None => self.palettes.names.len(),
        };
        self.move_colour_name(colour, at)
    }

    /// Removes the colour of the name `colour` from `palette` only; the name
    /// keeps what it shows.
    // @req FR-945, FR-935
    pub fn remove_palette_colour(
        &mut self,
        palette: &str,
        colour: &str,
    ) -> Result<(), EngineError> {
        let (p, c) = self.colour_index(palette, colour)?;
        self.palettes.list[p].colours.remove(c);
        Ok(())
    }

    /// The scenes and effects that refer to the colour name `name`.
    fn name_users(&self, name: &str) -> Vec<String> {
        let scenes = self
            .scenes
            .iter()
            .filter(|s| s.colours.iter().any(|c| c.colour == name))
            .map(|s| format!("the scene '{}'", s.name));
        let effects = self
            .effects()
            .definitions
            .iter()
            .filter(|d| {
                d.steps
                    .iter()
                    .any(|s| s.colours.iter().any(|c| step_names(c, name)))
            })
            .map(|d| format!("the effect '{}'", d.name));
        scenes.chain(effects).collect()
    }

    /// Removes the colour name `name` from every palette; each use keeps the
    /// colour it showed. A name that scenes or effects use only if
    /// `confirmed` is set; otherwise the error names them.
    // @req FR-953
    pub fn remove_colour_name(&mut self, name: &str, confirmed: bool) -> Result<(), EngineError> {
        let index = self.name_index(name)?;
        let users = self.name_users(name);
        if !users.is_empty() && !confirmed {
            return Err(EngineError(format!(
                "colour name '{name}' is used by {}; confirm to remove it",
                users.join(", ")
            )));
        }
        let last = self.palettes.shown.remove(name);
        self.palettes.names.remove(index);
        for palette in &mut self.palettes.list {
            palette.colours.retain(|c| c.name != name);
        }
        if let Some(blend) = &mut self.palettes.blend {
            blend.from.remove(name);
        }
        for scene in &mut self.scenes {
            scene.colours.retain(|c| c.colour != name);
        }
        self.showing.retain(|_, n| n != name);
        for list in self.effect_colour_lists() {
            match last {
                Some(last) => {
                    for step in list.iter_mut().filter(|s| step_names(s, name)) {
                        *step = Step::Colour(last);
                    }
                }
                None => list.retain(|s| !step_names(s, name)),
            }
        }
        self.recompile_effects();
        Ok(())
    }

    /// Sets every given fixture that has a colour attribute to the colour of
    /// the name `colour` and keeps the name for it.
    // @req FR-936
    pub fn apply_colour_name(
        &mut self,
        fixtures: &[FixtureId],
        colour: &str,
    ) -> Result<(), EngineError> {
        let value = self.shown_colour(colour)?;
        for id in self.set_colour(fixtures, value) {
            self.showing.insert(id, colour.to_string());
        }
        Ok(())
    }

    /// Applies the colour name to every current fixture of the group.
    // @req FR-936, FR-951
    pub fn apply_colour_name_to_group(
        &mut self,
        group: &str,
        colour: &str,
    ) -> Result<(), EngineError> {
        let fixtures = self.groups[self.group_index(group)?].fixtures.clone();
        self.apply_colour_name(&fixtures, colour)
    }

    /// [`Engine::apply_colour_name`] for a colour that `palette` has.
    pub fn apply_palette_colour(
        &mut self,
        fixtures: &[FixtureId],
        palette: &str,
        colour: &str,
    ) -> Result<(), EngineError> {
        self.colour_index(palette, colour)?;
        // A name the master never had takes the tapped colour.
        if !self.palettes.shown.contains_key(colour) {
            let (p, c) = self.colour_index(palette, colour)?;
            let value = self.palettes.list[p].colours[c].colour;
            self.palettes.shown.insert(colour.to_string(), value);
        }
        self.apply_colour_name(fixtures, colour)
    }

    /// [`Engine::apply_palette_colour`] on the current fixtures of a group.
    pub fn apply_palette_colour_to_group(
        &mut self,
        group: &str,
        palette: &str,
        colour: &str,
    ) -> Result<(), EngineError> {
        let fixtures = self.groups[self.group_index(group)?].fixtures.clone();
        self.apply_palette_colour(&fixtures, palette, colour)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::time::{Duration, Instant};

    use super::*;

    fn engine_with_two_palettes() -> Engine {
        let mut engine = Engine::new();
        for (name, red) in [("Warm", 100.0), ("Cold", 0.0)] {
            let colour = PaletteColour {
                name: "Primary 1".into(),
                colour: Rgb {
                    red,
                    green: 0.0,
                    blue: 100.0 - red,
                },
            };
            engine.save_palette(name, &[colour]).unwrap();
        }
        engine
    }

    // @req FR-1637
    #[test]
    fn a_change_of_the_master_still_fading_can_be_taken_to_its_end() {
        let mut engine = engine_with_two_palettes();
        let now = Instant::now();
        let slow = PaletteChange {
            fade: true,
            fade_ms: 10_000,
        };
        engine.switch_master("Cold", Some(slow), now).unwrap();
        let shown = |engine: &Engine, at: Instant| {
            engine
                .table(Some(at))
                .into_iter()
                .map(|c| (c.name, c.colour.red))
                .collect::<BTreeMap<_, _>>()
        };
        let mid = now + Duration::from_secs(5);
        assert!(shown(&engine, mid)["Primary 1"] > 0.0, "still fading");

        engine.end_master_blend(mid);

        assert_eq!(shown(&engine, mid)["Primary 1"], 0.0);
    }
}
