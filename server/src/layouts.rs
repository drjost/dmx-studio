//! Control pages: layouts of pages with controls on individual grids (ADR-0188).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::engine::{
    Attribute, EngineError, FixtureId, FlashTarget, PaletteChange, PaletteColour, ResponseCurve,
};

/// Default columns on the wide layout.
pub const COLUMNS: u8 = 8;

/// Default rows on the wide layout.
pub const ROWS: u8 = 6;

/// What a control looks like and how it is operated (FR-391).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum ControlKind {
    Button,
    Fader,
    ColourPicker,
    /// The XY pad (FR-403).
    PositionPad,
    Knob,
    Crossfader,
    GoboWheel,
    /// Shows its text only and operates nothing (FR-396).
    Label,
    ColourMixer,
    Positions,
    /// The colours of a palette or its own colours as buttons (FR-954).
    ColourRow,
    /// Fixed channel values as coloured buttons (FR-1160).
    ColourGrid,
    /// A display of one tile per fixture of a group (FR-906, FR-909).
    FixtureColours,
    /// A display of those tiles placed by stage position (FR-911).
    FixturePlan,
    /// A display of read-only level bars (FR-912).
    LevelMeter,
    /// A display of tempo, scene, running effects and masters (FR-913).
    Status,
    /// One recall button for each scene, or for chosen ones (FR-1138).
    SceneList,
}

impl ControlKind {
    /// Whether the control only shows values and sets nothing (FR-907).
    // @req FR-907
    pub fn is_display(self) -> bool {
        matches!(
            self,
            Self::FixtureColours | Self::FixturePlan | Self::LevelMeter | Self::Status
        )
    }
}

/// Which values a display shows (FR-901).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum ValueShown {
    /// After the mix and the masters.
    #[default]
    Output,
    /// After the mix and before the masters.
    BeforeMasters,
}

/// How the tiles of a display are laid out (FR-908).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum DisplayLayout {
    #[default]
    Row,
    /// Rows of 6 tiles.
    Grid,
}

/// What one bar of a level meter shows (FR-912).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "type")]
#[ts(export)]
pub enum MeterSource {
    /// One DMX channel, universe from 1, channel 1 to 512.
    Channel { universe: u16, channel: u16 },
    /// A group channel of a group.
    GroupChannel { group: String, channel: String },
    /// An output of an effect instance.
    Output { instance: String, output: String },
}

fn yes() -> bool {
    true
}

/// The source and options of a display (FR-908, FR-915).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Display {
    /// The group of a Fixture colours or Fixture plan display.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub group: Option<String>,
    /// The bars of a level meter.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<MeterSource>>")]
    pub meters: Vec<MeterSource>,
    #[serde(default)]
    #[ts(optional, as = "Option<ValueShown>")]
    pub shown: ValueShown,
    #[serde(default)]
    #[ts(optional, as = "Option<DisplayLayout>")]
    pub layout: DisplayLayout,
    #[serde(default = "yes")]
    #[ts(optional, as = "Option<bool>")]
    pub intensity_bar: bool,
    #[serde(default = "yes")]
    #[ts(optional, as = "Option<bool>")]
    pub tap_values: bool,
    #[serde(default)]
    #[ts(optional, as = "Option<bool>")]
    pub names: bool,
}

impl Default for Display {
    fn default() -> Self {
        Self {
            group: None,
            meters: Vec::new(),
            shown: ValueShown::default(),
            layout: DisplayLayout::default(),
            intensity_bar: true,
            tap_values: true,
            names: false,
        }
    }
}

/// How a control acts on all of its targets (FR-393, FR-399, FR-401).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Behaviour {
    Go,
    Toggle,
    Flash,
    Level,
    Attribute,
    Speed,
    Size,
    /// A fader that is a remote of one group channel or DMX channel (FR-721).
    ChannelValue,
    /// A button that makes its palette the master palette (FR-950).
    Palette,
}

/// The six colours a control can be given (FR-396).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum ControlColour {
    Amber,
    Blue,
    Teal,
    Pink,
    Purple,
    Grey,
}

/// The colour channels a colour mixer shows (FR-407).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum MixerMode {
    Rgb,
    Rgbw,
    Rgba,
    Rgbaw,
    RgbawUv,
}

/// A function a control can run (FR-390).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Function {
    /// Recalls the scene after the current one in the order of the scenes.
    NextScene,
    /// Returns every channel set by hand to the value the fixtures give it.
    ReleaseAllChannels,
    /// Stops every running effect instance (FR-991). Files of before the
    /// effects call it "Stop all animations".
    StopAllEffects,
    /// Shows the next or previous page on the device that reads the MIDI
    /// controller, in a circle (FR-1272).
    // @req FR-1272
    NextPage,
    PreviousPage,
    /// Saves into or recalls the state slot (FR-1412).
    // @req FR-1412, FR-1421
    SaveState,
    RecallState,
    /// Makes no scene current (FR-1421).
    NoScene,
}

/// Pan and tilt of one fixture in percent, stored in a position preset.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct StoredPosition {
    pub fixture: FixtureId,
    pub pan: f32,
    pub tilt: f32,
}

/// A named position per fixture of a positions control (FR-408, FR-409).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PositionPreset {
    pub name: String,
    pub positions: Vec<StoredPosition>,
}

/// One colour of a colour grid: the fixed values it sends to the channels
/// of the same names, each 0 to 255 (FR-1161).
// @req FR-1160, FR-1167
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GridColour {
    pub name: String,
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub amber: u8,
    pub white: u8,
    pub uv: u8,
}

/// What a control operates (FR-040, FR-390, FR-410).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type")]
#[ts(export)]
pub enum Link {
    Scene {
        name: String,
    },
    /// The attribute of the current fixtures of the group `group`, or of the
    /// selected fixtures without a group.
    Attribute {
        attribute: Attribute,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        group: Option<String>,
    },
    /// The colour names as buttons, in the colours of the master palette,
    /// for the current fixtures of the group `group`, or for the selected
    /// fixtures without a group (FR-951). `palette` is read by older clients
    /// only.
    Palette {
        palette: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        group: Option<String>,
    },
    /// Makes `palette` the master palette with this Cut or Fade (FR-950).
    MasterPalette {
        palette: String,
        change: PaletteChange,
    },
    /// Starts and stops the effect instance `name` (FR-818).
    Effect {
        name: String,
    },
    Blackout,
    Freeze,
    /// A button that flashes its target while it is held.
    Flash {
        target: FlashTarget,
    },
    /// The crossfader of this number; controls with the same number drive
    /// the same crossfader (ADR-0049).
    Crossfader {
        number: u32,
    },
    /// Launches the clip of `scene` in the Session column `column` (FR-458).
    Clip {
        column: String,
        scene: String,
    },
    /// Launches the row of `scene` on the Session page (FR-458).
    Row {
        scene: String,
    },
    /// Stops the Session column `column` (FR-458).
    StopColumn {
        column: String,
    },
    /// The current fixtures of a group (FR-410).
    Group {
        name: String,
    },
    /// One fixture (FR-410).
    Fixture {
        fixture: FixtureId,
    },
    /// A group channel of a group (FR-410, ADR-0060).
    GroupChannel {
        group: String,
        channel: String,
    },
    /// One DMX channel, universe from 1, channel 1 to 512 (FR-410).
    Channel {
        universe: u16,
        channel: u16,
    },
    /// A function (FR-390).
    Function {
        function: Function,
    },
    /// A MIDI button runs the press and release lists of this Live button
    /// (FR-1069, Q-564).
    Button {
        layout: String,
        control: String,
    },
}

/// What a Blackout or Freeze action does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Switching {
    On,
    Off,
    Toggle,
}

/// One action of the press or release list of a button (FR-1050, FR-1051,
/// ADR-0125). Levels are percent. The `Flash…` actions hold while the button
/// is held, or while a Latch button is on (FR-1052, FR-1053).
// @req FR-1050, FR-1051, FR-1054
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type")]
#[ts(export)]
pub enum Action {
    RecallScene {
        name: String,
    },
    /// The scene that was current before the last recall (FR-1063).
    PreviousScene,
    /// The Default scene of the show (FR-1064).
    DefaultScene,
    /// Save of the current scene, where the show allows it (FR-1065).
    SaveScene,
    /// Saves into or recalls the state slot (FR-1411).
    // @req FR-1411, FR-1509
    SaveState,
    RecallState,
    /// Makes no scene current (FR-1509).
    NoScene,
    FlashScene {
        name: String,
    },
    StartEffect {
        name: String,
    },
    StopEffect {
        name: String,
    },
    ToggleEffect {
        name: String,
    },
    FlashEffect {
        name: String,
    },
    /// Runs the instance from its first step (FR-1057).
    RestartEffect {
        name: String,
    },
    /// Speed of an instance, 0 to 200 % (FR-1058).
    EffectSpeed {
        name: String,
        level: f32,
    },
    /// Size of an instance, 0 to 100 % (FR-1058).
    EffectSize {
        name: String,
        level: f32,
    },
    FlashGroup {
        group: String,
    },
    FlashFixture {
        fixture: FixtureId,
    },
    FlashFixtures {
        fixtures: Vec<FixtureId>,
    },
    /// One DMX channel at a level while held (FR-421, FR-1056).
    FlashChannel {
        universe: u16,
        channel: u16,
        level: f32,
    },
    /// The Switch inputs that this button feeds (FR-846).
    FlashSwitch,
    /// The channel value of a group channel or DMX channel (FR-1055): the
    /// target is a `GroupChannel` or a `Channel` link.
    SetChannel {
        target: Link,
        level: f32,
    },
    MasterPalette {
        palette: String,
        change: PaletteChange,
    },
    NextPalette,
    PreviousPalette,
    Blackout {
        mode: Switching,
    },
    Freeze {
        mode: Switching,
    },
    LaunchClip {
        column: String,
        scene: String,
    },
    LaunchRow {
        scene: String,
    },
    StopColumn {
        column: String,
    },
    Function {
        function: Function,
    },
    /// The grand master (FR-1066).
    GrandMaster {
        level: f32,
    },
    /// The show tempo (FR-1059).
    TapTempo,
    DoubleTempo,
    HalveTempo,
    SetTempo {
        bpm: f32,
    },
    /// Overrides the fade time of later scene recalls; without seconds it is
    /// off (FR-1060).
    FadeTime {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        seconds: Option<f32>,
    },
    NextRecallInstantly,
    /// Shows the next or previous page of the layout on the device that
    /// pressed, in a circle (FR-1271).
    // @req FR-1271
    NextPage,
    PreviousPage,
    /// Shows a page on the device that pressed; without a page the Session
    /// page (FR-1062).
    GoToPage {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        page: Option<String>,
    },
}

impl Action {
    /// Whether the action lasts only while the button is held (FR-1052).
    pub fn is_flash(&self) -> bool {
        matches!(
            self,
            Self::FlashScene { .. }
                | Self::FlashEffect { .. }
                | Self::FlashGroup { .. }
                | Self::FlashFixture { .. }
                | Self::FlashFixtures { .. }
                | Self::FlashChannel { .. }
                | Self::FlashSwitch
        )
    }
}

/// A name in an action that a rename has to follow (FR-1074).
pub enum Named<'a> {
    Scene(&'a mut String),
    Effect(&'a mut String),
    Group(&'a mut String),
    /// A group channel of `group`.
    Channel {
        group: &'a str,
        channel: &'a mut String,
    },
    Palette(&'a mut String),
    Column(&'a mut String),
}

impl Action {
    /// Hands every name of this action to `f`.
    // @req FR-1074
    pub fn names(&mut self, f: &mut dyn FnMut(Named<'_>)) {
        match self {
            Self::RecallScene { name } | Self::FlashScene { name } => f(Named::Scene(name)),
            Self::StartEffect { name }
            | Self::StopEffect { name }
            | Self::ToggleEffect { name }
            | Self::FlashEffect { name }
            | Self::RestartEffect { name }
            | Self::EffectSpeed { name, .. }
            | Self::EffectSize { name, .. } => f(Named::Effect(name)),
            Self::FlashGroup { group } => f(Named::Group(group)),
            Self::SetChannel {
                target: Link::GroupChannel { group, channel },
                ..
            } => {
                f(Named::Channel { group, channel });
                f(Named::Group(group));
            }
            Self::MasterPalette { palette, .. } => f(Named::Palette(palette)),
            Self::LaunchClip { column, scene } => {
                f(Named::Column(column));
                f(Named::Scene(scene));
            }
            Self::LaunchRow { scene } => f(Named::Scene(scene)),
            Self::StopColumn { column } => f(Named::Column(column)),
            _ => {}
        }
    }
}

/// What the knob stripe of a fader shows instead of the automatic colour
/// (FR-904, FR-905); a control without one is Automatic.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type")]
#[ts(export)]
pub enum Indicator {
    /// No stripe, "None" in the properties (FR-905).
    Off,
    /// The light of the first fixture the fader reaches (FR-1468).
    FirstFixture,
    /// The colour of a group with the group channel Colour (FR-725).
    GroupColour {
        group: String,
    },
    Fixture {
        fixture: FixtureId,
    },
    /// A fixture channel, universe from 1, channel 1 to 512.
    Channel {
        universe: u16,
        channel: u16,
    },
    GroupChannel {
        group: String,
        channel: String,
    },
    /// An output of an effect instance.
    Output {
        instance: String,
        output: String,
    },
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

/// How a fader or knob shapes its value for all of its targets (FR-416 to
/// FR-419, ADR-0074). Applied in the order curve, invert, range, fan.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Shaping {
    /// Output at the bottom of the travel in percent.
    pub low: f32,
    /// Output at the top of the travel in percent.
    pub high: f32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub invert: bool,
    #[serde(default)]
    pub curve: ResponseCurve,
    /// Strength of the curve in percent.
    #[serde(default)]
    pub strength: f32,
    /// Fan across the fixtures from -100 to 100 percent.
    #[serde(default)]
    pub fan: f32,
}

/// The send amount of one target of a control (FR-424, ADR-0074); `target`
/// is the key of the target in the target picker.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TargetSend {
    pub target: String,
    /// Percent from 0 to 100.
    pub amount: f32,
}

/// One output of an XY pad, a colour mixer or a colour picker (FR-1239,
/// FR-1245).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS, PartialOrd, Ord)]
#[ts(export)]
pub enum RowOutput {
    X,
    Y,
    Red,
    Green,
    Blue,
    White,
    Amber,
    Uv,
}

impl RowOutput {
    /// The attribute a new row of this output feeds (FR-1240).
    // @req FR-1240
    pub fn usual(self) -> Attribute {
        match self {
            Self::X => Attribute::Pan,
            Self::Y => Attribute::Tilt,
            Self::Red => Attribute::Red,
            Self::Green => Attribute::Green,
            Self::Blue => Attribute::Blue,
            Self::White => Attribute::White,
            Self::Amber => Attribute::Amber,
            Self::Uv => Attribute::UV,
        }
    }
}

/// The value of one output of an XY pad or colour control, in percent.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OutputValue {
    pub output: RowOutput,
    pub level: f32,
}

/// What a control drives on the target of a row (FR-1220, ADR-0136).
// @req FR-1220
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "to")]
#[ts(export)]
pub enum RowDrive {
    Attribute {
        attribute: Attribute,
    },
    /// One output of an XY pad or colour control (FR-1239).
    Output {
        output: RowOutput,
        attribute: Attribute,
    },
    /// The value of a DMX channel or group channel (FR-1230).
    Value,
    /// The value shared by all faders of the channel (FR-721).
    ChannelValue,
    /// Speed of an effect instance, 0 to 200 % over the travel (FR-1231).
    Speed,
    Size,
    /// An input of an effect instance (FR-1232).
    Input {
        name: String,
    },
    /// One output of an XY pad or colour mixer to an input of an effect
    /// instance (FR-1522).
    Feed {
        output: RowOutput,
        name: String,
    },
}

/// One link row of a control: a target, what the control drives on it and the
/// send amount in percent (FR-1220, FR-1227).
// @req FR-1220, FR-1227
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LinkRow {
    pub target: Link,
    pub drive: RowDrive,
    #[serde(default = "full", skip_serializing_if = "is_full")]
    #[ts(optional, as = "Option<f32>")]
    pub send: f32,
}

fn full() -> f32 {
    100.0
}

fn is_full(send: &f32) -> bool {
    *send >= 100.0
}

impl LinkRow {
    pub fn new(target: Link, drive: RowDrive) -> Self {
        Self {
            target,
            drive,
            send: full(),
        }
    }

    /// Whether both rows drive the same thing of the same target, which a
    /// control keeps only once (FR-1224).
    // @req FR-1224
    pub fn same_drive(&self, other: &Self) -> bool {
        self.target == other.target
            && match (&self.drive, &other.drive) {
                (
                    RowDrive::Attribute { attribute: a } | RowDrive::Output { attribute: a, .. },
                    RowDrive::Attribute { attribute: b } | RowDrive::Output { attribute: b, .. },
                ) => a == b,
                // An input has one source, whichever output feeds it.
                (RowDrive::Feed { name: a, .. }, RowDrive::Feed { name: b, .. }) => a == b,
                (RowDrive::Value | RowDrive::ChannelValue, RowDrive::Value)
                | (RowDrive::Value | RowDrive::ChannelValue, RowDrive::ChannelValue) => true,
                (a, b) => a == b,
            }
    }

    /// The row as messages name it, such as "Front · Red".
    pub fn title(&self) -> String {
        let target = match &self.target {
            Link::Group { name } | Link::Effect { name } => name.clone(),
            Link::Fixture { fixture } => format!("Fixture {}", fixture.0),
            Link::GroupChannel { group, channel } => format!("{group} / {channel}"),
            Link::Channel { universe, channel } => format!("DMX {universe}.{channel}"),
            _ => "Target".into(),
        };
        let drive = match &self.drive {
            RowDrive::Attribute { attribute } | RowDrive::Output { attribute, .. } => {
                attribute.to_string()
            }
            RowDrive::Value => "Value".into(),
            RowDrive::ChannelValue => "Channel value".into(),
            RowDrive::Speed => "Speed".into(),
            RowDrive::Size => "Size".into(),
            RowDrive::Input { name } | RowDrive::Feed { name, .. } => name.clone(),
        };
        format!("{target} · {drive}")
    }
}

/// A control on a page; `x` and `y` count cells from 1. `name` identifies
/// the control in its layout; `label` is what it shows (FR-396).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Control {
    pub name: String,
    pub kind: ControlKind,
    pub x: u8,
    pub y: u8,
    pub w: u8,
    pub h: u8,
    /// The one target of a control of ADR-0022; moved into `targets` when
    /// the layout is loaded (FR-544).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub link: Option<Link>,
    /// What a button, positions control or colour picker operates (FR-393).
    /// On a fader, knob, XY pad or colour mixer this is the short form of
    /// `rows`, which `convert` turns into rows.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<Link>>")]
    pub targets: Vec<Link>,
    /// The actions of a button on press (FR-1050). A button with actions
    /// has no behaviour and keeps in `targets` only those that did nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<Action>>")]
    pub press: Vec<Action>,
    /// The actions of a button on release, or on the next press of a Latch
    /// button (FR-1051, FR-1053).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<Action>>")]
    pub release: Vec<Action>,
    /// Whether the button stays on until the next press (FR-1053).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub latch: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub colour: Option<ControlColour>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub behaviour: Option<Behaviour>,
    /// The attribute of a fader or knob with the behaviour Attribute.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub attribute: Option<Attribute>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub mixer: Option<MixerMode>,
    /// The own colours of a colour row; without them it shows its palette.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub colours: Option<Vec<PaletteColour>>,
    /// The colours of a colour grid; without them it has the default ones.
    // @req FR-1167
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub grid: Option<Vec<GridColour>>,
    /// The intensity in percent a press on a colour grid also sends (FR-1165).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub grid_intensity: Option<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<PositionPreset>>")]
    pub presets: Vec<PositionPreset>,
    /// The move time of a positions control in milliseconds.
    #[serde(default, skip_serializing_if = "is_zero")]
    #[ts(optional, as = "Option<u32>")]
    pub move_ms: u32,
    /// Range, invert, curve and fan of a fader or knob (FR-416 to FR-419).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub shape: Option<Shaping>,
    /// The send amounts of the targets; a target without one sends 100 %.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<TargetSend>>")]
    pub sends: Vec<TargetSend>,
    /// The link rows of a fader, knob, XY pad, colour mixer or colour picker,
    /// in the order they were added (FR-1220).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<LinkRow>>")]
    pub rows: Vec<LinkRow>,
    /// Whether the control is left out of the mix or its presses are ignored;
    /// every placement of a control has the same mute (FR-1285, FR-1466).
    // @req FR-1285, FR-1466
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub muted: bool,
    /// One placement of a control: the linked controls with the same name,
    /// in this or another layout, are the same control (FR-717, FR-718).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub linked: bool,
    /// The source and options of a display (FR-915); absent for every other
    /// control and for a display that keeps the defaults.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub display: Option<Display>,
    /// What the knob stripe of a fader shows (FR-904, FR-905).
    // @req FR-915
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub indicator: Option<Indicator>,
    /// The scenes a scene list shows, in their order; without them every
    /// scene of the show (FR-1138).
    // @req FR-1138
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<String>>")]
    pub scenes: Vec<String>,
    /// The description under the title, on every kind but a label
    /// (FR-1437); without one the client shows its default.
    // @req FR-1465, FR-1464: the example project sets these fields.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub caption: Option<String>,
    /// The colour of a button, a control colour name or "#RRGGBB"
    /// (FR-1452); it takes the place of `colour`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub fill: Option<String>,
    /// The colour of a button while it is on; absent is Automatic (FR-1456).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub on_fill: Option<String>,
    /// The symbol of a button (FR-1457).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub symbol: Option<ButtonSymbol>,
    /// The symbol while the button is on; absent is Same as off (FR-1456).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub on_symbol: Option<ButtonSymbol>,
    /// The number of the number badge, 1 to 99 (FR-1457).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub badge: Option<u8>,
}

impl Control {
    /// Takes away everything with which a display could set a value.
    // @req FR-907
    fn silence_display(&mut self) {
        if !self.kind.is_display() {
            return;
        }
        self.link = None;
        self.targets.clear();
        self.press.clear();
        self.release.clear();
        self.latch = false;
        self.behaviour = None;
        self.attribute = None;
        self.mixer = None;
        self.colours = None;
        self.grid = None;
        self.grid_intensity = None;
        self.presets.clear();
        self.move_ms = 0;
        self.shape = None;
        self.sends.clear();
        self.rows.clear();
        self.fill = None;
        self.on_fill = None;
        self.symbol = None;
        self.on_symbol = None;
        self.badge = None;
        self.muted = false;
    }

    /// Whether the control takes the mute of FR-1466: a button, a scene list
    /// or a colour row, which are no source of the mix (FR-1590).
    // @req FR-1466
    pub fn can_mute(&self) -> bool {
        matches!(
            self.kind,
            ControlKind::Button | ControlKind::SceneList | ControlKind::ColourRow
        )
    }

    /// Whether the control says on rows what it drives (FR-1220, FR-1239).
    pub fn has_rows(&self) -> bool {
        matches!(
            self.kind,
            ControlKind::Fader
                | ControlKind::Knob
                | ControlKind::PositionPad
                | ControlKind::ColourMixer
        )
    }

    /// Whether the control is a fader or knob.
    pub fn is_level(&self) -> bool {
        matches!(self.kind, ControlKind::Fader | ControlKind::Knob)
    }

    /// The outputs for which a new target gets a row, in order.
    // @req FR-1240
    pub fn outputs(&self) -> Vec<RowOutput> {
        use RowOutput::{Amber, Blue, Green, Red, Uv, White, X, Y};
        match self.kind {
            ControlKind::PositionPad => vec![X, Y],
            ControlKind::ColourMixer => match self.mixer.unwrap_or(MixerMode::Rgb) {
                MixerMode::Rgb => vec![Red, Green, Blue],
                MixerMode::Rgbw => vec![Red, Green, Blue, White],
                MixerMode::Rgba => vec![Red, Green, Blue, Amber],
                MixerMode::Rgbaw => vec![Red, Green, Blue, White, Amber],
                MixerMode::RgbawUv => vec![Red, Green, Blue, White, Amber, Uv],
            },
            // The parts beside the colour wheel (FR-1245).
            ControlKind::ColourPicker => match self.mixer.unwrap_or(MixerMode::Rgb) {
                MixerMode::Rgb => Vec::new(),
                MixerMode::Rgbw => vec![White],
                MixerMode::Rgba => vec![Amber],
                MixerMode::Rgbaw => vec![White, Amber],
                MixerMode::RgbawUv => vec![White, Amber, Uv],
            },
            _ => Vec::new(),
        }
    }

    /// The rows a newly added `target` gets (FR-1221, FR-1230, FR-1231,
    /// FR-1240); none for a target that stands in `targets`.
    // @req FR-1221, FR-1230, FR-1231, FR-1240, FR-1587
    pub fn first_rows(&self, target: &Link) -> Vec<LinkRow> {
        let row = |drive| LinkRow::new(target.clone(), drive);
        match target {
            Link::Group { .. } | Link::Fixture { .. } if self.is_level() => {
                vec![row(RowDrive::Attribute {
                    attribute: Attribute::Intensity,
                })]
            }
            Link::Group { .. } | Link::Fixture { .. } => self
                .outputs()
                .into_iter()
                .map(|output| {
                    row(RowDrive::Output {
                        output,
                        attribute: output.usual(),
                    })
                })
                .collect(),
            Link::GroupChannel { .. } | Link::Channel { .. } if self.is_level() => {
                vec![row(RowDrive::Value)]
            }
            Link::Effect { .. } if self.is_level() => vec![row(RowDrive::Speed)],
            _ => Vec::new(),
        }
    }

    /// Turns the short form, targets with one behaviour, attribute and send
    /// amounts, into rows; targets that no row can name stay. Channel value
    /// stays only on the single row of a fader (FR-1230, Q-633).
    // @req FR-1220, FR-1230
    fn write_rows(&mut self) {
        // A part that is switched off loses its rows (FR-1245), as does a
        // target that left a colour picker.
        // @req FR-1239, FR-1245
        if matches!(
            self.kind,
            ControlKind::ColourMixer | ControlKind::ColourPicker
        ) {
            let parts = self.outputs();
            let picker = self.kind == ControlKind::ColourPicker;
            let targets = &self.targets;
            self.rows.retain(|r| {
                matches!(
                    r.drive,
                    RowDrive::Output { output, .. } | RowDrive::Feed { output, .. }
                        if parts.contains(&output)
                ) && (!picker || targets.contains(&r.target))
            });
        }
        if !self.has_rows() {
            return;
        }
        let single = self.targets.len() == 1 && self.rows.is_empty();
        let mut kept = Vec::new();
        let mut made = false;
        for target in std::mem::take(&mut self.targets) {
            let (target, mut rows) = match target {
                Link::Attribute {
                    attribute,
                    group: Some(name),
                } if self.is_level() => {
                    let target = Link::Group { name };
                    let row = LinkRow::new(target.clone(), RowDrive::Attribute { attribute });
                    (target, vec![row])
                }
                target => {
                    let rows = self.first_rows(&target);
                    (target, rows)
                }
            };
            if rows.is_empty() {
                kept.push(target);
                continue;
            }
            made = true;
            let send = self.send_key(&target).and_then(|key| {
                self.sends
                    .iter()
                    .find(|s| s.target == key)
                    .map(|s| s.amount)
            });
            for row in &mut rows {
                row.send = send.unwrap_or(100.0);
                match (&mut row.drive, self.behaviour) {
                    (RowDrive::Attribute { attribute }, _) => {
                        *attribute = self.attribute.unwrap_or(*attribute);
                    }
                    (RowDrive::Speed, Some(Behaviour::Size)) => row.drive = RowDrive::Size,
                    (RowDrive::Value, Some(Behaviour::ChannelValue)) if single => {
                        row.drive = RowDrive::ChannelValue;
                    }
                    _ => {}
                }
            }
            for row in rows {
                if !self.rows.iter().any(|r| r.same_drive(&row)) {
                    self.rows.push(row);
                }
            }
        }
        self.targets = kept;
        if made {
            self.behaviour = None;
            self.attribute = None;
            self.sends.clear();
        }
        self.settle_channel_value();
    }

    /// A Channel value row that is not the only row of a fader becomes Value
    /// (Q-633).
    // @req FR-1230
    pub fn settle_channel_value(&mut self) {
        if self.kind == ControlKind::Fader && self.rows.len() == 1 {
            return;
        }
        for row in &mut self.rows {
            if row.drive == RowDrive::ChannelValue {
                row.drive = RowDrive::Value;
            }
        }
    }

    /// The key of a target in `sends`.
    fn send_key(&self, target: &Link) -> Option<String> {
        match target {
            Link::Group { name } => Some(format!("group:{name}")),
            Link::Fixture { fixture } => Some(format!("fixture:{}", fixture.0)),
            Link::GroupChannel { group, channel } => {
                Some(format!("groupchannel:{group}/{channel}"))
            }
            Link::Channel { universe, channel } => Some(format!("channel:{universe}.{channel}")),
            _ => None,
        }
    }

    /// Whether the control is a button written as action lists (FR-1050).
    pub fn has_actions(&self) -> bool {
        self.latch || !self.press.is_empty() || !self.release.is_empty()
    }

    /// Whether the button flashes while held rather than being toggled on,
    /// as far as its Switch inputs go (FR-846).
    pub fn is_flash_button(&self) -> bool {
        if self.has_actions() {
            !self.latch && self.press.iter().any(Action::is_flash)
        } else {
            self.behaviour == Some(Behaviour::Flash)
        }
    }

    /// A control without targets or settings.
    pub fn new(name: &str, kind: ControlKind, x: u8, y: u8, w: u8, h: u8) -> Control {
        Control {
            name: name.into(),
            kind,
            x,
            y,
            w,
            h,
            link: None,
            targets: Vec::new(),
            press: Vec::new(),
            release: Vec::new(),
            latch: false,
            indicator: None,
            label: None,
            colour: None,
            behaviour: None,
            attribute: None,
            mixer: None,
            colours: None,
            grid: None,
            grid_intensity: None,
            presets: Vec::new(),
            move_ms: 0,
            shape: None,
            sends: Vec::new(),
            rows: Vec::new(),
            muted: false,
            linked: false,
            display: None,
            scenes: Vec::new(),
            caption: None,
            fill: None,
            on_fill: None,
            symbol: None,
            on_symbol: None,
            badge: None,
        }
    }
}

/// The symbols of a button (FR-1457), drawn by the client.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum ButtonSymbol {
    Play,
    Stop,
    Pause,
    Blackout,
    Strobe,
    Star,
    Fog,
    Bulb,
    Left,
    Right,
    Number,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Page {
    pub name: String,
    pub controls: Vec<Control>,
    /// The controls that did not fit when the page was converted to the
    /// 8 × 6 grid (FR-544), by label.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<String>>")]
    pub left_out: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub columns: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub rows: Option<u8>,
}

/// A named set of control pages. `rows` is 6 for a layout on the 8 × 6 grid;
/// a layout with another number (0 in files of ADR-0022) is converted when it
/// is loaded (FR-544).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Layout {
    pub name: String,
    pub columns: u8,
    #[serde(default)]
    pub rows: u8,
    pub pages: Vec<Page>,
}

/// Page-specific dimensions never appeared in the old layout-wide format.
/// Do not reflow those pages if a malformed layout has nonstandard defaults.
pub(crate) fn legacy_grid(layout: &Layout) -> bool {
    (layout.columns != COLUMNS || layout.rows != ROWS)
        && layout
            .pages
            .iter()
            .all(|page| page.columns.is_none() && page.rows.is_none())
}

/// Brings a layout to the 8 × 6 grid: a layout of the column choice
/// of ADR-0022 has its controls placed in their order, row by row by their
/// top-left cell, each where it stands if it fits there, else on the first
/// free place where it fits; every control that fits nowhere is named in
/// `left_out` of its page. The one link of every control becomes its first
/// target.
// @req FR-544, FR-1622
pub fn convert(layout: &mut Layout) {
    for page in &mut layout.pages {
        for control in &mut page.controls {
            let link = control.link.take();
            if let Some(link) = link
                && control.targets.is_empty()
            {
                control.targets.push(link);
            }
            control.silence_display();
            control.write_rows();
        }
    }
    if !legacy_grid(layout) {
        return;
    }
    layout.columns = COLUMNS;
    layout.rows = ROWS;
    for page in &mut layout.pages {
        let mut ordered = std::mem::take(&mut page.controls);
        ordered.sort_by_key(|c| (c.y, c.x));
        for mut control in ordered {
            control.w = control.w.clamp(1, COLUMNS);
            control.h = control.h.clamp(1, ROWS);
            let fits = |c: &Control, placed: &[Control]| {
                inside(c, COLUMNS, ROWS) && !placed.iter().any(|p| overlap(c, p))
            };
            if !fits(&control, &page.controls) {
                let spot = (1..=ROWS)
                    .flat_map(|y| (1..=COLUMNS).map(move |x| (x, y)))
                    .find(|&(x, y)| {
                        let moved = Control {
                            x,
                            y,
                            ..control.clone()
                        };
                        fits(&moved, &page.controls)
                    });
                match spot {
                    Some((x, y)) => {
                        control.x = x;
                        control.y = y;
                    }
                    None => {
                        page.left_out
                            .push(control.label.clone().unwrap_or(control.name.clone()));
                        continue;
                    }
                }
            }
            page.controls.push(control);
        }
    }
}

fn inside(control: &Control, columns: u8, rows: u8) -> bool {
    control.x >= 1
        && control.y >= 1
        && control.w >= 1
        && control.h >= 1
        && u16::from(control.x) + u16::from(control.w) - 1 <= u16::from(columns)
        && u16::from(control.y) + u16::from(control.h) - 1 <= u16::from(rows)
}

/// The colours and the badge number of a button are ones the client can
/// draw (ADR-0152).
// @req FR-1452, FR-1457
fn check_look(control: &Control) -> Result<(), EngineError> {
    const NAMES: [&str; 6] = ["Amber", "Blue", "Teal", "Pink", "Purple", "Grey"];
    let colour = |text: &str| {
        NAMES.contains(&text)
            || text
                .strip_prefix('#')
                .is_some_and(|h| h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()))
    };
    if let Some(bad) = [&control.fill, &control.on_fill]
        .into_iter()
        .flatten()
        .find(|c| !colour(c))
    {
        return Err(EngineError(format!(
            "control '{}' has the colour '{bad}', which is no control colour or #RRGGBB",
            control.name
        )));
    }
    if control.badge.is_some_and(|b| !(1..=99).contains(&b)) {
        return Err(EngineError(format!(
            "control '{}' has a badge number outside 1 to 99",
            control.name
        )));
    }
    Ok(())
}

/// Checks that the layout has a name, uses the current layout format, and every
/// control lies inside its page and overlaps no other control.
// @req FR-039, FR-1622, FR-1623
pub fn check(layout: &Layout) -> Result<(), EngineError> {
    if layout.name.trim().is_empty() {
        return Err(EngineError("a layout needs a name".into()));
    }
    if layout.columns != COLUMNS || layout.rows != ROWS {
        return Err(EngineError(format!(
            "layout '{}' has {} × {} cells; expected layout defaults 8 × 6",
            layout.name, layout.columns, layout.rows
        )));
    }
    for page in &layout.pages {
        let columns = page.columns.unwrap_or(COLUMNS);
        let rows = page.rows.unwrap_or(ROWS);
        if !(3..=16).contains(&columns) || !(3..=12).contains(&rows) {
            return Err(EngineError(format!(
                "page '{}' needs 3–16 columns and 3–12 rows",
                page.name
            )));
        }
        for control in &page.controls {
            if !inside(control, columns, rows) {
                return Err(EngineError(format!(
                    "control '{}' lies outside page '{}'",
                    control.name, page.name
                )));
            }
        }
        // @req FR-1452, FR-1456, FR-1457
        for control in &page.controls {
            check_look(control)?;
        }
        // @req FR-1224
        for control in &page.controls {
            for (i, row) in control.rows.iter().enumerate() {
                if control.rows[..i].iter().any(|r| r.same_drive(row)) {
                    return Err(EngineError(format!(
                        "control '{}' has the row {} twice",
                        control.name,
                        row.title()
                    )));
                }
            }
        }
        for (i, a) in page.controls.iter().enumerate() {
            if let Some(b) = page.controls[i + 1..].iter().find(|b| overlap(a, b)) {
                return Err(EngineError(format!(
                    "controls '{}' and '{}' overlap on page '{}'",
                    a.name, b.name, page.name
                )));
            }
        }
    }
    Ok(())
}

fn overlap(a: &Control, b: &Control) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}
