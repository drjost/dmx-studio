//! Show state and frame computation (architecture: building block `engine`).
//!
//! One thread owns the engine (ADR-0012). Other blocks send commands through
//! an [`EngineHandle`] and watch the published [`State`].

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::{oneshot, watch};
use ts_rs::TS;

use crate::layouts::{self, Layout};
use crate::library;
use crate::output::{Output, Route, RouteSetting};
use crate::projects::Project;
use crate::watchdog::{self, Watchdog};

/// Number of channels in one DMX universe.
pub const CHANNELS: usize = 512;

/// Time between two frames: 40 frames per second.
pub const FRAME_PERIOD: Duration = Duration::from_millis(25);

/// A controllable property of a fixture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Attribute {
    Intensity,
    Red,
    Green,
    Blue,
    White,
    Zoom,
    Focus,
    Iris,
    /// A stepped attribute: a gobo wheel position.
    Gobo,
}

impl Attribute {
    /// Whether the attribute jumps between positions instead of fading.
    pub fn is_stepped(self) -> bool {
        matches!(self, Attribute::Gobo)
    }
}

/// A level from 0 to 100 %.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Percent(pub f32);

impl Percent {
    /// The DMX value of this level, rounded to the nearest step.
    pub fn to_dmx(self) -> u8 {
        let clamped = self.0.clamp(0.0, 100.0);
        (clamped / 100.0 * 255.0).round() as u8
    }
}

/// One channel layout of a fixture type, one attribute per channel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Mode {
    pub name: String,
    pub channels: Vec<Attribute>,
}

/// A fixture description from the library.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FixtureType {
    pub name: String,
    pub modes: Vec<Mode>,
}

/// Identifies a fixture in the show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FixtureId(pub u32);

/// A fixture patched into the show.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Fixture {
    pub id: FixtureId,
    pub name: String,
    pub type_name: String,
    pub mode: String,
    /// Universe, counted from 1.
    pub universe: u16,
    /// Start address, 1 to 512.
    pub address: u16,
    /// The attribute of each channel, starting at `address`.
    pub channels: Vec<Attribute>,
}

/// Why the engine refused a change.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct EngineError(pub String);

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Channel values of every universe for one frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    universes: BTreeMap<u16, [u8; CHANNELS]>,
}

impl Frame {
    /// The 512 channel values of a universe (counted from 1); zeros if unused.
    pub fn universe(&self, universe: u16) -> [u8; CHANNELS] {
        self.universes
            .get(&universe)
            .copied()
            .unwrap_or([0; CHANNELS])
    }

    /// The universes that carry at least one fixture or set channel, ascending.
    pub fn universes(&self) -> Vec<u16> {
        self.universes.keys().copied().collect()
    }
}

/// The stored level of one attribute of one fixture in a scene.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SceneValue {
    pub fixture: FixtureId,
    pub attribute: Attribute,
    /// Level in percent.
    pub level: f32,
}

/// A named look that is recalled with a fade.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Scene {
    pub name: String,
    /// Fade time in milliseconds.
    pub fade_ms: u32,
    pub values: Vec<SceneValue>,
    /// The animations the scene starts when it is recalled (FR-107).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<Animation>>", optional)]
    pub animations: Vec<Animation>,
    /// Split fades, curve and move in black of the scene (FR-110 to FR-112).
    #[serde(default, skip_serializing_if = "is_default")]
    #[ts(as = "Option<SceneTiming>", optional)]
    pub timing: SceneTiming,
}

/// Whether `value` equals the default of its type; such fields are left out.
fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// What the output sends on a hang when no fallback look is chosen (FR-083).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum HangOutput {
    /// Keep sending the last computed values.
    #[default]
    Hold,
    /// Send zero on every channel.
    Zero,
}

/// A named list of fixtures in a fixed order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Group {
    pub name: String,
    pub fixtures: Vec<FixtureId>,
}

/// A colour as red, green and blue levels in percent.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Rgb {
    pub red: f32,
    pub green: f32,
    pub blue: f32,
}

/// A named colour of a palette.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PaletteColour {
    pub name: String,
    pub colour: Rgb,
}

/// A named list of colours in a fixed order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Palette {
    pub name: String,
    pub colours: Vec<PaletteColour>,
}

/// A reference to the colour `colour` of the palette `palette` (ADR-0050).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PaletteRef {
    pub palette: String,
    pub colour: String,
}

/// The form of a shape animation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Shape {
    Sine,
    Sawtooth,
    Triangle,
    Square,
}

/// One step of a step animation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Step {
    /// A fixed colour.
    Colour(Rgb),
    /// The current colour of a palette colour.
    Palette(PaletteRef),
}

/// What an animation varies over its cycle.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type")]
#[ts(export)]
pub enum Pattern {
    /// A shape on one attribute.
    Shape { shape: Shape, attribute: Attribute },
    /// Colour steps on red, green and blue; `transition` is the share of
    /// each step (0 to 1) spent changing to the next step.
    Steps { steps: Vec<Step>, transition: f32 },
}

/// The fixtures an animation runs on (ADR-0050).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Target {
    /// These fixtures, in the order the spread starts from.
    Fixtures(Vec<FixtureId>),
    /// The current fixtures of the group of this name, in its order.
    Group(String),
}

/// The order in which an animation spreads across its fixtures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Spread {
    Forward,
    Reverse,
    CentreOut,
    OutsideIn,
    Mirrored,
    Random,
}

/// Whether an animation changes the values underneath or replaces them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Layer {
    Relative,
    Absolute,
}

/// An animation, identified by its name among the running animations
/// (ADR-0048).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Animation {
    pub name: String,
    pub target: Target,
    pub pattern: Pattern,
    /// Size in percent.
    pub size: f32,
    /// Time of one cycle at a speed master of 100 %.
    #[ts(type = "{ secs: number, nanos: number }")]
    pub cycle: Duration,
    /// Delay from one fixture to the next, as a share of the cycle.
    pub offset: f32,
    pub spread: Spread,
    pub layer: Layer,
    #[ts(type = "{ secs: number, nanos: number }")]
    pub fade_in: Duration,
    #[ts(type = "{ secs: number, nanos: number }")]
    pub fade_out: Duration,
}

/// The fade of one attribute type of a scene.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Split {
    #[ts(type = "{ secs: number, nanos: number }")]
    pub delay: Duration,
    #[ts(type = "{ secs: number, nanos: number }")]
    pub fade: Duration,
}

/// How a fade moves from its start to its end value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Curve {
    #[default]
    Linear,
    SCurve,
}

/// The fade settings of a scene beyond its single fade time; attribute types
/// without their own split use the fade time of the scene (ADR-0049).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SceneTiming {
    pub intensity: Option<Split>,
    pub colour: Option<Split>,
    pub position: Option<Split>,
    pub beam: Option<Split>,
    pub curve: Curve,
    /// Whether the scene opts out of move in black.
    pub no_move_in_black: bool,
}

/// A value set on a fixture attribute, with the order in which it was set.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Value {
    level: Percent,
    order: u64,
}

/// A running fade of one attribute towards the value of the same order.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fade {
    from: f32,
    start: Instant,
    duration: Duration,
    order: u64,
}

/// A channel value set directly in the channel view.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Override {
    value: u8,
    order: u64,
}

/// A running crossfade of the whole output from the frame before a project
/// switch to the frames of the new project.
#[derive(Clone, Debug, PartialEq)]
struct Transition {
    from: Frame,
    start: Instant,
    duration: Duration,
}

/// The show and the values set by the operator.
#[derive(Debug, Default)]
pub struct Engine {
    /// The name of the loaded project.
    project: Option<String>,
    /// The fixture types of the loaded project (Q-103).
    fixture_types: Vec<FixtureType>,
    transition: Option<Transition>,
    fixtures: Vec<Fixture>,
    values: HashMap<(FixtureId, Attribute), Value>,
    overrides: BTreeMap<(u16, u16), Override>,
    fades: HashMap<(FixtureId, Attribute), Fade>,
    scenes: Vec<Scene>,
    /// On-screen faders linked to scenes, by scene name; only those above zero.
    scene_faders: HashMap<String, Value>,
    /// Whether blackout is active.
    blackout: bool,
    /// The output held while freeze is active.
    frozen: Option<Frame>,
    fallback: Option<String>,
    /// The layouts of control pages (FR-039).
    layouts: Vec<Layout>,
    hang_output: HangOutput,
    next_id: u32,
    /// Counts changes, so that the newest of two sources wins.
    order: u64,
}

impl Engine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a fixture of the given type and mode to the show.
    // @req FR-001
    pub fn add_fixture(
        &mut self,
        name: &str,
        fixture_type: &FixtureType,
        mode: &str,
        universe: u16,
        address: u16,
    ) -> Result<FixtureId, EngineError> {
        let channels = fixture_type
            .modes
            .iter()
            .find(|m| m.name == mode)
            .map(|m| m.channels.clone())
            .ok_or_else(|| {
                EngineError(format!(
                    "fixture type '{}' has no mode '{mode}'",
                    fixture_type.name
                ))
            })?;
        if universe == 0 {
            return Err(EngineError("universes are counted from 1".into()));
        }
        // @req FR-003
        let count = channels.len().max(1);
        let last = usize::from(address) + count - 1;
        if address == 0 || last > CHANNELS {
            return Err(EngineError(format!(
                "address {address} does not fit {count} channel(s) into the universe; \
                 the highest valid start address is {}",
                CHANNELS - count + 1
            )));
        }
        self.next_id += 1;
        let id = FixtureId(self.next_id);
        self.fixtures.push(Fixture {
            id,
            name: name.to_string(),
            type_name: fixture_type.name.clone(),
            mode: mode.to_string(),
            universe,
            address,
            channels,
        });
        Ok(id)
    }

    /// The names of the fixtures whose channels overlap `count` channels
    /// from `address` in `universe`.
    // @req FR-002
    pub fn overlapping(&self, universe: u16, address: u16, count: usize) -> Vec<String> {
        let first = usize::from(address);
        let last = first + count.max(1) - 1;
        self.fixtures
            .iter()
            .filter(|f| f.universe == universe)
            .filter(|f| {
                let start = usize::from(f.address);
                let end = start + f.channels.len().max(1) - 1;
                start <= last && first <= end
            })
            .map(|f| f.name.clone())
            .collect()
    }

    /// The fixtures of the show in the order they were added.
    pub fn fixtures(&self) -> &[Fixture] {
        &self.fixtures
    }

    /// Sets an attribute on every given fixture that has it.
    // @req FR-004
    pub fn set(&mut self, fixtures: &[FixtureId], attribute: Attribute, level: Percent) {
        self.order += 1;
        for fixture in self.fixtures.iter().filter(|f| fixtures.contains(&f.id)) {
            if fixture.channels.contains(&attribute) {
                let order = self.order;
                self.values
                    .insert((fixture.id, attribute), Value { level, order });
                self.fades.remove(&(fixture.id, attribute));
            }
        }
    }

    /// The level of an attribute of a fixture, if one was set.
    pub fn level(&self, fixture: FixtureId, attribute: Attribute) -> Option<Percent> {
        self.values.get(&(fixture, attribute)).map(|v| v.level)
    }

    /// Sets a channel (universe from 1, channel 1 to 512) directly.
    // @req FR-066
    pub fn set_channel(
        &mut self,
        universe: u16,
        channel: u16,
        value: u8,
    ) -> Result<(), EngineError> {
        check_channel(universe, channel)?;
        self.order += 1;
        let order = self.order;
        self.overrides
            .insert((universe, channel), Override { value, order });
        Ok(())
    }

    /// Returns a channel to the value that the fixtures give it.
    // @req FR-067
    pub fn release_channel(&mut self, universe: u16, channel: u16) -> Result<(), EngineError> {
        check_channel(universe, channel)?;
        self.overrides.remove(&(universe, channel));
        Ok(())
    }

    /// The channels of a universe that are set directly, ascending.
    pub fn set_channels(&self, universe: u16) -> Vec<u16> {
        self.overrides
            .keys()
            .filter(|(u, _)| *u == universe)
            .map(|&(_, c)| c)
            .collect()
    }

    /// Stores the current values of `fixtures` as the scene `name`; a scene
    /// of the same name is replaced.
    // @req FR-012, FR-015
    pub fn save_scene(
        &mut self,
        name: &str,
        fixtures: &[FixtureId],
        fade: Duration,
    ) -> Result<(), EngineError> {
        let name = scene_name(name)?;
        if fixtures.is_empty() {
            return Err(EngineError(
                "select at least one fixture for the scene".into(),
            ));
        }
        let values = self
            .fixtures
            .iter()
            .filter(|f| fixtures.contains(&f.id))
            .flat_map(|f| {
                f.channels.iter().filter_map(|&attribute| {
                    self.values.get(&(f.id, attribute)).map(|v| SceneValue {
                        fixture: f.id,
                        attribute,
                        level: v.level.0,
                    })
                })
            })
            .collect();
        let scene = Scene {
            name,
            fade_ms: u32::try_from(fade.as_millis()).unwrap_or(u32::MAX),
            values,
            animations: Vec::new(),
            timing: SceneTiming::default(),
        };
        match self.scenes.iter_mut().find(|s| s.name == scene.name) {
            Some(existing) => *existing = scene,
            None => self.scenes.push(scene),
        }
        Ok(())
    }

    /// Gives the scene `from` the name `to`.
    // @req FR-015
    pub fn rename_scene(&mut self, from: &str, to: &str) -> Result<(), EngineError> {
        let to = scene_name(to)?;
        if to != from && self.scenes.iter().any(|s| s.name == to) {
            return Err(EngineError(format!("a scene named '{to}' already exists")));
        }
        let index = self.scene_index(from)?;
        if self.fallback.as_deref() == Some(from) {
            self.fallback = Some(to.clone());
        }
        if let Some(fader) = self.scene_faders.remove(from) {
            self.scene_faders.insert(to.clone(), fader);
        }
        self.scenes[index].name = to;
        Ok(())
    }

    /// Deletes the scene `name`; if it is the fallback look, none is left.
    // @req FR-015, FR-084
    pub fn delete_scene(&mut self, name: &str) -> Result<(), EngineError> {
        let index = self.scene_index(name)?;
        self.scenes.remove(index);
        self.scene_faders.remove(name);
        if self.fallback.as_deref() == Some(name) {
            self.fallback = None;
        }
        Ok(())
    }

    /// Sets the on-screen fader linked to the scene `name` to `level`: above
    /// zero the intensities of the scene are output scaled by `level` and its
    /// other attributes at their stored values, as the newest source; at zero
    /// the fader adds nothing.
    // @req FR-130
    pub fn set_scene_fader(&mut self, name: &str, level: Percent) -> Result<(), EngineError> {
        self.scene_index(name)?;
        if level.0 <= 0.0 {
            self.scene_faders.remove(name);
        } else {
            self.order += 1;
            let fader = Value {
                level: Percent(level.0.min(100.0)),
                order: self.order,
            };
            self.scene_faders.insert(name.to_string(), fader);
        }
        Ok(())
    }

    /// The values the scene faders bring, each with the order of its fader.
    fn fader_values(&self) -> HashMap<(FixtureId, Attribute), Value> {
        let mut values: HashMap<(FixtureId, Attribute), Value> = HashMap::new();
        for scene in &self.scenes {
            let Some(fader) = self.scene_faders.get(&scene.name) else {
                continue;
            };
            for stored in &scene.values {
                let level = if stored.attribute == Attribute::Intensity {
                    stored.level * fader.level.0 / 100.0
                } else {
                    stored.level
                };
                let key = (stored.fixture, stored.attribute);
                if values.get(&key).is_none_or(|v| v.order < fader.order) {
                    values.insert(
                        key,
                        Value {
                            level: Percent(level),
                            order: fader.order,
                        },
                    );
                }
            }
        }
        values
    }

    /// Activates or releases blackout; scenes, fades and changes go on
    /// underneath, so that releasing it shows their values of that moment.
    // @req FR-026, FR-027
    pub fn set_blackout(&mut self, active: bool) {
        self.blackout = active;
    }

    /// Whether blackout is active.
    pub fn blackout(&self) -> bool {
        self.blackout
    }

    /// Activates freeze at `now`, holding the output of that moment, or
    /// releases it; values keep changing underneath.
    // @req FR-028
    pub fn set_freeze(&mut self, active: bool, now: Instant) {
        if !active {
            self.frozen = None;
        } else if self.frozen.is_none() {
            self.frozen = Some(self.live_frame(now));
        }
    }

    /// Whether freeze is active.
    pub fn frozen(&self) -> bool {
        self.frozen.is_some()
    }

    /// Sets the intensity of every fixture to zero, and red, green, blue and
    /// white of the fixtures without intensity.
    // @req FR-026
    fn darken(&self, frame: &mut Frame) {
        for fixture in &self.fixtures {
            let has_intensity = fixture.channels.contains(&Attribute::Intensity);
            let data = frame
                .universes
                .entry(fixture.universe)
                .or_insert([0; CHANNELS]);
            for (offset, attribute) in fixture.channels.iter().enumerate() {
                let dark = if has_intensity {
                    *attribute == Attribute::Intensity
                } else {
                    matches!(
                        attribute,
                        Attribute::Red | Attribute::Green | Attribute::Blue | Attribute::White
                    )
                };
                if dark {
                    data[usize::from(fixture.address) - 1 + offset] = 0;
                }
            }
        }
    }

    /// The scenes of the show in the order they were saved.
    pub fn scenes(&self) -> &[Scene] {
        &self.scenes
    }

    /// Chooses the scene `name` as the fallback look, or none with `None`.
    // @req FR-069
    pub fn set_fallback(&mut self, name: Option<&str>) -> Result<(), EngineError> {
        self.fallback = match name {
            Some(name) => Some(self.scenes[self.scene_index(name)?].name.clone()),
            None => None,
        };
        Ok(())
    }

    /// The channel values of the fallback look: the values of its scene on
    /// its fixtures, zero on every other channel.
    // @req FR-070
    pub fn fallback_frame(&self) -> Option<Frame> {
        let scene = self
            .scenes
            .iter()
            .find(|s| Some(&s.name) == self.fallback.as_ref())?;
        let mut frame = Frame::default();
        for value in &scene.values {
            let Some(fixture) = self.fixtures.iter().find(|f| f.id == value.fixture) else {
                continue;
            };
            let data = frame
                .universes
                .entry(fixture.universe)
                .or_insert([0; CHANNELS]);
            for (offset, attribute) in fixture.channels.iter().enumerate() {
                if *attribute == value.attribute {
                    let channel = usize::from(fixture.address) + offset;
                    data[channel - 1] = Percent(value.level).to_dmx();
                }
            }
        }
        Some(frame)
    }

    /// The name of the scene that is the fallback look.
    pub fn fallback(&self) -> Option<&str> {
        self.fallback.as_deref()
    }

    /// Adds the layout, or replaces the layout of the same name, after
    /// checking its controls.
    // @req FR-039
    pub fn set_layout(&mut self, layout: Layout) -> Result<(), EngineError> {
        layouts::check(&layout)?;
        match self.layouts.iter_mut().find(|l| l.name == layout.name) {
            Some(existing) => *existing = layout,
            None => self.layouts.push(layout),
        }
        Ok(())
    }

    /// Removes the layout of this name.
    // @req FR-039
    pub fn delete_layout(&mut self, name: &str) -> Result<(), EngineError> {
        let before = self.layouts.len();
        self.layouts.retain(|l| l.name != name);
        if self.layouts.len() == before {
            return Err(EngineError(format!("there is no layout '{name}'")));
        }
        Ok(())
    }

    pub fn layouts(&self) -> &[Layout] {
        &self.layouts
    }

    /// Chooses what is sent on a hang without a fallback look.
    pub fn set_hang_output(&mut self, output: HangOutput) {
        self.hang_output = output;
    }

    /// What is sent on a hang without a fallback look.
    pub fn hang_output(&self) -> HangOutput {
        self.hang_output
    }

    /// Replaces the scenes, for example with the scenes of a saved show.
    pub fn restore_scenes(&mut self, scenes: Vec<Scene>) {
        self.scenes = scenes;
        self.scene_faders.clear();
    }

    /// Starts the fade to the scene `name` at `now`: continuous attributes
    /// change linearly over the fade time, stepped ones switch at once.
    // @req FR-005, FR-013, FR-014
    pub fn recall_scene(&mut self, name: &str, now: Instant) -> Result<(), EngineError> {
        let scene = self.scenes[self.scene_index(name)?].clone();
        let duration = Duration::from_millis(u64::from(scene.fade_ms));
        self.order += 1;
        let order = self.order;
        for value in &scene.values {
            let key = (value.fixture, value.attribute);
            let from = self.current(key, now);
            self.values.insert(
                key,
                Value {
                    level: Percent(value.level),
                    order,
                },
            );
            if duration.is_zero() || value.attribute.is_stepped() {
                self.fades.remove(&key);
            } else {
                self.fades.insert(
                    key,
                    Fade {
                        from,
                        start: now,
                        duration,
                        order,
                    },
                );
            }
        }
        Ok(())
    }

    /// Replaces the show by `project` and fades the output from its current
    /// values to the last state of the project over `fade`, starting at `now`;
    /// stepped attributes of the project switch at once.
    // @req FR-029, FR-160
    pub fn load_project(
        &mut self,
        project: &Project,
        now: Instant,
        fade: Duration,
    ) -> Result<(), EngineError> {
        let from = self.frame_at(now);
        self.project = Some(project.name.clone());
        self.fixture_types = project.fixture_types.clone();
        self.fixtures = project.fixtures.clone();
        self.next_id = self.fixtures.iter().map(|f| f.id.0).max().unwrap_or(0);
        self.values.clear();
        self.overrides.clear();
        self.fades.clear();
        self.order += 1;
        let order = self.order;
        for value in &project.levels {
            let known = self
                .fixtures
                .iter()
                .any(|f| f.id == value.fixture && f.channels.contains(&value.attribute));
            if known {
                self.values.insert(
                    (value.fixture, value.attribute),
                    Value {
                        level: Percent(value.level),
                        order,
                    },
                );
            }
        }
        self.scenes = project.scenes.clone();
        self.scene_faders.clear();
        self.layouts = project.layouts.clone();
        self.fallback = project
            .fallback
            .clone()
            .filter(|name| self.scenes.iter().any(|s| &s.name == name));
        self.transition = (!fade.is_zero()).then_some(Transition {
            from,
            start: now,
            duration: fade,
        });
        Ok(())
    }

    /// The name of the loaded project, if one was loaded.
    pub fn project_name(&self) -> Option<&str> {
        self.project.as_deref()
    }

    /// Gives the loaded project another name, after it was renamed.
    pub fn set_project_name(&mut self, name: &str) {
        self.project = Some(name.to_string());
    }

    /// The fixture types of the loaded project.
    pub fn fixture_types(&self) -> &[FixtureType] {
        &self.fixture_types
    }

    /// Computes the channel values of the frame at `now`, with running fades.
    /// The frame due at `now`: the held frame while freeze is active, with
    /// blackout on top.
    // @req FR-026, FR-027, FR-028
    pub fn frame_at(&self, now: Instant) -> Frame {
        let mut frame = match &self.frozen {
            Some(held) => held.clone(),
            None => self.live_frame(now),
        };
        if self.blackout {
            self.darken(&mut frame);
        }
        frame
    }

    /// The values of the scenes, fades, faders and changes at `now`.
    // @req FR-004, FR-005, FR-013, FR-066, FR-130
    fn live_frame(&self, now: Instant) -> Frame {
        let mut frame = Frame::default();
        let mut orders: HashMap<(u16, u16), u64> = HashMap::new();
        let faders = self.fader_values();
        for fixture in &self.fixtures {
            let data = frame
                .universes
                .entry(fixture.universe)
                .or_insert([0; CHANNELS]);
            for (offset, attribute) in fixture.channels.iter().enumerate() {
                let channel = fixture.address + offset as u16;
                let key = (fixture.id, *attribute);
                let set = self.values.get(&key);
                match faders.get(&key) {
                    Some(fader) if set.is_none_or(|v| fader.order > v.order) => {
                        data[usize::from(channel) - 1] = fader.level.to_dmx();
                        orders.insert((fixture.universe, channel), fader.order);
                    }
                    _ => {
                        if let Some(value) = set {
                            data[usize::from(channel) - 1] =
                                Percent(self.current(key, now)).to_dmx();
                            orders.insert((fixture.universe, channel), value.order);
                        }
                    }
                }
            }
        }
        for (&(universe, channel), o) in &self.overrides {
            let newer = orders
                .get(&(universe, channel))
                .is_none_or(|&order| o.order > order);
            let data = frame.universes.entry(universe).or_insert([0; CHANNELS]);
            if newer {
                data[usize::from(channel) - 1] = o.value;
            }
        }
        if let Some(transition) = &self.transition {
            self.blend(&mut frame, transition, now);
        }
        frame
    }

    /// Mixes the frame before a project switch into `frame`, linearly over
    /// the switch fade; stepped attributes take the new value at once.
    fn blend(&self, frame: &mut Frame, transition: &Transition, now: Instant) {
        let elapsed = now.saturating_duration_since(transition.start);
        if elapsed >= transition.duration {
            return;
        }
        let progress = elapsed.as_secs_f32() / transition.duration.as_secs_f32();
        let stepped: BTreeSet<(u16, usize)> = self
            .fixtures
            .iter()
            .flat_map(|f| {
                f.channels
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| a.is_stepped())
                    .map(move |(offset, _)| (f.universe, usize::from(f.address) + offset - 1))
            })
            .collect();
        for universe in transition.from.universes() {
            frame.universes.entry(universe).or_insert([0; CHANNELS]);
        }
        for (&universe, data) in &mut frame.universes {
            let old = transition.from.universe(universe);
            for (index, value) in data.iter_mut().enumerate() {
                if !stepped.contains(&(universe, index)) {
                    let from = f32::from(old[index]);
                    *value = (from + (f32::from(*value) - from) * progress).round() as u8;
                }
            }
        }
    }

    /// The level of an attribute at `now`, following a running fade.
    fn current(&self, key: (FixtureId, Attribute), now: Instant) -> f32 {
        let Some(value) = self.values.get(&key) else {
            return 0.0;
        };
        match self.fades.get(&key) {
            Some(fade) if fade.order == value.order => {
                let elapsed = now.saturating_duration_since(fade.start);
                if elapsed >= fade.duration {
                    value.level.0
                } else {
                    let progress = elapsed.as_secs_f32() / fade.duration.as_secs_f32();
                    fade.from + (value.level.0 - fade.from) * progress
                }
            }
            _ => value.level.0,
        }
    }

    fn scene_index(&self, name: &str) -> Result<usize, EngineError> {
        self.scenes
            .iter()
            .position(|s| s.name == name)
            .ok_or_else(|| EngineError(format!("there is no scene '{name}'")))
    }

    /// Computes the channel values of the frame due now.
    pub fn frame(&self) -> Frame {
        self.frame_at(Instant::now())
    }

    /// Starts `animation` at `now`; not implemented yet.
    pub fn start_animation(
        &mut self,
        animation: Animation,
        now: Instant,
    ) -> Result<(), EngineError> {
        let _ = (animation, now);
        Ok(())
    }

    /// Gives the running animation of the same name the settings of
    /// `animation` at `now`; not implemented yet.
    pub fn update_animation(
        &mut self,
        animation: Animation,
        now: Instant,
    ) -> Result<(), EngineError> {
        let _ = (animation, now);
        Ok(())
    }

    /// Stops the animation `name` at `now`; not implemented yet.
    pub fn stop_animation(&mut self, name: &str, now: Instant) -> Result<(), EngineError> {
        let _ = (name, now);
        Ok(())
    }

    /// Sets the speed master to `percent` at `now`; not implemented yet.
    pub fn set_speed_master(&mut self, percent: f32, now: Instant) {
        let _ = (percent, now);
    }

    /// Stores the fixtures `fixtures` in this order as the group `name`; not
    /// implemented yet.
    pub fn save_group(&mut self, name: &str, fixtures: &[FixtureId]) -> Result<(), EngineError> {
        let _ = (name, fixtures);
        Ok(())
    }

    /// Gives the group `from` the name `to`; not implemented yet.
    pub fn rename_group(&mut self, from: &str, to: &str) -> Result<(), EngineError> {
        let _ = (from, to);
        Ok(())
    }

    /// Replaces the fixtures of the group `name`, in this order; not
    /// implemented yet.
    pub fn set_group_fixtures(
        &mut self,
        name: &str,
        fixtures: &[FixtureId],
    ) -> Result<(), EngineError> {
        let _ = (name, fixtures);
        Ok(())
    }

    /// Stores the colours `colours` in this order as the palette `name`; not
    /// implemented yet.
    pub fn save_palette(
        &mut self,
        name: &str,
        colours: &[PaletteColour],
    ) -> Result<(), EngineError> {
        let _ = (name, colours);
        Ok(())
    }

    /// Gives the colour `from` of the palette `palette` the name `to`; not
    /// implemented yet.
    pub fn rename_palette_colour(
        &mut self,
        palette: &str,
        from: &str,
        to: &str,
    ) -> Result<(), EngineError> {
        let _ = (palette, from, to);
        Ok(())
    }

    /// Removes the colour `colour` from the palette `palette`; not
    /// implemented yet.
    pub fn remove_palette_colour(
        &mut self,
        palette: &str,
        colour: &str,
    ) -> Result<(), EngineError> {
        let _ = (palette, colour);
        Ok(())
    }

    /// Changes the value of the colour `colour` of the palette `palette`;
    /// not implemented yet.
    pub fn set_palette_colour(
        &mut self,
        palette: &str,
        colour: &str,
        value: Rgb,
    ) -> Result<(), EngineError> {
        let _ = (palette, colour, value);
        Ok(())
    }

    /// Adds `animation` to the scene `scene`; not implemented yet.
    pub fn add_scene_animation(
        &mut self,
        scene: &str,
        animation: Animation,
    ) -> Result<(), EngineError> {
        let _ = (scene, animation);
        Ok(())
    }

    /// Sets the split fades, curve and move in black of the scene `scene`;
    /// not implemented yet.
    pub fn set_scene_timing(
        &mut self,
        scene: &str,
        timing: SceneTiming,
    ) -> Result<(), EngineError> {
        let _ = (scene, timing);
        Ok(())
    }

    /// Switches move in black on or off; not implemented yet.
    pub fn set_move_in_black(&mut self, on: bool) {
        let _ = on;
    }

    /// Picks the next scene of the crossfader `crossfader`, or none, at
    /// `now`; not implemented yet.
    pub fn set_next_scene(
        &mut self,
        crossfader: u32,
        scene: Option<&str>,
        now: Instant,
    ) -> Result<(), EngineError> {
        let _ = (crossfader, scene, now);
        Ok(())
    }

    /// The next scene of the crossfader `crossfader`; not implemented yet.
    pub fn next_scene(&self, crossfader: u32) -> Option<&str> {
        let _ = crossfader;
        None
    }

    /// Moves the crossfader `crossfader` to `position` at `now`; not
    /// implemented yet.
    pub fn move_crossfader(
        &mut self,
        crossfader: u32,
        position: Percent,
        now: Instant,
    ) -> Result<(), EngineError> {
        let _ = (crossfader, position, now);
        Ok(())
    }
}

/// The trimmed scene name, or an error if it is empty.
fn scene_name(name: &str) -> Result<String, EngineError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(EngineError("a scene needs a name".into()));
    }
    Ok(name.to_string())
}

fn check_channel(universe: u16, channel: u16) -> Result<(), EngineError> {
    if universe == 0 || channel == 0 || usize::from(channel) > CHANNELS {
        return Err(EngineError(format!(
            "channel {channel} of universe {universe} does not exist"
        )));
    }
    Ok(())
}

/// A change sent to a running engine.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Set {
        fixtures: Vec<FixtureId>,
        attribute: Attribute,
        level: Percent,
    },
    /// Adds a fixture; one that overlaps others only when `confirmed`.
    AddFixture {
        name: String,
        type_name: String,
        mode: String,
        universe: u16,
        address: u16,
        confirmed: bool,
    },
    SetChannel {
        universe: u16,
        channel: u16,
        value: u8,
    },
    ReleaseChannel {
        universe: u16,
        channel: u16,
    },
    /// Sends a universe to a route, or stops sending it with `None`.
    Assign {
        universe: u16,
        route: Option<Route>,
    },
    SaveScene {
        name: String,
        fixtures: Vec<FixtureId>,
        fade: Duration,
    },
    RenameScene {
        from: String,
        to: String,
    },
    DeleteScene {
        name: String,
    },
    RecallScene {
        name: String,
    },
    /// Replaces the show by a project, sends its outputs and fades to its
    /// last state.
    LoadProject {
        project: Box<Project>,
        fade: Duration,
    },
    /// Gives the loaded project another name, after it was renamed.
    SetProjectName {
        name: String,
    },
    /// Replaces the fixture types of the library of the server.
    SetLibrary {
        types: Vec<FixtureType>,
    },
    /// Chooses a scene as the fallback look, or none with `None`.
    SetFallback {
        scene: Option<String>,
    },
    SetHangOutput {
        output: HangOutput,
    },
    /// Stops (`false`) or resumes (`true`) sending every universe.
    SetOutputEnabled {
        enabled: bool,
    },
    /// Activates or releases blackout.
    SetBlackout {
        active: bool,
    },
    /// Activates or releases freeze.
    SetFreeze {
        active: bool,
    },
    /// Adds a layout or replaces the one of the same name.
    SetLayout {
        layout: Layout,
    },
    DeleteLayout {
        name: String,
    },
    /// Moves the on-screen fader of a scene.
    SetSceneFader {
        name: String,
        level: Percent,
    },
    /// Blocks the engine thread, as a hang does. For tests only; devices
    /// cannot send it.
    #[doc(hidden)]
    Stall {
        duration: Duration,
    },
}

/// A fixture with the levels set on it, as devices show it.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct FixtureState {
    #[serde(flatten)]
    #[ts(flatten)]
    pub fixture: Fixture,
    /// Level in percent per attribute that was set.
    pub levels: BTreeMap<Attribute, f32>,
}

/// The output setting of a universe, as devices show it.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct UniverseState {
    pub universe: u16,
    pub route: Option<RouteSetting>,
    /// The 512 output values.
    pub values: Vec<u8>,
    /// Channels (1 to 512) set directly in the channel view.
    pub set_channels: Vec<u16>,
}

/// Everything a device shows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct State {
    pub fixture_types: Vec<FixtureType>,
    pub fixtures: Vec<FixtureState>,
    /// Universes that carry fixtures or set channels, or are assigned to an output.
    pub universes: Vec<UniverseState>,
    pub scenes: Vec<Scene>,
    /// Name of the active project.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub project: Option<String>,
    /// The scene that is the fallback look.
    pub fallback: Option<String>,
    pub hang_output: HangOutput,
    /// Whether the universes are sent (FR-136).
    pub output_enabled: bool,
    /// Whether blackout is active (FR-026).
    pub blackout: bool,
    /// Whether freeze is active (FR-028).
    pub frozen: bool,
    /// The layouts of control pages (FR-039).
    pub layouts: Vec<Layout>,
}

enum Message {
    Command(Command, Option<oneshot::Sender<Result<(), EngineError>>>),
    Stop,
}

/// Sends commands to a running engine and watches its state.
#[derive(Clone, Debug)]
pub struct EngineHandle {
    messages: mpsc::Sender<Message>,
    state: watch::Receiver<Arc<State>>,
}

impl std::fmt::Debug for Message {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Message::Command(c, _) => write!(f, "Command({c:?})"),
            Message::Stop => f.write_str("Stop"),
        }
    }
}

impl EngineHandle {
    /// Queues a command for the next frame.
    pub fn send(&self, command: Command) {
        let _ = self.messages.send(Message::Command(command, None));
    }

    /// Queues a command and waits until the engine has applied or refused it.
    pub async fn execute(&self, command: Command) -> Result<(), EngineError> {
        let (reply, result) = oneshot::channel();
        self.messages
            .send(Message::Command(command, Some(reply)))
            .map_err(|_| EngineError("the engine has stopped".into()))?;
        result
            .await
            .unwrap_or_else(|_| Err(EngineError("the engine has stopped".into())))
    }

    /// The state that devices show; changes when the engine applies a command.
    pub fn state(&self) -> watch::Receiver<Arc<State>> {
        self.state.clone()
    }
}

/// An engine running on its own thread, sending 40 frames per second.
#[derive(Debug)]
pub struct Running {
    handle: EngineHandle,
    thread: JoinHandle<()>,
    watchdog: Option<Watchdog>,
}

impl Running {
    /// Queues a command for the next frame.
    pub fn send(&self, command: Command) {
        self.handle.send(command);
    }

    /// A handle for other blocks.
    pub fn handle(&self) -> EngineHandle {
        self.handle.clone()
    }

    /// Stops the engine thread and the watchdog and waits for them.
    pub fn stop(mut self) {
        let _ = self.handle.messages.send(Message::Stop);
        let _ = self.thread.join();
        drop(self.watchdog.take());
    }
}

/// Starts the engine thread that sends every frame through `output`, and
/// the watchdog that sends the fallback look when it hangs (ADR-0024).
// @req NFR-001, NFR-002, FR-070
pub fn spawn(engine: Engine, output: Output) -> Running {
    let (messages, inbox) = mpsc::channel();
    let heartbeat = Arc::new(AtomicU64::new(0));
    let (updates, watched) = mpsc::channel();
    let watchdog = match Watchdog::start(heartbeat.clone(), watched) {
        Ok(watchdog) => Some(watchdog),
        Err(error) => {
            eprintln!("the watchdog could not start: {error}");
            None
        }
    };
    let mut worker = Worker {
        engine,
        output,
        library: library::builtin(),
        state: None,
        heartbeat,
        updates,
    };
    let (publish, state) = watch::channel(Arc::new(worker.state()));
    worker.state = Some(publish);
    let thread = thread::Builder::new()
        .name("engine".into())
        .spawn(move || worker.run(&inbox))
        .expect("start the engine thread");
    Running {
        handle: EngineHandle { messages, state },
        thread,
        watchdog,
    }
}

/// How far the output may fall behind its schedule and still catch up.
const MAX_LAG_FRAMES: u32 = 4;

/// When the frame after the one due at `due` is to be sent, seen at `now`.
///
/// The schedule stays fixed, so a frame sent late is followed at once by the
/// next one and the rate stays at one frame per `period`. Only after falling
/// behind by more than [`MAX_LAG_FRAMES`] does the schedule restart at `now`,
/// instead of sending the missed frames in a burst.
// @req NFR-001
pub(crate) fn next_frame_at(due: Instant, now: Instant, period: Duration) -> Instant {
    let next = due + period;
    if now > next + period * MAX_LAG_FRAMES {
        now
    } else {
        next
    }
}

struct Worker {
    engine: Engine,
    output: Output,
    /// The fixture types of the library of the server.
    library: Vec<FixtureType>,
    state: Option<watch::Sender<Arc<State>>>,
    /// Counts the frames; the watchdog notices when it stops (ADR-0024).
    heartbeat: Arc<AtomicU64>,
    updates: mpsc::Sender<watchdog::Update>,
}

impl Worker {
    /// Sends a frame every period, whether or not devices are connected.
    // @req FR-010
    fn run(&mut self, inbox: &mpsc::Receiver<Message>) {
        let mut next = Instant::now();
        self.update_watchdog();
        loop {
            let mut changed = false;
            loop {
                match inbox.try_recv() {
                    Ok(Message::Command(command, reply)) => {
                        let result = self.apply(command);
                        if result.is_ok() {
                            changed = true;
                            // At once, so that a hang right after a change
                            // still finds the new setup in the watchdog.
                            self.update_watchdog();
                        }
                        if let Some(reply) = reply {
                            let _ = reply.send(result);
                        }
                    }
                    Ok(Message::Stop) | Err(mpsc::TryRecvError::Disconnected) => return,
                    Err(mpsc::TryRecvError::Empty) => break,
                }
            }
            let frame = self.engine.frame();
            // A failed send is repeated with the next frame; nothing to do here.
            let _ = self.output.send(&frame);
            let _ = self.updates.send(watchdog::Update::Frame(frame));
            self.heartbeat.fetch_add(1, Ordering::Release);
            if changed && let Some(publish) = &self.state {
                publish.send_replace(Arc::new(self.state()));
            }
            let now = Instant::now();
            next = next_frame_at(next, now, FRAME_PERIOD);
            if next > now {
                thread::sleep(next - now);
            }
        }
    }

    /// Tells the watchdog the routes and what to send on a hang.
    fn update_watchdog(&self) {
        let _ = self.updates.send(watchdog::Update::Setup {
            routes: self.output.routes().clone(),
            fallback: self.engine.fallback_frame(),
            hang_output: self.engine.hang_output(),
            enabled: self.output.is_enabled(),
        });
    }

    fn apply(&mut self, command: Command) -> Result<(), EngineError> {
        match command {
            Command::Set {
                fixtures,
                attribute,
                level,
            } => {
                self.engine.set(&fixtures, attribute, level);
                Ok(())
            }
            Command::AddFixture {
                name,
                type_name,
                mode,
                universe,
                address,
                confirmed,
            } => {
                let fixture_type = self
                    .fixture_types()
                    .into_iter()
                    .find(|t| t.name == type_name)
                    .ok_or_else(|| EngineError(format!("unknown fixture type '{type_name}'")))?;
                // @req FR-002
                if !confirmed {
                    let count = fixture_type
                        .modes
                        .iter()
                        .find(|m| m.name == mode)
                        .map_or(1, |m| m.channels.len());
                    let overlapping = self.engine.overlapping(universe, address, count);
                    if !overlapping.is_empty() {
                        return Err(EngineError(format!(
                            "addresses overlap {}; confirm to add anyway",
                            overlapping.join(", ")
                        )));
                    }
                }
                self.engine
                    .add_fixture(&name, &fixture_type, &mode, universe, address)
                    .map(|_| ())
            }
            Command::SetChannel {
                universe,
                channel,
                value,
            } => self.engine.set_channel(universe, channel, value),
            Command::ReleaseChannel { universe, channel } => {
                self.engine.release_channel(universe, channel)
            }
            Command::Assign { universe, route } => {
                if universe == 0 {
                    return Err(EngineError("universes are counted from 1".into()));
                }
                match route {
                    Some(route) => self.output.assign(universe, route),
                    None => self.output.unassign(universe),
                }
                Ok(())
            }
            Command::SaveScene {
                name,
                fixtures,
                fade,
            } => self.engine.save_scene(&name, &fixtures, fade),
            Command::RenameScene { from, to } => self.engine.rename_scene(&from, &to),
            Command::DeleteScene { name } => self.engine.delete_scene(&name),
            Command::RecallScene { name } => self.engine.recall_scene(&name, Instant::now()),
            Command::LoadProject { project, fade } => {
                self.engine.load_project(&project, Instant::now(), fade)?;
                let assigned: Vec<u16> = self.output.routes().keys().copied().collect();
                for universe in assigned {
                    self.output.unassign(universe);
                }
                for (&universe, setting) in &project.outputs {
                    match Route::try_from(setting.clone()) {
                        Ok(route) => self.output.assign(universe, route),
                        Err(error) => eprintln!("project output of universe {universe}: {error}"),
                    }
                }
                Ok(())
            }
            Command::SetProjectName { name } => {
                self.engine.set_project_name(&name);
                Ok(())
            }
            Command::SetLibrary { types } => {
                self.library = types;
                Ok(())
            }
            Command::SetFallback { scene } => self.engine.set_fallback(scene.as_deref()),
            Command::SetHangOutput { output } => {
                self.engine.set_hang_output(output);
                Ok(())
            }
            // @req FR-136
            Command::SetOutputEnabled { enabled } => {
                self.output.set_enabled(enabled);
                Ok(())
            }
            Command::SetBlackout { active } => {
                self.engine.set_blackout(active);
                Ok(())
            }
            Command::SetFreeze { active } => {
                self.engine.set_freeze(active, Instant::now());
                Ok(())
            }
            // @req FR-039
            Command::SetLayout { layout } => self.engine.set_layout(layout),
            Command::DeleteLayout { name } => self.engine.delete_layout(&name),
            // @req FR-040, FR-130
            Command::SetSceneFader { name, level } => self.engine.set_scene_fader(&name, level),
            Command::Stall { duration } => {
                thread::sleep(duration);
                Ok(())
            }
        }
    }

    /// The fixture types of the loaded project, then those of the library
    /// that the project has no own copy of.
    fn fixture_types(&self) -> Vec<FixtureType> {
        let own = self.engine.fixture_types();
        own.iter()
            .chain(
                self.library
                    .iter()
                    .filter(|t| !own.iter().any(|o| o.name == t.name)),
            )
            .cloned()
            .collect()
    }

    fn state(&self) -> State {
        let fixtures = self
            .engine
            .fixtures()
            .iter()
            .map(|f| FixtureState {
                fixture: f.clone(),
                levels: f
                    .channels
                    .iter()
                    .filter_map(|&a| self.engine.level(f.id, a).map(|l| (a, l.0)))
                    .collect(),
            })
            .collect();
        let frame = self.engine.frame();
        let mut numbers: Vec<u16> = frame.universes();
        numbers.extend(self.output.routes().keys());
        numbers.sort_unstable();
        numbers.dedup();
        let universes = numbers
            .into_iter()
            .map(|universe| UniverseState {
                universe,
                route: self.output.routes().get(&universe).map(RouteSetting::from),
                values: frame.universe(universe).to_vec(),
                set_channels: self.engine.set_channels(universe),
            })
            .collect();
        State {
            fixture_types: self.fixture_types(),
            fixtures,
            universes,
            scenes: self.engine.scenes().to_vec(),
            project: self.engine.project_name().map(str::to_string),
            fallback: self.engine.fallback().map(str::to_string),
            hang_output: self.engine.hang_output(),
            output_enabled: self.output.is_enabled(),
            blackout: self.engine.blackout(),
            layouts: self.engine.layouts().to_vec(),
            frozen: self.engine.frozen(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sends frames for two seconds while every fifth wake-up comes 40 ms
    /// late, as on a busy computer, and counts the frames sent.
    // @req NFR-001
    #[test]
    fn late_wake_ups_do_not_lower_the_frame_rate() {
        let start = Instant::now();
        let end = start + Duration::from_secs(2);
        let (mut now, mut next, mut frames) = (start, start, 0);
        while now < end {
            frames += 1;
            next = next_frame_at(next, now, FRAME_PERIOD);
            if next > now {
                now = next;
                if frames % 5 == 0 {
                    now += Duration::from_millis(40);
                }
            }
        }
        assert!(frames >= 80, "{frames} frames in 2 s, expected 80");
    }

    /// A frame more than one period late is followed at once by the next.
    // @req NFR-001
    #[test]
    fn a_frame_late_by_more_than_a_period_is_made_up() {
        let start = Instant::now();
        let late = start + FRAME_PERIOD + Duration::from_millis(30);
        let next = next_frame_at(start + FRAME_PERIOD, late, FRAME_PERIOD);
        assert_eq!(next, start + 2 * FRAME_PERIOD);
    }

    /// After a long stall the schedule restarts instead of sending a burst.
    // @req NFR-001
    #[test]
    fn a_long_stall_restarts_the_schedule() {
        let start = Instant::now();
        let stalled = start + Duration::from_secs(1);
        assert_eq!(next_frame_at(start, stalled, FRAME_PERIOD), stalled);
    }
}
