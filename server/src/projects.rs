//! Project files and the project folder (architecture: building block
//! `projects`, ADR-0035, ADR-0036, ADR-0037).
//!
//! A project travels as one versioned JSON file. The file has its own types
//! per format version; this module maps them to and from [`Project`], the
//! show model the server works with.

use std::collections::HashMap;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::effects::Effects;
use crate::engine::{
    Attribute, Cell, ChannelDetail, ChannelMixSetting, DEFAULT_COLOUR_NAMES, Fixture, FixtureId,
    FixtureType, Group, MixDefaults, Mode, Palette, PaletteChange, PaletteColour, Rgb, Scene,
    SceneColour, SceneEffect, SceneGroupFader, SceneTiming, SceneValue, Session, Source, State,
    ValueRange,
};
use crate::layouts::{Control, Layout, Page};
use crate::midi::MidiLink;
use crate::output::RouteSetting;
use crate::stageplan::Placement;

/// Value of the `format` field of every project file.
pub const FORMAT: &str = "dmx-studio-project";

/// Format 5 pages have the default grid. Only format 6 can store other sizes.
// @req FR-1246, FR-1604, FR-1622
pub const FORMAT_VERSION: u32 = 6;
const FIRST_READABLE_VERSION: u32 = 5;

/// Whether the stored project file `data` states another format version than
/// this server reads; such a file must not be written over.
// @req FR-1075, FR-1142, FR-157
pub(crate) fn of_other_version(data: &str) -> bool {
    #[derive(Deserialize)]
    struct Head {
        version: u32,
    }
    serde_json::from_str::<Head>(data)
        .is_ok_and(|head| !(FIRST_READABLE_VERSION..=FORMAT_VERSION).contains(&head.version))
}

/// Largest project file the server accepts (NFR-011).
pub const MAX_FILE_BYTES: usize = 50 * 1024 * 1024;

/// End of the name of every project file.
pub const FILE_SUFFIX: &str = ".dmxstudio.json";

/// Time a project switch takes until the operator sets another (Q-108).
pub const DEFAULT_SWITCH_FADE: Duration = Duration::from_secs(3);

/// Everything of one show that a project file carries.
#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    pub name: String,
    /// Whether the DMX output is on while the project is open (FR-1632).
    pub output_enabled: bool,
    /// Connections from show inputs to fixture channels (FR-1603).
    pub masters: Vec<crate::engine::Master>,
    /// The project's own copies of the fixture types it uses (Q-103).
    pub fixture_types: Vec<FixtureType>,
    pub fixtures: Vec<Fixture>,
    pub scenes: Vec<Scene>,
    pub groups: Vec<Group>,
    pub palettes: Vec<Palette>,
    /// The colour names all palettes share (FR-930); empty for a show that
    /// was never given any.
    pub colour_names: Vec<String>,
    /// The master palette (FR-931).
    pub master_palette: Option<String>,
    /// Cut or Fade of a switch (FR-934).
    pub palette_change: PaletteChange,
    /// The colours that names the master palette lacks still show (FR-935).
    pub kept_colours: Vec<PaletteColour>,
    /// Output assignment per universe.
    pub outputs: BTreeMap<u16, RouteSetting>,
    /// The levels that were set when the project was last active.
    pub levels: Vec<SceneValue>,
    /// The scene that is the fallback look (Q-110).
    pub fallback: Option<String>,
    /// The layouts of control pages (FR-039).
    pub layouts: Vec<Layout>,
    /// The fixtures on the stage plan (FR-034, Q-191).
    pub placements: Vec<Placement>,
    /// The buttons and faders of MIDI controllers linked to functions
    /// (FR-031, FR-033).
    pub midi_links: Vec<MidiLink>,
    /// The master timeout in seconds; `None` while it is off (ADR-0051).
    pub master_timeout_s: Option<u32>,
    /// The one show tempo in beats per minute (FR-381).
    pub show_tempo: f32,
    /// Quantisation and free columns of the Session page (ADR-0061).
    pub session: Session,
    /// The effect definitions and instances (ADR-0113).
    pub effects: Effects,
    /// The source order and own rule of the fixture channels (ADR-0124).
    pub channel_mix: Vec<ChannelMixSetting>,
    /// The default rule of each channel type (FR-1037).
    pub mix_defaults: MixDefaults,
    /// The display order of the channels by fixture type (FR-1020).
    pub channel_orders: BTreeMap<String, Vec<Attribute>>,
    /// Whether buttons may save scenes (FR-1065, Q-563).
    pub buttons_save: bool,
    /// What reading the project left out, to tell the operator; not saved.
    pub load_messages: Vec<String>,
}

impl Default for Project {
    /// An empty project with the master timeout of a new show (FR-082).
    // @req FR-082
    fn default() -> Self {
        Project {
            name: String::new(),
            output_enabled: true,
            masters: Vec::new(),
            fixture_types: Vec::new(),
            fixtures: Vec::new(),
            scenes: Vec::new(),
            groups: Vec::new(),
            palettes: Vec::new(),
            colour_names: Vec::new(),
            master_palette: None,
            palette_change: PaletteChange::default(),
            kept_colours: Vec::new(),
            outputs: BTreeMap::new(),
            levels: Vec::new(),
            fallback: None,
            layouts: Vec::new(),
            placements: Vec::new(),
            midi_links: Vec::new(),
            master_timeout_s: Some(DEFAULT_MASTER_TIMEOUT_S),
            show_tempo: crate::engine::DEFAULT_TEMPO,
            session: Session::default(),
            effects: Effects::default(),
            channel_mix: Vec::new(),
            mix_defaults: MixDefaults::default(),
            channel_orders: BTreeMap::new(),
            buttons_save: false,
            load_messages: Vec::new(),
        }
    }
}

/// The master timeout of a new show and of a project file without one, in
/// seconds (FR-082).
const DEFAULT_MASTER_TIMEOUT_S: u32 = 30;

impl Project {
    /// A show the operator creates: the palette "Standard" is its master on
    /// the default colour names (FR-1414).
    // @req FR-1414
    pub fn new_show(name: &str) -> Project {
        const STANDARD: [(f32, f32, f32); 6] = [
            (100.0, 0.0, 0.0),
            (0.0, 0.0, 100.0),
            (100.0, 63.0, 0.0),
            (100.0, 0.0, 100.0),
            (100.0, 100.0, 100.0),
            (0.0, 0.0, 40.0),
        ];
        let colours = DEFAULT_COLOUR_NAMES
            .iter()
            .zip(STANDARD)
            .map(|(name, (red, green, blue))| PaletteColour {
                name: (*name).to_string(),
                colour: Rgb { red, green, blue },
            })
            .collect();
        Project {
            name: name.into(),
            colour_names: DEFAULT_COLOUR_NAMES.map(str::to_string).to_vec(),
            palettes: vec![Palette {
                name: "Standard".into(),
                colours,
            }],
            master_palette: Some("Standard".into()),
            ..Project::default()
        }
    }

    /// The project `name` as the published state shows it: the fixtures with
    /// their levels, the fixture types they use, the scenes, the output
    /// assignments and the fallback look.
    pub fn from_state(name: &str, state: &State) -> Project {
        let mut fixture_types: Vec<FixtureType> = Vec::new();
        for fixture in state.fixtures.iter().map(|f| &f.fixture) {
            let index = match fixture_types
                .iter()
                .position(|t| t.name == fixture.type_name)
            {
                Some(index) => index,
                None => {
                    let known = state
                        .fixture_types
                        .iter()
                        .find(|t| t.name == fixture.type_name)
                        .cloned();
                    fixture_types.push(known.unwrap_or_else(|| FixtureType {
                        name: fixture.type_name.clone(),
                        modes: Vec::new(),
                        ..Default::default()
                    }));
                    fixture_types.len() - 1
                }
            };
            // Keeps the project readable when a fixture was patched with a
            // mode its type does not have: the fixture's channels are kept.
            let modes = &mut fixture_types[index].modes;
            if !modes.iter().any(|m| m.name == fixture.mode) {
                modes.push(Mode {
                    name: fixture.mode.clone(),
                    channels: fixture.channels.clone(),
                    ..Default::default()
                });
            }
        }
        Project {
            name: name.to_string(),
            // @req FR-1632
            output_enabled: state.output_enabled,
            masters: state.masters.clone(),
            effects: state.effects.clone(),
            // @req FR-1033, FR-1037, FR-1020
            channel_mix: state.channel_mix.clone(),
            mix_defaults: state.mix_defaults,
            channel_orders: state.channel_orders.clone(),
            buttons_save: state.buttons_save,
            fixture_types,
            fixtures: state.fixtures.iter().map(|f| f.fixture.clone()).collect(),
            scenes: state.scenes.clone(),
            groups: state.groups.clone(),
            palettes: state.palettes.clone(),
            colour_names: state.colour_names.clone(),
            master_palette: state.master_palette.clone(),
            palette_change: state.palette_change,
            kept_colours: state
                .shown_colours
                .iter()
                .filter(|c| {
                    !state
                        .palettes
                        .iter()
                        .filter(|p| Some(&p.name) == state.master_palette.as_ref())
                        .any(|p| p.colours.iter().any(|m| m.name == c.name))
                })
                .cloned()
                .collect(),
            outputs: state
                .universes
                .iter()
                .filter_map(|u| u.route.clone().map(|r| (u.universe, r)))
                .collect(),
            levels: state
                .fixtures
                .iter()
                .flat_map(|f| {
                    f.levels.iter().map(|(&attribute, &level)| SceneValue {
                        fixture: f.fixture.id,
                        attribute,
                        level,
                    })
                })
                .collect(),
            fallback: state.fallback.clone(),
            layouts: state.layouts.clone(),
            placements: state.placements.clone(),
            midi_links: state.midi_links.clone(),
            master_timeout_s: state.master_timeout_s,
            show_tempo: state.show_tempo,
            // @req FR-441, FR-444
            session: Session {
                quantise: state.session.quantise,
                free_columns: state
                    .session
                    .columns
                    .iter()
                    .filter(|c| !c.group)
                    .map(|c| c.name.clone())
                    .collect(),
            },
            load_messages: Vec::new(),
        }
    }
}

/// Which output assignments an imported project uses (FR-154).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Outputs {
    /// Those of the project file.
    FromFile,
    /// Those of the active project.
    FromActive,
}

/// What an import does when a project of the same name exists (FR-155).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum OnClash {
    Replace,
    /// Adds the import under a new name, such as "Gala (2)".
    Copy,
}

/// Why a project or project file was refused.
#[derive(Clone, Debug, PartialEq)]
pub enum ProjectError {
    /// The file is larger than [`MAX_FILE_BYTES`].
    TooLarge {
        bytes: usize,
    },
    /// The file was written by a newer dmx-studio.
    NewerVersion {
        file: u32,
        server: u32,
    },
    /// The file has the format of an older dmx-studio (FR-1075).
    OlderVersion {
        file: u32,
        server: u32,
    },
    /// The file is damaged, incomplete or not a project file.
    Unreadable {
        file: Option<String>,
        reason: String,
    },
    /// A project of this name exists and no choice was made (FR-155).
    NameExists {
        name: String,
    },
    /// The active project cannot be deleted (FR-162).
    Active {
        name: String,
    },
    /// No project, project file or fixture type of this name.
    Unknown {
        name: String,
    },
    /// A project needs a name.
    NoName,
    /// A change to the fixture library was refused, with the reason
    /// (FR-182, FR-183).
    Refused(String),
    Io(String),
}

impl ProjectError {
    /// The same error, naming the file it came from.
    fn in_file(self, file_name: &str) -> ProjectError {
        match self {
            ProjectError::Unreadable { file: None, reason } => ProjectError::Unreadable {
                file: Some(file_name.to_string()),
                reason,
            },
            other => other,
        }
    }
}

impl std::fmt::Display for ProjectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProjectError::TooLarge { bytes } => write!(
                f,
                "the project file has {} MB, at most {} MB are accepted",
                bytes.div_ceil(1024 * 1024),
                MAX_FILE_BYTES / (1024 * 1024)
            ),
            ProjectError::NewerVersion { file, server } => write!(
                f,
                "the project file has format version {file}, this server reads up to \
                 version {server}; update dmx-studio to open it"
            ),
            ProjectError::OlderVersion { file, server } => write!(
                f,
                "the project file has format version {file}, this server reads format \
                 version {FIRST_READABLE_VERSION} through version {server}; the file is left unchanged"
            ),
            ProjectError::Unreadable {
                file: Some(file),
                reason,
            } => write!(f, "{file}: {reason}"),
            ProjectError::Unreadable { file: None, reason } => {
                write!(f, "the project file cannot be read: {reason}")
            }
            ProjectError::NameExists { name } => {
                write!(f, "a project named '{name}' already exists")
            }
            ProjectError::Active { name } => write!(
                f,
                "'{name}' is the active project; switch to another project first"
            ),
            ProjectError::Unknown { name } => write!(f, "there is no '{name}'"),
            ProjectError::NoName => f.write_str("a project needs a name"),
            ProjectError::Refused(reason) | ProjectError::Io(reason) => f.write_str(reason),
        }
    }
}

impl std::error::Error for ProjectError {}

impl From<io::Error> for ProjectError {
    fn from(error: io::Error) -> Self {
        ProjectError::Io(error.to_string())
    }
}

fn unreadable(reason: impl Into<String>) -> ProjectError {
    ProjectError::Unreadable {
        file: None,
        reason: reason.into(),
    }
}

mod colours;

/// Format version 1 of the project file. Unknown fields are refused, so that
/// nothing in a file is dropped silently (ADR-0036).
mod v1 {
    use super::*;

    #[derive(Debug, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct File {
        pub format: String,
        pub version: u32,
        pub name: String,
        /// The DMX output switch (FR-1632); only written while it is off,
        /// files without it have it on.
        #[serde(default = "default_output_enabled", skip_serializing_if = "is_true")]
        pub output_enabled: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub masters: Vec<crate::engine::Master>,
        pub fixture_types: Vec<FixtureType>,
        pub fixtures: Vec<Fixture>,
        pub scenes: Vec<Scene>,
        pub outputs: Vec<Output>,
        pub levels: Vec<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub fallback: Option<String>,
        /// Control pages (FR-039); files without them have none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub layouts: Vec<Layout>,
        /// The stage plan (FR-034, ADR-0047); files without it have none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub placements: Vec<Placement>,
        /// MIDI links (FR-031, ADR-0078); files without them have none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub midi_links: Vec<crate::midi::MidiLink>,
        /// Groups of fixtures (FR-051, ADR-0047); files without them have none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub groups: Vec<Group>,
        /// Colour palettes (FR-930, ADR-0047); files without them have none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub palettes: Vec<Palette>,
        /// The shared colour names (FR-930, ADR-0121); files of before the
        /// master palette have none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub colour_names: Vec<String>,
        /// The master palette (FR-931).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub master_palette: Option<String>,
        /// Cut or Fade of a switch (FR-934); files without it fade 2 s.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub palette_change: Option<crate::engine::PaletteChange>,
        /// The colours that names the master lacks still show (FR-935).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub kept_colours: Vec<Colour>,
        /// The master timeout in seconds, `null` while it is off; files
        /// without it have 30 seconds (FR-082, ADR-0051 addendum).
        #[serde(default = "default_master_timeout_s")]
        pub master_timeout_s: Option<u32>,
        /// The show tempo in beats per minute; files without it have 120
        /// (FR-381).
        #[serde(default = "default_show_tempo")]
        pub show_tempo: f32,
        /// Quantisation and free columns of the Session page (ADR-0061);
        /// files without it have the defaults.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub session: Option<Session>,
        /// Effect definitions and instances (ADR-0113); files without them
        /// have none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub effects: Option<Effects>,
        /// The source order and own rule of the fixture channels (ADR-0124);
        /// files of before have none and get the order of FR-839.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub channel_mix: Vec<crate::engine::ChannelMixSetting>,
        /// The mix defaults (FR-1037), if changed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub mix_defaults: Option<crate::engine::MixDefaults>,
        /// The display order of the channels by fixture type (FR-1020).
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        pub channel_orders: BTreeMap<String, Vec<Attribute>>,
        #[serde(default, skip_serializing_if = "is_false")]
        pub buttons_save: bool,
    }

    fn default_output_enabled() -> bool {
        true
    }

    fn is_true(value: &bool) -> bool {
        *value
    }

    fn default_show_tempo() -> f32 {
        crate::engine::DEFAULT_TEMPO
    }

    #[allow(clippy::unnecessary_wraps)]
    fn default_master_timeout_s() -> Option<u32> {
        Some(DEFAULT_MASTER_TIMEOUT_S)
    }

    #[derive(Debug, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct Group {
        pub name: String,
        pub fixtures: Vec<u32>,
        /// Group channels (FR-353 to FR-365); files without them have none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub channels: Vec<crate::engine::GroupChannel>,
    }

    #[derive(Debug, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct Palette {
        pub name: String,
        pub colours: Vec<Colour>,
    }

    /// A named colour: red, green and blue in percent.
    #[derive(Debug, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct Colour {
        pub name: String,
        pub red: f32,
        pub green: f32,
        pub blue: f32,
    }

    /// A fixture of a scene that shows a colour name (FR-932).
    #[derive(Debug, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct SceneColour {
        pub fixture: u32,
        /// Written by versions before the master palette (FR-952).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub palette: Option<String>,
        pub colour: String,
    }

    #[derive(Debug, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct Placement {
        pub fixture: u32,
        pub x: f32,
        pub y: f32,
    }

    #[derive(Debug, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct Layout {
        pub name: String,
        pub columns: u8,
        /// 6 on the 8 × 6 grid; files of ADR-0022 have none (FR-544).
        #[serde(default, skip_serializing_if = "is_zero_u8")]
        pub rows: u8,
        pub pages: Vec<Page>,
    }

    #[allow(clippy::trivially_copy_pass_by_ref)]
    fn is_zero_u8(value: &u8) -> bool {
        *value == 0
    }

    #[allow(clippy::trivially_copy_pass_by_ref)]
    fn is_zero_u32(value: &u32) -> bool {
        *value == 0
    }

    #[derive(Debug, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct Page {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub columns: Option<u8>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub rows: Option<u8>,
        pub name: String,
        pub controls: Vec<Control>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub left_out: Vec<String>,
    }

    #[derive(Debug, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct Control {
        pub name: String,
        pub kind: crate::layouts::ControlKind,
        pub x: u8,
        pub y: u8,
        pub w: u8,
        pub h: u8,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub link: Option<crate::layouts::Link>,
        /// The settings of concept 2 (FR-389 to FR-409); files without
        /// them have none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub targets: Vec<crate::layouts::Link>,
        /// The action lists of a button (FR-1050); a button without them
        /// has targets and a behaviour (FR-1054).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub press: Vec<crate::layouts::Action>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub release: Vec<crate::layouts::Action>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub latch: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub label: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub colour: Option<crate::layouts::ControlColour>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub behaviour: Option<crate::layouts::Behaviour>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub attribute: Option<crate::engine::Attribute>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub mixer: Option<crate::layouts::MixerMode>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub colours: Option<Vec<crate::engine::PaletteColour>>,
        /// The colours and intensity of a colour grid (FR-1167).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub grid: Option<Vec<crate::layouts::GridColour>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub grid_intensity: Option<u8>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub presets: Vec<crate::layouts::PositionPreset>,
        #[serde(default, skip_serializing_if = "is_zero_u32")]
        pub move_ms: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub shape: Option<crate::layouts::Shaping>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub sends: Vec<crate::layouts::TargetSend>,
        /// The link rows (FR-1220); format 4.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub rows: Vec<crate::layouts::LinkRow>,
        /// The mute of a source (FR-1285); format 4.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub muted: bool,
        /// A placement of a linked control (FR-717); false in older files.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub linked: bool,
        /// The source and options of a display (FR-915); none in older files.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub display: Option<crate::layouts::Display>,
        /// The indicator of a fader (FR-915); older files have none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub indicator: Option<crate::layouts::Indicator>,
        /// The scenes of a scene list (FR-1138).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub scenes: Vec<String>,
        /// The description, colours and symbols of the Live cards
        /// (FR-1465); format 4.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub caption: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub fill: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub on_fill: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub symbol: Option<crate::layouts::ButtonSymbol>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub on_symbol: Option<crate::layouts::ButtonSymbol>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub badge: Option<u8>,
    }

    #[derive(Debug, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct FixtureType {
        /// Manufacturer, version, source and own mark (ADR-0043, ADR-0047);
        /// files without them have none.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        pub manufacturer: String,
        pub name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub version: Option<String>,
        pub modes: Vec<Mode>,
        #[serde(default, skip_serializing_if = "is_created")]
        pub source: Source,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub changed: bool,
    }

    fn is_created(source: &Source) -> bool {
        *source == Source::Created
    }

    #[derive(Debug, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct Mode {
        pub name: String,
        pub channels: Vec<Attribute>,
        /// Details per channel (ADR-0044); files without them have none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub details: Vec<ChannelDetail>,
    }

    /// What a mode says about one channel; each field is left out at its
    /// default (ADR-0047).
    #[derive(Debug, Default, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct ChannelDetail {
        #[serde(default, skip_serializing_if = "is_zero")]
        pub default: u8,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub fine_of: Option<u16>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub ranges: Vec<ValueRange>,
        /// The name of a raw channel from the imported file (FR-560).
        #[serde(default, skip_serializing_if = "String::is_empty")]
        pub name: String,
    }

    #[derive(Debug, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct ValueRange {
        pub name: String,
        pub low: u16,
        pub high: u16,
    }

    fn is_zero(value: &u8) -> bool {
        *value == 0
    }

    fn is_false(value: &bool) -> bool {
        !*value
    }

    /// A fixture; its channels come from the mode of its fixture type.
    #[derive(Debug, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct Fixture {
        pub id: u32,
        pub name: String,
        pub type_name: String,
        pub mode: String,
        pub universe: u16,
        pub address: u16,
        /// How pan and tilt are mounted (ADR-0052); left out when not set.
        #[serde(default, skip_serializing_if = "is_false")]
        pub invert_pan: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        pub invert_tilt: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        pub swap: bool,
    }

    #[derive(Debug, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct Scene {
        pub name: String,
        pub fade_ms: u32,
        pub values: Vec<Value>,
        /// Palette colours of the scene (FR-936, ADR-0047).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub colours: Vec<SceneColour>,
        /// The cells of the scene's row on the Session page (ADR-0061).
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        pub clips: BTreeMap<String, Cell>,
        /// Split fades, curve and move in black of the scene (FR-110 to
        /// FR-112, ADR-0049).
        #[serde(default, skip_serializing_if = "is_default_timing")]
        pub timing: SceneTiming,
        /// The parts of the scene (FR-1120, ADR-0127).
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        pub controls: BTreeMap<String, f32>,
        /// The faders and knobs that are not set (FR-1633).
        #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
        pub unset_controls: BTreeSet<String>,
        /// The outputs of pads, mixers and picker sliders (FR-1520).
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        pub outputs: BTreeMap<String, BTreeMap<crate::layouts::RowOutput, f32>>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        pub effects: BTreeMap<String, SceneEffect>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub palette: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub looks: Vec<u32>,
        /// The levels of group faders (FR-1594).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub group_faders: Vec<SceneGroupFader>,
    }

    fn is_default_timing(timing: &SceneTiming) -> bool {
        *timing == SceneTiming::default()
    }

    #[derive(Debug, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct Value {
        pub fixture: u32,
        pub attribute: Attribute,
        pub level: f32,
    }

    #[derive(Debug, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    pub struct Output {
        pub universe: u16,
        pub route: Route,
    }

    #[derive(Debug, Serialize, Deserialize)]
    #[serde(tag = "protocol", deny_unknown_fields)]
    pub enum Route {
        ArtNet {
            target: String,
            port_address: u16,
        },
        Sacn {
            universe: u16,
            priority: u8,
            #[serde(default)]
            target: Option<String>,
        },
        ArtNetAuto {
            port_address: u16,
        },
        ArtNetMany {
            targets: Vec<String>,
            port_address: u16,
        },
    }
}

fn to_v1_value(value: &SceneValue) -> v1::Value {
    v1::Value {
        fixture: value.fixture.0,
        attribute: value.attribute,
        level: value.level,
    }
}

fn from_v1_layout(layout: v1::Layout) -> Layout {
    Layout {
        name: layout.name,
        columns: layout.columns,
        rows: layout.rows,
        pages: layout
            .pages
            .into_iter()
            .map(|p| Page {
                name: p.name,
                columns: p.columns,
                rows: p.rows,
                left_out: p.left_out,
                controls: p
                    .controls
                    .into_iter()
                    .map(|c| Control {
                        name: c.name,
                        kind: c.kind,
                        x: c.x,
                        y: c.y,
                        w: c.w,
                        h: c.h,
                        link: c.link,
                        targets: c.targets,
                        press: c.press,
                        release: c.release,
                        latch: c.latch,
                        label: c.label,
                        colour: c.colour,
                        behaviour: c.behaviour,
                        attribute: c.attribute,
                        mixer: c.mixer,
                        colours: c.colours,
                        grid: c.grid,
                        grid_intensity: c.grid_intensity,
                        presets: c.presets,
                        move_ms: c.move_ms,
                        shape: c.shape,
                        sends: c.sends,
                        rows: c.rows,
                        muted: c.muted,
                        linked: c.linked,
                        display: c.display,
                        indicator: c.indicator,
                        scenes: c.scenes,
                        caption: c.caption,
                        fill: c.fill,
                        on_fill: c.on_fill,
                        symbol: c.symbol,
                        on_symbol: c.on_symbol,
                        badge: c.badge,
                    })
                    .collect(),
            })
            .collect(),
    }
}

fn from_v1_value(value: v1::Value) -> SceneValue {
    SceneValue {
        fixture: FixtureId(value.fixture),
        attribute: value.attribute,
        level: value.level,
    }
}

/// A mode of the file; its details are empty or one per channel, and a fine
/// channel names a coarse channel of the same mode (ADR-0044).
fn from_v1_mode(type_name: &str, mode: v1::Mode) -> Result<Mode, ProjectError> {
    let count = mode.channels.len();
    let wrong = |reason: &str| {
        unreadable(format!(
            "mode '{}' of fixture type '{type_name}' {reason}",
            mode.name
        ))
    };
    if !mode.details.is_empty() && mode.details.len() != count {
        return Err(wrong(&format!(
            "has {} channel details for {count} channels",
            mode.details.len()
        )));
    }
    if mode
        .details
        .iter()
        .any(|d| d.fine_of.is_some_and(|c| usize::from(c) >= count))
    {
        return Err(wrong("has a fine channel of a channel it does not have"));
    }
    let details = mode
        .details
        .into_iter()
        .map(|d| ChannelDetail {
            default: d.default,
            fine_of: d.fine_of,
            name: d.name,
            ranges: d
                .ranges
                .into_iter()
                .map(|r| ValueRange {
                    name: r.name,
                    low: r.low,
                    high: r.high,
                })
                .collect(),
        })
        .collect();
    Ok(Mode {
        name: mode.name,
        channels: mode.channels,
        details,
    })
}

fn to_v1_colour(colour: &PaletteColour) -> v1::Colour {
    v1::Colour {
        name: colour.name.clone(),
        red: colour.colour.red,
        green: colour.colour.green,
        blue: colour.colour.blue,
    }
}

fn from_v1_colour(colour: v1::Colour) -> PaletteColour {
    PaletteColour {
        name: colour.name,
        colour: Rgb {
            red: colour.red,
            green: colour.green,
            blue: colour.blue,
        },
    }
}

// @req FR-225
fn to_v1(project: &Project) -> v1::File {
    v1::File {
        format: FORMAT.to_string(),
        version: FORMAT_VERSION,
        name: project.name.clone(),
        output_enabled: project.output_enabled,
        fixture_types: project
            .fixture_types
            .iter()
            .map(|t| v1::FixtureType {
                manufacturer: t.manufacturer.clone(),
                name: t.name.clone(),
                version: t.version.clone(),
                modes: t
                    .modes
                    .iter()
                    .map(|m| v1::Mode {
                        name: m.name.clone(),
                        channels: m.channels.clone(),
                        details: m
                            .details
                            .iter()
                            .map(|d| v1::ChannelDetail {
                                default: d.default,
                                fine_of: d.fine_of,
                                name: d.name.clone(),
                                ranges: d
                                    .ranges
                                    .iter()
                                    .map(|r| v1::ValueRange {
                                        name: r.name.clone(),
                                        low: r.low,
                                        high: r.high,
                                    })
                                    .collect(),
                            })
                            .collect(),
                    })
                    .collect(),
                source: t.source.clone(),
                changed: t.changed,
            })
            .collect(),
        fixtures: project
            .fixtures
            .iter()
            .map(|f| v1::Fixture {
                id: f.id.0,
                name: f.name.clone(),
                type_name: f.type_name.clone(),
                mode: f.mode.clone(),
                universe: f.universe,
                address: f.address,
                invert_pan: f.invert_pan,
                invert_tilt: f.invert_tilt,
                swap: f.swap,
            })
            .collect(),
        scenes: project
            .scenes
            .iter()
            .map(|s| v1::Scene {
                name: s.name.clone(),
                fade_ms: s.fade_ms,
                values: s.values.iter().map(to_v1_value).collect(),
                colours: s
                    .colours
                    .iter()
                    .map(|c| v1::SceneColour {
                        fixture: c.fixture.0,
                        palette: None,
                        colour: c.colour.clone(),
                    })
                    .collect(),
                clips: s.clips.clone(),
                timing: s.timing,
                controls: s.controls.clone(),
                unset_controls: s.unset_controls.clone(),
                outputs: s.outputs.clone(),
                effects: s.effects.clone(),
                palette: s.palette.clone(),
                looks: s.looks.iter().map(|f| f.0).collect(),
                group_faders: s.group_faders.clone(),
            })
            .collect(),
        outputs: project
            .outputs
            .iter()
            .map(|(&universe, route)| v1::Output {
                universe,
                route: match route.clone() {
                    RouteSetting::ArtNet {
                        target,
                        port_address,
                    } => v1::Route::ArtNet {
                        target,
                        port_address,
                    },
                    RouteSetting::Sacn {
                        universe,
                        priority,
                        target,
                    } => v1::Route::Sacn {
                        universe,
                        priority,
                        target,
                    },
                    RouteSetting::ArtNetAuto { port_address } => {
                        v1::Route::ArtNetAuto { port_address }
                    }
                    RouteSetting::ArtNetMany {
                        targets,
                        port_address,
                    } => v1::Route::ArtNetMany {
                        targets,
                        port_address,
                    },
                },
            })
            .collect(),
        levels: project.levels.iter().map(to_v1_value).collect(),
        fallback: project.fallback.clone(),
        master_timeout_s: project.master_timeout_s,
        show_tempo: project.show_tempo,
        session: (project.session != Session::default()).then(|| project.session.clone()),
        effects: (!project.effects.is_empty()).then(|| project.effects.clone()),
        channel_mix: project.channel_mix.clone(),
        masters: project.masters.clone(),
        mix_defaults: (project.mix_defaults != MixDefaults::default())
            .then_some(project.mix_defaults),
        channel_orders: project.channel_orders.clone(),
        buttons_save: project.buttons_save,
        layouts: project
            .layouts
            .iter()
            .map(|l| v1::Layout {
                name: l.name.clone(),
                columns: l.columns,
                rows: l.rows,
                pages: l
                    .pages
                    .iter()
                    .map(|p| v1::Page {
                        name: p.name.clone(),
                        columns: p.columns,
                        rows: p.rows,
                        left_out: p.left_out.clone(),
                        controls: p
                            .controls
                            .iter()
                            .map(|c| v1::Control {
                                name: c.name.clone(),
                                kind: c.kind,
                                x: c.x,
                                y: c.y,
                                w: c.w,
                                h: c.h,
                                link: c.link.clone(),
                                targets: c.targets.clone(),
                                press: c.press.clone(),
                                release: c.release.clone(),
                                latch: c.latch,
                                label: c.label.clone(),
                                colour: c.colour,
                                behaviour: c.behaviour,
                                attribute: c.attribute,
                                mixer: c.mixer,
                                colours: c.colours.clone(),
                                grid: c.grid.clone(),
                                grid_intensity: c.grid_intensity,
                                presets: c.presets.clone(),
                                move_ms: c.move_ms,
                                shape: c.shape.clone(),
                                sends: c.sends.clone(),
                                rows: c.rows.clone(),
                                muted: c.muted,
                                linked: c.linked,
                                display: c.display.clone(),
                                indicator: c.indicator.clone(),
                                scenes: c.scenes.clone(),
                                caption: c.caption.clone(),
                                fill: c.fill.clone(),
                                on_fill: c.on_fill.clone(),
                                symbol: c.symbol,
                                on_symbol: c.on_symbol,
                                badge: c.badge,
                            })
                            .collect(),
                    })
                    .collect(),
            })
            .collect(),
        midi_links: project.midi_links.clone(),
        placements: project
            .placements
            .iter()
            .map(|p| v1::Placement {
                fixture: p.fixture.0,
                x: p.x,
                y: p.y,
            })
            .collect(),
        groups: project
            .groups
            .iter()
            .map(|g| v1::Group {
                name: g.name.clone(),
                fixtures: g.fixtures.iter().map(|f| f.0).collect(),
                channels: g.channels.clone(),
            })
            .collect(),
        colour_names: project.colour_names.clone(),
        master_palette: project.master_palette.clone(),
        palette_change: (project.palette_change != PaletteChange::default())
            .then_some(project.palette_change),
        kept_colours: project.kept_colours.iter().map(to_v1_colour).collect(),
        palettes: project
            .palettes
            .iter()
            .map(|p| v1::Palette {
                name: p.name.clone(),
                colours: p.colours.iter().map(to_v1_colour).collect(),
            })
            .collect(),
    }
}

// @req FR-225
fn from_v1(mut file: v1::File) -> Result<Project, ProjectError> {
    // @req FR-952
    let load_messages = colours::to_names(&mut file);
    let fixture_types: Vec<FixtureType> = file
        .fixture_types
        .into_iter()
        // @req FR-176
        .map(|t| {
            let modes = t
                .modes
                .into_iter()
                .map(|m| from_v1_mode(&t.name, m))
                .collect::<Result<_, _>>()?;
            Ok(FixtureType {
                manufacturer: t.manufacturer,
                name: t.name,
                version: t.version,
                modes,
                source: t.source,
                changed: t.changed,
            })
        })
        .collect::<Result<_, ProjectError>>()?;
    let fixtures = file
        .fixtures
        .into_iter()
        .map(|f| {
            let channels = fixture_types
                .iter()
                .find(|t| t.name == f.type_name)
                .and_then(|t| t.modes.iter().find(|m| m.name == f.mode))
                .map(|m| m.channels.clone())
                .ok_or_else(|| {
                    unreadable(format!(
                        "fixture '{}' uses mode '{}' of fixture type '{}', which the file \
                         does not contain",
                        f.name, f.mode, f.type_name
                    ))
                })?;
            Ok(Fixture {
                id: FixtureId(f.id),
                name: f.name,
                type_name: f.type_name,
                mode: f.mode,
                universe: f.universe,
                address: f.address,
                channels,
                invert_pan: f.invert_pan,
                invert_tilt: f.invert_tilt,
                swap: f.swap,
            })
        })
        .collect::<Result<Vec<_>, ProjectError>>()?;
    Ok(Project {
        load_messages,
        colour_names: file.colour_names,
        master_palette: file.master_palette,
        palette_change: file.palette_change.unwrap_or_default(),
        kept_colours: file.kept_colours.into_iter().map(from_v1_colour).collect(),
        name: file.name,
        output_enabled: file.output_enabled,
        fixture_types,
        fixtures,
        scenes: file
            .scenes
            .into_iter()
            .map(|s| Scene {
                name: s.name,
                fade_ms: s.fade_ms,
                values: s.values.into_iter().map(from_v1_value).collect(),
                colours: s
                    .colours
                    .into_iter()
                    .map(|c| SceneColour {
                        fixture: FixtureId(c.fixture),
                        colour: c.colour,
                    })
                    .collect(),
                clips: s.clips,
                timing: s.timing,
                // A stored level counts.
                // @req FR-1633
                unset_controls: s
                    .unset_controls
                    .into_iter()
                    .filter(|name| !s.controls.contains_key(name))
                    .collect(),
                controls: s.controls,
                outputs: s.outputs,
                effects: s.effects,
                palette: s.palette,
                looks: s.looks.into_iter().map(FixtureId).collect(),
                group_faders: s.group_faders,
            })
            .collect(),
        groups: file
            .groups
            .into_iter()
            .map(|g| Group {
                channels: g.channels,
                ..Group::new(&g.name, g.fixtures.into_iter().map(FixtureId).collect())
            })
            .collect(),
        palettes: file
            .palettes
            .into_iter()
            .map(|p| Palette {
                name: p.name,
                colours: p.colours.into_iter().map(from_v1_colour).collect(),
            })
            .collect(),
        outputs: file
            .outputs
            .into_iter()
            .map(|o| {
                let route = match o.route {
                    v1::Route::ArtNet {
                        target,
                        port_address,
                    } => RouteSetting::ArtNet {
                        target,
                        port_address,
                    },
                    v1::Route::Sacn {
                        universe,
                        priority,
                        target,
                    } => RouteSetting::Sacn {
                        universe,
                        priority,
                        target,
                    },
                    v1::Route::ArtNetAuto { port_address } => {
                        RouteSetting::ArtNetAuto { port_address }
                    }
                    v1::Route::ArtNetMany {
                        targets,
                        port_address,
                    } => RouteSetting::ArtNetMany {
                        targets,
                        port_address,
                    },
                };
                (o.universe, route)
            })
            .collect(),
        levels: file.levels.into_iter().map(from_v1_value).collect(),
        fallback: file.fallback,
        master_timeout_s: file.master_timeout_s,
        show_tempo: file.show_tempo,
        session: file.session.unwrap_or_default(),
        effects: file.effects.unwrap_or_default(),
        channel_mix: file.channel_mix,
        masters: file.masters,
        mix_defaults: file.mix_defaults.unwrap_or_default(),
        channel_orders: file.channel_orders,
        buttons_save: file.buttons_save,
        layouts: file.layouts.into_iter().map(from_v1_layout).collect(),
        midi_links: file.midi_links,
        placements: file
            .placements
            .into_iter()
            .map(|p| Placement {
                fixture: FixtureId(p.fixture),
                x: p.x,
                y: p.y,
            })
            .collect(),
    })
}

/// Writes `project` as a project file of the current format version.
// @req FR-150, NFR-025
pub fn to_file(project: &Project) -> Result<Vec<u8>, ProjectError> {
    serde_json::to_vec_pretty(&to_v1(project)).map_err(|e| ProjectError::Io(e.to_string()))
}

/// Reads format 5 and 6 projects. Checks the size and format and refuses
/// unsupported versions and unknown
/// fields (ADR-0036).
// @req FR-153, FR-157, FR-158, FR-1075, NFR-011, NFR-025
pub fn from_file(bytes: &[u8]) -> Result<Project, ProjectError> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(ProjectError::TooLarge { bytes: bytes.len() });
    }
    let mut file: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| unreadable(e.to_string()))?;
    if file.get("format").and_then(serde_json::Value::as_str) != Some(FORMAT) {
        return Err(unreadable("this is not a dmx-studio project file"));
    }
    let version = file
        .get("version")
        .and_then(serde_json::Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .filter(|&v| v >= 1)
        .ok_or_else(|| unreadable("the project file has no valid format version"))?;
    if version > FORMAT_VERSION {
        return Err(ProjectError::NewerVersion {
            file: version,
            server: FORMAT_VERSION,
        });
    }
    // Older versions are refused, not converted (FR-1075).
    if version < FIRST_READABLE_VERSION {
        return Err(ProjectError::OlderVersion {
            file: version,
            server: FORMAT_VERSION,
        });
    }
    let load_messages = drop_removed(&mut file);
    group_to_targets(&mut file);
    let file: v1::File = serde_json::from_value(file).map_err(|e| unreadable(e.to_string()))?;
    let mut project = from_v1(file)?;
    // @req FR-1622: legacy layout conversion still runs when the engine opens it.
    for layout in &mut project.layouts {
        if version == 5 {
            for page in &mut layout.pages {
                page.columns = None;
                page.rows = None;
            }
        }
        if !crate::layouts::legacy_grid(layout) {
            crate::layouts::check(layout).map_err(|error| unreadable(error.0))?;
        }
    }
    project.load_messages.splice(0..0, load_messages);
    Ok(project)
}

/// Turns the instances that acted across one group into instances with
/// targets (ADR-0122): the group, then a further target for every group
/// channel an output was connected to, driven by that output alone. An
/// attribute stays connected on the fixtures of the group, and an output that
/// was not connected drives nothing.
// @req FR-967
fn group_to_targets(file: &mut serde_json::Value) {
    use serde_json::{Map, Value, json};
    let Some(effects) = file.get_mut("effects") else {
        return;
    };
    let outputs_of: HashMap<String, Vec<String>> = effects
        .get("definitions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|d| {
            let outputs = d.get("outputs")?.as_array()?;
            let names = outputs.iter().filter_map(|o| o.get("name")?.as_str());
            Some((
                d.get("name")?.as_str()?.to_string(),
                names.map(str::to_string).collect(),
            ))
        })
        .collect();
    let instances = effects.get_mut("instances").and_then(Value::as_array_mut);
    for instance in instances.into_iter().flatten() {
        let Some(instance) = instance.as_object_mut() else {
            continue;
        };
        let Some(group) = instance.remove("group") else {
            continue;
        };
        let old = match instance.remove("outputs") {
            Some(Value::Object(old)) => old,
            _ => Map::new(),
        };
        let channel_target =
            |channel: &Value| json!({ "type": "GroupChannel", "group": group, "channel": channel });
        let mut targets = vec![json!({ "type": "Group", "group": group })];
        for to in old.values() {
            if let Some(channel) = to.get("channel") {
                let target = channel_target(channel);
                if !targets.contains(&target) {
                    targets.push(target);
                }
            }
        }
        let definition = instance.get("definition").and_then(Value::as_str);
        let lanes = definition.and_then(|d| outputs_of.get(d));
        let mut channels = Map::new();
        for lane in lanes.into_iter().flatten() {
            let to = old
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(lane))
                .map(|(_, to)| to);
            let nothing = json!({ "channels": [] });
            let choices = match to {
                Some(to) if to.get("channel").is_some() => {
                    let target = channel_target(&to["channel"]);
                    vec![nothing, json!({ "for": target, "channels": [to] })]
                }
                Some(to) => {
                    let mut choices = Vec::new();
                    // Without a choice it drives the attribute of its name.
                    let same = to
                        .get("attribute")
                        .and_then(Value::as_str)
                        .is_some_and(|a| a.eq_ignore_ascii_case(lane));
                    if !same {
                        choices.push(json!({ "channels": [to] }));
                    }
                    // No further group channel is driven by it.
                    for target in &targets[1..] {
                        choices.push(json!({ "for": target, "channels": [] }));
                    }
                    choices
                }
                None => vec![nothing],
            };
            if !choices.is_empty() {
                channels.insert(lane.clone(), Value::Array(choices));
            }
        }
        instance.insert("targets".into(), Value::Array(targets));
        instance.insert("channels".into(), Value::Object(channels));
    }
}

/// Gives the function of files of before the effects its new name.
fn rename_stop_all(value: &mut serde_json::Value) {
    use serde_json::Value;
    match value {
        Value::String(text) if text == "StopAllAnimations" => *text = "StopAllEffects".into(),
        Value::Object(map) => {
            if map.get("type").and_then(Value::as_str) == Some("Function")
                && let Some(function) = map.get_mut("function")
            {
                rename_stop_all(function);
            } else {
                map.values_mut().for_each(rename_stop_all);
            }
        }
        Value::Array(list) => list.iter_mut().for_each(rename_stop_all),
        _ => {}
    }
}

/// Takes out of a project file what this version no longer has (device
/// chains, expression devices, animations and their links, which effects
/// replace), so that the rest still loads, and says what was left out, one
/// line per kind (FR-225, Q-500).
// @req FR-225
fn drop_removed(file: &mut serde_json::Value) -> Vec<String> {
    use serde_json::Value;
    fn take(value: &mut Value, key: &str) -> Vec<Value> {
        match value.as_object_mut().and_then(|o| o.remove(key)) {
            Some(Value::Array(list)) => list,
            Some(Value::Object(map)) => map.into_iter().map(|(_, v)| v).collect(),
            _ => Vec::new(),
        }
    }
    fn list_mut<'a>(value: &'a mut Value, key: &str) -> &'a mut [Value] {
        match value.get_mut(key) {
            Some(Value::Array(list)) => list,
            _ => &mut [],
        }
    }
    fn kind(value: &Value) -> Option<&str> {
        value.get("type").and_then(Value::as_str)
    }
    let removed_link = |link: &Value| matches!(kind(link), Some("Animation" | "Macro"));

    let (mut animations, mut scripts, mut chains, mut presets, mut devices, mut links) =
        (0, 0, 0, 0, 0, 0);
    for scene in list_mut(file, "scenes") {
        animations += take(scene, "animations").len();
        if let Some(clips) = scene.get_mut("clips").and_then(Value::as_object_mut) {
            clips.retain(|_, cell| {
                if kind(cell) != Some("Clip") {
                    return true;
                }
                animations += take(cell, "animations").len();
                scripts += usize::from(cell.get("script").is_some_and(|s| !s.is_null()));
                false
            });
        }
    }
    if let Some(session) = file.get_mut("session") {
        let columns = take(session, "chains");
        let saved = take(session, "presets");
        chains += columns.len();
        presets += saved.len();
        devices += columns
            .iter()
            .chain(saved.iter().filter_map(|p| p.get("chain")))
            .filter_map(|c| c.get("devices").and_then(Value::as_array))
            .flatten()
            .filter(|d| d.get("kind").and_then(kind) == Some("Expression"))
            .count();
    }
    for layout in list_mut(file, "layouts") {
        for page in list_mut(layout, "pages") {
            for control in list_mut(page, "controls") {
                let Some(control) = control.as_object_mut() else {
                    continue;
                };
                if control.get("link").is_some_and(removed_link) {
                    control.remove("link");
                    links += 1;
                }
                if let Some(Value::Array(targets)) = control.get_mut("targets") {
                    let before = targets.len();
                    targets.retain(|t| !removed_link(t));
                    links += before - targets.len();
                }
            }
        }
    }
    // "Stop all animations" is now "Stop all effects" (FR-991).
    rename_stop_all(file);
    if let Some(Value::Array(midi)) = file.get_mut("midi_links") {
        let before = midi.len();
        midi.retain(|m| !m.get("link").is_some_and(removed_link));
        links += before - midi.len();
    }
    [
        (animations, "animation(s)"),
        (chains, "device chain(s)"),
        (presets, "saved device chain(s)"),
        (devices, "expression device(s)"),
        (scripts, "clip script(s)"),
        (links, "control or MIDI link(s) to animations or macros"),
    ]
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, what)| format!("Left out {count} {what}: effects take their place."))
    .collect()
}

/// The name under which a project is kept as a file: the project name with
/// every character that could leave the folder or upset a file system
/// replaced, so that it is always a plain file name (NFR-026).
// @req NFR-026
pub fn file_name(project_name: &str) -> String {
    let replaced: String = project_name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let mut stem = replaced
        .trim_matches(|c: char| c == '.' || c.is_whitespace())
        .to_string();
    if stem.is_empty() {
        stem = "project".into();
    }
    let upper = stem.to_ascii_uppercase();
    let device = upper.len() == 4
        && (upper.starts_with("COM") || upper.starts_with("LPT"))
        && upper.as_bytes()[3].is_ascii_digit();
    if ["CON", "PRN", "AUX", "NUL"].contains(&upper.as_str()) || device {
        stem.insert(0, '_');
    }
    format!("{stem}{FILE_SUFFIX}")
}

/// A file in the project folder.
#[derive(Clone, Debug, PartialEq)]
pub struct FileEntry {
    pub file_name: String,
    pub modified: SystemTime,
}

/// The folder where project files are dropped and uploads are kept.
#[derive(Clone, Debug)]
pub struct Folder {
    root: PathBuf,
}

impl Folder {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The project files in the folder at this moment, by name; a missing
    /// folder holds none.
    // @req FR-152
    pub fn list(&self) -> io::Result<Vec<FileEntry>> {
        let entries = match std::fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut files = Vec::new();
        for entry in entries {
            let entry = entry?;
            let Ok(file_name) = entry.file_name().into_string() else {
                continue;
            };
            let metadata = entry.metadata()?;
            if metadata.is_file() && file_name.ends_with(FILE_SUFFIX) {
                files.push(FileEntry {
                    file_name,
                    modified: metadata.modified()?,
                });
            }
        }
        files.sort_by(|a, b| a.file_name.cmp(&b.file_name));
        Ok(files)
    }

    /// Checks an uploaded project file and stores it under a name built from
    /// its project name, inside the folder.
    // @req FR-151, NFR-026
    pub fn store_upload(&self, bytes: &[u8]) -> Result<FileEntry, ProjectError> {
        let project = from_file(bytes)?;
        std::fs::create_dir_all(&self.root)?;
        let file_name = file_name(&project.name);
        let path = self.root.join(&file_name);
        std::fs::write(&path, bytes)?;
        Ok(FileEntry {
            modified: std::fs::metadata(&path)?.modified()?,
            file_name,
        })
    }

    /// Reads the project file `file_name` of the folder.
    // @req FR-153, FR-158
    pub fn read(&self, file_name: &str) -> Result<Project, ProjectError> {
        let plain = Path::new(file_name)
            .file_name()
            .is_some_and(|n| n == file_name);
        if !plain || file_name.contains(['/', '\\']) {
            return Err(ProjectError::Unknown {
                name: file_name.to_string(),
            });
        }
        let path = self.root.join(file_name);
        let bytes = match std::fs::metadata(&path) {
            Ok(m) if m.len() > MAX_FILE_BYTES as u64 => {
                return Err(ProjectError::TooLarge {
                    bytes: usize::try_from(m.len()).unwrap_or(usize::MAX),
                });
            }
            Ok(_) => std::fs::read(&path)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(ProjectError::Unknown {
                    name: file_name.to_string(),
                });
            }
            Err(error) => return Err(error.into()),
        };
        from_file(&bytes).map_err(|e| e.in_file(file_name))
    }
}

/// Which of two copies of a project was changed last (FR-163).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Newer {
    Stored,
    File,
    Same,
}

/// One line of the project list.
#[derive(Clone, Debug, PartialEq)]
pub struct ListEntry {
    pub name: String,
    /// When the project of the server was changed last, if there is one.
    pub stored: Option<SystemTime>,
    /// The project file of the same name in the folder, if there is one.
    pub file: Option<String>,
    /// Set when both exist.
    pub newer: Option<Newer>,
}

/// The project list: the projects of the server and the files of the folder,
/// by name; a file belongs to the project whose name it is built from.
// @req FR-152, FR-163
pub fn listing(stored: &[(String, SystemTime)], files: &[FileEntry]) -> Vec<ListEntry> {
    let keys: BTreeSet<String> = stored
        .iter()
        .map(|(name, _)| file_name(name))
        .chain(files.iter().map(|f| f.file_name.clone()))
        .collect();
    let mut list: Vec<ListEntry> = keys
        .into_iter()
        .map(|key| {
            let project = stored.iter().find(|(name, _)| file_name(name) == key);
            let file = files.iter().find(|f| f.file_name == key);
            let name = project.map_or_else(
                || key.trim_end_matches(FILE_SUFFIX).to_string(),
                |(name, _)| name.clone(),
            );
            let newer = match (project, file) {
                (Some((_, changed)), Some(file)) => Some(match changed.cmp(&file.modified) {
                    std::cmp::Ordering::Greater => Newer::Stored,
                    std::cmp::Ordering::Less => Newer::File,
                    std::cmp::Ordering::Equal => Newer::Same,
                }),
                _ => None,
            };
            ListEntry {
                name,
                stored: project.map(|(_, changed)| *changed),
                file: file.map(|f| f.file_name.clone()),
                newer,
            }
        })
        .collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}

/// One line of the project list, as devices show it.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct ProjectRow {
    pub name: String,
    /// Whether the server keeps a project of this name.
    pub stored: bool,
    /// The project file of the same name in the folder.
    pub file: Option<String>,
    /// Set when both exist.
    pub newer: Option<Newer>,
}

impl From<ListEntry> for ProjectRow {
    fn from(entry: ListEntry) -> Self {
        ProjectRow {
            name: entry.name,
            stored: entry.stored.is_some(),
            file: entry.file,
            newer: entry.newer,
        }
    }
}
