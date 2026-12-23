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
use crate::stageplan::Placement;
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
    /// Pan; a 16-bit pan has a second channel with the fine part.
    Pan,
    /// Tilt; a 16-bit tilt has a second channel with the fine part.
    Tilt,
    /// A colour wheel position.
    ColorWheel,
    /// A prism position.
    Prism,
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

/// A named range of DMX values of a channel, such as a gobo position.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ValueRange {
    pub name: String,
    /// Lowest DMX value of the range.
    pub low: u16,
    /// Highest DMX value of the range.
    pub high: u16,
}

/// What a mode says about one channel beyond its attribute.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ChannelDetail {
    /// Value the channel sends until it is set.
    pub default: u8,
    /// Position (from 0) in the mode of the channel whose fine part this
    /// channel carries.
    pub fine_of: Option<u16>,
    pub ranges: Vec<ValueRange>,
}

/// One channel layout of a fixture type, one attribute per channel.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Mode {
    pub name: String,
    pub channels: Vec<Attribute>,
    /// Details per channel, in the order of `channels`; may be empty.
    #[serde(default)]
    pub details: Vec<ChannelDetail>,
}

/// Where a fixture type comes from.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(export)]
pub enum Source {
    /// Described in dmx-studio.
    #[default]
    Created,
    /// From the built-in library, which took it from `library`.
    Builtin { library: String, licence: String },
    /// From an imported file.
    Imported { file: String },
}

/// A fixture description from the library.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FixtureType {
    #[serde(default)]
    pub manufacturer: String,
    pub name: String,
    #[serde(default)]
    pub version: Option<String>,
    pub modes: Vec<Mode>,
    #[serde(default)]
    pub source: Source,
    /// Whether the type was changed in dmx-studio.
    #[serde(default)]
    pub changed: bool,
}

/// What identifies a fixture type (ADR-0043): manufacturer, name, version
/// and whether it is an own version, compared exactly.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS,
)]
#[ts(export)]
pub struct FixtureKey {
    pub manufacturer: String,
    pub name: String,
    pub version: Option<String>,
    /// Whether this is an own version, shown with "(own)".
    pub changed: bool,
}

impl FixtureType {
    /// The key of the fixture type.
    pub fn key(&self) -> FixtureKey {
        FixtureKey {
            manufacturer: self.manufacturer.clone(),
            name: self.name.clone(),
            version: self.version.clone(),
            changed: self.changed,
        }
    }
}

/// The outcome of a correction of a fixture type.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub enum Correction {
    Applied,
    /// Not applied: the named fixtures would overlap; applied after the
    /// operator confirms.
    Confirm {
        fixtures: Vec<String>,
    },
}

/// How pan and tilt of a fixture are mounted: inverted or swapped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Orientation {
    pub invert_pan: bool,
    pub invert_tilt: bool,
    /// Pan and tilt swapped.
    pub swap: bool,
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
    /// Pan mirrored: 0 % and 100 % change places.
    pub invert_pan: bool,
    /// Tilt mirrored: 0 % and 100 % change places.
    pub invert_tilt: bool,
    /// Pan and tilt swapped.
    pub swap: bool,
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
}

/// What a flash button brings while it is held.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type")]
#[ts(export)]
pub enum FlashTarget {
    /// The stored values of a scene.
    Scene { name: String },
    /// Fixtures at full intensity.
    Fixtures { fixtures: Vec<FixtureId> },
}

/// Consecutive address ranges for a selection: the first fixture starts at
/// `start`, each following one `gap` channels after the end of the one before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AddressRun {
    pub start: u16,
    pub gap: u16,
}

/// The patch settings to change on a selection of fixtures; `None` leaves a
/// setting as it is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FixtureEdit {
    /// The name; a name ending with a number is numbered up in the order of
    /// selection.
    pub name: Option<String>,
    pub mode: Option<String>,
    pub universe: Option<u16>,
    pub addresses: Option<AddressRun>,
    /// Pan mirrored (FR-037).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub invert_pan: Option<bool>,
    /// Tilt mirrored (FR-037).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub invert_tilt: Option<bool>,
    /// Pan and tilt swapped (FR-037).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub swap: Option<bool>,
}

/// Why a change to a selection of fixtures was refused; no fixture changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditRefusal {
    /// The address ranges of these fixtures would end beyond channel 512.
    BeyondLastChannel(Vec<FixtureId>),
    /// The new address ranges overlap; these fixtures are affected. Apply
    /// again with confirmation to change them anyway.
    Overlaps(Vec<FixtureId>),
    /// The selected fixtures have different fixture types, so their mode
    /// cannot change.
    DifferentTypes,
    /// Another reason, such as an unknown fixture or mode.
    Invalid(String),
}

/// `name` for the fixture at `index` in the order of selection: a name that
/// ends with a number counts up from it, keeping its width; any other name
/// stays as it is.
// @req FR-224
fn numbered(name: &str, index: usize) -> String {
    let prefix = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let digits = &name[prefix.len()..];
    match digits.parse::<u64>() {
        Ok(first) if index > 0 => {
            let number = first.saturating_add(index as u64);
            format!("{prefix}{number:0width$}", width = digits.len())
        }
        _ => name.to_string(),
    }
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

/// The grand master, in percent; full unless the operator lowers it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct GrandMaster(f32);

impl Default for GrandMaster {
    fn default() -> Self {
        GrandMaster(100.0)
    }
}

/// A flash held on a device, with the order in which it was pressed.
#[derive(Clone, Debug, PartialEq)]
struct Flash {
    holder: u64,
    target: FlashTarget,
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
    /// The located fixtures (FR-214); never saved, so a restart ends locate.
    located: Vec<FixtureId>,
    /// The channel details of the mode of each fixture that has them (ADR-0044).
    details: HashMap<FixtureId, Vec<ChannelDetail>>,
    grand_master: GrandMaster,
    /// The flashes held on devices, oldest first.
    flashes: Vec<Flash>,
    fallback: Option<String>,
    /// The layouts of control pages (FR-039).
    layouts: Vec<Layout>,
    /// The fixtures on the stage plan (FR-034).
    placements: Vec<Placement>,
    hang_output: HangOutput,
    next_id: u32,
    /// Counts changes, so that the newest of two sources wins.
    order: u64,
}

impl Engine {
    /// An engine without a project, which offers the generic fixture types
    /// until a project is loaded.
    pub fn new() -> Self {
        Self {
            fixture_types: library::generic(),
            ..Self::default()
        }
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
        let found = fixture_type
            .modes
            .iter()
            .find(|m| m.name == mode)
            .ok_or_else(|| {
                EngineError(format!(
                    "fixture type '{}' has no mode '{mode}'",
                    fixture_type.name
                ))
            })?;
        let channels = found.channels.clone();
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
        // @req FR-176
        if !self
            .fixture_types
            .iter()
            .any(|t| t.key() == fixture_type.key())
        {
            self.fixture_types.push(fixture_type.clone());
        }
        self.next_id += 1;
        let id = FixtureId(self.next_id);
        if !found.details.is_empty() {
            self.details.insert(id, found.details.clone());
        }
        self.fixtures.push(Fixture {
            id,
            name: name.to_string(),
            type_name: fixture_type.name.clone(),
            mode: mode.to_string(),
            universe,
            address,
            channels,
            invert_pan: false,
            invert_tilt: false,
            swap: false,
        });
        Ok(id)
    }

    /// Changes the patch settings of the `fixtures` (in the order of
    /// selection) as `edit` says, all of them or none; `fixture_types`
    /// provides the modes. An overlap is applied only when `confirmed`.
    pub fn edit_fixtures(
        &mut self,
        fixtures: &[FixtureId],
        edit: &FixtureEdit,
        fixture_types: &[FixtureType],
        confirmed: bool,
    ) -> Result<(), EditRefusal> {
        let planned = self.plan_edit(fixtures, edit, fixture_types)?;
        // @req FR-222
        let beyond: Vec<FixtureId> = planned
            .iter()
            .filter(|f| usize::from(f.address) + f.channels.len().max(1) - 1 > CHANNELS)
            .map(|f| f.id)
            .collect();
        if !beyond.is_empty() {
            return Err(EditRefusal::BeyondLastChannel(beyond));
        }
        // @req FR-002
        if !confirmed {
            let overlaps = self.edit_overlaps(&planned);
            if !overlaps.is_empty() {
                return Err(EditRefusal::Overlaps(overlaps));
            }
        }
        for new in planned {
            // The channel details follow a changed mode (ADR-0044).
            let details = fixture_types
                .iter()
                .find(|t| t.name == new.type_name)
                .and_then(|t| t.modes.iter().find(|m| m.name == new.mode))
                .map(|m| m.details.clone())
                .filter(|d| !d.is_empty());
            match details {
                Some(details) => {
                    self.details.insert(new.id, details);
                }
                None if edit.mode.is_some() => {
                    self.details.remove(&new.id);
                }
                None => {}
            }
            if let Some(f) = self.fixtures.iter_mut().find(|f| f.id == new.id) {
                *f = new;
            }
        }
        Ok(())
    }

    /// The selected fixtures, in the order of selection, as `edit` would
    /// leave them; an address beyond channel 512 is kept for the caller to
    /// refuse.
    // @req FR-220, FR-221, FR-223, FR-224
    fn plan_edit(
        &self,
        fixtures: &[FixtureId],
        edit: &FixtureEdit,
        fixture_types: &[FixtureType],
    ) -> Result<Vec<Fixture>, EditRefusal> {
        let mut planned = Vec::with_capacity(fixtures.len());
        for (i, id) in fixtures.iter().enumerate() {
            if fixtures[..i].contains(id) {
                return Err(EditRefusal::Invalid(format!(
                    "fixture {} is selected twice",
                    id.0
                )));
            }
            let fixture = self
                .fixtures
                .iter()
                .find(|f| f.id == *id)
                .ok_or_else(|| EditRefusal::Invalid(format!("unknown fixture {}", id.0)))?;
            planned.push(fixture.clone());
        }
        if let Some(mode) = &edit.mode {
            if planned.iter().any(|f| f.type_name != planned[0].type_name) {
                return Err(EditRefusal::DifferentTypes);
            }
            for f in &mut planned {
                let channels = fixture_types
                    .iter()
                    .find(|t| t.name == f.type_name)
                    .and_then(|t| t.modes.iter().find(|m| m.name == *mode))
                    .ok_or_else(|| {
                        EditRefusal::Invalid(format!(
                            "fixture type '{}' has no mode '{mode}'",
                            f.type_name
                        ))
                    })?;
                f.mode.clone_from(mode);
                f.channels.clone_from(&channels.channels);
            }
        }
        if let Some(universe) = edit.universe {
            if universe == 0 {
                return Err(EditRefusal::Invalid("universes are counted from 1".into()));
            }
            for f in &mut planned {
                f.universe = universe;
            }
        }
        if let Some(run) = edit.addresses {
            if run.start == 0 {
                return Err(EditRefusal::Invalid("addresses start at 1".into()));
            }
            let mut next = usize::from(run.start);
            for f in &mut planned {
                f.address = u16::try_from(next).unwrap_or(u16::MAX);
                next += f.channels.len().max(1) + usize::from(run.gap);
            }
        }
        if let Some(name) = &edit.name {
            for (i, f) in planned.iter_mut().enumerate() {
                f.name = numbered(name, i);
            }
        }
        // @req FR-037
        for f in &mut planned {
            if let Some(invert) = edit.invert_pan {
                f.invert_pan = invert;
            }
            if let Some(invert) = edit.invert_tilt {
                f.invert_tilt = invert;
            }
            if let Some(swap) = edit.swap {
                f.swap = swap;
            }
        }
        Ok(planned)
    }

    /// The fixtures whose ranges would overlap after the selected fixtures
    /// took the `planned` patch: selected ones and others, each once.
    // @req FR-002
    fn edit_overlaps(&self, planned: &[Fixture]) -> Vec<FixtureId> {
        let after: Vec<&Fixture> = self
            .fixtures
            .iter()
            .filter(|f| planned.iter().all(|p| p.id != f.id))
            .chain(planned)
            .collect();
        let range = |f: &Fixture| {
            let start = usize::from(f.address);
            (start, start + f.channels.len().max(1) - 1)
        };
        let mut named = Vec::new();
        for p in planned {
            let (first, last) = range(p);
            for f in &after {
                let (start, end) = range(f);
                if f.id != p.id && f.universe == p.universe && start <= last && first <= end {
                    for id in [p.id, f.id] {
                        if !named.contains(&id) {
                            named.push(id);
                        }
                    }
                }
            }
        }
        named
    }

    /// A text for `refusal` that names the fixtures.
    pub fn describe_refusal(&self, refusal: &EditRefusal) -> String {
        let names = |ids: &[FixtureId]| {
            ids.iter()
                .map(|id| {
                    self.fixtures
                        .iter()
                        .find(|f| f.id == *id)
                        .map_or_else(|| id.0.to_string(), |f| f.name.clone())
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        match refusal {
            EditRefusal::BeyondLastChannel(ids) => format!(
                "no fixture changed: {} would extend beyond channel {CHANNELS}",
                names(ids)
            ),
            EditRefusal::Overlaps(ids) => {
                format!("addresses overlap {}; confirm to change anyway", names(ids))
            }
            EditRefusal::DifferentTypes => {
                "no fixture changed: the mode cannot change for different fixture types".into()
            }
            EditRefusal::Invalid(reason) => reason.clone(),
        }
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

    /// Sets how pan and tilt of `fixture` are mounted; every position it
    /// outputs from then on is inverted or swapped accordingly (ADR-0052).
    // @req FR-037
    pub fn set_orientation(
        &mut self,
        fixture: FixtureId,
        orientation: Orientation,
    ) -> Result<(), EngineError> {
        let fixture = self
            .fixtures
            .iter_mut()
            .find(|f| f.id == fixture)
            .ok_or_else(|| EngineError(format!("there is no fixture {}", fixture.0)))?;
        fixture.invert_pan = orientation.invert_pan;
        fixture.invert_tilt = orientation.invert_tilt;
        fixture.swap = orientation.swap;
        Ok(())
    }

    /// Chooses the named range `name` of the `attribute` channel on every
    /// given fixture whose mode has it: the middle of the range is output
    /// (ADR-0044). Fixtures without a range of this name keep their value.
    // @req FR-038
    pub fn choose_slot(&mut self, fixtures: &[FixtureId], attribute: Attribute, name: &str) {
        self.order += 1;
        let order = self.order;
        for fixture in self.fixtures.iter().filter(|f| fixtures.contains(&f.id)) {
            let details = self.details.get(&fixture.id).map_or(&[][..], Vec::as_slice);
            let Some(level) = range_level(fixture, details, attribute, |r| r.name == name) else {
                continue;
            };
            self.values
                .insert((fixture.id, attribute), Value { level, order });
            self.fades.remove(&(fixture.id, attribute));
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

    /// Sets the grand master to `level`, from 0 to 100 %; scenes, fades and
    /// flashes go on unchanged.
    // @req FR-202
    pub fn set_grand_master(&mut self, level: Percent) {
        self.grand_master = GrandMaster(level.0.clamp(0.0, 100.0));
    }

    /// The grand master.
    pub fn grand_master(&self) -> Percent {
        Percent(self.grand_master.0)
    }

    /// Starts the flash of `target`, held on the device `holder`; it wins
    /// over every other source and over the flashes pressed before it.
    // @req FR-206, FR-207, FR-209
    pub fn press_flash(&mut self, holder: u64, target: FlashTarget) -> Result<(), EngineError> {
        if let FlashTarget::Scene { name } = &target {
            self.scene_index(name)?;
        }
        self.flashes
            .retain(|f| !(f.holder == holder && f.target == target));
        self.order += 1;
        self.flashes.push(Flash {
            holder,
            target,
            order: self.order,
        });
        Ok(())
    }

    /// Ends the flash of `target` held on the device `holder`; it lasts as
    /// long as another device holds it.
    // @req FR-208, FR-210
    pub fn release_flash(&mut self, holder: u64, target: &FlashTarget) {
        self.flashes
            .retain(|f| !(f.holder == holder && &f.target == target));
    }

    /// Ends every flash held on the device `holder`, for example when it
    /// loses its connection.
    // @req FR-210
    pub fn release_flashes(&mut self, holder: u64) {
        self.flashes.retain(|f| f.holder != holder);
    }

    /// The values the held flashes bring; of two on the same attribute, the
    /// one pressed last. A scene brings its stored values on every attribute
    /// of its fixtures, zero where it stores none; fixtures bring full
    /// intensity, or full colour if they have no intensity channel.
    // @req FR-206, FR-207, FR-209
    fn flash_values(&self) -> HashMap<(FixtureId, Attribute), Value> {
        let mut values = HashMap::new();
        for flash in &self.flashes {
            let order = flash.order;
            match &flash.target {
                FlashTarget::Scene { name } => {
                    let Some(scene) = self.scenes.iter().find(|s| &s.name == name) else {
                        continue;
                    };
                    // Every attribute of a fixture in the scene comes from
                    // the scene, zero where it stores none.
                    let in_scene = self
                        .fixtures
                        .iter()
                        .filter(|f| scene.values.iter().any(|v| v.fixture == f.id));
                    for fixture in in_scene {
                        for &attribute in &fixture.channels {
                            let level = scene
                                .values
                                .iter()
                                .find(|v| v.fixture == fixture.id && v.attribute == attribute)
                                .map_or(0.0, |v| v.level);
                            values.insert(
                                (fixture.id, attribute),
                                Value {
                                    level: Percent(level),
                                    order,
                                },
                            );
                        }
                    }
                }
                FlashTarget::Fixtures { fixtures } => {
                    for fixture in self.fixtures.iter().filter(|f| fixtures.contains(&f.id)) {
                        for &attribute in fixture.channels.iter().filter(|&&a| lights(fixture, a)) {
                            values.insert(
                                (fixture.id, attribute),
                                Value {
                                    level: Percent(100.0),
                                    order,
                                },
                            );
                        }
                    }
                }
            }
        }
        values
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

    /// Locates `fixtures`, so that they can be found in the rig; unknown
    /// fixtures are ignored.
    // @req FR-214
    pub fn locate(&mut self, fixtures: &[FixtureId]) {
        self.located.clear();
        for &id in fixtures {
            if !self.located.contains(&id) && self.fixtures.iter().any(|f| f.id == id) {
                self.located.push(id);
            }
        }
    }

    /// Ends locate on every located fixture; they output the values of the
    /// other sources at once, without a fade.
    // @req FR-215
    pub fn end_locate(&mut self) {
        self.located.clear();
    }

    /// Locates only the fixture after the last located one, by universe and
    /// address; after the last fixture comes the first (Q-189).
    // @req FR-216
    pub fn locate_next(&mut self) {
        let order = self.patch_order();
        let Some(last) = order.iter().rposition(|id| self.located.contains(id)) else {
            return;
        };
        self.located = vec![order[(last + 1) % order.len()]];
    }

    /// Locates only the fixture before the first located one, by universe
    /// and address; before the first fixture comes the last (Q-189).
    // @req FR-216
    pub fn locate_previous(&mut self) {
        let order = self.patch_order();
        let Some(first) = order.iter().position(|id| self.located.contains(id)) else {
            return;
        };
        self.located = vec![order[(first + order.len() - 1) % order.len()]];
    }

    /// The located fixtures.
    pub fn located(&self) -> &[FixtureId] {
        &self.located
    }

    /// The fixtures by universe and start address.
    fn patch_order(&self) -> Vec<FixtureId> {
        let mut fixtures: Vec<&Fixture> = self.fixtures.iter().collect();
        fixtures.sort_by_key(|f| (f.universe, f.address, f.id));
        fixtures.into_iter().map(|f| f.id).collect()
    }

    /// Outputs the located fixtures at full intensity in open white, without
    /// gobo and prism, with pan and tilt at their centre; this wins over
    /// every other source (Q-188). "No gobo" is the range named "open" of the
    /// gobo channel, otherwise DMX 0 (Q-190); the colour wheel and the prism
    /// follow the same rule.
    // @req FR-214
    fn light_located(&self, frame: &mut Frame) {
        for fixture in self
            .fixtures
            .iter()
            .filter(|f| self.located.contains(&f.id))
        {
            let details = self.details.get(&fixture.id).map_or(&[][..], Vec::as_slice);
            let levels: HashMap<Attribute, (f32, u64)> = fixture
                .channels
                .iter()
                .filter_map(|&attribute| {
                    let level = match attribute {
                        Attribute::Intensity
                        | Attribute::Red
                        | Attribute::Green
                        | Attribute::Blue
                        | Attribute::White => 100.0,
                        Attribute::Pan | Attribute::Tilt => 50.0,
                        Attribute::Gobo | Attribute::ColorWheel | Attribute::Prism => {
                            range_level(fixture, details, attribute, |r| {
                                r.name.eq_ignore_ascii_case("open")
                            })
                            .map_or(0.0, |l| l.0)
                        }
                        _ => return None,
                    };
                    Some((attribute, (level, 0)))
                })
                .collect();
            let data = frame
                .universes
                .entry(fixture.universe)
                .or_insert([0; CHANNELS]);
            for (offset, out) in render(fixture, details, &levels).into_iter().enumerate() {
                if let Some((value, _)) = out {
                    data[usize::from(fixture.address) - 1 + offset] = value;
                }
            }
        }
    }

    /// Multiplies the intensity of every fixture by `factor` (0 to 1), and
    /// red, green, blue and white of the fixtures without intensity; with
    /// zero, this darkens every fixture. A channel with a fine channel is
    /// scaled as one 16-bit value (ADR-0044).
    // @req FR-026, FR-200, FR-201
    fn dim(&self, frame: &mut Frame, factor: f32) {
        for fixture in &self.fixtures {
            let details = self.details.get(&fixture.id).map_or(&[][..], Vec::as_slice);
            let data = frame
                .universes
                .entry(fixture.universe)
                .or_insert([0; CHANNELS]);
            let base = usize::from(fixture.address) - 1;
            for (offset, attribute) in fixture.channels.iter().enumerate() {
                if !lights(fixture, *attribute)
                    || details.get(offset).is_some_and(|d| d.fine_of.is_some())
                {
                    continue;
                }
                let fine = details
                    .iter()
                    .position(|d| d.fine_of.map(usize::from) == Some(offset));
                match fine {
                    Some(fine) => {
                        let wide =
                            u16::from(data[base + offset]) << 8 | u16::from(data[base + fine]);
                        let scaled = (f32::from(wide) * factor).round() as u16;
                        data[base + offset] = (scaled >> 8) as u8;
                        data[base + fine] = (scaled & 0xFF) as u8;
                    }
                    None => {
                        let value = &mut data[base + offset];
                        *value = (f32::from(*value) * factor).round() as u8;
                    }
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
        for fixture in &self.fixtures {
            let levels: HashMap<Attribute, (f32, u64)> = scene
                .values
                .iter()
                .filter(|v| v.fixture == fixture.id)
                .map(|v| (v.attribute, (v.level, 0)))
                .collect();
            if levels.is_empty() {
                continue;
            }
            let details = self.details.get(&fixture.id).map_or(&[][..], Vec::as_slice);
            let data = frame
                .universes
                .entry(fixture.universe)
                .or_insert([0; CHANNELS]);
            for (offset, out) in render(fixture, details, &levels).into_iter().enumerate() {
                if let Some((value, _)) = out {
                    data[usize::from(fixture.address) - 1 + offset] = value;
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

    /// Places a fixture on the stage plan, or moves it there.
    // @req FR-034
    pub fn set_placement(&mut self, placement: Placement) -> Result<(), EngineError> {
        if !self.fixtures.iter().any(|f| f.id == placement.fixture) {
            return Err(EngineError(format!(
                "there is no fixture {}",
                placement.fixture.0
            )));
        }
        let placement = placement
            .on_plan()
            .ok_or_else(|| EngineError("a place on the stage plan must be a number".into()))?;
        match self
            .placements
            .iter_mut()
            .find(|p| p.fixture == placement.fixture)
        {
            Some(existing) => *existing = placement,
            None => self.placements.push(placement),
        }
        Ok(())
    }

    /// Takes a fixture off the stage plan.
    // @req FR-034
    pub fn remove_placement(&mut self, fixture: FixtureId) -> Result<(), EngineError> {
        let before = self.placements.len();
        self.placements.retain(|p| p.fixture != fixture);
        if self.placements.len() == before {
            return Err(EngineError(format!(
                "fixture {} is not on the stage plan",
                fixture.0
            )));
        }
        Ok(())
    }

    /// The fixtures on the stage plan.
    pub fn placements(&self) -> &[Placement] {
        &self.placements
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
        self.details = self
            .fixtures
            .iter()
            .filter_map(|f| {
                let mode = project
                    .fixture_types
                    .iter()
                    .find(|t| t.name == f.type_name)?
                    .modes
                    .iter()
                    .find(|m| m.name == f.mode)?;
                (!mode.details.is_empty()).then(|| (f.id, mode.details.clone()))
            })
            .collect();
        self.next_id = self.fixtures.iter().map(|f| f.id.0).max().unwrap_or(0);
        self.values.clear();
        self.overrides.clear();
        self.fades.clear();
        // @req FR-218
        self.located.clear();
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
        // @req FR-205
        self.flashes.clear();
        self.grand_master = GrandMaster::default();
        self.layouts = project.layouts.clone();
        self.placements = project
            .placements
            .iter()
            .filter(|p| self.fixtures.iter().any(|f| f.id == p.fixture))
            .filter_map(|p| p.on_plan())
            .collect();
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

    /// Replaces the fixture type of the loaded project that has the
    /// manufacturer, name and version of `fixture_type`; refused, naming the
    /// fixtures, if a fixture would end beyond channel 512.
    // @req FR-180, FR-181, FR-227
    pub fn correct_fixture_type(
        &mut self,
        fixture_type: FixtureType,
        confirmed: bool,
    ) -> Result<Correction, EngineError> {
        let same = |t: &FixtureType| {
            t.manufacturer == fixture_type.manufacturer
                && t.name == fixture_type.name
                && t.version == fixture_type.version
        };
        let index = self.fixture_types.iter().position(same).ok_or_else(|| {
            EngineError(format!(
                "the project has no fixture type '{}'",
                fixture_type.name
            ))
        })?;
        let old_name = self.fixture_types[index].name.clone();
        // The channels each fixture of the type gets.
        let corrected: Vec<(usize, Vec<Attribute>)> = self
            .fixtures
            .iter()
            .enumerate()
            .filter(|(_, f)| f.type_name == old_name)
            .filter_map(|(i, f)| {
                let mode = fixture_type.modes.iter().find(|m| m.name == f.mode)?;
                Some((i, mode.channels.clone()))
            })
            .collect();
        let range = |i: usize| {
            let fixture = &self.fixtures[i];
            let count = corrected
                .iter()
                .find(|(c, _)| *c == i)
                .map_or(fixture.channels.len(), |(_, channels)| channels.len());
            let start = usize::from(fixture.address);
            (fixture.universe, start, start + count.max(1) - 1)
        };
        // @req FR-227
        let beyond: Vec<String> = corrected
            .iter()
            .filter(|(i, _)| range(*i).2 > CHANNELS)
            .map(|(i, _)| self.fixtures[*i].name.clone())
            .collect();
        if !beyond.is_empty() {
            return Err(EngineError(format!(
                "the correction would end {} beyond channel 512; nothing was changed",
                beyond.join(", ")
            )));
        }
        // @req FR-181
        if !confirmed {
            let mut overlapping: Vec<String> = Vec::new();
            for (i, _) in &corrected {
                let (universe, start, end) = range(*i);
                for other in 0..self.fixtures.len() {
                    let (u, s, e) = range(other);
                    if other != *i && u == universe && s <= end && start <= e {
                        for name in [&self.fixtures[*i].name, &self.fixtures[other].name] {
                            if !overlapping.contains(name) {
                                overlapping.push(name.clone());
                            }
                        }
                    }
                }
            }
            let grew = corrected
                .iter()
                .any(|(i, channels)| channels.len() != self.fixtures[*i].channels.len());
            if grew && !overlapping.is_empty() {
                return Ok(Correction::Confirm {
                    fixtures: overlapping,
                });
            }
        }
        for (i, channels) in corrected {
            let fixture = &mut self.fixtures[i];
            fixture.channels = channels;
            fixture.type_name = fixture_type.name.clone();
            // The channel details follow the corrected mode (ADR-0044).
            let details = fixture_type
                .modes
                .iter()
                .find(|m| m.name == fixture.mode)
                .map(|m| m.details.clone())
                .filter(|d| !d.is_empty());
            match details {
                Some(details) => self.details.insert(fixture.id, details),
                None => self.details.remove(&fixture.id),
            };
        }
        self.fixture_types[index] = FixtureType {
            changed: true,
            ..fixture_type
        };
        Ok(Correction::Applied)
    }

    /// Computes the channel values of the frame at `now`, with running fades.
    /// The frame due at `now`: the held frame while freeze is active, with
    /// blackout on top; both win over held flashes.
    // @req FR-026, FR-027, FR-028, FR-211, FR-212
    pub fn frame_at(&self, now: Instant) -> Frame {
        let mut frame = match &self.frozen {
            Some(held) => held.clone(),
            None => self.live_frame(now),
        };
        if self.blackout {
            self.dim(&mut frame, 0.0);
        }
        frame
    }

    /// The values of the scenes, fades, faders, changes and flashes at `now`,
    /// scaled by the grand master.
    // @req FR-004, FR-005, FR-013, FR-066, FR-130, FR-036, FR-037, FR-200, FR-206
    fn live_frame(&self, now: Instant) -> Frame {
        let mut frame = Frame::default();
        let mut orders: HashMap<(u16, u16), u64> = HashMap::new();
        let faders = self.fader_values();
        for fixture in &self.fixtures {
            let mut levels: HashMap<Attribute, (f32, u64)> = HashMap::new();
            for &attribute in &fixture.channels {
                let key = (fixture.id, attribute);
                let set = self.values.get(&key);
                match faders.get(&key) {
                    Some(fader) if set.is_none_or(|v| fader.order > v.order) => {
                        levels.insert(attribute, (fader.level.0, fader.order));
                    }
                    _ => {
                        if let Some(value) = set {
                            levels.insert(attribute, (self.current(key, now), value.order));
                        }
                    }
                }
            }
            let details = self.details.get(&fixture.id).map_or(&[][..], Vec::as_slice);
            let data = frame
                .universes
                .entry(fixture.universe)
                .or_insert([0; CHANNELS]);
            for (offset, out) in render(fixture, details, &levels).into_iter().enumerate() {
                let channel = fixture.address + offset as u16;
                data[usize::from(channel) - 1] = match out {
                    Some((value, order)) => {
                        orders.insert((fixture.universe, channel), order);
                        value
                    }
                    // @req FR-178
                    None => details.get(offset).map_or(0, |d| d.default),
                };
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
        let flashes = self.flash_values();
        if !flashes.is_empty() {
            for fixture in &self.fixtures {
                let levels: HashMap<Attribute, (f32, u64)> = fixture
                    .channels
                    .iter()
                    .filter_map(|&attribute| {
                        let flash = flashes.get(&(fixture.id, attribute))?;
                        Some((attribute, (flash.level.0, flash.order)))
                    })
                    .collect();
                if levels.is_empty() {
                    continue;
                }
                let details = self.details.get(&fixture.id).map_or(&[][..], Vec::as_slice);
                let data = frame
                    .universes
                    .entry(fixture.universe)
                    .or_insert([0; CHANNELS]);
                for (offset, out) in render(fixture, details, &levels).into_iter().enumerate() {
                    if let Some((value, _)) = out {
                        data[usize::from(fixture.address) - 1 + offset] = value;
                    }
                }
            }
        }
        if self.grand_master.0 < 100.0 {
            self.dim(&mut frame, self.grand_master.0 / 100.0);
        }
        if let Some(transition) = &self.transition {
            self.blend(&mut frame, transition, now);
        }
        self.light_located(&mut frame);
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
}

/// The channel values of `fixture` for a level and order per attribute:
/// pan and tilt are mirrored and swapped as the fixture is mounted (ADR-0052),
/// then a level with a fine channel is split into coarse and fine part
/// (ADR-0044). Channels whose attribute has no level stay `None`.
// @req FR-036, FR-037, FR-178
fn render(
    fixture: &Fixture,
    details: &[ChannelDetail],
    levels: &HashMap<Attribute, (f32, u64)>,
) -> Vec<Option<(u8, u64)>> {
    let mut levels = levels.clone();
    for (inverted, attribute) in [
        (fixture.invert_pan, Attribute::Pan),
        (fixture.invert_tilt, Attribute::Tilt),
    ] {
        if let (true, Some(entry)) = (inverted, levels.get_mut(&attribute)) {
            entry.0 = 100.0 - entry.0.clamp(0.0, 100.0);
        }
    }
    if fixture.swap {
        let pan = levels.remove(&Attribute::Pan);
        let tilt = levels.remove(&Attribute::Tilt);
        if let Some(tilt) = tilt {
            levels.insert(Attribute::Pan, tilt);
        }
        if let Some(pan) = pan {
            levels.insert(Attribute::Tilt, pan);
        }
    }
    let fine = |offset: usize| details.get(offset).and_then(|d| d.fine_of);
    let has_fine = |offset: usize| {
        details
            .iter()
            .any(|d| d.fine_of.map(usize::from) == Some(offset))
    };
    let wide = |level: f32| (level.clamp(0.0, 100.0) / 100.0 * 65535.0).round() as u16;
    fixture
        .channels
        .iter()
        .enumerate()
        .map(|(offset, attribute)| {
            let &(level, order) = levels.get(attribute)?;
            let value = if fine(offset).is_some() {
                (wide(level) & 0xFF) as u8
            } else if has_fine(offset) {
                (wide(level) >> 8) as u8
            } else {
                Percent(level).to_dmx()
            };
            Some((value, order))
        })
        .collect()
}

/// The level that outputs the middle of the first range of a coarse
/// `attribute` channel of `fixture` that `matches` (ADR-0044).
fn range_level(
    fixture: &Fixture,
    details: &[ChannelDetail],
    attribute: Attribute,
    matches: impl Fn(&ValueRange) -> bool,
) -> Option<Percent> {
    fixture
        .channels
        .iter()
        .zip(details)
        .filter(|(a, d)| **a == attribute && d.fine_of.is_none())
        .find_map(|(_, d)| d.ranges.iter().find(|r| matches(r)))
        .map(|r| {
            let middle = (f32::from(r.low) + f32::from(r.high)) / 2.0;
            Percent(middle.round().min(255.0) / 255.0 * 100.0)
        })
}

/// Whether `attribute` makes `fixture` give light: its intensity, or its
/// red, green, blue and white if it has no intensity channel.
fn lights(fixture: &Fixture, attribute: Attribute) -> bool {
    if fixture.channels.contains(&Attribute::Intensity) {
        attribute == Attribute::Intensity
    } else {
        matches!(
            attribute,
            Attribute::Red | Attribute::Green | Attribute::Blue | Attribute::White
        )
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
    /// Sets how pan and tilt of a fixture are mounted.
    SetOrientation {
        fixture: FixtureId,
        orientation: Orientation,
    },
    /// Chooses a named gobo, colour wheel or prism position.
    ChooseSlot {
        fixtures: Vec<FixtureId>,
        attribute: Attribute,
        name: String,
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
    /// Adds a fixture of the library type `key`, as `AddFixture`.
    AddLibraryFixture {
        key: FixtureKey,
        name: String,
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
    /// Changes the patch settings of several fixtures in one step.
    EditFixtures {
        fixtures: Vec<FixtureId>,
        edit: FixtureEdit,
        confirmed: bool,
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
    /// Locates fixtures.
    Locate {
        fixtures: Vec<FixtureId>,
    },
    /// Ends locate.
    EndLocate,
    /// Locates the next fixture by universe and address.
    LocateNext,
    /// Locates the previous fixture by universe and address.
    LocatePrevious,
    /// Adds a layout or replaces the one of the same name.
    SetLayout {
        layout: Layout,
    },
    DeleteLayout {
        name: String,
    },
    /// Places a fixture on the stage plan, or moves it there.
    SetPlacement {
        placement: Placement,
    },
    /// Takes a fixture off the stage plan.
    RemovePlacement {
        fixture: FixtureId,
    },
    /// Moves the on-screen fader of a scene.
    SetSceneFader {
        name: String,
        level: Percent,
    },
    SetGrandMaster {
        level: Percent,
    },
    /// Starts a flash held on the device `holder`.
    PressFlash {
        holder: u64,
        target: FlashTarget,
    },
    /// Ends a flash held on the device `holder`.
    ReleaseFlash {
        holder: u64,
        target: FlashTarget,
    },
    /// Ends every flash held on the device `holder`.
    ReleaseFlashes {
        holder: u64,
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
    /// The located fixtures.
    pub located: Vec<FixtureId>,
    /// The layouts of control pages (FR-039).
    pub layouts: Vec<Layout>,
    /// The grand master in percent.
    pub grand_master: f32,
    /// The fixtures on the stage plan (FR-034); omitted while there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<Placement>>")]
    pub placements: Vec<Placement>,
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
        library: library::generic(),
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
            // @req FR-037
            Command::SetOrientation {
                fixture,
                orientation,
            } => self.engine.set_orientation(fixture, orientation),
            // @req FR-038
            Command::ChooseSlot {
                fixtures,
                attribute,
                name,
            } => {
                self.engine.choose_slot(&fixtures, attribute, &name);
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
                self.add(&fixture_type, &name, &mode, universe, address, confirmed)
            }
            // @req FR-176
            Command::AddLibraryFixture {
                key,
                name,
                mode,
                universe,
                address,
                confirmed,
            } => {
                let fixture_type = self
                    .engine
                    .fixture_types()
                    .iter()
                    .chain(&self.library)
                    .find(|t| t.key() == key)
                    .cloned()
                    .ok_or_else(|| EngineError(format!("unknown fixture type '{}'", key.name)))?;
                self.add(&fixture_type, &name, &mode, universe, address, confirmed)
            }
            // @req FR-220, FR-222, FR-223, FR-224
            Command::EditFixtures {
                fixtures,
                edit,
                confirmed,
            } => {
                let types = self.fixture_types();
                self.engine
                    .edit_fixtures(&fixtures, &edit, &types, confirmed)
                    .map_err(|refusal| EngineError(self.engine.describe_refusal(&refusal)))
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
            // @req FR-214, FR-215, FR-216
            Command::Locate { fixtures } => {
                self.engine.locate(&fixtures);
                Ok(())
            }
            Command::EndLocate => {
                self.engine.end_locate();
                Ok(())
            }
            Command::LocateNext => {
                self.engine.locate_next();
                Ok(())
            }
            Command::LocatePrevious => {
                self.engine.locate_previous();
                Ok(())
            }
            // @req FR-039
            Command::SetLayout { layout } => self.engine.set_layout(layout),
            Command::DeleteLayout { name } => self.engine.delete_layout(&name),
            // @req FR-034
            Command::SetPlacement { placement } => self.engine.set_placement(placement),
            Command::RemovePlacement { fixture } => self.engine.remove_placement(fixture),
            // @req FR-040, FR-130
            Command::SetSceneFader { name, level } => self.engine.set_scene_fader(&name, level),
            Command::SetGrandMaster { level } => {
                self.engine.set_grand_master(level);
                Ok(())
            }
            Command::PressFlash { holder, target } => self.engine.press_flash(holder, target),
            Command::ReleaseFlash { holder, target } => {
                self.engine.release_flash(holder, &target);
                Ok(())
            }
            Command::ReleaseFlashes { holder } => {
                self.engine.release_flashes(holder);
                Ok(())
            }
            Command::Stall { duration } => {
                thread::sleep(duration);
                Ok(())
            }
        }
    }

    /// Adds a fixture of `fixture_type`; one that overlaps others only when
    /// `confirmed`.
    fn add(
        &mut self,
        fixture_type: &FixtureType,
        name: &str,
        mode: &str,
        universe: u16,
        address: u16,
        confirmed: bool,
    ) -> Result<(), EngineError> {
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
            .add_fixture(name, fixture_type, mode, universe, address)
            .map(|_| ())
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
            // @req NFR-030
            fixture_types: self.engine.fixture_types().to_vec(),
            fixtures,
            universes,
            scenes: self.engine.scenes().to_vec(),
            project: self.engine.project_name().map(str::to_string),
            fallback: self.engine.fallback().map(str::to_string),
            hang_output: self.engine.hang_output(),
            output_enabled: self.output.is_enabled(),
            blackout: self.engine.blackout(),
            layouts: self.engine.layouts().to_vec(),
            placements: self.engine.placements().to_vec(),
            frozen: self.engine.frozen(),
            grand_master: self.engine.grand_master().0,
            // @req FR-217
            located: self.engine.located().to_vec(),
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
