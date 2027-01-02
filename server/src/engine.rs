//! Show state and frame computation (architecture: building block `engine`).
//!
//! One thread owns the engine (ADR-0012). Other blocks send commands through
//! an [`EngineHandle`] and watch the published [`State`].

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::{oneshot, watch};
use ts_rs::TS;

use crate::effects::{
    EffectChannel, EffectDefinition, EffectDirection, EffectInstance, EffectTarget, Effects,
};
use crate::fade::fade_point;
use crate::layouts::{
    self, Action, ControlKind, Display, Indicator, Layout, Link, LinkRow, MeterSource, Named,
    OutputValue, RowOutput, StoredPosition,
};
use crate::library;
use crate::midi::{self, MidiInput, MidiLink};
use crate::output::{
    self, FRAME_RATES, ListeningNode, Output, OutputSettings, Route, RouteSetting,
};
use crate::projects::Project;
use crate::sender::{Change, Sender};
use crate::shared::{KeyMap, Shared};
use crate::stageplan::Placement;
use crate::watchdog::{self, Watchdog};

mod channel_value;
mod effect_targets;
mod effects;
mod light_fades;
mod link_rows;
mod masters;
mod source_mute;
pub use effects::{EffectCellError, EffectRate, QueuedEffect};
mod mixing;
mod reports;
use reports::{Board, Reporter, Request};
mod palettes;
mod scenes;
use scenes::shaped_level;
mod session;
mod values;
mod virtual_intensity;
pub use scenes::{DEFAULT_SCENE, SceneEffect, SceneGroupFader, ScenePart};
pub use values::{
    ChannelLevel, FixtureValues, GroupChannelLevel, OutputLevel, ValuesQuery, ValuesReport,
    WatchedChannel, WatchedGroupChannel, WatchedOutput,
};

pub use channel_value::ChannelValue;
use channel_value::ValueChannel;
use mixing::{ChannelMix, GroupSend, Mode as MixMode, RoutingCache};
mod rows;
use masters::MasterState;
pub use masters::{Master, MasterInput, MasterTarget};
pub use mixing::RowState;
pub use mixing::{
    ChannelRoute, ChannelSource, ChannelsReport, FixtureFlow, FlowChannel, FlowMaster,
    FlowProcessing, FlowQuery, FlowReport, FlowSource, GroupChannel, GroupChannelKind,
    GroupChannelState, GroupChannels, GroupHandSet, GroupLevel, HandSet, MixRule, MuteSolo,
    MuteTarget, OfferedAttribute, PROGRAMMER, Processing, ResponseCurve, SourceKind,
    VirtualIntensity, VirtualSource,
};
pub use palettes::{DEFAULT_COLOUR_NAMES, DEFAULT_FADE_MS, PaletteChange};
use rows::ChannelSettings;
pub use rows::{ChannelMixSetting, ChannelRule, ChannelType, MixDefaults, RowKey, RowKind};
use session::ColumnRun;
pub use session::{Cell, ColumnState, Quantise, Queued, Session, SessionState};
use virtual_intensity::{Dimmed, Dimmers, Mixed, is_additive, scale};

/// Number of channels in one DMX universe.
pub const CHANNELS: usize = 512;

/// Time between two frames: 40 frames per second.
pub const FRAME_PERIOD: Duration = Duration::from_millis(25);

/// A controllable property of a fixture. Written by name ("Red"); a raw
/// channel as "Raw:" and its channel number ("Raw:4", ADR-0080).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, TS)]
#[ts(
    export,
    type = "\"Intensity\" | \"Red\" | \"Green\" | \"Blue\" | \"White\" | \"Zoom\" | \"Focus\" | \"Iris\" | \"Gobo\" | \"Pan\" | \"Tilt\" | \"ColorWheel\" | \"Prism\" | \"Shutter\" | \"Amber\" | \"Lime\" | \"UV\" | \"Cyan\" | \"Magenta\" | \"Yellow\" | \"ColorTemperature\" | \"Frost\" | \"GoboRotation\" | \"PrismRotation\" | `Raw:${number}`"
)]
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
    /// Shutter and strobe, with named ranges such as open, closed and
    /// strobe speeds (FR-701).
    Shutter,
    /// Intensity of amber light (FR-702).
    Amber,
    /// Intensity of lime light (FR-703).
    Lime,
    /// Intensity of ultraviolet light (FR-704).
    #[allow(clippy::upper_case_acronyms)]
    UV,
    /// Subtractive colour mixing: the cyan flag (FR-705).
    Cyan,
    /// Subtractive colour mixing: the magenta flag (FR-705).
    Magenta,
    /// Subtractive colour mixing: the yellow flag (FR-705).
    Yellow,
    /// Colour temperature or its correction, CTO or CTB (FR-706).
    ColorTemperature,
    /// A frost or diffusion filter (FR-707).
    Frost,
    /// Rotation of a gobo or the gobo wheel: index, direction, speed (FR-708).
    GoboRotation,
    /// Rotation of a prism: direction and speed (FR-709).
    PrismRotation,
    /// A channel of an imported fixture that dmx-studio has no attribute
    /// for, by its channel number in the mode from 1; it is set as a DMX
    /// value (FR-560, ADR-0080). Its name is in the channel's detail.
    Raw(u16),
}

/// The attributes written by name, with their names.
// @req FR-701, FR-702, FR-703, FR-704, FR-705, FR-706, FR-707, FR-708, FR-709
const NAMED: [(Attribute, &str); 24] = [
    (Attribute::Intensity, "Intensity"),
    (Attribute::Red, "Red"),
    (Attribute::Green, "Green"),
    (Attribute::Blue, "Blue"),
    (Attribute::White, "White"),
    (Attribute::Zoom, "Zoom"),
    (Attribute::Focus, "Focus"),
    (Attribute::Iris, "Iris"),
    (Attribute::Gobo, "Gobo"),
    (Attribute::Pan, "Pan"),
    (Attribute::Tilt, "Tilt"),
    (Attribute::ColorWheel, "ColorWheel"),
    (Attribute::Prism, "Prism"),
    (Attribute::Shutter, "Shutter"),
    (Attribute::Amber, "Amber"),
    (Attribute::Lime, "Lime"),
    (Attribute::UV, "UV"),
    (Attribute::Cyan, "Cyan"),
    (Attribute::Magenta, "Magenta"),
    (Attribute::Yellow, "Yellow"),
    (Attribute::ColorTemperature, "ColorTemperature"),
    (Attribute::Frost, "Frost"),
    (Attribute::GoboRotation, "GoboRotation"),
    (Attribute::PrismRotation, "PrismRotation"),
];

impl Attribute {
    /// Whether the attribute jumps between positions instead of fading; a
    /// raw channel and the shutter jump too, so that a fade never runs
    /// through macros or strobe speeds (ADR-0080).
    // @req FR-560, FR-701
    pub fn is_stepped(self) -> bool {
        matches!(
            self,
            Attribute::Gobo | Attribute::Shutter | Attribute::Raw(_)
        )
    }
}

impl std::fmt::Display for Attribute {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Attribute::Raw(channel) => write!(f, "Raw:{channel}"),
            named => {
                let name = NAMED
                    .iter()
                    .find(|(a, _)| a == named)
                    .map_or("", |(_, n)| n);
                f.write_str(name)
            }
        }
    }
}

impl std::str::FromStr for Attribute {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if let Some(channel) = text.strip_prefix("Raw:") {
            return channel
                .parse::<u16>()
                .ok()
                .filter(|&c| c >= 1)
                .map(Attribute::Raw)
                .ok_or_else(|| format!("'{text}' is not a raw channel number"));
        }
        NAMED
            .iter()
            .find(|(_, n)| *n == text)
            .map(|(a, _)| *a)
            .ok_or_else(|| format!("unknown attribute '{text}'"))
    }
}

// @req FR-560
impl Serialize for Attribute {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Attribute {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = std::borrow::Cow::<str>::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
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
    /// The name the imported file gives a raw channel (FR-560); empty for
    /// other channels.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(optional, as = "Option<String>")]
    pub name: String,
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
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Scene {
    pub name: String,
    /// Fade time in milliseconds.
    pub fade_ms: u32,
    pub values: Vec<SceneValue>,
    /// The fixtures that showed a colour name when the scene was saved;
    /// their colour follows the master palette (FR-932, ADR-0121).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<SceneColour>>")]
    pub colours: Vec<SceneColour>,
    /// The cells of the scene's row on the Session page, by column name:
    /// clips with animations and stop marks (FR-442, FR-520, ADR-0061). The
    /// look clip of a group column is the scene's values for the fixtures
    /// of the group and needs no cell (FR-441).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[ts(as = "Option<BTreeMap<String, Cell>>", optional)]
    pub clips: BTreeMap<String, Cell>,
    /// Split fades, curve and move in black of the scene (FR-110 to FR-112).
    #[serde(default, skip_serializing_if = "is_default")]
    #[ts(as = "Option<SceneTiming>", optional)]
    pub timing: SceneTiming,
    /// The levels of faders and knobs the scene holds, by name (FR-1120).
    // @req FR-1120
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[ts(as = "Option<BTreeMap<String, f32>>", optional)]
    pub controls: BTreeMap<String, f32>,
    /// The faders and knobs that drive a virtual Intensity and that the scene
    /// holds as "not set" (FR-1633); none of them is in `controls`.
    // @req FR-1633
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    #[ts(as = "Option<BTreeSet<String>>", optional)]
    pub unset_controls: BTreeSet<String>,
    /// The outputs of XY pads, colour mixers and picker sliders the scene
    /// holds, by control name (FR-1520).
    // @req FR-1520
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[ts(as = "Option<BTreeMap<String, BTreeMap<RowOutput, f32>>>", optional)]
    pub outputs: BTreeMap<String, BTreeMap<RowOutput, f32>>,
    /// The effect instances the scene holds, by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[ts(as = "Option<BTreeMap<String, SceneEffect>>", optional)]
    pub effects: BTreeMap<String, SceneEffect>,
    /// The master palette, if the scene holds it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub palette: Option<String>,
    /// The fixtures whose look the scene holds, also those without a value.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<FixtureId>>", optional)]
    pub looks: Vec<FixtureId>,
    /// The levels of the group faders the scene holds (FR-1594).
    // @req FR-1594
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<SceneGroupFader>>", optional)]
    pub group_faders: Vec<SceneGroupFader>,
}

/// Whether `value` equals the default of its type; such fields are left out.
fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// A fixture of a scene that shows a colour name (FR-932, ADR-0121).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SceneColour {
    pub fixture: FixtureId,
    pub colour: String,
}

/// A named list of fixtures in a fixed order, with its group channels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Group {
    pub name: String,
    pub fixtures: Vec<FixtureId>,
    /// The own and added group channels and the automatic ones whose
    /// routing or processing changed (FR-353 to FR-365).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<GroupChannel>>")]
    pub channels: Vec<GroupChannel>,
}

impl Group {
    /// A group of `fixtures` without group channels.
    pub fn new(name: &str, fixtures: Vec<FixtureId>) -> Self {
        Group {
            name: name.to_string(),
            fixtures,
            channels: Vec::new(),
        }
    }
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

/// A palette: a colour for some or all of the colour names, in their order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Palette {
    pub name: String,
    pub colours: Vec<PaletteColour>,
}

/// A colour of a palette, as effect steps referred to it before ADR-0121;
/// only the colour name counts now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PaletteRef {
    pub palette: String,
    pub colour: String,
}

/// One colour of a colour list of an effect step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Step {
    /// A fixed colour.
    Colour(Rgb),
    /// The colour of a colour name in the master palette (FR-932).
    Name(String),
    /// A step of an older show or client; taken as `Name` of its colour.
    Palette(PaletteRef),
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

/// How much of a light colour at the hue `centre` (degrees) the colour at
/// `hue` holds: 1 at the centre, falling to 0 at `width` degrees away.
fn hue_weight(hue: f32, centre: f32, width: f32) -> f32 {
    let distance = (hue - centre).rem_euclid(360.0);
    let distance = distance.min(360.0 - distance);
    (1.0 - distance / width).max(0.0)
}

/// The levels (percent) of amber, lime, UV, cyan, magenta and yellow that
/// show `value` (FR-710), the same formula as `colourExtras` in the client:
///
/// - cyan, magenta and yellow filter out red, green and blue: cyan is
///   100 - red, magenta 100 - green, yellow 100 - blue (subtractive);
/// - amber (hue 45°), lime (hue 75°) and UV (violet, hue 270°) are the
///   chroma (max - min of red, green, blue) times a weight that is 1 at
///   their hue and 0 from 30° away, so a white or a colour of another hue
///   gives them nothing.
// @req FR-710
fn colour_extras(value: Rgb) -> [(Attribute, f32); 6] {
    let [r, g, b] = [value.red, value.green, value.blue].map(|v| v.clamp(0.0, 100.0));
    let max = r.max(g).max(b);
    let chroma = max - r.min(g).min(b);
    let hue = if chroma <= 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / chroma).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / chroma + 2.0)
    } else {
        60.0 * ((r - g) / chroma + 4.0)
    };
    let part = |centre: f32| chroma * hue_weight(hue, centre, 30.0);
    [
        (Attribute::Amber, part(45.0)),
        (Attribute::Lime, part(75.0)),
        (Attribute::UV, part(270.0)),
        (Attribute::Cyan, 100.0 - r),
        (Attribute::Magenta, 100.0 - g),
        (Attribute::Yellow, 100.0 - b),
    ]
}

/// The levels of the colour attributes of `fixture` that show `value`: red,
/// green and blue as they are, or with their shared part on white for a
/// fixture with red, green, blue and white (Q-177), and amber, lime, UV,
/// cyan, magenta and yellow as far as the fixture has them (FR-710). Empty
/// for a fixture without red, green, blue, cyan, magenta or yellow.
// @req FR-058, FR-710
fn colour_levels(fixture: &Fixture, value: Rgb) -> Vec<(Attribute, f32)> {
    let has = |a: Attribute| fixture.channels.contains(&a);
    let mut rgb = [
        (Attribute::Red, value.red),
        (Attribute::Green, value.green),
        (Attribute::Blue, value.blue),
    ];
    let mut levels = Vec::new();
    if rgb.iter().all(|&(a, _)| has(a)) && has(Attribute::White) {
        let white = value.red.min(value.green).min(value.blue);
        for (_, level) in &mut rgb {
            *level -= white;
        }
        levels.push((Attribute::White, white));
    }
    levels.splice(0..0, rgb.into_iter().filter(|&(a, _)| has(a)));
    levels.extend(colour_extras(value).into_iter().filter(|&(a, _)| has(a)));
    let mixes = |a: Attribute| {
        matches!(
            a,
            Attribute::Red
                | Attribute::Green
                | Attribute::Blue
                | Attribute::Cyan
                | Attribute::Magenta
                | Attribute::Yellow
        )
    };
    if !levels.iter().any(|&(a, _)| mixes(a)) {
        return Vec::new();
    }
    levels
}

/// The trimmed `name` for a `kind` of item, if it is not empty and none of
/// `names` other than `current` has it.
// @req FR-226
fn free_name(
    kind: &str,
    names: &[&str],
    name: &str,
    current: Option<&str>,
) -> Result<String, EngineError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(EngineError(format!("a {kind} needs a name")));
    }
    if Some(name) != current && names.contains(&name) {
        return Err(EngineError(format!(
            "a {kind} named '{name}' already exists"
        )));
    }
    Ok(name.to_string())
}

/// The actions of both lists of a button.
fn actions_of(control: &layouts::Control) -> impl Iterator<Item = &Action> {
    control.press.iter().chain(&control.release)
}

impl Command {
    /// Names `device` as the one that holds or releases the flashes.
    // @req FR-210
    pub(crate) fn held_by(&mut self, device: u64) {
        match self {
            Command::PressFlash { holder, .. } | Command::ReleaseFlash { holder, .. } => {
                *holder = device;
            }
            Command::Batch(commands) => commands.iter_mut().for_each(|c| c.held_by(device)),
            _ => {}
        }
    }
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
    /// The Switch inputs of effect instances that the button `control`
    /// feeds (FR-846).
    Control { control: String },
}

/// Consecutive address ranges for a selection: the first fixture starts at
/// `start`, each following one `gap` channels after the end of the one before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AddressRun {
    pub start: u16,
    pub gap: u16,
}

/// A fixture to add together with others in one step (FR-305).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NewFixture {
    pub name: String,
    pub type_name: String,
    pub mode: String,
    pub universe: u16,
    pub address: u16,
    /// The library type to add, by its full key (ADR-0043); without it the
    /// type is found by `type_name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub key: Option<FixtureKey>,
}

/// A copy of the patched fixture `of`, to add at `universe` and `address`
/// under `name` (FR-712).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FixtureCopy {
    pub of: FixtureId,
    pub name: String,
    pub universe: u16,
    pub address: u16,
}

/// The patch settings to change on a selection of fixtures; `None` leaves a
/// setting as it is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FixtureEdit {
    /// The name; on several fixtures it is numbered up in the order of
    /// their addresses (FR-530).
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

/// `name` for the fixture at `index` in the address order of `count`
/// fixtures: a name that ends with a number counts up from it, keeping its
/// width; on several fixtures any other name gets a number from 1.
// @req FR-530
fn numbered(name: &str, index: usize, count: usize) -> String {
    let prefix = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let digits = &name[prefix.len()..];
    match digits.parse::<u64>() {
        Ok(first) if index > 0 => {
            let number = first.saturating_add(index as u64);
            format!("{prefix}{number:0width$}", width = digits.len())
        }
        Ok(_) => name.to_string(),
        Err(_) if count > 1 => format!("{} {}", name.trim_end(), index + 1),
        Err(_) => name.to_string(),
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
    /// Time before the fade starts (FR-110).
    delay: Duration,
    duration: Duration,
    curve: Curve,
    order: u64,
}

/// A crossfader with a next scene (FR-116).
#[derive(Clone, Debug, PartialEq)]
struct Crossfader {
    next: String,
    /// The levels of the attributes of the next scene when it was picked;
    /// none for a virtual Intensity without a value.
    from: HashMap<(FixtureId, Attribute), f32>,
    /// The positions of the controls of the next scene then; none for one
    /// that was not set.
    controls: BTreeMap<String, Option<f32>>,
    /// Their outputs then (FR-1521).
    outputs: BTreeMap<String, BTreeMap<RowOutput, f32>>,
    /// The positions of its group faders then (FR-1594).
    group_faders: BTreeMap<scenes::FaderKey, f32>,
    /// The mix then of the channels whose light may move as a whole.
    before: BTreeMap<light_fades::Key, Vec<mixing::Kept>>,
}

/// The attribute types that a scene can time on their own (FR-110).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AttributeType {
    Intensity,
    Colour,
    Position,
    Beam,
}

fn attribute_type(attribute: Attribute) -> AttributeType {
    match attribute {
        Attribute::Intensity => AttributeType::Intensity,
        Attribute::Red
        | Attribute::Green
        | Attribute::Blue
        | Attribute::White
        | Attribute::ColorWheel
        | Attribute::Amber
        | Attribute::Lime
        | Attribute::UV
        | Attribute::Cyan
        | Attribute::Magenta
        | Attribute::Yellow
        | Attribute::ColorTemperature => AttributeType::Colour,
        Attribute::Pan | Attribute::Tilt => AttributeType::Position,
        Attribute::Zoom
        | Attribute::Focus
        | Attribute::Iris
        | Attribute::Gobo
        | Attribute::Prism
        | Attribute::Shutter
        | Attribute::Frost
        | Attribute::GoboRotation
        | Attribute::PrismRotation
        | Attribute::Raw(_) => AttributeType::Beam,
    }
}

/// The delay and fade time of `attribute` in `scene`: its own split, or the
/// fade time of the scene.
// @req FR-110
fn split_of(scene: &Scene, attribute: Attribute) -> Split {
    let timing = &scene.timing;
    let own = match attribute_type(attribute) {
        AttributeType::Intensity => timing.intensity,
        AttributeType::Colour => timing.colour,
        AttributeType::Position => timing.position,
        AttributeType::Beam => timing.beam,
    };
    own.unwrap_or(Split {
        delay: Duration::ZERO,
        fade: Duration::from_millis(u64::from(scene.fade_ms)),
    })
}

/// The time from the recall of `scene` until its last attribute arrives.
fn scene_length(scene: &Scene) -> Duration {
    scene
        .values
        .iter()
        .map(|v| {
            let split = split_of(scene, v.attribute);
            split.delay + split.fade
        })
        .max()
        .unwrap_or(Duration::ZERO)
}

/// The master timeout of a new show (FR-082, Q-037).
pub const DEFAULT_MASTER_TIMEOUT: Duration = Duration::from_secs(30);
/// The shortest master timeout (FR-078).
pub const MASTER_TIMEOUT_MIN: Duration = Duration::from_secs(5);
/// The longest master timeout (FR-078).
pub const MASTER_TIMEOUT_MAX: Duration = Duration::from_secs(600);

/// The speed master, in percent; 100 % unless the operator changes it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct SpeedMaster(f32);

impl Default for SpeedMaster {
    fn default() -> Self {
        SpeedMaster(100.0)
    }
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

/// The show and the values set by the operator. A copy shares the show and
/// is what reports are built from (ADR-0128).
#[derive(Clone, Debug, Default)]
pub struct Engine {
    /// The name of the loaded project.
    project: Option<String>,
    /// The fixture types of the loaded project (Q-103).
    fixture_types: Shared<Vec<FixtureType>>,
    transition: Option<Transition>,
    fixtures: Shared<Vec<Fixture>>,
    /// The scenes and the changes no control names: one source per
    /// channel in which the latest change wins (FR-1040, Q-246).
    values: Shared<KeyMap<(FixtureId, Attribute), Value>>,
    /// The scene that set each value of `values`; none for other changes.
    origins: KeyMap<(FixtureId, Attribute), String>,
    /// Values set by hand on fixture channels, with their order (FR-535).
    hand: Shared<KeyMap<(FixtureId, Attribute), (f32, u64)>>,
    /// Values that named controls send to fixture channels.
    controls: BTreeMap<String, HashMap<(FixtureId, Attribute), Value>>,
    /// Values sent to group channels by controls or by hand (FR-360).
    sends: Shared<Vec<GroupSend>>,
    /// The last position of each fader and knob, by control name (FR-1588, FR-009).
    control_levels: Shared<BTreeMap<String, f32>>,
    /// What the faders and knobs send whose position is part of the way to or
    /// from "not set" (FR-1634); all others send their position.
    control_sent: BTreeMap<String, Option<f32>>,
    /// The last values of the outputs of XY pads and colour controls with
    /// link rows, by control name (FR-1520).
    control_outputs: BTreeMap<String, BTreeMap<RowOutput, f32>>,
    /// The values of the faders with the behaviour Channel value (FR-721).
    channel_values: Shared<BTreeMap<ValueChannel, f32>>,
    /// The groups and fixtures that are muted or soloed (FR-366, FR-1609).
    mute_solo: MuteSolo,
    /// Raw channels set by hand in the channel view (FR-339).
    overrides: BTreeMap<(u16, u16), Override>,
    /// Raw channels that named controls drive (FR-420, FR-421), by universe,
    /// channel and control; a value set by hand wins over them (FR-371).
    channel_controls: BTreeMap<(u16, u16, String), Override>,
    /// Goes up when a control starts or ends to send to a channel or a group
    /// channel, but not with the values it sends (FR-1596).
    sent_keys: u64,
    fades: KeyMap<(FixtureId, Attribute), Fade>,
    /// The channels on their way from one mix to another (FR-1634).
    light_fades: BTreeMap<light_fades::Key, Vec<light_fades::Layer>>,
    /// The virtual Intensities that the operator set since the start and no
    /// recall has set since (FR-1633).
    set_by_operator: BTreeSet<(FixtureId, Attribute)>,
    scenes: Shared<Vec<Scene>>,
    /// Recalled levels on their way, the current scene's baseline (ADR-0127).
    scene_state: scenes::SceneState,
    /// Whether blackout is active.
    blackout: bool,
    /// The output held while freeze is active.
    frozen: Option<Frame>,
    /// What each virtual Intensity gave when freeze began, in percent.
    frozen_virtual: BTreeMap<FixtureId, f32>,
    /// The located fixtures (FR-214); never saved, so a restart ends locate.
    located: Vec<FixtureId>,
    /// The channel details of the mode of each fixture that has them (ADR-0044).
    details: Shared<HashMap<FixtureId, Vec<ChannelDetail>>>,
    grand_master: GrandMaster,
    /// The flashes held on devices, oldest first.
    flashes: Vec<Flash>,
    fallback: Option<String>,
    /// How long the master device may be gone; `None` while off (FR-078).
    master_timeout: Option<Duration>,
    /// The fade to the fallback look after the master device was lost.
    fallback_look: Option<Transition>,
    /// Whether the fallback look is sent for the DMX nodes to record.
    preparing_nodes: bool,
    /// The layouts of control pages (FR-039).
    layouts: Shared<Vec<Layout>>,
    /// The fixtures on the stage plan (FR-034).
    placements: Shared<Vec<Placement>>,
    /// The buttons and faders of MIDI controllers linked to functions
    /// (FR-031, ADR-0078).
    midi_links: Shared<Vec<MidiLink>>,
    /// The groups of fixtures (FR-051).
    groups: Shared<Vec<Group>>,
    /// The colour names, palettes and master palette (FR-930, FR-931).
    palettes: palettes::Palettes,
    /// The colour name each fixture shows, until one of its colour
    /// attributes is set otherwise (FR-936).
    showing: HashMap<FixtureId, String>,
    hang_output: HangOutput,
    speed_master: SpeedMaster,
    /// What reading the loaded project left out (FR-225).
    load_messages: Vec<String>,
    /// Whether move in black is switched off (FR-112); on by default.
    no_move_in_black: bool,
    /// The crossfaders that have a next scene, by number (ADR-0049).
    crossfaders: BTreeMap<u32, Crossfader>,
    /// The settings of the Session page (ADR-0061).
    session: Session,
    /// Where the beat count starts while no beat 1 was tapped (ADR-0061).
    clock: session::Clock,
    /// What plays and waits in each Session column (ADR-0061).
    columns: BTreeMap<String, ColumnRun>,
    /// The values of a waiting row launch on fixtures of no group column.
    pending_row: Option<(String, Instant)>,
    next_id: u32,
    /// Counts changes, so that the newest of two sources wins.
    order: u64,
    /// The scene recalled last, until another project is loaded (FR-400).
    current_scene: Option<String>,
    /// The scene a Status display names: the one recalled last, by a button,
    /// the Scenes panel or a Session row, until Stop all (FR-913).
    status_recall: Option<String>,
    /// The one show tempo of the project (FR-381).
    show_tempo: ShowTempo,
    /// The fade time of every scene recall while a button set one; not saved
    /// (FR-1060, Q-565).
    recall_fade: Option<Duration>,
    /// Whether the next scene recall cuts (FR-1061).
    next_instant: bool,
    /// The effect definitions and instances (ADR-0110).
    effects: effects::EffectEngine,
    /// The source order and own rule of the fixture channels (ADR-0124).
    channel_mix: Shared<BTreeMap<(FixtureId, Attribute), ChannelSettings>>,
    /// The default rule of each channel type (FR-1037).
    mix_defaults: MixDefaults,
    /// The display order of the channels by fixture type (FR-1020).
    channel_orders: BTreeMap<String, Vec<Attribute>>,
    /// The group channels of every group, built on change (ADR-0129).
    routing_cache: RoutingCache,
    /// The inputs connected to fixture channels after the mix (FR-1596).
    masters: Shared<Vec<Master>>,
    /// What the connections come to for the frame (FR-1597, FR-1599).
    master_state: RefCell<MasterState>,
}

/// The lowest and highest show tempo in beats per minute (FR-381).
pub const TEMPO_RANGE: (f32, f32) = (40.0, 240.0);

/// The show tempo of a new project in beats per minute.
pub const DEFAULT_TEMPO: f32 = 120.0;

/// The one show tempo and the time of the last beat 1 (FR-381).
#[derive(Clone, Copy, Debug)]
struct ShowTempo {
    bpm: f32,
    beat_one: Option<Instant>,
}

impl Default for ShowTempo {
    fn default() -> Self {
        ShowTempo {
            bpm: DEFAULT_TEMPO,
            beat_one: None,
        }
    }
}

impl Engine {
    /// An engine without a project, which offers the generic fixture types
    /// until a project is loaded.
    pub fn new() -> Self {
        Self {
            fixture_types: library::generic().into(),
            master_timeout: Some(DEFAULT_MASTER_TIMEOUT),
            palettes: palettes::Palettes::new(),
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
        // @req FR-1126
        self.sync_default();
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
        self.settle_rows();
        Ok(())
    }

    /// Adds the `fixtures` in this order, all of them or none, with types
    /// from `fixture_types`; puts them into the group `group`, which is
    /// created if it does not exist. Returns their IDs.
    // @req FR-305, FR-308, FR-309, FR-310, FR-312, FR-319
    pub fn add_fixtures(
        &mut self,
        fixtures: &[NewFixture],
        fixture_types: &[FixtureType],
        group: Option<&str>,
    ) -> Result<Vec<FixtureId>, EngineError> {
        let mut planned: Vec<(FixtureType, &NewFixture, usize)> = Vec::new();
        for new in fixtures {
            let fixture_type = fixture_types
                .iter()
                .find(|t| match &new.key {
                    Some(key) => t.key() == *key,
                    None => t.name == new.type_name,
                })
                .ok_or_else(|| {
                    EngineError(format!(
                        "'{}' does not fit: unknown fixture type '{}'",
                        new.name, new.type_name
                    ))
                })?;
            let count = fixture_type
                .modes
                .iter()
                .find(|m| m.name == new.mode)
                .map(|m| m.channels.len().max(1))
                .ok_or_else(|| {
                    EngineError(format!(
                        "'{}' does not fit: fixture type '{}' has no mode '{}'",
                        new.name, fixture_type.name, new.mode
                    ))
                })?;
            let first = usize::from(new.address);
            let last = first + count - 1;
            if new.universe == 0 || new.address == 0 || last > CHANNELS {
                return Err(EngineError(format!(
                    "'{}' does not fit: universe {} address {} to {last} is outside the universe",
                    new.name, new.universe, new.address
                )));
            }
            let taken = self.overlapping(new.universe, new.address, count);
            let batch = planned.iter().any(|(_, other, n)| {
                let start = usize::from(other.address);
                other.universe == new.universe && start <= last && first < start + n
            });
            if !taken.is_empty() || batch {
                return Err(EngineError(format!(
                    "'{}' does not fit: universe {} address {} to {last} is in use",
                    new.name, new.universe, new.address
                )));
            }
            planned.push((fixture_type.clone(), new, count));
        }
        if group.is_some_and(|g| g.trim().is_empty()) {
            return Err(EngineError("a group needs a name".into()));
        }
        let mut ids = Vec::with_capacity(planned.len());
        for (fixture_type, new, _) in planned {
            let id = self.add_fixture(
                &new.name,
                &fixture_type,
                &new.mode,
                new.universe,
                new.address,
            )?;
            ids.push(id);
        }
        if let Some(name) = group {
            let name = name.trim();
            match self.groups.iter_mut().find(|g| g.name == name) {
                Some(existing) => existing.fixtures.extend(&ids),
                None => self.groups.push(Group::new(name, ids.clone())),
            }
            self.settle_effects();
        }
        Ok(ids)
    }

    /// Adds the `copies` in this order, all of them or none, each of the type
    /// and mode of its original, with its settings (pan and tilt mounting,
    /// channel details) and in its groups after their fixtures; scenes,
    /// palettes and the stage plan are left as they are. Returns their IDs.
    // @req FR-712, FR-308, FR-309
    pub fn duplicate_fixtures(
        &mut self,
        copies: &[FixtureCopy],
    ) -> Result<Vec<FixtureId>, EngineError> {
        let mut originals = Vec::with_capacity(copies.len());
        let mut news = Vec::with_capacity(copies.len());
        for copy in copies {
            let original = self
                .fixtures
                .iter()
                .find(|f| f.id == copy.of)
                .cloned()
                .ok_or_else(|| {
                    EngineError(format!(
                        "'{}' does not fit: fixture {} to copy is not in the patch",
                        copy.name, copy.of.0
                    ))
                })?;
            let key = self
                .fixture_types
                .iter()
                .find(|t| t.name == original.type_name)
                .map(FixtureType::key);
            news.push(NewFixture {
                name: copy.name.clone(),
                type_name: original.type_name.clone(),
                mode: original.mode.clone(),
                universe: copy.universe,
                address: copy.address,
                key,
            });
            originals.push(original);
        }
        let types = self.fixture_types.clone();
        let ids = self.add_fixtures(&news, &types, None)?;
        for (original, id) in originals.iter().zip(&ids) {
            if let Some(made) = self.fixtures.iter_mut().find(|f| f.id == *id) {
                made.channels = original.channels.clone();
                made.invert_pan = original.invert_pan;
                made.invert_tilt = original.invert_tilt;
                made.swap = original.swap;
            }
            match self.details.get(&original.id).cloned() {
                Some(details) => self.details.insert(*id, details),
                None => self.details.remove(id),
            };
            for group in &mut self.groups {
                if group.fixtures.contains(&original.id) {
                    group.fixtures.push(*id);
                }
            }
        }
        self.settle_effects();
        self.rebind_rows();
        Ok(ids)
    }

    /// What uses the `fixtures`: scenes and controls, by name.
    // @req FR-534
    pub fn fixture_users(&self, fixtures: &[FixtureId]) -> Vec<String> {
        let uses = |list: &[FixtureId]| list.iter().any(|id| fixtures.contains(id));
        let mut users = Vec::new();
        for scene in &self.scenes {
            if scene.values.iter().any(|v| fixtures.contains(&v.fixture))
                || scene.colours.iter().any(|c| fixtures.contains(&c.fixture))
            {
                users.push(format!("scene '{}'", scene.name));
            }
        }
        for control in self
            .layouts
            .iter()
            .flat_map(|l| &l.pages)
            .flat_map(|p| &p.controls)
        {
            let in_actions = actions_of(control).any(|a| match a {
                Action::FlashFixtures { fixtures: list } => uses(list),
                Action::FlashFixture { fixture } => fixtures.contains(fixture),
                _ => false,
            });
            if in_actions
                || matches!(&control.link, Some(Link::Flash {
                    target: FlashTarget::Fixtures { fixtures: list },
                }) if uses(list))
            {
                users.push(format!("control '{}'", control.name));
            }
        }
        users
    }

    /// Removes the `fixtures` from the patch, their groups, the stage plan,
    /// scenes and controls. Fixtures that something uses are
    /// removed only when `confirmed`; otherwise the error names the users.
    // @req FR-321, FR-534
    pub fn remove_fixtures(
        &mut self,
        fixtures: &[FixtureId],
        confirmed: bool,
    ) -> Result<(), EngineError> {
        if let Some(id) = fixtures
            .iter()
            .find(|id| !self.fixtures.iter().any(|f| f.id == **id))
        {
            return Err(EngineError(format!("there is no fixture {}", id.0)));
        }
        let users = self.fixture_users(fixtures);
        if !users.is_empty() && !confirmed {
            return Err(EngineError(format!(
                "the fixtures are used by {}; confirm to remove them",
                users.join(", ")
            )));
        }
        let gone = |id: &FixtureId| fixtures.contains(id);
        self.fixtures.retain(|f| !gone(&f.id));
        self.leave_groups(fixtures);
        self.placements.retain(|p| !gone(&p.fixture));
        self.values.retain(|(id, _), _| !gone(id));
        self.channel_mix.retain(|(id, _), _| !gone(id));
        self.origins.retain(|(id, _), _| !gone(id));
        self.hand.retain(|(id, _), _| !gone(id));
        for values in self.controls.values_mut() {
            values.retain(|(id, _), _| !gone(id));
        }
        let kept = |t: &MuteTarget| !matches!(t, MuteTarget::Fixture { id } if gone(id));
        self.mute_solo.muted.retain(kept);
        self.mute_solo.soloed.retain(kept);
        self.fades.retain(|(id, _), _| !gone(id));
        self.light_fades.retain(|(id, _), _| !gone(id));
        self.set_by_operator.retain(|(id, _)| !gone(id));
        self.details.retain(|id, _| !gone(id));
        self.showing.retain(|id, _| !gone(id));
        self.located.retain(|id| !gone(id));
        for scene in &mut self.scenes {
            scene.values.retain(|v| !gone(&v.fixture));
            scene.colours.retain(|c| !gone(&c.fixture));
        }
        for link in self.links_mut() {
            if let Link::Flash {
                target: FlashTarget::Fixtures { fixtures: list },
            } = link
            {
                list.retain(|id| !gone(id));
            }
        }
        for action in self
            .layouts
            .iter_mut()
            .flat_map(|l| &mut l.pages)
            .flat_map(|p| &mut p.controls)
            .flat_map(|c| c.press.iter_mut().chain(&mut c.release))
        {
            if let Action::FlashFixtures { fixtures: list } = action {
                list.retain(|id| !gone(id));
            }
        }
        for flash in &mut self.flashes {
            if let FlashTarget::Fixtures { fixtures: list } = &mut flash.target {
                list.retain(|id| !gone(id));
            }
        }
        self.forget_effect_fixtures(fixtures);
        Ok(())
    }

    /// The selected fixtures, in the order of their addresses, as `edit`
    /// would leave them; an address beyond channel 512 is kept for the caller
    /// to refuse.
    // @req FR-220, FR-221, FR-529, FR-530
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
        // @req FR-529, FR-530
        planned.sort_by_key(|f| (f.universe, f.address));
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
            let count = planned.len();
            for (i, f) in planned.iter_mut().enumerate() {
                f.name = numbered(name, i, count);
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
        self.end_fallback();
        let mut set = Vec::new();
        for fixture in self.fixtures.iter().filter(|f| fixtures.contains(&f.id)) {
            if fixture.has(attribute) {
                let order = self.order;
                self.values
                    .insert((fixture.id, attribute), Value { level, order });
                self.origins.remove(&(fixture.id, attribute));
                self.fades.remove(&(fixture.id, attribute));
                if is_colour(attribute) {
                    self.showing.remove(&fixture.id);
                }
                set.push((fixture.id, attribute));
            }
        }
        for key in set {
            self.join_scenes(key);
            self.free_look(key);
            // @req FR-1633
            if self.is_virtual(key) {
                self.set_by_operator.insert(key);
            }
        }
    }

    /// Lists the row of the scenes and unnamed changes on a channel.
    // @req FR-1034
    fn join_scenes(&mut self, key: (FixtureId, Attribute)) {
        self.join_row(key, RowKind::Scenes, "", None);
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
        self.end_fallback();
        let order = self.order;
        for fixture in self.fixtures.iter().filter(|f| fixtures.contains(&f.id)) {
            let details = self.details.get(&fixture.id).map_or(&[][..], Vec::as_slice);
            let Some(level) = range_level(fixture, details, attribute, |r| r.name == name) else {
                continue;
            };
            self.values
                .insert((fixture.id, attribute), Value { level, order });
            self.origins.remove(&(fixture.id, attribute));
            self.fades.remove(&(fixture.id, attribute));
        }
    }

    /// The level of an attribute of a fixture after the mix of the sources
    /// that set it, without fades and animations; none if nothing set it.
    pub fn level(&self, fixture: FixtureId, attribute: Attribute) -> Option<Percent> {
        self.programmed_levels()
            .get(&fixture)
            .and_then(|levels| levels.get(&attribute))
            .map(|&l| Percent(l))
    }

    /// The last position of each fader and knob.
    pub fn control_levels(&self) -> Vec<ControlLevel> {
        self.control_levels
            .iter()
            .map(|(control, &level)| ControlLevel {
                control: control.clone(),
                level,
            })
            .collect()
    }

    /// The values of the outputs of each XY pad and colour control.
    // @req FR-1521
    pub fn control_outputs(&self) -> Vec<ControlOutputs> {
        self.control_outputs
            .iter()
            .map(|(control, values)| ControlOutputs {
                control: control.clone(),
                outputs: output_values(values),
            })
            .collect()
    }

    /// Sets a channel (universe from 1, channel 1 to 512) by hand: it keeps
    /// the value until it is released (FR-339).
    // @req FR-339
    pub fn set_channel(
        &mut self,
        universe: u16,
        channel: u16,
        value: u8,
    ) -> Result<(), EngineError> {
        check_channel(universe, channel)?;
        self.order += 1;
        self.end_fallback();
        let order = self.order;
        self.overrides
            .insert((universe, channel), Override { value, order });
        Ok(())
    }

    /// Sends `value` to a channel from the control `source`: it is a control
    /// source on the channel, not a value set by hand (FR-420, FR-421).
    // @req FR-420, FR-421, FR-371
    pub fn set_channel_from(
        &mut self,
        source: &str,
        universe: u16,
        channel: u16,
        value: u8,
    ) -> Result<(), EngineError> {
        check_channel(universe, channel)?;
        self.order += 1;
        self.end_fallback();
        let order = self.order;
        let first = self
            .channel_controls
            .insert(
                (universe, channel, source.to_string()),
                Override { value, order },
            )
            .is_none();
        if first {
            self.sent_keys += 1;
        }
        // @req FR-1034
        if first && let Some(key) = self.fixture_channel(universe, channel) {
            self.join_row(key, RowKind::Control, source, None);
        }
        Ok(())
    }

    /// Ends what the control `source` sends to a channel.
    // @req FR-421
    pub fn release_channel_from(
        &mut self,
        source: &str,
        universe: u16,
        channel: u16,
    ) -> Result<(), EngineError> {
        check_channel(universe, channel)?;
        let key = (universe, channel, source.to_string());
        if self.channel_controls.remove(&key).is_some() {
            self.sent_keys += 1;
        }
        Ok(())
    }

    /// The control whose latest value a raw channel has, and that value.
    fn control_on_channel(&self, universe: u16, channel: u16) -> Option<(&str, u8)> {
        // @req FR-1590
        let muted = self.source_mute();
        self.channel_controls
            .range((universe, channel, String::new())..)
            .take_while(|((u, c, _), _)| *u == universe && *c == channel)
            .filter(|((_, _, source), _)| !muted.dmx(source, universe, channel))
            .max_by_key(|(_, o)| o.order)
            .map(|((_, _, source), o)| (source.as_str(), o.value))
    }

    /// Returns a channel to the value that the fixtures give it, without the
    /// value set by hand on and the live sends to that fixture channel.
    // @req FR-067, FR-341, FR-1612
    pub fn release_channel(&mut self, universe: u16, channel: u16) -> Result<(), EngineError> {
        check_channel(universe, channel)?;
        self.overrides.remove(&(universe, channel));
        if let Some(released) = self.fixture_channel(universe, channel) {
            // The Release button of Channels sends only this command, also for
            // a value set in the property panel (FR-535).
            self.hand.remove(&released);
            self.end_live_sends(|key| key == released);
        }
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
    // @req FR-015, FR-560, FR-1147
    pub fn save_scene(
        &mut self,
        name: &str,
        fixtures: &[FixtureId],
        fade: Duration,
    ) -> Result<(), EngineError> {
        Self::check_not_default(name)?;
        let name = scene_name(name)?;
        // @req FR-837
        let (clips, timing) = self
            .scenes
            .iter()
            .find(|s| s.name == name)
            .map(|s| (s.clips.clone(), s.timing))
            .unwrap_or_default();
        if fixtures.is_empty() {
            return Err(EngineError(
                "select at least one fixture for the scene".into(),
            ));
        }
        let levels = self.programmed_levels();
        let overrides = &self.overrides;
        let values = self
            .fixtures
            .iter()
            .filter(|f| fixtures.contains(&f.id))
            .flat_map(|f| {
                let set = levels.get(&f.id);
                f.slots().filter_map(move |(offset, attribute)| {
                    // A raw channel set by hand in the Channels view is
                    // stored with its DMX value (FR-560).
                    let by_hand = match (attribute, offset) {
                        (Attribute::Raw(n), Some(offset)) if usize::from(n) == offset + 1 => {
                            u16::try_from(offset)
                                .ok()
                                .and_then(|o| overrides.get(&(f.universe, f.address + o)))
                                .map(|o| f32::from(o.value) / 255.0 * 100.0)
                        }
                        _ => None,
                    };
                    by_hand
                        .or_else(|| set.and_then(|s| s.get(&attribute)).copied())
                        .map(|level| SceneValue {
                            fixture: f.id,
                            attribute,
                            level,
                        })
                })
            })
            .collect();
        // @req FR-932, FR-936
        let colours = self
            .fixtures
            .iter()
            .filter(|f| fixtures.contains(&f.id))
            .filter_map(|f| {
                self.showing.get(&f.id).map(|name| SceneColour {
                    fixture: f.id,
                    colour: name.clone(),
                })
            })
            .collect();
        let scene = Scene {
            name,
            fade_ms: u32::try_from(fade.as_millis()).unwrap_or(u32::MAX),
            values,
            colours,
            clips,
            timing,
            looks: fixtures.to_vec(),
            ..Scene::default()
        };
        match self.scenes.iter_mut().find(|s| s.name == scene.name) {
            Some(existing) => *existing = scene,
            None => self.scenes.push(scene),
        }
        // @req FR-1034
        self.settle_rows();
        Ok(())
    }

    /// Gives the scene `from` the name `to`.
    // @req FR-015
    pub fn rename_scene(&mut self, from: &str, to: &str) -> Result<(), EngineError> {
        let to = scene_name(to)?;
        if to != from {
            Self::check_not_default(from)?;
        }
        if to != from && self.scenes.iter().any(|s| s.name == to) {
            return Err(EngineError(format!("a scene named '{to}' already exists")));
        }
        let index = self.scene_index(from)?;
        if self.fallback.as_deref() == Some(from) {
            self.fallback = Some(to.clone());
        }
        for fader in self.crossfaders.values_mut() {
            if fader.next == from {
                fader.next = to.clone();
            }
        }
        for origin in self.origins.values_mut().filter(|o| *o == from) {
            *origin = to.clone();
        }
        // @req FR-913
        if self.status_recall.as_deref() == Some(from) {
            self.status_recall = Some(to.clone());
        }
        // @req FR-1074
        let rename = |name: &mut String| {
            if name == from {
                name.clone_from(&to);
            }
        };
        self.action_names(|named| {
            if let Named::Scene(name) = named {
                rename(name);
            }
        });
        // A button that is not yet written as actions follows too.
        for link in self.button_links_mut() {
            match link {
                Link::Scene { name }
                | Link::Flash {
                    target: FlashTarget::Scene { name },
                } => rename(name),
                Link::Row { scene } | Link::Clip { scene, .. } => rename(scene),
                _ => {}
            }
        }
        // @req FR-1138
        for control in self
            .layouts
            .iter_mut()
            .flat_map(|l| &mut l.pages)
            .flat_map(|p| &mut p.controls)
        {
            for scene in control.scenes.iter_mut().filter(|s| *s == from) {
                scene.clone_from(&to);
            }
        }
        self.scenes[index].name = to;
        Ok(())
    }

    /// Deletes the scene `name`; if it is the fallback look, none is left.
    // @req FR-015, FR-084
    pub fn delete_scene(&mut self, name: &str) -> Result<(), EngineError> {
        let index = self.scene_index(name)?;
        Self::check_not_default(name)?;
        self.scenes.remove(index);
        if self.fallback.as_deref() == Some(name) {
            self.fallback = None;
        }
        self.crossfaders.retain(|_, c| c.next != name);
        Ok(())
    }

    /// Stores the fixtures `fixtures` in this order as the group `name`.
    // @req FR-051, FR-226
    pub fn save_group(&mut self, name: &str, fixtures: &[FixtureId]) -> Result<(), EngineError> {
        let name = self.free_group_name(name, None)?;
        if fixtures.is_empty() {
            return Err(EngineError(
                "select at least one fixture for the group".into(),
            ));
        }
        let fixtures = self.known_fixtures(fixtures)?;
        self.leave_groups(&fixtures);
        self.groups.push(Group::new(&name, fixtures));
        self.settle_effects();
        // @req FR-1588
        self.rebind_rows();
        Ok(())
    }

    /// Takes the `fixtures` out of every group, so that a group they are put
    /// into is their only one.
    // @req FR-313
    fn leave_groups(&mut self, fixtures: &[FixtureId]) {
        for group in &mut self.groups {
            group.fixtures.retain(|id| !fixtures.contains(id));
        }
    }

    /// The groups of the show.
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    /// Gives the group `from` the name `to` and renames it in every control
    /// link that uses it, in one step.
    // @req FR-055, FR-226
    pub fn rename_group(&mut self, from: &str, to: &str) -> Result<(), EngineError> {
        let index = self.group_index(from)?;
        let to = self.free_group_name(to, Some(from))?;
        for link in self.links_mut() {
            if let Link::Attribute { group, .. } | Link::Palette { group, .. } = link
                && group.as_deref() == Some(from)
            {
                *group = Some(to.clone());
            }
            if let Link::Group { name } = link
                && name == from
            {
                name.clone_from(&to);
            }
            if let Link::GroupChannel { group, .. } = link
                && group == from
            {
                group.clone_from(&to);
            }
        }
        // @req FR-1074
        self.action_names(|named| {
            if let Named::Group(group) = named
                && group == from
            {
                group.clone_from(&to);
            }
        });
        // @req FR-906
        for display in self.displays_mut() {
            if display.group.as_deref() == Some(from) {
                display.group = Some(to.clone());
            }
            for meter in &mut display.meters {
                if let MeterSource::GroupChannel { group, .. } = meter
                    && group == from
                {
                    group.clone_from(&to);
                }
            }
        }
        self.rename_group_uses(from, &to);
        self.rename_value_group(from, &to);
        self.rename_effect_group(from, &to);
        // @req FR-904
        for control in self
            .layouts
            .iter_mut()
            .flat_map(|l| &mut l.pages)
            .flat_map(|p| &mut p.controls)
        {
            if let Some(Indicator::GroupColour { group } | Indicator::GroupChannel { group, .. }) =
                &mut control.indicator
                && group == from
            {
                group.clone_from(&to);
            }
        }
        // @req FR-441
        self.rename_column_data(from, &to);
        self.rename_rows(|row| {
            if row.group.as_deref() == Some(from) {
                row.group = Some(to.clone());
            }
        });
        self.rename_masters(|master| {
            if let MasterTarget::Group { group } = &mut master.target
                && group == from
            {
                group.clone_from(&to);
            }
            if let MasterInput::GroupChannel { group, .. } = &mut master.input
                && group == from
            {
                group.clone_from(&to);
            }
        });
        self.groups[index].name = to;
        self.settle_effects();
        Ok(())
    }

    /// Replaces the fixtures of the group `name`, in this order.
    // @req FR-055, FR-317, FR-318
    pub fn set_group_fixtures(
        &mut self,
        name: &str,
        fixtures: &[FixtureId],
    ) -> Result<(), EngineError> {
        let index = self.group_index(name)?;
        let fixtures = self.known_fixtures(fixtures)?;
        // @req FR-313
        self.leave_groups(&fixtures);
        self.groups[index].fixtures = fixtures;
        self.settle_effects();
        // @req FR-1588
        self.rebind_rows();
        // @req FR-1584: the rows of group faders follow the fixtures.
        self.settle_rows();
        Ok(())
    }

    /// Deletes the group `name`. A group that a control or an effect instance
    /// uses is deleted only if `confirmed` is set; otherwise the error names
    /// its users.
    // @req FR-056, FR-1603
    pub fn delete_group(&mut self, name: &str, confirmed: bool) -> Result<(), EngineError> {
        let index = self.group_index(name)?;
        let masters: Vec<&MasterInput> = self.master_inputs_of_group(name).collect();
        let mut users: Vec<&str> = self
            .layouts
            .iter()
            .flat_map(|l| &l.pages)
            .flat_map(|p| &p.controls)
            .filter(|c| {
                // @req FR-906
                c.display.as_ref().is_some_and(|d| {
                    d.group.as_deref() == Some(name)
                        || d.meters.iter().any(|m| {
                            matches!(m, MeterSource::GroupChannel { group, .. } if group == name)
                        })
                }) || actions_of(c).any(|a| match a {
                    Action::FlashGroup { group }
                    | Action::SetChannel {
                        target: Link::GroupChannel { group, .. },
                        ..
                    } => group == name,
                    _ => false,
                }) || masters
                    .iter()
                    .any(|i| matches!(i, MasterInput::Control { control } if *control == c.name))
                    || c.link
                        .iter()
                        .chain(&c.targets)
                        .chain(c.rows.iter().map(|r| &r.target))
                        .any(|link| match link {
                            Link::Attribute { group, .. } | Link::Palette { group, .. } => {
                                group.as_deref() == Some(name)
                            }
                            Link::Group { name: group } | Link::GroupChannel { group, .. } => {
                                group == name
                            }
                            _ => false,
                        })
            })
            .map(|c| c.name.as_str())
            .collect();
        // @req FR-056, FR-998
        users.extend(self.effect_users_of_group(name));
        let mut named = BTreeSet::new();
        users.retain(|user| named.insert(*user));
        if !users.is_empty() && !confirmed {
            return Err(EngineError(format!(
                "group '{name}' is used by {}; confirm to delete it",
                users.join(", ")
            )));
        }
        self.groups.remove(index);
        // @req FR-998
        self.forget_effect_group(name, None);
        self.settle_effects();
        self.forget_group_uses(name);
        self.forget_value_group(name, None);
        // @req FR-441
        self.forget_column(name);
        self.forget_rows(|row| row.group.as_deref() == Some(name));
        // @req FR-1588
        self.rebind_rows();
        Ok(())
    }

    /// Sends a level to the group channel of `attribute` of the group
    /// `group`, which passes it on to its current fixtures (FR-054, FR-360).
    // @req FR-054, FR-360
    pub fn set_group(
        &mut self,
        group: &str,
        attribute: Attribute,
        level: Percent,
    ) -> Result<(), EngineError> {
        self.send_group_channel(
            PROGRAMMER,
            group,
            &format!("{attribute:?}"),
            level,
            Instant::now(),
        )
    }

    /// Sets the colour attributes of the given fixtures to `value`; returns
    /// the fixtures that have a colour attribute.
    fn set_colour(&mut self, fixtures: &[FixtureId], value: Rgb) -> Vec<FixtureId> {
        self.order += 1;
        self.end_fallback();
        let order = self.order;
        let mut coloured = Vec::new();
        let mut set = Vec::new();
        for fixture in self.fixtures.iter().filter(|f| fixtures.contains(&f.id)) {
            let levels = colour_levels(fixture, value);
            if levels.is_empty() {
                continue;
            }
            for (attribute, level) in levels {
                let key = (fixture.id, attribute);
                self.values.insert(
                    key,
                    Value {
                        level: Percent(level),
                        order,
                    },
                );
                self.fades.remove(&key);
                set.push(key);
            }
            coloured.push(fixture.id);
        }
        for key in set {
            self.join_scenes(key);
        }
        coloured
    }

    /// The settings of every display of every layout.
    fn displays_mut(&mut self) -> impl Iterator<Item = &mut Display> {
        self.layouts
            .iter_mut()
            .flat_map(|l| &mut l.pages)
            .flat_map(|p| &mut p.controls)
            .filter_map(|c| c.display.as_mut())
    }

    /// Follows a renamed effect instance in the control targets, the fader
    /// indicators, the meters of the displays, the MIDI links and the
    /// Session clips.
    // @req FR-988
    fn rename_effect_uses(&mut self, from: &str, to: &str) {
        let rename = |name: &mut String| {
            if name == from {
                *name = to.to_string();
            }
        };
        for link in self.links_mut() {
            if let Link::Effect { name } = link {
                rename(name);
            }
        }
        // @req FR-1074
        self.action_names(|named| {
            if let Named::Effect(name) = named {
                rename(name);
            }
        });
        for link in &mut self.midi_links {
            if let Link::Effect { name } = &mut link.link {
                rename(name);
            }
        }
        for display in self.displays_mut() {
            for meter in &mut display.meters {
                if let MeterSource::Output { instance, .. } = meter {
                    rename(instance);
                }
            }
        }
        for control in self
            .layouts
            .iter_mut()
            .flat_map(|l| &mut l.pages)
            .flat_map(|p| &mut p.controls)
        {
            if let Some(Indicator::Output { instance, .. }) = &mut control.indicator {
                rename(instance);
            }
        }
        self.rename_effect_clips(from, to);
    }

    /// Follows a renamed group channel in the control targets, the fader
    /// indicators and the meters of the displays.
    // @req FR-354, FR-904, FR-915
    fn rename_channel_in_layouts(&mut self, group: &str, from: &str, to: &str) {
        // @req FR-1074
        self.action_names(|named| {
            if let Named::Channel {
                group: g,
                channel: c,
            } = named
                && g == group
                && c == from
            {
                *c = to.to_string();
            }
        });
        for link in self.links_mut() {
            if let Link::GroupChannel {
                group: g,
                channel: c,
            } = link
                && g == group
                && c == from
            {
                *c = to.to_string();
            }
        }
        for control in self
            .layouts
            .iter_mut()
            .flat_map(|l| &mut l.pages)
            .flat_map(|p| &mut p.controls)
        {
            if let Some(Indicator::GroupChannel {
                group: g,
                channel: c,
            }) = &mut control.indicator
                && g == group
                && c == from
            {
                *c = to.to_string();
            }
            for meter in control.display.iter_mut().flat_map(|d| &mut d.meters) {
                if let MeterSource::GroupChannel {
                    group: g,
                    channel: c,
                } = meter
                    && g == group
                    && c == from
                {
                    *c = to.to_string();
                }
            }
        }
    }

    /// Hands every name in an action of every button to `f` (FR-1074).
    fn action_names(&mut self, mut f: impl FnMut(Named<'_>)) {
        for control in self
            .layouts
            .iter_mut()
            .flat_map(|l| &mut l.pages)
            .flat_map(|p| &mut p.controls)
        {
            for action in control.press.iter_mut().chain(&mut control.release) {
                action.names(&mut f);
            }
        }
    }

    /// The links of every button.
    fn button_links_mut(&mut self) -> impl Iterator<Item = &mut Link> {
        self.layouts
            .iter_mut()
            .flat_map(|l| &mut l.pages)
            .flat_map(|p| &mut p.controls)
            .filter(|c| c.kind == ControlKind::Button)
            .flat_map(|c| c.link.iter_mut().chain(c.targets.iter_mut()))
    }

    /// The links of every control of every layout.
    fn links_mut(&mut self) -> impl Iterator<Item = &mut Link> {
        self.layouts
            .iter_mut()
            .flat_map(|l| &mut l.pages)
            .flat_map(|p| &mut p.controls)
            .flat_map(|c| {
                let rows = c.rows.iter_mut().map(|r| &mut r.target);
                c.link.iter_mut().chain(c.targets.iter_mut()).chain(rows)
            })
    }

    /// The fixtures, in this order, after checking that each exists.
    fn known_fixtures(&self, fixtures: &[FixtureId]) -> Result<Vec<FixtureId>, EngineError> {
        for id in fixtures {
            if !self.fixtures.iter().any(|f| f.id == *id) {
                return Err(EngineError(format!("there is no fixture {}", id.0)));
            }
        }
        Ok(fixtures.to_vec())
    }

    fn group_index(&self, name: &str) -> Result<usize, EngineError> {
        self.groups
            .iter()
            .position(|g| g.name == name)
            .ok_or_else(|| EngineError(format!("there is no group '{name}'")))
    }

    /// The trimmed group name, if no other group has it; `current` is the
    /// name of the group being renamed.
    // @req FR-226
    fn free_group_name(&self, name: &str, current: Option<&str>) -> Result<String, EngineError> {
        let names: Vec<&str> = self.groups.iter().map(|g| g.name.as_str()).collect();
        free_name("group", &names, name, current)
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
        self.end_fallback();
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
    /// of its fixtures, zero where it stores none and 100 % for a virtual
    /// Intensity; fixtures bring full intensity, and full colour if they have
    /// no intensity channel.
    // @req FR-206, FR-207, FR-209, FR-1144, FR-1605
    fn flash_values(&self, now: Instant) -> HashMap<(FixtureId, Attribute), Value> {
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
                        for attribute in fixture.attributes() {
                            let level = scene
                                .values
                                .iter()
                                .find(|v| v.fixture == fixture.id && v.attribute == attribute)
                                .map_or_else(
                                    || self.unset_level((fixture.id, attribute)),
                                    |v| {
                                        self.blended(
                                            &scene.colours,
                                            fixture.id,
                                            attribute,
                                            v.level,
                                            now,
                                        )
                                    },
                                );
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
                // It sets no channel itself: the instances read it (FR-846).
                FlashTarget::Control { .. } => {}
                FlashTarget::Fixtures { fixtures } => {
                    for fixture in self.fixtures.iter().filter(|f| fixtures.contains(&f.id)) {
                        let colours = fixture.has_virtual_intensity();
                        let lit = |a: &Attribute| {
                            *a == Attribute::Intensity || (colours && is_colour(*a))
                        };
                        for attribute in fixture.attributes().filter(lit) {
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
            self.frozen_virtual.clear();
        } else if self.frozen.is_none() {
            self.frozen = Some(self.live_frame(now));
            self.frozen_virtual = self.virtual_outputs(now);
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
    /// follow the same rule. Each shutter channel is opened (FR-727).
    // @req FR-214, FR-727
    fn light_located(&self, frame: &mut Frame) {
        for fixture in self
            .fixtures
            .iter()
            .filter(|f| self.located.contains(&f.id))
        {
            let details = self.details.get(&fixture.id).map_or(&[][..], Vec::as_slice);
            let levels: KeyMap<Attribute, (f32, u64)> = fixture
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
            for (offset, out) in render(fixture, details, levels).into_iter().enumerate() {
                if let Some((value, _)) = out {
                    data[usize::from(fixture.address) - 1 + offset] = value;
                }
            }
            // @req FR-727
            for (offset, &attribute) in fixture.channels.iter().enumerate() {
                if attribute == Attribute::Shutter {
                    data[usize::from(fixture.address) - 1 + offset] = open_shutter(details, offset);
                }
            }
        }
    }

    /// Multiplies the intensity of every fixture by its `factor` (0 to 1);
    /// for a fixture without an intensity channel its additive colours, by
    /// its virtual Intensity in `dimmers` too. With zero, this darkens the
    /// fixture. A channel with a fine channel is scaled as one 16-bit value
    /// (ADR-0044).
    // @req FR-026, FR-200, FR-366, FR-1606, FR-1609, FR-1597
    fn dim(&self, frame: &mut Frame, mut dimmers: Dimmers, factor: impl Fn(&Fixture) -> f32) {
        for fixture in &self.fixtures {
            let factor = factor(fixture);
            let mut dimmed = dimmers.universe(fixture.universe);
            if factor >= 1.0 && dimmed.is_none() {
                continue;
            }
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
                let at = base + offset;
                let dimmed = dimmed.as_mut().map_or(Dimmed::FULL, |dimmed| {
                    std::mem::replace(&mut dimmed[at], Dimmed::FULL)
                });
                scale(data, at, fine.map(|fine| base + fine), factor, dimmed);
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
    /// its fixtures, dimmed by the virtual Intensity it stores, zero on every
    /// other channel.
    // @req FR-070, FR-1606
    pub fn fallback_frame(&self) -> Option<Frame> {
        let scene = self
            .scenes
            .iter()
            .find(|s| Some(&s.name) == self.fallback.as_ref())?;
        let mut frame = Frame::default();
        let mut dimmers = Dimmers::default();
        for fixture in &self.fixtures {
            let levels: KeyMap<Attribute, (f32, u64)> = scene
                .values
                .iter()
                .filter(|v| v.fixture == fixture.id)
                .map(|v| (v.attribute, (v.level, 0)))
                .collect();
            if levels.is_empty() {
                continue;
            }
            let details = self.details.get(&fixture.id).map_or(&[][..], Vec::as_slice);
            dimmers.set(fixture, details, &levels, false);
            let data = frame
                .universes
                .entry(fixture.universe)
                .or_insert([0; CHANNELS]);
            for (offset, out) in render(fixture, details, levels).into_iter().enumerate() {
                if let Some((value, _)) = out {
                    data[usize::from(fixture.address) - 1 + offset] = value;
                }
            }
        }
        self.dim(&mut frame, dimmers, |_| 1.0);
        Some(frame)
    }

    /// The name of the scene that is the fallback look.
    pub fn fallback(&self) -> Option<&str> {
        self.fallback.as_deref()
    }

    /// Adds the layout, or replaces the layout of the same name, after
    /// checking its controls.
    // @req FR-039
    // @req FR-544
    pub fn set_layout(&mut self, mut layout: Layout) -> Result<(), EngineError> {
        layouts::convert(&mut layout);
        layouts::check(&layout)?;
        self.keep_control_mutes(&mut layout);
        self.add_new_parts(&mut layout);
        // @req FR-1522
        self.add_effect_feeds(&mut layout);
        // @req FR-1596, FR-1603: refused before anything changes.
        let renamed = self.renamed_master_control(&layout);
        for control in layout.pages.iter().flat_map(|p| &p.controls) {
            let name = match &renamed {
                Some((from, to)) if *to == control.name => from,
                _ => &control.name,
            };
            self.check_control_rows(name, control)?;
        }
        if let Some((from, to)) = renamed {
            self.rename_master_control(&from, &to);
        }
        // After the rename, so that only a change of the rows is left.
        let old = self.rows_by_control();
        match self.layouts.iter_mut().find(|l| l.name == layout.name) {
            Some(existing) => *existing = layout,
            None => self.layouts.push(layout),
        }
        // @req FR-1232
        self.apply_rows(&old);
        // @req FR-1126
        self.sync_default();
        // @req FR-1034
        self.settle_rows();
        Ok(())
    }

    /// Removes the layout of this name.
    // @req FR-039
    pub fn delete_layout(&mut self, name: &str) -> Result<(), EngineError> {
        let before = self.layouts.len();
        let old = self.rows_by_control();
        self.layouts.retain(|l| l.name != name);
        if self.layouts.len() == before {
            return Err(EngineError(format!("there is no layout '{name}'")));
        }
        self.apply_rows(&old);
        self.sync_default();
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

    /// Links a button or fader of a MIDI controller to a function, or gives
    /// a linked one its new function (FR-031).
    // @req FR-031
    pub fn set_midi_link(&mut self, link: MidiLink) -> Result<(), EngineError> {
        midi::check(&link.input)?;
        match self.midi_links.iter_mut().find(|l| l.input == link.input) {
            Some(existing) => *existing = link,
            None => self.midi_links.push(link),
        }
        Ok(())
    }

    /// Removes the link of a button or fader of a MIDI controller.
    // @req FR-031
    pub fn remove_midi_link(&mut self, input: &MidiInput) -> Result<(), EngineError> {
        let before = self.midi_links.len();
        self.midi_links.retain(|l| &l.input != input);
        if self.midi_links.len() == before {
            return Err(EngineError(format!(
                "{} {:?} {} on channel {} is not linked",
                input.device, input.kind, input.number, input.channel
            )));
        }
        Ok(())
    }

    /// The buttons and faders of MIDI controllers linked to functions.
    pub fn midi_links(&self) -> &[MidiLink] {
        &self.midi_links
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
        self.scenes = scenes.into();
    }

    /// Starts the fade to the scene `name` at `now`: continuous attributes
    /// change linearly over the fade time, stepped ones switch at once.
    // @req FR-1037, FR-013, FR-014
    // @req FR-110, FR-111, FR-112
    pub fn recall_scene(&mut self, name: &str, now: Instant) -> Result<(), EngineError> {
        self.recall(name, now, false)?;
        // @req FR-1061
        self.next_instant = false;
        Ok(())
    }

    /// Recalls the current scene `name` again without any fade; if it is no
    /// longer the current one, this is an ordinary recall with its fade.
    // @req FR-1637
    pub fn reset_scene(&mut self, name: &str, now: Instant) -> Result<(), EngineError> {
        if self.current_scene() != Some(name) {
            return self.recall_scene(name, now);
        }
        // The master that is already on would keep fading in otherwise.
        if self.scenes[self.scene_index(name)?].palette.is_some() {
            self.end_master_blend(now);
        }
        self.recall(name, now, true)?;
        // @req FR-1061
        self.next_instant = false;
        Ok(())
    }

    /// The fade that replaces the fade times of a recall, if one does.
    fn recall_override(&self) -> Option<Duration> {
        if self.next_instant {
            Some(Duration::ZERO)
        } else {
            self.recall_fade
        }
    }

    /// Recalls every later scene over `fade` instead of its own fade time,
    /// or over its own again with `None`.
    // @req FR-1060
    pub fn set_recall_fade(&mut self, fade: Option<Duration>) {
        self.recall_fade = fade.map(|f| f.min(Duration::from_secs(60)));
    }

    /// The fade time override, if one is set.
    pub fn recall_fade(&self) -> Option<Duration> {
        self.recall_fade
    }

    /// Lets the next scene recall cut, or takes that back.
    // @req FR-1061
    pub fn toggle_next_instant(&mut self) {
        self.next_instant = !self.next_instant;
    }

    /// Whether the next scene recall cuts.
    pub fn next_instant(&self) -> bool {
        self.next_instant
    }

    /// Fades the values and palette colours of `scene` on the fixtures that
    /// `keep` accepts in from `now`; the order of the new values.
    fn apply_values(
        &mut self,
        scene: &Scene,
        keep: impl Fn(FixtureId) -> bool,
        now: Instant,
        at_once: bool,
    ) -> u64 {
        // @req FR-1060, FR-1061
        let overridden = self.recall_override().map(|fade| Scene {
            fade_ms: u32::try_from(fade.as_millis()).unwrap_or(u32::MAX),
            timing: SceneTiming {
                curve: scene.timing.curve,
                ..SceneTiming::default()
            },
            ..scene.clone()
        });
        let scene = overridden.as_ref().unwrap_or(scene);
        let dark = self.dark_fixtures(scene, now);
        self.order += 1;
        self.end_fallback();
        let order = self.order;
        for value in scene.values.iter().filter(|v| keep(v.fixture)) {
            let key = (value.fixture, value.attribute);
            let from = self.fade_start(key, now);
            self.values.insert(
                key,
                Value {
                    level: Percent(value.level),
                    order,
                },
            );
            self.origins.insert(key, scene.name.clone());
            self.set_by_operator.remove(&key);
            self.join_scenes(key);
            let split = split_of(scene, value.attribute);
            let stepped = value.attribute.is_stepped();
            let in_black = dark.contains(&value.fixture)
                && attribute_type(value.attribute) != AttributeType::Intensity;
            let cuts =
                at_once || in_black || (split.delay.is_zero() && (split.fade.is_zero() || stepped));
            // A virtual Intensity without a value has no level to fade from.
            // @req FR-1634
            if let Some(from) = from
                && !cuts
            {
                self.fades.insert(
                    key,
                    Fade {
                        from,
                        start: now,
                        delay: split.delay,
                        duration: if stepped { Duration::ZERO } else { split.fade },
                        curve: scene.timing.curve,
                        order,
                    },
                );
            } else {
                self.fades.remove(&key);
            }
            if is_colour(value.attribute) {
                self.showing.remove(&value.fixture);
            }
        }
        // @req FR-933
        for reference in scene.colours.iter().filter(|c| keep(c.fixture)) {
            self.showing
                .insert(reference.fixture, reference.colour.clone());
        }
        order
    }

    /// The scene recalled last (FR-400).
    pub fn current_scene(&self) -> Option<&str> {
        self.current_scene.as_deref()
    }

    /// The scene a Status display names: the one recalled last, while a value
    /// or a playing clip of it is still on (FR-913, Q-525).
    // @req FR-913
    pub fn status_scene(&self) -> Option<&str> {
        let name = self.status_recall.as_deref()?;
        let on = self.origins.values().any(|o| o == name)
            || self.columns.values().any(|run| run.playing() == Some(name))
            || self.scenes.iter().any(|s| {
                s.name == name
                    && !(s.controls.is_empty()
                        && s.unset_controls.is_empty()
                        && s.outputs.is_empty()
                        && s.effects.is_empty()
                        && s.palette.is_none())
            });
        on.then_some(name)
    }

    /// Sets the one show tempo, limited to 40 to 240 beats per minute; with
    /// `beat_one`, `now` is beat 1 of a bar (FR-381).
    // @req FR-381, FR-445
    pub fn set_show_tempo(&mut self, bpm: f32, beat_one: bool, now: Instant) {
        if bpm.is_finite() {
            self.show_tempo.bpm = bpm.clamp(TEMPO_RANGE.0, TEMPO_RANGE.1);
        }
        if beat_one {
            self.show_tempo.beat_one = Some(now);
        }
    }

    /// The show tempo in beats per minute (FR-381).
    pub fn show_tempo(&self) -> f32 {
        self.show_tempo.bpm
    }

    /// The time of the last beat 1 that was tapped, if any (FR-381).
    pub fn beat_one(&self) -> Option<Instant> {
        self.show_tempo.beat_one
    }

    /// Moves pan and tilt of every given fixture that has them to the
    /// stored position of that fixture over `fade`, starting at `now`
    /// (FR-408).
    // @req FR-408
    pub fn move_positions(&mut self, positions: &[StoredPosition], fade: Duration, now: Instant) {
        self.order += 1;
        self.end_fallback();
        let order = self.order;
        for position in positions {
            let Some(fixture) = self.fixtures.iter().find(|f| f.id == position.fixture) else {
                continue;
            };
            let channels = fixture.channels.clone();
            for (attribute, level) in [
                (Attribute::Pan, position.pan),
                (Attribute::Tilt, position.tilt),
            ] {
                if !channels.contains(&attribute) {
                    continue;
                }
                let key = (position.fixture, attribute);
                let level = level.clamp(0.0, 100.0);
                let from = self.current(key, now);
                self.join_scenes(key);
                self.values.insert(
                    key,
                    Value {
                        level: Percent(level),
                        order,
                    },
                );
                if fade.is_zero() {
                    self.fades.remove(&key);
                } else {
                    self.fades.insert(
                        key,
                        Fade {
                            from,
                            start: now,
                            delay: Duration::ZERO,
                            duration: fade,
                            curve: Curve::Linear,
                            order,
                        },
                    );
                }
            }
        }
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
        // @req FR-225
        self.load_messages = project.load_messages.clone();
        self.fixture_types = project.fixture_types.clone().into();
        self.fixtures = project.fixtures.clone().into();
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
            .collect::<HashMap<_, _>>()
            .into();
        self.next_id = self.fixtures.iter().map(|f| f.id.0).max().unwrap_or(0);
        self.values.clear();
        self.origins.clear();
        self.controls.clear();
        self.sends.clear();
        self.control_levels.clear();
        self.control_sent.clear();
        self.control_outputs.clear();
        self.channel_values.clear();
        // @req FR-536
        self.hand.clear();
        self.overrides.clear();
        self.channel_controls.clear();
        self.sent_keys += 1;
        // @req FR-540
        self.mute_solo = MuteSolo::default();
        self.fades.clear();
        self.light_fades.clear();
        // @req FR-1633
        self.set_by_operator.clear();
        // The percentages a freeze holds are of the fixtures before.
        // @req FR-1608
        self.frozen_virtual.clear();
        // @req FR-218
        self.located.clear();
        self.order += 1;
        self.end_fallback();
        let order = self.order;
        for value in &project.levels {
            let known = self
                .fixtures
                .iter()
                .any(|f| f.id == value.fixture && f.has(value.attribute));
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
        self.scenes = project.scenes.clone().into();
        // @req FR-051, FR-931, FR-952
        self.groups = project.groups.clone().into();
        self.palettes = palettes::Palettes::load(
            &project.colour_names,
            &project.palettes,
            project.master_palette.as_deref(),
            project.palette_change,
            &project.kept_colours,
        );
        self.showing.clear();
        // @req FR-205
        self.flashes.clear();
        self.grand_master = GrandMaster::default();
        self.crossfaders.clear();
        // @req FR-815
        self.load_effects(&project.effects);
        self.load_session(&project.session);
        self.layouts = project.layouts.clone().into();
        // @req FR-033
        self.midi_links = project.midi_links.clone().into();
        // @req FR-544
        for layout in self.layouts.iter_mut() {
            layouts::convert(layout);
        }
        self.current_scene = None;
        self.status_recall = None;
        // @req FR-1060, FR-1061
        self.recall_fade = None;
        self.next_instant = false;
        // @req FR-381
        self.show_tempo = ShowTempo {
            bpm: project.show_tempo.clamp(TEMPO_RANGE.0, TEMPO_RANGE.1),
            beat_one: None,
        };
        self.placements = project
            .placements
            .iter()
            .filter(|p| self.fixtures.iter().any(|f| f.id == p.fixture))
            .filter_map(|p| p.on_plan())
            .collect::<Vec<_>>()
            .into();
        self.fallback = project
            .fallback
            .clone()
            .filter(|name| self.scenes.iter().any(|s| &s.name == name));
        // @req FR-1044
        self.load_mix(
            &project.channel_mix,
            project.mix_defaults,
            &project.channel_orders,
        );
        self.load_masters(&project.masters);
        // @req FR-078, FR-082
        self.master_timeout = project.master_timeout_s.map(|s| {
            Duration::from_secs(u64::from(s)).clamp(MASTER_TIMEOUT_MIN, MASTER_TIMEOUT_MAX)
        });
        self.transition = (!fade.is_zero()).then_some(Transition {
            from,
            start: now,
            duration: fade,
        });
        // @req FR-1126
        self.load_scene_state(project.buttons_save);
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
        let frame = match &self.frozen {
            Some(held) => held.clone(),
            None => self.live_frame(now),
        };
        self.sent_frame(frame, now)
    }

    /// The frame at `now` as [`Engine::frame_at`] gives it, built on the
    /// values before the masters that the caller has mixed already, so that
    /// a report of both mixes once (ADR-0120).
    fn frame_on(&self, mixed: Mixed, now: Instant) -> Frame {
        let frame = match &self.frozen {
            Some(held) => held.clone(),
            None => self.mastered_frame(mixed, now),
        };
        self.sent_frame(frame, now)
    }

    /// Blackout, the fallback look and the preparation of nodes, which act
    /// on the frame after the masters and on a frozen one.
    fn sent_frame(&self, mut frame: Frame, now: Instant) -> Frame {
        if self.blackout {
            self.dim(&mut frame, Dimmers::default(), |_| 0.0);
        }
        // @req FR-075
        if let Some(look) = &self.fallback_look
            && let Some(mut target) = self.fallback_target(&frame)
        {
            self.blend(&mut target, look, now);
            frame = target;
        }
        // @req FR-081
        if self.preparing_nodes
            && let Some(target) = self.fallback_target(&frame)
        {
            frame = target;
        }
        frame
    }

    /// The values of the sources at `now` after the mix rule, the
    /// animations, the channels set by hand, the flashes and the masters
    /// (ADR-0060).
    // @req FR-004, FR-013, FR-036, FR-037, FR-200, FR-206
    // @req FR-339, FR-371, FR-1036, FR-1037, FR-1040, FR-537, FR-538, FR-539
    fn live_frame(&self, now: Instant) -> Frame {
        self.mastered_frame(self.mixed_frame(now), now)
    }

    /// The virtual Intensity and the masters, rounded once, then the
    /// transition and locate on the values of the mix.
    fn mastered_frame(&self, mixed: Mixed, now: Instant) -> Frame {
        let Mixed { mut frame, dimmers } = mixed;
        // @req FR-1597, FR-1602
        if self.masters.is_empty() {
            self.dim(&mut frame, dimmers, |fixture| self.light_factor(fixture));
        } else {
            self.apply_connected_masters(&mut frame, dimmers);
        }
        if let Some(transition) = &self.transition {
            self.blend(&mut frame, transition, now);
        }
        // @req FR-538
        self.light_located(&mut frame);
        frame
    }

    /// The values at `now` before the masters: the mix, the animations, the
    /// channels set by hand and the flashes (FR-330, ADR-0072).
    fn mixed_frame(&self, now: Instant) -> Mixed {
        self.begin_masters();
        let mut frame = Frame::default();
        let mut dimmers = Dimmers::default();
        let mut tables = self.prepare(MixMode::Frame, now);
        for fixture in &self.fixtures {
            let levels: KeyMap<Attribute, (f32, u64)> = self
                .mix_fixture(fixture, &mut tables, MixMode::Frame, now)
                .into_iter()
                .filter_map(|c| c.level.map(|l| (c.attribute, l)))
                .collect();
            let details = self.details.get(&fixture.id).map_or(&[][..], Vec::as_slice);
            dimmers.set(fixture, details, &levels, self.held_full(fixture));
            let data = frame
                .universes
                .entry(fixture.universe)
                .or_insert([0; CHANNELS]);
            for (offset, out) in render(fixture, details, levels).into_iter().enumerate() {
                let channel = fixture.address + offset as u16;
                data[usize::from(channel) - 1] = match out {
                    Some((value, _)) => value,
                    // @req FR-178
                    None => details.get(offset).map_or(0, |d| d.default),
                };
            }
        }
        // Channels that controls drive; a value set by hand wins (FR-420, FR-371).
        let driven: std::collections::BTreeSet<(u16, u16)> = self
            .channel_controls
            .keys()
            .map(|(u, c, _)| (*u, *c))
            .collect();
        for (universe, channel) in driven {
            if self.fixture_channel(universe, channel).is_some() {
                continue;
            }
            if let Some((_, value)) = self.control_on_channel(universe, channel) {
                let data = frame.universes.entry(universe).or_insert([0; CHANNELS]);
                data[usize::from(channel) - 1] = value;
            }
        }
        // A channel set by hand keeps its value until it is released (FR-339).
        for (&(universe, channel), o) in &self.overrides {
            let data = frame.universes.entry(universe).or_insert([0; CHANNELS]);
            data[usize::from(channel) - 1] = o.value;
        }
        let flashes = self.flash_values(now);
        if !flashes.is_empty() {
            for fixture in &self.fixtures {
                let levels: KeyMap<Attribute, (f32, u64)> = fixture
                    .attributes()
                    .filter_map(|attribute| {
                        let flash = flashes.get(&(fixture.id, attribute))?;
                        Some((attribute, (flash.level.0, flash.order)))
                    })
                    .collect();
                if levels.is_empty() {
                    continue;
                }
                let details = self.details.get(&fixture.id).map_or(&[][..], Vec::as_slice);
                dimmers.set(fixture, details, &levels, self.held_full(fixture));
                let data = frame
                    .universes
                    .entry(fixture.universe)
                    .or_insert([0; CHANNELS]);
                for (offset, out) in render(fixture, details, levels).into_iter().enumerate() {
                    if let Some((value, _)) = out {
                        data[usize::from(fixture.address) - 1 + offset] = value;
                    }
                }
            }
        }
        Mixed { frame, dimmers }
    }

    /// Whether a held flash sets `attribute` of `fixture`.
    fn flash_holds(&self, fixture: FixtureId, attribute: Attribute) -> bool {
        !self.flashes.is_empty()
            && self
                .flash_values(Instant::now())
                .contains_key(&(fixture, attribute))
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
            Some(fade) if fade.order == value.order => fade_point(
                fade.from,
                value.level.0,
                fade.delay,
                fade.duration,
                fade.curve,
                now.saturating_duration_since(fade.start),
            ),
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

    /// How long the master device may be gone before the fallback look
    /// appears; `None` while the master timeout is off.
    pub fn master_timeout(&self) -> Option<Duration> {
        self.master_timeout
    }

    /// Sets the master timeout, from 5 seconds to 10 minutes, or switches it
    /// off with `None`; other values are refused with the range.
    // @req FR-078
    pub fn set_master_timeout(&mut self, timeout: Option<Duration>) -> Result<(), EngineError> {
        if let Some(timeout) = timeout
            && !(MASTER_TIMEOUT_MIN..=MASTER_TIMEOUT_MAX).contains(&timeout)
        {
            return Err(EngineError(
                "the master timeout must be from 5 seconds to 10 minutes, or off".into(),
            ));
        }
        self.master_timeout = timeout;
        Ok(())
    }

    /// Starts the fade to the fallback look at `now`, after the master
    /// device was lost: from the output of that moment over the fade time of
    /// its scene, over blackout and freeze (ADR-0051).
    // @req FR-075
    pub fn activate_fallback(&mut self, now: Instant) -> Result<(), EngineError> {
        let scene = self
            .scenes
            .iter()
            .find(|s| Some(&s.name) == self.fallback.as_ref())
            .ok_or_else(|| EngineError("a fallback look has to be chosen first".into()))?;
        let duration = Duration::from_millis(u64::from(scene.fade_ms));
        let from = self.frame_at(now);
        self.fallback_look = Some(Transition {
            from,
            start: now,
            duration,
        });
        Ok(())
    }

    /// Whether the fallback look is active because the master device was lost.
    pub fn fallback_active(&self) -> bool {
        self.fallback_look.is_some()
    }

    /// Ends the fallback look after the master device was lost; blackout
    /// and freeze apply again where they are still active (Q-186).
    // @req FR-077
    fn end_fallback(&mut self) {
        self.fallback_look = None;
    }

    /// Starts (`true`) or ends (`false`) sending the fallback look for the
    /// DMX nodes to record; starting is refused without a fallback look.
    // @req FR-081
    pub fn set_preparing_nodes(&mut self, active: bool) -> Result<(), EngineError> {
        if active && self.fallback_frame().is_none() {
            return Err(EngineError(
                "a fallback look has to be chosen first; choose a scene as the fallback look"
                    .into(),
            ));
        }
        self.preparing_nodes = active;
        Ok(())
    }

    /// Whether the DMX nodes are being prepared.
    pub fn preparing_nodes(&self) -> bool {
        self.preparing_nodes
    }

    /// The fallback look on every universe of `frame` and of the fallback
    /// scene: the values of the scene, zero on every other channel (Q-187).
    // @req FR-075, FR-081
    fn fallback_target(&self, frame: &Frame) -> Option<Frame> {
        let mut target = self.fallback_frame()?;
        for universe in frame.universes() {
            target.universes.entry(universe).or_insert([0; CHANNELS]);
        }
        Some(target)
    }

    /// Sets the speed master to `percent` at `now`; every animation continues
    /// from its current point at its own speed times `percent`.
    // @req FR-106
    pub fn set_speed_master(&mut self, percent: f32, _now: Instant) {
        let percent = if percent.is_finite() {
            percent.max(0.0)
        } else {
            100.0
        };
        self.speed_master = SpeedMaster(percent);
    }

    /// What reading the loaded project left out (FR-225).
    pub fn load_messages(&self) -> &[String] {
        &self.load_messages
    }

    /// The speed master in percent.
    pub fn speed_master(&self) -> f32 {
        self.speed_master.0
    }

    /// Sets the split fades, curve and move in black of the scene `scene`.
    // @req FR-110, FR-111, FR-112
    pub fn set_scene_timing(
        &mut self,
        scene: &str,
        timing: SceneTiming,
    ) -> Result<(), EngineError> {
        let index = self.scene_index(scene)?;
        self.scenes[index].timing = timing;
        Ok(())
    }

    /// Switches move in black on or off.
    // @req FR-112
    pub fn set_move_in_black(&mut self, on: bool) {
        self.no_move_in_black = !on;
    }

    /// Whether move in black is switched on.
    pub fn move_in_black(&self) -> bool {
        !self.no_move_in_black
    }

    /// Picks the next scene of the crossfader `crossfader`, or none, at
    /// `now`; dark fixtures take colour, position and beam of the scene at
    /// once (move in black).
    // @req FR-116, FR-112
    pub fn set_next_scene(
        &mut self,
        crossfader: u32,
        scene: Option<&str>,
        now: Instant,
    ) -> Result<(), EngineError> {
        let Some(name) = scene else {
            self.crossfaders.remove(&crossfader);
            self.leave_mix(crossfader);
            return Ok(());
        };
        let scene = self.scenes[self.scene_index(name)?].clone();
        self.leave_mix(crossfader);
        let dark = self.dark_fixtures(&scene, now);
        if !dark.is_empty() {
            self.order += 1;
            self.end_fallback();
            self.end_fallback();
            let order = self.order;
            for value in &scene.values {
                if dark.contains(&value.fixture)
                    && attribute_type(value.attribute) != AttributeType::Intensity
                {
                    self.put(value, order, &scene.name);
                }
            }
        }
        let from = scene
            .values
            .iter()
            .filter_map(|v| {
                let key = (v.fixture, v.attribute);
                Some((key, self.fade_start(key, now)?))
            })
            .collect();
        let controls = self.control_positions(&scene);
        let group_faders = self.group_positions(&scene, now);
        let outputs = self.output_positions(&scene);
        let before = self.mix_before(&scene, now);
        self.crossfaders.insert(
            crossfader,
            Crossfader {
                next: scene.name,
                from,
                controls,
                outputs,
                group_faders,
                before,
            },
        );
        Ok(())
    }

    /// The next scene of the crossfader `crossfader`.
    pub fn next_scene(&self, crossfader: u32) -> Option<&str> {
        self.crossfaders.get(&crossfader).map(|c| c.next.as_str())
    }

    /// The crossfaders that have a next scene, as number and scene name.
    pub fn crossfaders(&self) -> Vec<(u32, &str)> {
        self.crossfaders
            .iter()
            .map(|(&number, c)| (number, c.next.as_str()))
            .collect()
    }

    /// Moves the crossfader `crossfader` to `position` at `now`: the next
    /// scene shows the point of its fade that matches the position, and at
    /// the end of the travel it counts as recalled. Without a next scene
    /// nothing changes.
    // @req FR-116, FR-117
    pub fn move_crossfader(
        &mut self,
        crossfader: u32,
        position: Percent,
        now: Instant,
    ) -> Result<(), EngineError> {
        let Some(fader) = self.crossfaders.get(&crossfader).cloned() else {
            return Ok(());
        };
        let Ok(index) = self.scene_index(&fader.next) else {
            self.crossfaders.remove(&crossfader);
            return Ok(());
        };
        let share = position.0.clamp(0.0, 100.0) / 100.0;
        if share >= 1.0 {
            self.crossfaders.remove(&crossfader);
            return self.recall(&fader.next, now, true);
        }
        let scene = self.scenes[index].clone();
        let intensity = split_of(&scene, Attribute::Intensity);
        let mut length = scene_length(&scene);
        // @req FR-1633
        if !self.ended_intensities(&scene).is_empty() {
            length = length.max(intensity.delay + intensity.fade);
        }
        let elapsed = length.mul_f32(share);
        self.order += 1;
        self.end_fallback();
        let order = self.order;
        for value in &scene.values {
            let key = (value.fixture, value.attribute);
            let from = fader.from.get(&key).copied();
            // One without a value moves with the mix, below.
            if from.is_none() && self.is_virtual(key) {
                continue;
            }
            let split = split_of(&scene, value.attribute);
            let duration = if value.attribute.is_stepped() {
                Duration::ZERO
            } else {
                split.fade
            };
            let level = fade_point(
                from.unwrap_or(0.0),
                value.level,
                split.delay,
                duration,
                scene.timing.curve,
                elapsed,
            );
            self.put(&SceneValue { level, ..*value }, order, &scene.name);
        }
        // @req FR-1145
        self.crossfade_controls(&scene, &fader.controls, share, now);
        // @req FR-1594
        self.crossfade_group_faders(&scene, &fader.group_faders, share, order, now);
        // @req FR-1521
        self.crossfade_outputs(&scene, &fader.outputs, share);
        // @req FR-1634
        let curve = scene.timing.curve;
        let Split { delay, fade } = intensity;
        let travel = Duration::from_secs(1);
        let ways = (
            fade_point(0.0, 1.0, delay, fade, curve, elapsed),
            fade_point(
                0.0,
                1.0,
                Duration::ZERO,
                travel,
                curve,
                travel.mul_f32(share),
            ),
        );
        self.hold_mix(crossfader, fader.before, &scene, ways, now);
        Ok(())
    }

    /// Sets a value of the scene `scene` at once, without a fade.
    fn put(&mut self, value: &SceneValue, order: u64, scene: &str) {
        let key = (value.fixture, value.attribute);
        self.values.insert(
            key,
            Value {
                level: Percent(value.level),
                order,
            },
        );
        self.origins.insert(key, scene.to_string());
        self.set_by_operator.remove(&key);
        self.join_scenes(key);
        self.fades.remove(&key);
        if is_colour(value.attribute) {
            self.showing.remove(&value.fixture);
        }
    }

    /// The fixtures of `scene` that are dark at `now` and take colour,
    /// position and beam at once; none while move in black is off or the
    /// scene opts out.
    // @req FR-112
    fn dark_fixtures(&self, scene: &Scene, now: Instant) -> Vec<FixtureId> {
        if self.no_move_in_black || scene.timing.no_move_in_black {
            return Vec::new();
        }
        let held: BTreeSet<FixtureId> = scene.values.iter().map(|v| v.fixture).collect();
        let mut sent = None;
        held.into_iter()
            .filter(|&id| {
                let Some(fixture) = self.fixtures.iter().find(|f| f.id == id) else {
                    return false;
                };
                // Without a value it is as dark as the other sources make it.
                // @req FR-1605
                if fixture.has_virtual_intensity() {
                    let sent = sent.get_or_insert_with(|| self.prepare_sources(now));
                    return self.sent_intensity(fixture, sent, now) <= 0.0;
                }
                fixture.has(Attribute::Intensity)
                    && self.current((id, Attribute::Intensity), now) <= 0.0
            })
            .collect()
    }
}

/// Whether the attribute belongs to the colour of a fixture.
fn is_colour(attribute: Attribute) -> bool {
    matches!(
        attribute,
        Attribute::Red | Attribute::Green | Attribute::Blue | Attribute::White
    )
}

/// The channel values of `fixture` for a level and order per attribute:
/// pan and tilt are mirrored and swapped as the fixture is mounted (ADR-0052),
/// then a level with a fine channel is split into coarse and fine part
/// (ADR-0044). Channels whose attribute has no level stay `None`.
// @req FR-036, FR-037, FR-178
fn render(
    fixture: &Fixture,
    details: &[ChannelDetail],
    mut levels: KeyMap<Attribute, (f32, u64)>,
) -> Vec<Option<(u8, u64)>> {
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

/// Whether a range name says that the shutter is open, such as "Open",
/// "Shutter open" or "Open (LED on)".
// @req FR-727
pub(crate) fn names_open_shutter(name: &str) -> bool {
    let name = name.split(" (").next().unwrap_or_default().trim();
    ["open", "shutter open", "open shutter", "shutteropen"]
        .iter()
        .any(|open| name.eq_ignore_ascii_case(open))
}

/// The DMX value that opens the shutter channel at `offset`: the start of
/// its first range named open, otherwise its starting value. The fine part
/// of such a range start is 0.
// @req FR-727
fn open_shutter(details: &[ChannelDetail], offset: usize) -> u8 {
    let Some(detail) = details.get(offset) else {
        return 0;
    };
    let coarse = detail
        .fine_of
        .and_then(|coarse| details.get(usize::from(coarse)));
    let open = coarse
        .unwrap_or(detail)
        .ranges
        .iter()
        .find(|r| names_open_shutter(&r.name));
    match open {
        Some(_) if coarse.is_some() => 0,
        Some(range) => u8::try_from(range.low).unwrap_or(u8::MAX),
        None => detail.default,
    }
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

/// Whether `attribute` is a channel that makes `fixture` give light: its
/// intensity, or its additive colours if it has no intensity channel.
fn lights(fixture: &Fixture, attribute: Attribute) -> bool {
    if fixture.channels.contains(&Attribute::Intensity) {
        attribute == Attribute::Intensity
    } else {
        is_additive(attribute)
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
    /// Adds fixtures in one step, all or none, into a group (FR-305).
    AddFixtures {
        fixtures: Vec<NewFixture>,
        group: Option<String>,
    },
    /// Adds copies of patched fixtures in one step, all or none (FR-712).
    DuplicateFixtures {
        fixtures: Vec<FixtureCopy>,
    },
    /// Removes fixtures; those in use only when `confirmed` (FR-321).
    RemoveFixtures {
        fixtures: Vec<FixtureId>,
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
        /// The control that sends it; none for a value set by hand (FR-339, FR-420).
        source: Option<String>,
    },
    ReleaseChannel {
        universe: u16,
        channel: u16,
        /// The control that ends its value; none for a value set by hand.
        source: Option<String>,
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
    ResetScene {
        name: String,
    },
    SaveGroup {
        name: String,
        fixtures: Vec<FixtureId>,
    },
    /// Replaces the fixtures of a group, in this order.
    SetGroupFixtures {
        name: String,
        fixtures: Vec<FixtureId>,
    },
    /// Renames a palette and every use of it.
    RenamePalette {
        from: String,
        to: String,
    },
    RemovePaletteColour {
        palette: String,
        colour: String,
    },
    /// Changes the value of a colour of a palette.
    SetPaletteColour {
        palette: String,
        colour: String,
        value: Rgb,
    },
    /// Renames a group and every use of it.
    RenameGroup {
        from: String,
        to: String,
    },
    /// Deletes a group; one in use only if `confirmed` is set.
    DeleteGroup {
        name: String,
        confirmed: bool,
    },
    /// Sets an attribute on the current fixtures of a group.
    SetGroup {
        group: String,
        attribute: Attribute,
        level: Percent,
    },
    /// Makes a palette the master palette, with its own Cut or Fade or the
    /// panel's.
    SwitchMasterPalette {
        palette: String,
        change: Option<PaletteChange>,
    },
    /// Stores the panel's Cut or Fade.
    SetPaletteChange {
        change: PaletteChange,
    },
    NewPalette,
    DuplicatePalette {
        name: String,
    },
    /// Deletes a palette; one in use only if `confirmed` is set.
    DeletePalette {
        name: String,
        confirmed: bool,
    },
    AddColourName {
        palette: String,
    },
    RenameColourName {
        from: String,
        to: String,
    },
    MoveColourName {
        name: String,
        index: usize,
    },
    /// Removes a colour name from every palette.
    RemoveColourName {
        name: String,
        confirmed: bool,
    },
    ApplyColourName {
        fixtures: Vec<FixtureId>,
        colour: String,
    },
    ApplyColourNameToGroup {
        group: String,
        colour: String,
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
    /// The frames computed and sent per second, one of
    /// [`FRAME_RATES`] (FR-1180).
    SetFrameRate {
        frame_rate: u16,
    },
    /// Sends unchanged universes less often (FR-1182).
    SetSparseSend {
        on: bool,
    },
    /// The nodes of the node list that listen to Art-Net Port-Addresses,
    /// for the automatic targets (FR-133).
    SetListeningNodes {
        nodes: Vec<ListeningNode>,
    },
    /// Sends DMX from the network interface with this local address, or
    /// from every interface with `None` (FR-045).
    SetOutputAddress {
        address: Option<std::net::Ipv4Addr>,
    },
    /// Activates or releases blackout.
    SetBlackout {
        active: bool,
    },
    /// Activates or releases freeze.
    SetFreeze {
        active: bool,
    },
    /// Sets the master timeout, or switches it off with `None`.
    SetMasterTimeout {
        timeout: Option<Duration>,
    },
    /// Fades to the fallback look, after the master device was lost.
    ActivateFallback,
    /// Starts (`true`) or ends (`false`) sending the fallback look for the
    /// DMX nodes to record.
    PrepareNodes {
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
    /// Adds a target with its first rows to a control (FR-1221).
    AddRow {
        layout: String,
        control: String,
        target: Link,
    },
    /// Replaces one row of a control (FR-1587).
    SetRow {
        layout: String,
        control: String,
        index: usize,
        row: LinkRow,
    },
    DuplicateRow {
        layout: String,
        control: String,
        index: usize,
    },
    RemoveRow {
        layout: String,
        control: String,
        index: usize,
    },
    /// The values of the outputs of an XY pad or colour control (FR-1239).
    SetControlOutputs {
        control: String,
        outputs: Vec<OutputValue>,
    },
    DeleteLayout {
        name: String,
    },
    /// Places a fixture on the stage plan, or moves it there.
    SetPlacement {
        placement: Placement,
    },
    /// Links a button or fader of a MIDI controller to a function (FR-031).
    SetMidiLink {
        link: MidiLink,
    },
    /// Removes the link of a button or fader of a MIDI controller.
    RemoveMidiLink {
        input: MidiInput,
    },
    /// Takes a fixture off the stage plan.
    RemovePlacement {
        fixture: FixtureId,
    },
    /// Stores the parts of the current scene and those of `include`
    /// (FR-1129); from a button only where the show allows it (FR-1065).
    SaveCurrentScene {
        include: Vec<ScenePart>,
        button: bool,
    },
    /// Stores every part as a new scene (FR-1131).
    SaveSceneAsNew,
    /// Adds a part to a scene or removes it (FR-1134).
    SetScenePart {
        scene: String,
        part: ScenePart,
        on: bool,
    },
    /// The fade time of a scene (FR-1134).
    SetSceneFade {
        scene: String,
        fade: Duration,
    },
    /// Keeps only the looks of these fixtures in a scene (FR-1147).
    KeepOnlyFixtures {
        scene: String,
        fixtures: Vec<FixtureId>,
    },
    /// Recalls the scene that was current before the last recall (FR-1063).
    RecallPreviousScene,
    /// Saves into or recalls the state slot (FR-1407, FR-1408).
    SaveState,
    RecallState,
    /// Makes no scene current (FR-1509).
    LeaveScene,
    /// The show setting "Buttons may save scenes" (Q-563).
    SetButtonsSave {
        on: bool,
    },
    SetGrandMaster {
        level: Percent,
    },
    /// Remembers the position of a fader or knob for every device (FR-1588, FR-009).
    SetControlLevel {
        control: String,
        level: f32,
    },
    /// Sets the value that the faders with the behaviour Channel value of a
    /// channel share (FR-721).
    SetChannelValue {
        target: Link,
        level: f32,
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
    /// Sets the speed master, in percent (FR-106).
    SetSpeedMaster {
        level: f32,
    },
    /// Launches the clip of a scene in a Session column (FR-445).
    Launch {
        column: String,
        scene: String,
    },
    /// Launches the row of a scene on the Session page (FR-448).
    LaunchRow {
        scene: String,
    },
    /// Stops a Session column at the next quantised moment (FR-450).
    StopColumn {
        column: String,
    },
    /// Stops every clip and animation at once (FR-451).
    StopAll,
    /// Sets the launch quantisation of the Session page (FR-444).
    SetQuantise {
        quantise: Quantise,
    },
    /// Adds a free Session column (FR-441).
    AddColumn {
        name: String,
    },
    /// Renames a free Session column.
    RenameColumn {
        from: String,
        to: String,
    },
    /// Deletes a free Session column.
    DeleteColumn {
        name: String,
    },
    /// Sets or empties a cell of the session grid (FR-442, FR-520).
    SetClip {
        scene: String,
        column: String,
        cell: Option<Cell>,
    },
    /// Sets split fades, curve and move in black of a scene (FR-110 to FR-112).
    SetSceneTiming {
        scene: String,
        timing: SceneTiming,
    },
    /// Switches move in black on or off (FR-112).
    SetMoveInBlack {
        on: bool,
    },
    /// Picks the next scene of a crossfader, or none (FR-116).
    SetNextScene {
        crossfader: u32,
        scene: Option<String>,
    },
    /// Moves a crossfader, in percent of its travel (FR-116, FR-117).
    MoveCrossfader {
        crossfader: u32,
        position: f32,
    },
    /// Sets the one show tempo; with `beat_one` now is beat 1 (FR-381).
    SetShowTempo {
        bpm: f32,
        beat_one: bool,
    },
    /// Moves fixtures to stored positions over a time (FR-408).
    MovePositions {
        positions: Vec<StoredPosition>,
        fade_ms: u32,
    },
    /// Sends a level from a named control to fixtures (FR-1037, FR-1040).
    SetFrom {
        source: String,
        fixtures: Vec<FixtureId>,
        attribute: Attribute,
        level: Percent,
    },
    /// Sends a level from a named control to a group channel (FR-360).
    SendGroupChannel {
        source: String,
        group: String,
        channel: String,
        level: Percent,
    },
    /// Sets an attribute of fixtures by hand (FR-535).
    SetByHand {
        fixtures: Vec<FixtureId>,
        attribute: Attribute,
        level: Percent,
    },
    /// Releases every channel of the fixtures that is set by hand, or only
    /// `attribute`.
    ReleaseByHand {
        fixtures: Vec<FixtureId>,
        attribute: Option<Attribute>,
    },
    /// Moves a group channel fader (FR-1584).
    SetGroupChannelByHand {
        group: String,
        channel: String,
        level: Percent,
    },
    /// Releases a group channel fader (FR-1593).
    ReleaseGroupChannel {
        group: String,
        channel: String,
    },
    /// Adds a group channel for an attribute of some fixtures (FR-353).
    AddGroupChannel {
        group: String,
        attribute: Attribute,
    },
    /// Creates an own group channel (FR-354).
    CreateGroupChannel {
        group: String,
        name: String,
    },
    /// Renames an own group channel (FR-354).
    RenameGroupChannel {
        group: String,
        from: String,
        to: String,
    },
    /// Deletes an added or own group channel (FR-355).
    DeleteGroupChannel {
        group: String,
        channel: String,
    },
    /// Sets the route of one fixture of a group channel (FR-357 to FR-359).
    SetChannelRoute {
        group: String,
        channel: String,
        route: ChannelRoute,
    },
    /// Returns a group channel to automatic routing (FR-361).
    ResetGroupChannel {
        group: String,
        channel: String,
    },
    /// Sets limit, curve and smoothing of a group channel (FR-362 to FR-364).
    SetProcessing {
        group: String,
        channel: String,
        processing: Processing,
    },
    /// Mutes or unmutes a group or a fixture (FR-366).
    SetMute {
        target: MuteTarget,
        on: bool,
    },
    /// Mutes or unmutes a source or a press control (FR-1590, FR-1466).
    SetControlMute {
        control: String,
        on: bool,
    },
    /// Connects or disconnects an input after the mix (FR-1596, FR-1600).
    AddMaster {
        master: Master,
    },
    RemoveMaster {
        master: Master,
    },
    /// Mutes or unmutes an effect instance as a source of the mix (FR-1283).
    SetEffectMute {
        instance: String,
        on: bool,
    },
    /// Solos or ends the solo of a group or a fixture (FR-1609).
    SetSolo {
        target: MuteTarget,
        on: bool,
    },
    /// Moves a source of a fixture channel above `before`, or to the bottom
    /// (FR-1043).
    MoveSource {
        fixture: FixtureId,
        attribute: Attribute,
        source: RowKey,
        before: Option<RowKey>,
    },
    /// Gives a fixture channel its own mix rule, or the default (FR-1038).
    SetChannelRule {
        fixture: FixtureId,
        attribute: Attribute,
        rule: Option<ChannelRule>,
    },
    /// Copies the rule of a channel to every fixture of its type (FR-1039).
    ApplyRuleToType {
        fixture: FixtureId,
        attribute: Attribute,
    },
    /// Sets the default mix rule of a channel type (FR-1037).
    SetMixDefault {
        channel_type: ChannelType,
        rule: ChannelRule,
    },
    /// Sets the display order of the channels of a fixture type (FR-1020).
    SetChannelOrder {
        fixture_type: String,
        channels: Vec<Attribute>,
    },
    /// Blocks the engine thread, as a hang does. For tests only; devices
    /// cannot send it.
    #[doc(hidden)]
    Stall {
        duration: Duration,
    },
    /// Creates a definition that passes its input through (FR-802).
    NewEffectDefinition {
        name: String,
    },
    /// Creates or replaces a definition.
    SetEffectDefinition {
        definition: EffectDefinition,
    },
    CopyEffectDefinition {
        from: String,
        to: String,
    },
    RenameEffectDefinition {
        from: String,
        to: String,
    },
    DeleteEffectDefinition {
        name: String,
        confirmed: bool,
    },
    /// Adds a definition under a name that no definition of the show has
    /// (FR-821).
    AddEffectDefinition {
        definition: Box<EffectDefinition>,
    },
    RemoveEffectLane {
        definition: String,
        lane: String,
        confirmed: bool,
    },
    /// Creates or changes an instance (FR-960).
    SetEffectInstance {
        instance: EffectInstance,
    },
    /// Ticks or unticks a target of an instance (FR-960).
    SetEffectTarget {
        name: String,
        target: EffectTarget,
        on: bool,
    },
    /// Sets the channels of an output lane for a target, or for all (FR-963).
    SetEffectChannels {
        name: String,
        output: String,
        target: Option<EffectTarget>,
        channels: Option<Vec<EffectChannel>>,
    },
    /// Moves a single fixture in the order of an instance (FR-965).
    MoveEffectFixture {
        name: String,
        fixture: FixtureId,
        to: usize,
    },
    /// Moves the block of a targeted group before or after another target.
    MoveEffectGroup {
        name: String,
        group: String,
        other: EffectTarget,
        after: bool,
    },
    /// Sets the Direction of an instance (FR-971).
    SetEffectDirection {
        name: String,
        direction: EffectDirection,
    },
    /// Numbers each target of an instance on its own, or not (FR-974).
    SetEffectEachTarget {
        name: String,
        on: bool,
    },
    /// Sorts the targets of an instance once by stage position (FR-965).
    SortEffectByStage {
        name: String,
    },
    RenameEffectInstance {
        from: String,
        to: String,
    },
    RemoveEffectInstance {
        name: String,
    },
    /// Starts or stops an effect instance like a clip, on the beat (FR-818).
    LaunchEffect {
        name: String,
    },
    ReleaseEffect {
        name: String,
    },
    /// Runs an instance from its first step, on the beat (FR-1057).
    RestartEffect {
        name: String,
    },
    /// Sets the speed or size of an instance (FR-1058).
    SetEffectRate {
        name: String,
        rate: EffectRate,
        level: f32,
    },
    /// Sets or ends the fade time override of scene recalls (FR-1060).
    SetRecallFade {
        fade: Option<Duration>,
    },
    /// Lets the next recall cut, or takes that back (FR-1061).
    ToggleNextInstant,
    /// Commands of one button press, carried out before the next frame; one
    /// that fails does not stop the others (FR-1050, FR-1074).
    Batch(Vec<Command>),
    StartEffect {
        name: String,
    },
    StopEffect {
        name: String,
    },
    /// Stops every running effect instance (FR-991).
    StopAllEffects,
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
    pub groups: Vec<Group>,
    pub palettes: Vec<Palette>,
    /// The colour names all palettes share, in their order (FR-930).
    #[ts(optional, as = "Option<Vec<String>>")]
    pub colour_names: Vec<String>,
    /// The master palette; absent while there is no palette (FR-931).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub master_palette: Option<String>,
    /// The panel's Cut or Fade (FR-934).
    #[ts(optional, as = "Option<PaletteChange>")]
    pub palette_change: PaletteChange,
    /// The colour each name shows: the master's, or the one it showed before
    /// the master lacked it (FR-935).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<PaletteColour>>")]
    pub shown_colours: Vec<PaletteColour>,
    /// Per palette that lacks colour names, those names (FR-935).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[ts(optional, as = "Option<BTreeMap<String, Vec<String>>>")]
    pub missing_colours: BTreeMap<String, Vec<String>>,
    /// Name of the active project.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub project: Option<String>,
    /// The scene that is the fallback look.
    pub fallback: Option<String>,
    pub hang_output: HangOutput,
    /// Whether the universes are sent (FR-136).
    pub output_enabled: bool,
    /// Frames per second (FR-1180).
    pub frame_rate: u16,
    /// Whether unchanged universes are sent less often (FR-1182).
    pub sparse_send: bool,
    /// Whether blackout is active (FR-026).
    pub blackout: bool,
    /// Whether freeze is active (FR-028).
    pub frozen: bool,
    /// The master timeout in seconds; `None` while it is off.
    pub master_timeout_s: Option<u32>,
    /// Whether the fallback look is active because the master device was lost.
    pub fallback_active: bool,
    /// Whether the DMX nodes are being prepared.
    pub preparing_nodes: bool,
    /// The located fixtures.
    pub located: Vec<FixtureId>,
    /// The layouts of control pages (FR-039).
    pub layouts: Vec<Layout>,
    /// The saved input connections that act as masters.
    // @req FR-1596, FR-1603
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<Master>>")]
    pub masters: Vec<Master>,
    /// The grand master in percent.
    pub grand_master: f32,
    /// The fixtures on the stage plan (FR-034); omitted while there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<Placement>>")]
    pub placements: Vec<Placement>,
    /// The buttons and faders of MIDI controllers linked to functions
    /// (FR-031); omitted while there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<MidiLink>>")]
    pub midi_links: Vec<MidiLink>,
    /// What reading this project left out because this version no longer
    /// has it, one line each (FR-225); omitted while there is nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<String>>")]
    pub load_messages: Vec<String>,
    /// The speed master in percent (FR-106).
    #[ts(optional, as = "Option<f32>")]
    pub speed_master: f32,
    /// Whether move in black is switched on (FR-112).
    #[ts(optional, as = "Option<bool>")]
    pub move_in_black: bool,
    /// The crossfaders that have a next scene (FR-116).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<CrossfaderState>>")]
    pub crossfaders: Vec<CrossfaderState>,
    /// The one show tempo in beats per minute (FR-381).
    #[ts(optional, as = "Option<f32>")]
    pub show_tempo: f32,
    /// The scene recalled last (FR-400).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub current_scene: Option<String>,
    /// The fade time that every recall takes instead of its scene's, while a
    /// button set one (FR-1060).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub recall_fade_ms: Option<u32>,
    /// Whether the next recall cuts (FR-1061).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub next_instant: bool,
    /// The scene a Status display names (FR-913).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub status_scene: Option<String>,
    /// Whether a part of the current scene was changed (FR-1125).
    // @req FR-1125
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub scene_modified: bool,
    /// Whether the state slot holds a state (FR-1409).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub state_saved: bool,
    /// The parts changed since the current scene was recalled (FR-1130).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<ScenePart>>")]
    pub changed_parts: Vec<ScenePart>,
    /// The time the latest recall still fades (FR-1128).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub scene_fading_ms: Option<u32>,
    /// The controls a recall set that nobody has moved since (FR-1124).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<String>>")]
    pub recalled_controls: Vec<String>,
    /// The show setting "Buttons may save scenes" (FR-1065).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub buttons_save: bool,
    /// The groups and fixtures that are muted or soloed (FR-366, FR-1609).
    #[serde(default, skip_serializing_if = "is_default")]
    #[ts(optional, as = "Option<MuteSolo>")]
    pub mute_solo: MuteSolo,
    /// The group channels of every group (FR-350 to FR-356).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<GroupChannels>>")]
    pub group_channels: Vec<GroupChannels>,
    /// The fixture channels set by hand (FR-371).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<HandSet>>")]
    pub by_hand: Vec<HandSet>,
    /// The fixture channels that a fader or knob sends to live, without a
    /// link row (FR-1612).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<HandSet>>")]
    pub live: Vec<HandSet>,
    /// The sending group faders (FR-1584).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<GroupHandSet>>")]
    pub group_hand: Vec<GroupHandSet>,
    /// The last position of each fader and knob, by control name (FR-1588, FR-009).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<ControlLevel>>")]
    pub control_levels: Vec<ControlLevel>,
    /// The values of the outputs of XY pads and colour controls (FR-1521).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<ControlOutputs>>")]
    pub control_outputs: Vec<ControlOutputs>,
    /// The channel values of the faders with that behaviour (FR-722).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<ChannelValue>>")]
    pub channel_values: Vec<ChannelValue>,
    /// The Session page: quantisation, beat and columns (ADR-0061).
    #[ts(optional, as = "Option<SessionState>")]
    pub session: SessionState,
    /// The effect definitions and instances (FR-800, FR-960).
    #[serde(default, skip_serializing_if = "Effects::is_empty")]
    #[ts(optional, as = "Option<Effects>")]
    pub effects: Effects,
    /// The names of the running instances.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<String>>")]
    pub running_effects: Vec<String>,
    /// The buttons whose Switch input of an effect instance is on (FR-846).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<String>>")]
    pub switched_on: Vec<String>,
    /// The starts and stops of instances that wait for their beat (FR-818).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<QueuedEffect>>")]
    pub queued_effects: Vec<QueuedEffect>,
    /// The running instances that flash more than 3 times per second
    /// (FR-838).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<String>>")]
    pub flashing_effects: Vec<String>,
    /// The messages about effect definitions refused from the loaded project
    /// (NFR-072).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<String>>")]
    pub refused_effects: Vec<String>,
    /// By definition name, the outputs whose value differs between fixtures;
    /// only the instances of a listed definition have a Direction (FR-972,
    /// FR-973).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    #[ts(
        optional,
        as = "Option<std::collections::BTreeMap<String, Vec<String>>>"
    )]
    pub per_fixture_outputs: std::collections::BTreeMap<String, Vec<String>>,
    /// The group channels that a lane does not drive because its value
    /// differs between fixtures (FR-975).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<EffectCellError>>")]
    pub effect_errors: Vec<EffectCellError>,
    /// The default mix rule of each channel type (FR-1037).
    #[ts(optional, as = "Option<MixDefaults>")]
    pub mix_defaults: MixDefaults,
    /// The display order of the channels by fixture type (FR-1020).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[ts(optional, as = "Option<BTreeMap<String, Vec<Attribute>>>")]
    pub channel_orders: BTreeMap<String, Vec<Attribute>>,
    /// The source order and own rule of the fixture channels, for the
    /// project that is saved; devices get them in the Signal flow report.
    #[serde(skip)]
    #[ts(skip)]
    pub channel_mix: Vec<ChannelMixSetting>,
}

/// The position of a fader or knob, as devices show it (FR-1588, FR-009).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ControlLevel {
    pub control: String,
    pub level: f32,
}

/// The outputs of an XY pad or colour control, as devices show them.
// @req FR-1521
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ControlOutputs {
    pub control: String,
    pub outputs: Vec<OutputValue>,
}

/// The outputs as the messages name them.
fn output_values(values: &BTreeMap<RowOutput, f32>) -> Vec<OutputValue> {
    values
        .iter()
        .map(|(&output, &level)| OutputValue { output, level })
        .collect()
}

/// A crossfader and its next scene, as devices show it.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct CrossfaderState {
    pub number: u32,
    pub next: String,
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
    /// Where devices ask for reports (ADR-0128).
    reports: Arc<Board>,
    refused: Arc<AtomicU64>,
}

impl std::fmt::Debug for Message {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Message::Command(c, _) => write!(f, "Command({c:?})"),
            Message::Stop => f.write_str("Stop"),
        }
    }
}

/// What the engine could not do in time since it started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Performance {
    /// Report cycles skipped because earlier reports took too long (FR-1185).
    pub skipped_report_cycles: u64,
    /// Packets the network refused, which were dropped (FR-1183).
    pub refused_packets: u64,
}

impl EngineHandle {
    /// Queues a command for the next frame.
    pub fn send(&self, command: Command) {
        let _ = self.messages.send(Message::Command(command, None));
    }

    /// Queues a command and returns where the engine answers, so that the
    /// next one can be queued for the same frame.
    pub(crate) fn submit(&self, command: Command) -> oneshot::Receiver<Result<(), EngineError>> {
        let (reply, result) = oneshot::channel();
        // A stopped engine drops the reply, which the receiver reports.
        let _ = self.messages.send(Message::Command(command, Some(reply)));
        result
    }

    /// Queues a command and waits until the engine has applied or refused it.
    pub async fn execute(&self, command: Command) -> Result<(), EngineError> {
        let (reply, result) = oneshot::channel();
        self.messages
            .send(Message::Command(command, Some(reply)))
            .map_err(|_| stopped())?;
        result.await.unwrap_or_else(|_| Err(stopped()))
    }

    /// The Signal flow report of `query`, from the next finished frame.
    // @req FR-1184
    pub async fn report(&self, query: FlowQuery) -> Result<FlowReport, EngineError> {
        let (reply, result) = oneshot::channel();
        self.reports.ask(Request::Flow(query, reply));
        result.await.map_err(|_| stopped())
    }

    /// The live values of `universe` for the Channels view (ADR-0072).
    // @req FR-1184
    pub async fn channels(&self, universe: u16) -> Result<ChannelsReport, EngineError> {
        let (reply, result) = oneshot::channel();
        self.reports.ask(Request::Channels(universe, reply));
        result.await.map_err(|_| stopped())
    }

    /// The values `query` asks for (ADR-0120).
    // @req FR-1184
    pub async fn values(&self, query: ValuesQuery) -> Result<ValuesReport, EngineError> {
        let (reply, result) = oneshot::channel();
        self.reports.ask(Request::Values(Box::new(query), reply));
        result.await.map_err(|_| stopped())
    }

    /// The counts of skipped report cycles and refused packets.
    // @req FR-1183, FR-1185
    pub fn performance(&self) -> Performance {
        Performance {
            skipped_report_cycles: self.reports.skipped(),
            refused_packets: self.refused.load(Ordering::Relaxed),
        }
    }

    /// The state that devices show; changes when the engine applies a command.
    pub fn state(&self) -> watch::Receiver<Arc<State>> {
        self.state.clone()
    }
}

fn stopped() -> EngineError {
    EngineError("the engine has stopped".into())
}

/// An engine running on its own thread, sending the frames at the chosen
/// rate.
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

/// Starts the engine thread that computes every frame, the sender thread
/// that sends it through `output`, the report thread (ADR-0128) and the
/// watchdog that sends the fallback look when the engine hangs (ADR-0024).
// @req NFR-001, NFR-002, FR-070, FR-1183, FR-1184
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
    let reports = Arc::new(Board::default());
    let refused = output.refused();
    let frame = Arc::new(engine.frame());
    let mut worker = Worker {
        routes: output.routes().clone(),
        enabled: output.is_enabled(),
        settings: output.settings(),
        sender: Sender::start(output),
        reporter: Reporter::start(reports.clone()),
        engine,
        frame,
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
        handle: EngineHandle {
            messages,
            state,
            reports,
            refused,
        },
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
    sender: Sender,
    reporter: Reporter,
    /// The route of every assigned universe and whether the output is on, as
    /// the sender has them.
    routes: BTreeMap<u16, Route>,
    enabled: bool,
    settings: OutputSettings,
    /// The frame computed last.
    frame: Arc<Frame>,
    /// The fixture types of the library of the server.
    library: Vec<FixtureType>,
    state: Option<watch::Sender<Arc<State>>>,
    /// Counts the frames; the watchdog notices when it stops (ADR-0024).
    heartbeat: Arc<AtomicU64>,
    updates: mpsc::Sender<watchdog::Update>,
}

impl Worker {
    /// Computes a frame every period, whether or not devices are connected,
    /// and hands it to the sender.
    // @req FR-010, FR-1180, FR-1181, FR-1184
    fn run(&mut self, inbox: &mpsc::Receiver<Message>) {
        let mut next = Instant::now();
        self.update_watchdog();
        loop {
            let mut changed = false;
            loop {
                match inbox.try_recv() {
                    Ok(Message::Command(command, reply)) => {
                        // A batch that failed in part has changed something.
                        let batch = matches!(command, Command::Batch(_));
                        let result = self.apply(command);
                        if result.is_ok() || batch {
                            // @req FR-904
                            self.engine.drop_dead_indicators();
                            self.engine.settle_masters();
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
            // @req FR-445, NFR-050
            if self.engine.tick(Instant::now()) {
                changed = true;
            }
            let now = Instant::now();
            self.engine.set_frame_time(now);
            self.frame = Arc::new(self.engine.frame_at(now));
            self.sender.frame(self.frame.clone());
            let _ = self
                .updates
                .send(watchdog::Update::Frame(self.frame.clone()));
            // A sender thread that failed counts as a hang, so that the
            // watchdog takes over (ADR-0024, ADR-0128). The report thread
            // does not: the frames still go out, and the watchdog would send
            // its look between them.
            if self.sender.runs() {
                self.heartbeat.fetch_add(1, Ordering::Release);
            }
            if self.reporter.board.wants(now) {
                self.reporter.board.hand_over(self.engine.clone(), now);
            }
            if changed && let Some(publish) = &self.state {
                publish.send_replace(Arc::new(self.state()));
            }
            let now = Instant::now();
            next = next_frame_at(next, now, self.settings.frame_period());
            if next > now {
                thread::sleep(next - now);
            }
        }
    }

    /// Tells the watchdog the routes and what to send on a hang.
    fn update_watchdog(&self) {
        let _ = self.updates.send(watchdog::Update::Setup {
            routes: self.routes.clone(),
            fallback: self.engine.fallback_frame(),
            hang_output: self.engine.hang_output(),
            enabled: self.enabled,
            period: self.settings.frame_period(),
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
            // @req FR-305, FR-310, FR-312
            Command::AddFixtures { fixtures, group } => {
                let types: Vec<FixtureType> = self
                    .engine
                    .fixture_types()
                    .iter()
                    .chain(&self.library)
                    .cloned()
                    .collect();
                self.engine
                    .add_fixtures(&fixtures, &types, group.as_deref())
                    .map(|_| ())
            }
            // @req FR-712
            Command::DuplicateFixtures { fixtures } => {
                self.engine.duplicate_fixtures(&fixtures).map(|_| ())
            }
            // @req FR-321, FR-534
            Command::RemoveFixtures {
                fixtures,
                confirmed,
            } => self.engine.remove_fixtures(&fixtures, confirmed),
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
            // @req FR-220, FR-222, FR-529, FR-530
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
                source: None,
            } => self.engine.set_channel(universe, channel, value),
            // @req FR-420
            Command::SetChannel {
                universe,
                channel,
                value,
                source: Some(source),
            } => self
                .engine
                .set_channel_from(&source, universe, channel, value),
            Command::ReleaseChannel {
                universe,
                channel,
                source: None,
            } => self.engine.release_channel(universe, channel),
            // @req FR-421
            Command::ReleaseChannel {
                universe,
                channel,
                source: Some(source),
            } => self.engine.release_channel_from(&source, universe, channel),
            Command::Assign { universe, route } => {
                if universe == 0 {
                    return Err(EngineError("universes are counted from 1".into()));
                }
                match route {
                    Some(route) => self.assign(universe, route),
                    None => self.unassign(universe),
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
            Command::ResetScene { name } => self.engine.reset_scene(&name, Instant::now()),
            Command::SaveGroup { name, fixtures } => self.engine.save_group(&name, &fixtures),
            Command::SetGroupFixtures { name, fixtures } => {
                self.engine.set_group_fixtures(&name, &fixtures)
            }
            Command::RenamePalette { from, to } => self.engine.rename_palette(&from, &to),
            Command::RemovePaletteColour { palette, colour } => {
                self.engine.remove_palette_colour(&palette, &colour)
            }
            Command::SetPaletteColour {
                palette,
                colour,
                value,
            } => self.engine.set_palette_colour(&palette, &colour, value),
            Command::SwitchMasterPalette { palette, change } => {
                self.engine.switch_master(&palette, change, Instant::now())
            }
            Command::SetPaletteChange { change } => self.engine.set_palette_change(change),
            Command::NewPalette => {
                self.engine.new_palette();
                Ok(())
            }
            Command::DuplicatePalette { name } => self.engine.duplicate_palette(&name).map(|_| ()),
            Command::DeletePalette { name, confirmed } => {
                self.engine.delete_palette(&name, confirmed, Instant::now())
            }
            Command::AddColourName { palette } => self.engine.add_colour_name(&palette).map(|_| ()),
            Command::RenameColourName { from, to } => self.engine.rename_colour_name(&from, &to),
            Command::MoveColourName { name, index } => self.engine.move_colour_name(&name, index),
            Command::RemoveColourName { name, confirmed } => {
                self.engine.remove_colour_name(&name, confirmed)
            }
            Command::ApplyColourName { fixtures, colour } => {
                self.engine.apply_colour_name(&fixtures, &colour)
            }
            Command::ApplyColourNameToGroup { group, colour } => {
                self.engine.apply_colour_name_to_group(&group, &colour)
            }
            Command::RenameGroup { from, to } => self.engine.rename_group(&from, &to),
            Command::DeleteGroup { name, confirmed } => self.engine.delete_group(&name, confirmed),
            Command::SetGroup {
                group,
                attribute,
                level,
            } => self.engine.set_group(&group, attribute, level),
            Command::SetFrom {
                source,
                fixtures,
                attribute,
                level,
            } => {
                self.engine.set_from(&source, &fixtures, attribute, level);
                Ok(())
            }
            Command::SendGroupChannel {
                source,
                group,
                channel,
                level,
            } => self
                .engine
                .send_group_channel(&source, &group, &channel, level, Instant::now()),
            Command::SetByHand {
                fixtures,
                attribute,
                level,
            } => {
                self.engine.set_by_hand(&fixtures, attribute, level);
                Ok(())
            }
            Command::ReleaseByHand {
                fixtures,
                attribute,
            } => {
                match attribute {
                    Some(attribute) => self.engine.release_attribute(&fixtures, attribute),
                    None => self.engine.release_by_hand(&fixtures),
                }
                Ok(())
            }
            Command::SetGroupChannelByHand {
                group,
                channel,
                level,
            } => self
                .engine
                .set_group_channel_by_hand(&group, &channel, level, Instant::now()),
            Command::ReleaseGroupChannel { group, channel } => {
                self.engine.release_group_channel(&group, &channel)
            }
            Command::AddGroupChannel { group, attribute } => {
                self.engine.add_group_channel(&group, attribute)
            }
            Command::CreateGroupChannel { group, name } => {
                self.engine.create_group_channel(&group, &name).map(|_| ())
            }
            Command::RenameGroupChannel { group, from, to } => {
                self.engine.rename_group_channel(&group, &from, &to)
            }
            Command::DeleteGroupChannel { group, channel } => {
                self.engine.delete_group_channel(&group, &channel)
            }
            Command::SetChannelRoute {
                group,
                channel,
                route,
            } => self.engine.set_channel_route(&group, &channel, route),
            Command::ResetGroupChannel { group, channel } => {
                self.engine.reset_group_channel(&group, &channel)
            }
            Command::SetProcessing {
                group,
                channel,
                processing,
            } => self.engine.set_processing(&group, &channel, processing),
            Command::SetMute { target, on } => {
                self.engine.set_mute(target, on);
                Ok(())
            }
            Command::SetControlMute { control, on } => self.engine.set_control_mute(&control, on),
            Command::AddMaster { master } => self.engine.add_master(master),
            Command::RemoveMaster { master } => self.engine.remove_master(&master),
            Command::SetEffectMute { instance, on } => self.engine.set_effect_mute(&instance, on),
            Command::SetSolo { target, on } => {
                self.engine.set_solo(target, on);
                Ok(())
            }
            // @req FR-1043
            Command::MoveSource {
                fixture,
                attribute,
                source,
                before,
            } => self
                .engine
                .move_source(fixture, attribute, &source, before.as_ref()),
            // @req FR-1038, FR-1039, FR-1037, FR-1020
            Command::SetChannelRule {
                fixture,
                attribute,
                rule,
            } => self.engine.set_channel_rule(fixture, attribute, rule),
            Command::ApplyRuleToType { fixture, attribute } => {
                self.engine.apply_rule_to_type(fixture, attribute)
            }
            Command::SetMixDefault { channel_type, rule } => {
                self.engine.set_mix_default(channel_type, rule);
                Ok(())
            }
            Command::SetChannelOrder {
                fixture_type,
                channels,
            } => self.engine.set_channel_order(&fixture_type, channels),
            Command::LoadProject { project, fade } => {
                // Nobody saw the light of the project before on stage while
                // the output was off, so there is nothing to fade from.
                // @req FR-1632
                let fade = if self.enabled { fade } else { Duration::ZERO };
                // @req FR-1127
                self.engine.open_project(&project, Instant::now(), fade)?;
                // Freeze would hold that unseen light; a refused project has
                // left above and changes nothing.
                // @req FR-1632, FR-028
                if !self.enabled {
                    self.engine.set_freeze(false, Instant::now());
                }
                // A frame of the project before must not go to the new targets.
                // @req FR-1632
                self.sender.drop_frame();
                let assigned: Vec<u16> = self.routes.keys().copied().collect();
                for universe in assigned {
                    self.unassign(universe);
                }
                // With no route assigned, so that nothing goes to the old or
                // the new targets against the switch.
                // @req FR-1632
                self.set_enabled(project.output_enabled);
                for (&universe, setting) in &project.outputs {
                    match Route::try_from(setting.clone()) {
                        Ok(route) => self.assign(universe, route),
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
                self.set_enabled(enabled);
                Ok(())
            }
            // @req FR-133
            Command::SetListeningNodes { nodes } => {
                self.sender.change(Change::Listening(nodes));
                Ok(())
            }
            // @req FR-045
            Command::SetOutputAddress { address } => {
                let local = address.unwrap_or(Ipv4Addr::UNSPECIFIED);
                let socket = output::bind(local).map_err(|e| EngineError(e.to_string()))?;
                self.sender.change(Change::Interface(socket, local));
                Ok(())
            }
            // @req FR-1180
            Command::SetFrameRate { frame_rate } => {
                if !FRAME_RATES.contains(&frame_rate) {
                    return Err(EngineError(format!(
                        "there is no frame rate of {frame_rate} frames per second"
                    )));
                }
                self.settings.frame_rate = frame_rate;
                Ok(())
            }
            // @req FR-1182
            Command::SetSparseSend { on } => {
                self.settings.sparse_send = on;
                self.sender.change(Change::SparseSend(on));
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
            Command::SetMasterTimeout { timeout } => self.engine.set_master_timeout(timeout),
            Command::ActivateFallback => self.engine.activate_fallback(Instant::now()),
            Command::PrepareNodes { active } => self.engine.set_preparing_nodes(active),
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
            // @req FR-1221, FR-1587, FR-1225, FR-1226, FR-1239
            Command::AddRow {
                layout,
                control,
                target,
            } => self.engine.add_row(&layout, &control, target),
            Command::SetRow {
                layout,
                control,
                index,
                row,
            } => self.engine.set_row(&layout, &control, index, row),
            Command::DuplicateRow {
                layout,
                control,
                index,
            } => self.engine.duplicate_row(&layout, &control, index),
            Command::RemoveRow {
                layout,
                control,
                index,
            } => self.engine.remove_row(&layout, &control, index),
            Command::SetControlOutputs { control, outputs } => {
                self.engine.set_control_outputs(&control, &outputs)
            }
            Command::DeleteLayout { name } => self.engine.delete_layout(&name),
            // @req FR-034
            Command::SetPlacement { placement } => self.engine.set_placement(placement),
            Command::RemovePlacement { fixture } => self.engine.remove_placement(fixture),
            // @req FR-031
            Command::SetMidiLink { link } => self.engine.set_midi_link(link),
            Command::RemoveMidiLink { input } => self.engine.remove_midi_link(&input),
            // @req FR-1129, FR-1065
            Command::SaveCurrentScene { include, button } => {
                if button {
                    self.engine.save_current_scene_from_button(Instant::now())
                } else {
                    self.engine.save_current_scene(&include, Instant::now())
                }
            }
            // @req FR-1131
            Command::SaveSceneAsNew => self.engine.save_scene_as_new(Instant::now()).map(|_| ()),
            // @req FR-1134
            Command::SetScenePart { scene, part, on } => {
                self.engine
                    .set_scene_part(&scene, &part, on, Instant::now())
            }
            Command::SetSceneFade { scene, fade } => self.engine.set_scene_fade(&scene, fade),
            // @req FR-1147
            Command::KeepOnlyFixtures { scene, fixtures } => {
                self.engine.keep_only_fixtures(&scene, &fixtures)
            }
            // @req FR-1063
            Command::RecallPreviousScene => self.engine.recall_previous_scene(Instant::now()),
            // @req FR-1407, FR-1408, FR-1509
            Command::SaveState => {
                self.engine.save_state(Instant::now());
                Ok(())
            }
            Command::RecallState => {
                self.engine.recall_state(Instant::now());
                Ok(())
            }
            Command::LeaveScene => {
                self.engine.leave_scene();
                Ok(())
            }
            // @req FR-1065
            Command::SetButtonsSave { on } => {
                self.engine.set_buttons_save(on);
                Ok(())
            }
            Command::SetGrandMaster { level } => {
                self.engine.set_grand_master(level);
                Ok(())
            }
            // @req FR-1588, FR-009
            Command::SetControlLevel { control, level } => {
                self.engine.set_control_level(&control, level);
                Ok(())
            }
            // @req FR-721
            Command::SetChannelValue { target, level } => {
                self.engine
                    .set_channel_value(&target, level, Instant::now())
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
            Command::SetSpeedMaster { level } => {
                self.engine.set_speed_master(level, Instant::now());
                Ok(())
            }
            // @req FR-381, FR-445
            Command::SetShowTempo { bpm, beat_one } => {
                self.engine.set_show_tempo(bpm, beat_one, Instant::now());
                Ok(())
            }
            // @req FR-408
            Command::MovePositions { positions, fade_ms } => {
                self.engine.move_positions(
                    &positions,
                    Duration::from_millis(u64::from(fade_ms)),
                    Instant::now(),
                );
                Ok(())
            }
            Command::Launch { column, scene } => {
                self.engine.launch_clip(&column, &scene, Instant::now())
            }
            Command::LaunchRow { scene } => self.engine.launch_row(&scene, Instant::now()),
            Command::StopColumn { column } => self.engine.stop_column(&column, Instant::now()),
            Command::StopAll => {
                self.engine.stop_all(Instant::now());
                Ok(())
            }
            Command::SetQuantise { quantise } => {
                self.engine.set_quantise(quantise);
                Ok(())
            }
            Command::AddColumn { name } => self.engine.add_column(&name),
            Command::RenameColumn { from, to } => self.engine.rename_column(&from, &to),
            Command::DeleteColumn { name } => self.engine.delete_column(&name, Instant::now()),
            Command::SetClip {
                scene,
                column,
                cell,
            } => self.engine.set_clip(&scene, &column, cell),
            Command::SetSceneTiming { scene, timing } => {
                self.engine.set_scene_timing(&scene, timing)
            }
            Command::SetMoveInBlack { on } => {
                self.engine.set_move_in_black(on);
                Ok(())
            }
            Command::SetNextScene { crossfader, scene } => {
                self.engine
                    .set_next_scene(crossfader, scene.as_deref(), Instant::now())
            }
            Command::MoveCrossfader {
                crossfader,
                position,
            } => self
                .engine
                .move_crossfader(crossfader, Percent(position), Instant::now()),
            Command::Stall { duration } => {
                thread::sleep(duration);
                Ok(())
            }
            Command::NewEffectDefinition { name } => self.engine.create_effect_definition(&name),
            Command::SetEffectDefinition { definition } => {
                self.engine.set_effect_definition(definition)
            }
            Command::CopyEffectDefinition { from, to } => {
                self.engine.copy_effect_definition(&from, &to)
            }
            Command::RenameEffectDefinition { from, to } => {
                self.engine.rename_effect_definition(&from, &to)
            }
            Command::DeleteEffectDefinition { name, confirmed } => {
                self.engine.delete_effect_definition(&name, confirmed)
            }
            // @req FR-821
            Command::AddEffectDefinition { definition } => {
                let name = &definition.name;
                if self
                    .engine
                    .effects()
                    .definitions
                    .iter()
                    .any(|d| &d.name == name)
                {
                    Err(EngineError(format!("there is already an effect '{name}'")))
                } else {
                    self.engine.set_effect_definition(*definition)
                }
            }
            Command::RemoveEffectLane {
                definition,
                lane,
                confirmed,
            } => self
                .engine
                .remove_effect_lane(&definition, &lane, confirmed),
            Command::SetEffectInstance { instance } => self.engine.set_effect_instance(instance),
            Command::SetEffectTarget { name, target, on } => {
                self.engine.set_effect_target(&name, target, on)
            }
            Command::SetEffectChannels {
                name,
                output,
                target,
                channels,
            } => self
                .engine
                .set_effect_channels(&name, &output, target, channels),
            Command::MoveEffectFixture { name, fixture, to } => {
                self.engine.move_effect_fixture(&name, fixture, to)
            }
            Command::MoveEffectGroup {
                name,
                group,
                other,
                after,
            } => self.engine.move_effect_group(&name, &group, &other, after),
            Command::SetEffectDirection { name, direction } => {
                self.engine.set_effect_direction(&name, direction)
            }
            Command::SetEffectEachTarget { name, on } => {
                self.engine.set_effect_each_target(&name, on)
            }
            Command::SortEffectByStage { name } => self.engine.sort_effect_by_stage(&name),
            Command::RenameEffectInstance { from, to } => {
                self.engine.rename_effect_instance(&from, &to)
            }
            Command::RemoveEffectInstance { name } => self.engine.remove_effect_instance(&name),
            Command::LaunchEffect { name } => self.engine.launch_effect(&name, Instant::now()),
            Command::ReleaseEffect { name } => self.engine.release_effect(&name, Instant::now()),
            // @req FR-1057
            Command::RestartEffect { name } => self.engine.restart_effect(&name, Instant::now()),
            // @req FR-1058
            Command::SetEffectRate { name, rate, level } => {
                self.engine.set_effect_rate(&name, rate, level)
            }
            Command::SetRecallFade { fade } => {
                self.engine.set_recall_fade(fade);
                Ok(())
            }
            Command::ToggleNextInstant => {
                self.engine.toggle_next_instant();
                Ok(())
            }
            // @req FR-1050, FR-1074
            Command::Batch(commands) => {
                let mut first = Ok(());
                for command in commands {
                    // Stopping what does not run is no error of a button.
                    if let Command::ReleaseEffect { name } = &command
                        && self.engine.effect_is_off(name)
                    {
                        continue;
                    }
                    let result = self.apply(command);
                    self.engine.settle_masters();
                    if first.is_ok() {
                        first = result;
                    }
                }
                first
            }
            Command::StartEffect { name } => self.engine.start_effect(&name, Instant::now()),
            Command::StopEffect { name } => self.engine.stop_effect(&name),
            Command::StopAllEffects => {
                self.engine.stop_all_effects();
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

    fn assign(&mut self, universe: u16, route: Route) {
        self.routes.insert(universe, route.clone());
        self.sender.change(Change::Assign(universe, route));
    }

    /// Switches the DMX output on or off (FR-136).
    fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        self.sender.change(Change::Enabled(enabled));
    }

    fn unassign(&mut self, universe: u16) {
        self.routes.remove(&universe);
        self.sender.change(Change::Unassign(universe));
    }

    fn state(&self) -> State {
        let mut levels = self.engine.programmed_levels();
        let fixtures = self
            .engine
            .fixtures()
            .iter()
            .map(|f| FixtureState {
                fixture: f.clone(),
                levels: levels.remove(&f.id).unwrap_or_default(),
            })
            .collect();
        let frame = &self.frame;
        let mut numbers: Vec<u16> = frame.universes();
        numbers.extend(self.routes.keys());
        numbers.sort_unstable();
        numbers.dedup();
        let universes = numbers
            .into_iter()
            .map(|universe| UniverseState {
                universe,
                route: self.routes.get(&universe).map(RouteSetting::from),
                values: frame.universe(universe).to_vec(),
                set_channels: self.engine.set_channels(universe),
            })
            .collect();
        // @req FR-1125
        let (scene_modified, changed_parts) = self.engine.scene_changes();
        State {
            // @req NFR-030
            fixture_types: self.engine.fixture_types().to_vec(),
            fixtures,
            universes,
            scenes: self.engine.scenes().to_vec(),
            groups: self.engine.groups().to_vec(),
            palettes: self.engine.palettes().to_vec(),
            colour_names: self.engine.colour_names().to_vec(),
            master_palette: self.engine.master_palette().map(str::to_string),
            palette_change: self.engine.palette_change(),
            shown_colours: self.engine.shown_colours(),
            missing_colours: self
                .engine
                .palettes()
                .iter()
                .filter_map(|p| {
                    let missing: Vec<String> = self
                        .engine
                        .colour_names()
                        .iter()
                        .filter(|n| !p.colours.iter().any(|c| &c.name == *n))
                        .cloned()
                        .collect();
                    (!missing.is_empty()).then(|| (p.name.clone(), missing))
                })
                .collect(),
            project: self.engine.project_name().map(str::to_string),
            fallback: self.engine.fallback().map(str::to_string),
            hang_output: self.engine.hang_output(),
            output_enabled: self.enabled,
            frame_rate: self.settings.frame_rate,
            sparse_send: self.settings.sparse_send,
            blackout: self.engine.blackout(),
            layouts: self.engine.layouts().to_vec(),
            masters: self.engine.masters().to_vec(),
            placements: self.engine.placements().to_vec(),
            midi_links: self.engine.midi_links().to_vec(),
            frozen: self.engine.frozen(),
            master_timeout_s: self
                .engine
                .master_timeout()
                .map(|t| u32::try_from(t.as_secs()).unwrap_or(u32::MAX)),
            fallback_active: self.engine.fallback_active(),
            preparing_nodes: self.engine.preparing_nodes(),
            grand_master: self.engine.grand_master().0,
            load_messages: self.engine.load_messages().to_vec(),
            speed_master: self.engine.speed_master(),
            show_tempo: self.engine.show_tempo(),
            current_scene: self.engine.current_scene().map(str::to_string),
            status_scene: self.engine.status_scene().map(str::to_string),
            scene_modified,
            changed_parts,
            state_saved: self.engine.state_saved(),
            scene_fading_ms: self
                .engine
                .scene_fading(Instant::now())
                .map(|d| u32::try_from(d.as_millis()).unwrap_or(u32::MAX)),
            recalled_controls: self.engine.recalled_controls(),
            buttons_save: self.engine.buttons_save(),
            move_in_black: self.engine.move_in_black(),
            crossfaders: self
                .engine
                .crossfaders()
                .into_iter()
                .map(|(number, next)| CrossfaderState {
                    number,
                    next: next.to_string(),
                })
                .collect(),
            // @req FR-217
            located: self.engine.located().to_vec(),
            // @req FR-370, FR-540
            mute_solo: self.engine.mute_solo(),
            group_channels: self.engine.all_group_channels(),
            by_hand: self
                .engine
                .by_hand()
                .into_iter()
                .map(|(fixture, attribute)| HandSet { fixture, attribute })
                .collect(),
            live: self
                .engine
                .live_channels()
                .into_iter()
                .map(|(fixture, attribute)| HandSet { fixture, attribute })
                .collect(),
            group_hand: self.engine.group_channels_by_hand(),
            control_levels: self.engine.control_levels(),
            control_outputs: self.engine.control_outputs(),
            channel_values: self.engine.channel_values(Instant::now()),
            session: self.engine.session_state(Instant::now()),
            effects: self.engine.effects().clone(),
            running_effects: self.engine.running_effects(),
            queued_effects: self.engine.queued_effects(),
            recall_fade_ms: self
                .engine
                .recall_fade()
                .map(|f| u32::try_from(f.as_millis()).unwrap_or(u32::MAX)),
            next_instant: self.engine.next_instant(),
            switched_on: self.engine.switched_on(),
            flashing_effects: self.engine.flashing_effects(),
            refused_effects: self.engine.refused_effects().to_vec(),
            per_fixture_outputs: self.engine.per_fixture_outputs(),
            effect_errors: self.engine.effect_errors(),
            mix_defaults: self.engine.mix_defaults(),
            channel_orders: self.engine.channel_orders().clone(),
            channel_mix: self.engine.channel_mix(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // @req NFR-102
    #[test]
    fn the_group_channels_are_built_once_while_the_show_does_not_change() {
        let mut engine = Engine::new();
        let dimmer = engine.fixture_types()[0].clone();
        let mode = dimmer.modes[0].name.clone();
        let id = engine.add_fixture("D", &dimmer, &mode, 1, 1).unwrap();
        engine.save_group("All", &[id]).unwrap();
        let built = engine.routing();

        engine.tick(Instant::now());
        engine.frame_at(Instant::now());

        assert!(Arc::ptr_eq(&built, &engine.routing()));
        engine.save_group("Other", &[id]).unwrap();
        assert!(!Arc::ptr_eq(&built, &engine.routing()));
    }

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

    /// Group "All" with one RGB fixture, at 1.
    fn group_of_one() -> (Engine, FixtureId) {
        let mut engine = Engine::new();
        let (kind, mode) = engine
            .fixture_types()
            .iter()
            .flat_map(|t| t.modes.iter().map(move |m| (t.clone(), m.name.clone())))
            .find(|(t, name)| {
                let mode = t.modes.iter().find(|m| &m.name == name).unwrap();
                mode.channels.contains(&Attribute::Red)
            })
            .expect("a type with red");
        let id = engine.add_fixture("Par", &kind, &mode, 1, 1).unwrap();
        engine.save_group("All", &[id]).unwrap();
        (engine, id)
    }

    fn red_at(engine: &Engine, id: FixtureId, now: Instant) -> f32 {
        let mixed = engine.mixed(id, now);
        let red = mixed.iter().find(|m| m.attribute == Attribute::Red);
        red.expect("a red channel").value()
    }

    fn move_red(engine: &mut Engine, level: f32, now: Instant) {
        engine
            .set_group_channel_by_hand("All", "Red", Percent(level), now)
            .unwrap();
    }

    // @req FR-1594, FR-1122
    #[test]
    fn a_look_value_wins_over_the_group_fader_of_its_scene_while_that_fades() {
        let (mut engine, id) = group_of_one();
        let start = Instant::now();
        engine.set_by_hand(&[id], Attribute::Red, Percent(10.0));
        move_red(&mut engine, 100.0, start);
        engine.save_scene_as_new(start).unwrap();
        engine
            .set_scene_fade("Scene 1", Duration::from_secs(2))
            .unwrap();
        move_red(&mut engine, 0.0, start);

        engine.recall_scene("Scene 1", start).unwrap();

        for ms in (0..=3000).step_by(500) {
            let now = start + Duration::from_millis(ms);
            engine.tick(now);
            let red = red_at(&engine, id, now);
            assert!((red - 10.0).abs() < 0.5, "{red} after {ms} ms");
        }
        move_red(&mut engine, 60.0, start);
        let red = red_at(&engine, id, start + Duration::from_secs(4));
        assert!((red - 60.0).abs() < 0.5, "moved later: {red}");
    }

    // @req FR-1594, FR-362
    #[test]
    fn a_limit_set_while_a_group_fader_fades_holds_at_once() {
        let (mut engine, id) = group_of_one();
        let start = Instant::now();
        move_red(&mut engine, 100.0, start);
        engine.save_scene_as_new(start).unwrap();
        engine
            .set_scene_fade("Scene 1", Duration::from_secs(2))
            .unwrap();
        move_red(&mut engine, 0.0, start);
        engine.recall_scene("Scene 1", start).unwrap();
        let limit = Processing {
            limit: 50.0,
            smooth_ms: 500,
            ..Processing::default()
        };

        engine.set_processing("All", "Red", limit).unwrap();

        for ms in (0..=4000).step_by(25) {
            let now = start + Duration::from_millis(ms);
            engine.tick(now);
            let red = red_at(&engine, id, now);
            assert!(red <= 50.1, "{red} after {ms} ms");
        }
    }

    // @req FR-1594, FR-364
    #[test]
    fn a_released_group_fader_on_a_smoothed_channel_does_not_start_at_zero() {
        let (mut engine, id) = group_of_one();
        let start = Instant::now();
        let smooth = Processing {
            smooth_ms: 500,
            ..Processing::default()
        };
        engine.set_processing("All", "Red", smooth).unwrap();
        move_red(&mut engine, 90.0, start);
        engine.save_scene_as_new(start).unwrap();
        engine.release_group_channel("All", "Red").unwrap();
        engine.set(&[id], Attribute::Red, Percent(70.0));
        let recall = start + Duration::from_secs(5);

        engine.recall_scene("Scene 1", recall).unwrap();
        engine.tick(recall);

        let red = red_at(&engine, id, recall);
        assert!((red - 70.0).abs() < 0.5, "{red}");
    }

    // @req FR-1594, FR-1145
    #[test]
    fn a_crossfader_keeps_the_start_of_a_group_fader_whose_group_is_renamed() {
        let (mut engine, _) = group_of_one();
        let now = Instant::now();
        move_red(&mut engine, 100.0, now);
        engine.save_scene_as_new(now).unwrap();
        move_red(&mut engine, 80.0, now);
        engine.set_next_scene(1, Some("Scene 1"), now).unwrap();

        engine.rename_group("All", "Front").unwrap();
        engine.move_crossfader(1, Percent(50.0), now).unwrap();

        let level = engine.group_channels_by_hand()[0].level;
        assert!((level - 90.0).abs() < 0.5, "{level}");
    }
}
