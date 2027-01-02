//! Delivers the client and exchanges commands and state with devices
//! (architecture: building block `web`).

use std::collections::{HashMap, VecDeque};
use std::io;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime};

use axum::Router;
use axum::body::Body;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path as UrlPath, State as Shared};
use axum::http::{HeaderMap, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use rust_embed::RustEmbed;
use serde::{Deserialize, Serialize};
use tokio::sync::{oneshot, watch};
use ts_rs::TS;

use crate::changes::Change;
use crate::discovery::{DiscoveryHandle, NodeId, NodeList};
use crate::effects::preview::{EffectPreviewQuery, EffectPreviewReport, Follow, Followed, Preview};
use crate::effects::{
    EffectChannel, EffectDefinition, EffectDirection, EffectInstance, EffectTarget,
};
use crate::engine::{
    Attribute, Cell, ChannelRoute, ChannelRule, ChannelType, ChannelsReport, Command, EffectRate,
    EngineError, EngineHandle, FixtureCopy, FixtureEdit, FixtureId, FixtureKey, FixtureType,
    FlashTarget, FlowQuery, FlowReport, HangOutput, MuteTarget, NewFixture, Orientation,
    PROGRAMMER, PaletteChange, Percent, Processing, Quantise, Rgb, RowKey, ScenePart, SceneTiming,
    State, ValuesQuery, ValuesReport,
};
use crate::hotspot::HotspotSettings;
use crate::import;
use crate::layouts::{Layout, Link, LinkRow, OutputValue, StoredPosition};
use crate::library::{self, Found, Library};
use crate::licences::{self, About};
use crate::mdns::{HostName, check_host_name};
use crate::midi::{MidiInput, MidiLink};
use crate::network::{self, HostSystem, NetworkSettings, NetworkStatus, NetworkTrial, System};
use crate::output::RouteSetting;
use crate::projects::{self, Folder, MAX_FILE_BYTES, OnClash, Outputs, ProjectError, ProjectRow};
use crate::stageplan::Placement;
use crate::store::ProjectStore;
use crate::threads;
use crate::updates::{DeviceTraffic, Feed, Publisher, Traffic};

/// The built client, compiled into the program.
#[derive(RustEmbed)]
#[folder = "../client/dist"]
#[allow_missing = true]
struct Embedded;

/// Where the client files come from.
#[derive(Clone, Debug)]
pub enum Assets {
    /// Files in a folder, for tests and development.
    Dir(PathBuf),
    /// The client compiled into the program.
    Embedded,
}

impl Assets {
    fn load(&self, path: &str) -> Option<Vec<u8>> {
        match self {
            Assets::Dir(root) => {
                if path.split('/').any(|part| part == "..") {
                    return None;
                }
                std::fs::read(root.join(path)).ok()
            }
            Assets::Embedded => Embedded::get(path).map(|file| file.data.into_owned()),
        }
    }

    /// Whether the start page is available.
    pub fn has_index(&self) -> bool {
        self.load("index.html").is_some()
    }
}

/// A message from a device.
#[derive(Clone, Debug, PartialEq, Deserialize, TS)]
#[serde(tag = "type")]
#[ts(export)]
pub enum ClientMessage {
    AddFixture {
        name: String,
        type_name: String,
        mode: String,
        universe: u16,
        address: u16,
        /// Set after the operator confirmed an overlap with other fixtures (FR-002).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        confirmed: Option<bool>,
        /// The library type to add, by its full key (ADR-0043); without it
        /// the type is found by `type_name`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        key: Option<FixtureKey>,
    },
    /// Adds fixtures in one step, all or none, into the group `group`, which
    /// is created if it does not exist (FR-305, FR-312).
    AddFixtures {
        fixtures: Vec<NewFixture>,
        group: Option<String>,
    },
    /// Adds copies of patched fixtures in one step, all or none, each with
    /// the type, mode, settings and groups of its original (FR-712).
    DuplicateFixtures {
        fixtures: Vec<FixtureCopy>,
    },
    /// Removes fixtures from the patch; fixtures in use only when
    /// `confirmed` (FR-321, FR-534).
    RemoveFixtures {
        fixtures: Vec<FixtureId>,
        confirmed: bool,
    },
    Set {
        fixtures: Vec<FixtureId>,
        attribute: Attribute,
        level: f32,
        /// The control that sends it, shown in Signal flow (FR-378).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        source: Option<String>,
    },
    /// Sends a universe to an output, or stops sending it with `null`.
    Assign {
        universe: u16,
        route: Option<RouteSetting>,
    },
    SetChannel {
        universe: u16,
        channel: u16,
        value: u8,
        /// The control that sends it; without it the value is set by hand (FR-339, FR-420).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        source: Option<String>,
    },
    ReleaseChannel {
        universe: u16,
        channel: u16,
        /// The control that ends its value; without it the release is by hand.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        source: Option<String>,
    },
    /// Saves the current values of `fixtures` as a scene; replaces a scene of the same name.
    SaveScene {
        name: String,
        fixtures: Vec<FixtureId>,
        fade_ms: u32,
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
    /// Asks for the project list (FR-152).
    ListProjects,
    /// Switches to another project; the device has asked for confirmation.
    SwitchProject {
        name: String,
    },
    /// Imports a project file of the project folder.
    ImportProject {
        file_name: String,
        outputs: Outputs,
        on_clash: Option<OnClash>,
    },
    CreateProject {
        name: String,
    },
    /// Adds a copy of the built-in demo venue as a new project (FR-1631).
    AddDemoProject,
    RenameProject {
        from: String,
        to: String,
    },
    DeleteProject {
        name: String,
    },
    /// Copies a fixture type of a project to the library.
    AddToLibrary {
        project: String,
        type_name: String,
    },
    /// Asks for the definitions of the shared effect library (FR-821).
    ListEffectLibrary,
    /// Stores a definition of the show in the library, replacing the one
    /// of its name.
    SaveEffectToLibrary {
        name: String,
    },
    /// Removes a definition from the library; the device has asked for
    /// confirmation (FR-845).
    DeleteEffectFromLibrary {
        name: String,
        confirmed: bool,
    },
    /// Copies a definition of the library into the show under the name `to`.
    CopyEffectFromLibrary {
        name: String,
        to: String,
    },
    SetSwitchFade {
        fade_ms: u32,
    },
    /// Sets the password of the fallback hotspot for the next time it opens.
    SetHotspotPassword {
        password: String,
    },
    /// Chooses a scene as the fallback look, or none with `null`.
    SetFallback {
        scene: Option<String>,
    },
    SetHangOutput {
        output: HangOutput,
    },
    /// Switches the DMX output off (`false`) or on (`true`).
    SetOutputEnabled {
        enabled: bool,
    },
    /// Sets how many frames are computed and sent per second (FR-1180).
    SetFrameRate {
        frame_rate: u16,
    },
    /// Switches Sparse send on or off (FR-1182).
    SetSparseSend {
        on: bool,
    },
    /// Activates or releases blackout.
    SetBlackout {
        active: bool,
    },
    /// Activates or releases freeze.
    SetFreeze {
        active: bool,
    },
    /// Names the device by the random ID it keeps (ADR-0025); the first
    /// message after each connect.
    Hello {
        device_id: String,
    },
    /// Makes this device the master device.
    TakeMaster,
    /// Sets the master timeout in seconds, or switches it off with `null`.
    SetMasterTimeout {
        timeout_s: Option<u32>,
    },
    /// Starts (`true`) or ends (`false`) sending the fallback look for the
    /// DMX nodes to record.
    PrepareNodes {
        active: bool,
    },
    /// Asks for the fixture types of the library that contain `text`
    /// (ADR-0045).
    SearchLibrary {
        text: String,
    },
    /// Asks for the fixture types of the manufacturer `name`.
    LibraryManufacturer {
        name: String,
    },
    /// Asks for the whole fixture type `key`.
    OpenFixtureType {
        key: FixtureKey,
    },
    /// Asks for the manufacturers of the library.
    ListManufacturers,
    /// Changes the patch settings of several fixtures in one step; an
    /// overlap is applied only when `confirmed`.
    EditFixtures {
        fixtures: Vec<FixtureId>,
        edit: FixtureEdit,
        confirmed: bool,
    },
    /// Locates the given fixtures (FR-214).
    Locate {
        fixtures: Vec<FixtureId>,
    },
    /// Ends locate (FR-215).
    EndLocate,
    /// Locates the next fixture by universe and address (FR-216).
    LocateNext,
    /// Locates the previous fixture by universe and address (FR-216).
    LocatePrevious,
    /// Adds a layout of control pages or replaces the one of the same name.
    SetLayout {
        layout: Layout,
    },
    /// Adds a target with its first rows to a control (FR-1221).
    AddRow {
        layout: String,
        control: String,
        target: Link,
    },
    /// Replaces the row `index`, counted from 0 (FR-1587).
    SetRow {
        layout: String,
        control: String,
        index: u32,
        row: LinkRow,
    },
    DuplicateRow {
        layout: String,
        control: String,
        index: u32,
    },
    RemoveRow {
        layout: String,
        control: String,
        index: u32,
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
    /// Takes a fixture off the stage plan.
    RemovePlacement {
        fixture: FixtureId,
    },
    /// Links a button or fader of a MIDI controller to a function, or gives
    /// a linked one a new function (FR-031).
    SetMidiLink {
        link: MidiLink,
    },
    /// Removes the link of a button or fader of a MIDI controller.
    RemoveMidiLink {
        input: MidiInput,
    },
    /// Stores the parts of the current scene and the ticked changed ones
    /// (FR-1129); `button` for the button action, which the show may forbid.
    SaveCurrentScene {
        #[serde(default)]
        #[ts(optional, as = "Option<Vec<ScenePart>>")]
        include: Vec<ScenePart>,
        #[serde(default)]
        #[ts(optional, as = "Option<bool>")]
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
        fade_ms: u32,
    },
    /// Keeps only the looks of these fixtures in a scene (FR-1147).
    KeepOnlyFixtures {
        scene: String,
        fixtures: Vec<FixtureId>,
    },
    /// Recalls the scene that was current before (FR-1063).
    RecallPreviousScene,
    /// Saves into or recalls the state slot (FR-1407, FR-1408).
    SaveState,
    RecallState,
    /// Makes no scene current (FR-1509).
    LeaveScene,
    /// The show setting "Buttons may save scenes" (FR-1065).
    SetButtonsSave {
        on: bool,
    },
    /// Saves fixtures in the order of selection as a group.
    SaveGroup {
        name: String,
        fixtures: Vec<FixtureId>,
    },
    /// Replaces the fixtures of a group, in this order.
    SetGroupFixtures {
        name: String,
        fixtures: Vec<FixtureId>,
    },
    /// Renames a group and every use of it.
    RenameGroup {
        from: String,
        to: String,
    },
    /// Renames a palette and every use of it.
    RenamePalette {
        from: String,
        to: String,
    },
    /// Removes a colour from one palette; the name is missing there (FR-945).
    /// Called `RemovePaletteColour` since before the colour names.
    RemovePaletteColour {
        palette: String,
        colour: String,
    },
    /// Gives a colour name its colour in a palette (FR-942).
    SetPaletteColour {
        palette: String,
        colour: String,
        value: Rgb,
    },
    /// Makes a palette the master palette (FR-933), with its own Cut or
    /// Fade or, without one, the panel's (FR-934).
    SwitchMasterPalette {
        palette: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        change: Option<PaletteChange>,
    },
    /// Stores the panel's Cut or Fade with the show (FR-934).
    SetPaletteChange {
        change: PaletteChange,
    },
    /// Adds a palette with the colours of the master palette (FR-946).
    NewPalette,
    /// Adds a copy of a palette (FR-947).
    DuplicatePalette {
        name: String,
    },
    /// Deletes a palette; one in use only after the device has asked
    /// (FR-948).
    DeletePalette {
        name: String,
        confirmed: bool,
    },
    /// Adds a new colour name, with a colour in this palette (FR-944).
    AddColourName {
        palette: String,
    },
    /// Renames a colour name and every use of it (FR-941).
    RenameColourName {
        from: String,
        to: String,
    },
    /// Moves a colour name to a position, counted from 0 (FR-943).
    MoveColourName {
        name: String,
        index: u32,
    },
    /// Removes a colour name from every palette; one in use only after the
    /// device has asked (FR-953).
    RemoveColourName {
        name: String,
        confirmed: bool,
    },
    /// Sets the fixtures to the colour of a name and keeps the name (FR-936).
    ApplyColourName {
        fixtures: Vec<FixtureId>,
        colour: String,
    },
    /// The same for the current fixtures of a group (FR-951).
    ApplyColourNameToGroup {
        group: String,
        colour: String,
    },
    /// Deletes a group; one in use only after the device has asked.
    DeleteGroup {
        name: String,
        confirmed: bool,
    },
    /// Sets an attribute on the current fixtures of a group, in percent.
    SetGroup {
        group: String,
        attribute: Attribute,
        level: f32,
        /// The control that sends it, shown in Signal flow (FR-378).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        source: Option<String>,
        /// The group channel, if not the one of `attribute` (FR-354).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        channel: Option<String>,
    },
    /// Sets how pan and tilt of a fixture are mounted (FR-037).
    SetOrientation {
        fixture: FixtureId,
        invert_pan: bool,
        invert_tilt: bool,
        swap: bool,
    },
    /// Chooses a named gobo, colour wheel or prism position (FR-038).
    ChooseSlot {
        fixtures: Vec<FixtureId>,
        attribute: Attribute,
        name: String,
    },
    /// Sets the grand master, in percent.
    SetGrandMaster {
        level: f32,
    },
    /// Remembers the position of a fader or knob, so that every device shows it (FR-401, FR-009).
    SetControlLevel {
        control: String,
        level: f32,
    },
    /// Moves a fader with the behaviour Channel value (FR-721).
    SetChannelValue {
        target: Link,
        level: f32,
    },
    /// A flash button is pressed on this device.
    PressFlash {
        target: FlashTarget,
    },
    /// A flash button is released on this device.
    ReleaseFlash {
        target: FlashTarget,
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
    /// Creates an effect definition that passes its input through (FR-802).
    NewEffectDefinition {
        name: String,
    },
    /// Creates the definition, or replaces the one of the same name.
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
    /// Deletes a definition; one with instances only when confirmed.
    DeleteEffectDefinition {
        name: String,
        #[serde(default)]
        confirmed: bool,
    },
    /// Removes a lane; a used one only when confirmed (FR-808).
    RemoveEffectLane {
        definition: String,
        lane: String,
        #[serde(default)]
        confirmed: bool,
    },
    /// Creates the instance, or changes the one of the same name (FR-960).
    SetEffectInstance {
        instance: EffectInstance,
    },
    /// Ticks or unticks a target of an instance (FR-960).
    SetEffectTarget {
        name: String,
        target: EffectTarget,
        on: bool,
    },
    /// Sets the channels of an output lane for one target, or for all of
    /// them without one; an empty list is Nothing, and without `channels`
    /// the choice is taken away (FR-963).
    SetEffectChannels {
        name: String,
        output: String,
        #[serde(default)]
        #[ts(optional)]
        target: Option<EffectTarget>,
        #[serde(default)]
        #[ts(optional)]
        channels: Option<Vec<EffectChannel>>,
    },
    /// Moves a single fixture to the place `to` of the order (FR-965).
    MoveEffectFixture {
        name: String,
        fixture: FixtureId,
        to: u32,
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
    /// Sorts the targets once by stage position, left to right (FR-965).
    SortEffectByStage {
        name: String,
    },
    RemoveEffectInstance {
        name: String,
    },
    /// Renames an effect instance; what names it follows (FR-988).
    RenameEffectInstance {
        from: String,
        to: String,
    },
    /// Starts an effect instance like a clip, on the beat (FR-818).
    LaunchEffect {
        name: String,
    },
    /// Stops an effect instance like a clip, on the beat (FR-818).
    ReleaseEffect {
        name: String,
    },
    /// Runs an instance from its first step, on the beat (FR-1057).
    RestartEffect {
        name: String,
    },
    /// Sets the speed or size of an instance, in percent (FR-1058).
    SetEffectRate {
        name: String,
        rate: EffectRate,
        level: f32,
    },
    /// Recalls every later scene over `fade_ms`, or over its own fade time
    /// without it (FR-1060).
    SetRecallFade {
        #[serde(default)]
        #[ts(optional)]
        fade_ms: Option<u32>,
    },
    /// Lets the next recall cut, or takes that back (FR-1061).
    ToggleNextInstant,
    /// The messages of one press or release of a button, carried out before
    /// the next frame (FR-1050).
    Batch {
        messages: Vec<ClientMessage>,
    },
    StartEffect {
        name: String,
    },
    StopEffect {
        name: String,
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
    /// Sets the one show tempo in beats per minute; with `beat_one` the
    /// moment the message arrives is beat 1 (FR-381).
    SetShowTempo {
        bpm: f32,
        #[serde(default)]
        beat_one: bool,
    },
    /// Moves fixtures to their stored pan and tilt over `fade_ms` (FR-408).
    MovePositions {
        positions: Vec<StoredPosition>,
        fade_ms: u32,
    },
    /// Sets an attribute of fixtures by hand (FR-535).
    SetByHand {
        fixtures: Vec<FixtureId>,
        attribute: Attribute,
        level: f32,
    },
    /// Releases every channel of the fixtures that is set by hand, or only
    /// `attribute`, for the virtual Intensity without an address (FR-1605).
    ReleaseByHand {
        fixtures: Vec<FixtureId>,
        #[serde(default)]
        #[ts(optional)]
        attribute: Option<Attribute>,
    },
    /// Moves a group channel fader in the channel view (FR-1584).
    SetGroupChannelByHand {
        group: String,
        channel: String,
        level: f32,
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
    AddMaster {
        master: crate::engine::Master,
    },
    RemoveMaster {
        master: crate::engine::Master,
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
    /// Moves a source row of a fixture channel above the row `before`, or to
    /// the bottom without one (FR-1043).
    MoveSource {
        fixture: FixtureId,
        attribute: Attribute,
        source: RowKey,
        #[ts(optional)]
        before: Option<RowKey>,
    },
    /// Gives a fixture channel its own mix rule; `null` is "Back to default"
    /// (FR-1038).
    SetChannelRule {
        fixture: FixtureId,
        attribute: Attribute,
        rule: Option<ChannelRule>,
    },
    /// "Apply to all": the rule of this channel to the same channel of every
    /// fixture of its type (FR-1039).
    ApplyRuleToType {
        fixture: FixtureId,
        attribute: Attribute,
    },
    /// Sets the default mix rule of a channel type (FR-1037).
    SetMixDefault {
        channel_type: ChannelType,
        rule: ChannelRule,
    },
    /// Sets the display order of the channels of a fixture type; an empty
    /// list goes back to the order of the fixture (FR-1020).
    SetChannelOrder {
        fixture_type: String,
        channels: Vec<Attribute>,
    },
    /// Watches fixtures or a control in Signal flow, or stops with `null`;
    /// the device gets `Flow` up to 10 times per second (ADR-0060).
    WatchFlow {
        query: Option<FlowQuery>,
    },
    /// Watches the live values of a universe in the Channels view, or stops
    /// with `null`; the device gets `Channels` up to 10 times per second
    /// (ADR-0072).
    WatchChannels {
        universe: Option<u16>,
    },
    /// Watches the values a Live page shows, for its displays and fader
    /// stripes, or stops with `null`; the device gets `Values` at once and
    /// then when they changed, up to 10 times per second (ADR-0120).
    WatchValues {
        query: Option<ValuesQuery>,
    },
    /// Test runs a definition on six preview fixtures, or stops with `null`;
    /// the device gets `EffectPreview` up to 20 times per second and nothing
    /// reaches a light (FR-999).
    WatchEffect {
        preview: Option<EffectPreviewQuery>,
    },
    /// The device is still there; it sends this every second (FR-210).
    Ping,
    /// Asks for the full state, after changes that did not fit (FR-1502).
    SendState,
    /// Watches what the server sends to each device, or stops; the device
    /// gets `Traffic` once per second (FR-1507).
    WatchTraffic {
        on: bool,
    },
    /// Adds a node by its IPv4 address (FR-086).
    AddNode {
        address: String,
    },
    /// Confirms a node found by ArtPoll (FR-088).
    ConfirmNode {
        id: NodeId,
    },
    /// Tries new network settings; they stay if a device connects through
    /// the new web port within 60 seconds (FR-045, FR-046).
    SetNetwork {
        settings: NetworkSettings,
    },
    /// Changes the name the server announces itself under (FR-050).
    SetHostName {
        name: String,
    },
    /// Stops every running effect instance (FR-991).
    StopAllEffects,
}

impl TryFrom<ClientMessage> for Command {
    type Error = EngineError;

    fn try_from(message: ClientMessage) -> Result<Self, EngineError> {
        Ok(match message {
            ClientMessage::AddFixture {
                name,
                type_name,
                mode,
                universe,
                address,
                confirmed,
                key,
            } => match key {
                Some(key) => Command::AddLibraryFixture {
                    key,
                    name,
                    mode,
                    universe,
                    address,
                    confirmed: confirmed.unwrap_or(false),
                },
                None => Command::AddFixture {
                    name,
                    type_name,
                    mode,
                    universe,
                    address,
                    confirmed: confirmed.unwrap_or(false),
                },
            },
            ClientMessage::AddFixtures { fixtures, group } => {
                Command::AddFixtures { fixtures, group }
            }
            ClientMessage::DuplicateFixtures { fixtures } => {
                Command::DuplicateFixtures { fixtures }
            }
            ClientMessage::RemoveFixtures {
                fixtures,
                confirmed,
            } => Command::RemoveFixtures {
                fixtures,
                confirmed,
            },
            ClientMessage::Set {
                fixtures,
                attribute,
                level,
                source,
            } => match source {
                // @req FR-1037
                Some(source) => Command::SetFrom {
                    source,
                    fixtures,
                    attribute,
                    level: Percent(level),
                },
                None => Command::Set {
                    fixtures,
                    attribute,
                    level: Percent(level),
                },
            },
            ClientMessage::Assign { universe, route } => Command::Assign {
                universe,
                route: route.map(TryInto::try_into).transpose()?,
            },
            ClientMessage::SetChannel {
                universe,
                channel,
                value,
                source,
            } => Command::SetChannel {
                universe,
                channel,
                value,
                source,
            },
            ClientMessage::ReleaseChannel {
                universe,
                channel,
                source,
            } => Command::ReleaseChannel {
                universe,
                channel,
                source,
            },
            ClientMessage::SaveScene {
                name,
                fixtures,
                fade_ms,
            } => Command::SaveScene {
                name,
                fixtures,
                fade: std::time::Duration::from_millis(u64::from(fade_ms)),
            },
            ClientMessage::RenameScene { from, to } => Command::RenameScene { from, to },
            ClientMessage::DeleteScene { name } => Command::DeleteScene { name },
            ClientMessage::RecallScene { name } => Command::RecallScene { name },
            ClientMessage::ResetScene { name } => Command::ResetScene { name },
            ClientMessage::ListProjects
            | ClientMessage::SwitchProject { .. }
            | ClientMessage::ImportProject { .. }
            | ClientMessage::CreateProject { .. }
            | ClientMessage::AddDemoProject
            | ClientMessage::RenameProject { .. }
            | ClientMessage::DeleteProject { .. }
            | ClientMessage::AddToLibrary { .. }
            | ClientMessage::ListEffectLibrary
            | ClientMessage::SaveEffectToLibrary { .. }
            | ClientMessage::DeleteEffectFromLibrary { .. }
            | ClientMessage::CopyEffectFromLibrary { .. }
            | ClientMessage::SetSwitchFade { .. }
            | ClientMessage::SetHotspotPassword { .. } => {
                return Err(EngineError(
                    "project messages are not engine commands".into(),
                ));
            }
            ClientMessage::SearchLibrary { .. }
            | ClientMessage::LibraryManufacturer { .. }
            | ClientMessage::OpenFixtureType { .. }
            | ClientMessage::ListManufacturers => {
                return Err(EngineError(
                    "library messages are not engine commands".into(),
                ));
            }
            ClientMessage::SetFallback { scene } => Command::SetFallback { scene },
            ClientMessage::SetHangOutput { output } => Command::SetHangOutput { output },
            ClientMessage::SetOutputEnabled { enabled } => Command::SetOutputEnabled { enabled },
            ClientMessage::SetFrameRate { frame_rate } => Command::SetFrameRate { frame_rate },
            ClientMessage::SetSparseSend { on } => Command::SetSparseSend { on },
            ClientMessage::SetBlackout { active } => Command::SetBlackout { active },
            ClientMessage::SetFreeze { active } => Command::SetFreeze { active },
            ClientMessage::Hello { .. } | ClientMessage::TakeMaster => {
                return Err(EngineError(
                    "master messages are not engine commands".into(),
                ));
            }
            ClientMessage::SetMasterTimeout { timeout_s } => Command::SetMasterTimeout {
                timeout: timeout_s.map(|s| Duration::from_secs(u64::from(s))),
            },
            ClientMessage::PrepareNodes { active } => Command::PrepareNodes { active },
            ClientMessage::EditFixtures {
                fixtures,
                edit,
                confirmed,
            } => Command::EditFixtures {
                fixtures,
                edit,
                confirmed,
            },
            // @req FR-214, FR-215, FR-216
            ClientMessage::Locate { fixtures } => Command::Locate { fixtures },
            ClientMessage::EndLocate => Command::EndLocate,
            ClientMessage::LocateNext => Command::LocateNext,
            ClientMessage::LocatePrevious => Command::LocatePrevious,
            ClientMessage::SetLayout { layout } => Command::SetLayout { layout },
            ClientMessage::AddRow {
                layout,
                control,
                target,
            } => Command::AddRow {
                layout,
                control,
                target,
            },
            ClientMessage::SetRow {
                layout,
                control,
                index,
                row,
            } => Command::SetRow {
                layout,
                control,
                index: index as usize,
                row,
            },
            ClientMessage::DuplicateRow {
                layout,
                control,
                index,
            } => Command::DuplicateRow {
                layout,
                control,
                index: index as usize,
            },
            ClientMessage::RemoveRow {
                layout,
                control,
                index,
            } => Command::RemoveRow {
                layout,
                control,
                index: index as usize,
            },
            ClientMessage::SetControlOutputs { control, outputs } => {
                Command::SetControlOutputs { control, outputs }
            }
            ClientMessage::DeleteLayout { name } => Command::DeleteLayout { name },
            ClientMessage::SetPlacement { placement } => Command::SetPlacement { placement },
            ClientMessage::RemovePlacement { fixture } => Command::RemovePlacement { fixture },
            // @req FR-031
            ClientMessage::SetMidiLink { link } => Command::SetMidiLink { link },
            ClientMessage::RemoveMidiLink { input } => Command::RemoveMidiLink { input },
            ClientMessage::SaveCurrentScene { include, button } => {
                Command::SaveCurrentScene { include, button }
            }
            ClientMessage::SaveSceneAsNew => Command::SaveSceneAsNew,
            ClientMessage::SetScenePart { scene, part, on } => {
                Command::SetScenePart { scene, part, on }
            }
            ClientMessage::SetSceneFade { scene, fade_ms } => Command::SetSceneFade {
                scene,
                fade: Duration::from_millis(u64::from(fade_ms)),
            },
            ClientMessage::KeepOnlyFixtures { scene, fixtures } => {
                Command::KeepOnlyFixtures { scene, fixtures }
            }
            ClientMessage::RecallPreviousScene => Command::RecallPreviousScene,
            ClientMessage::SaveState => Command::SaveState,
            ClientMessage::RecallState => Command::RecallState,
            ClientMessage::LeaveScene => Command::LeaveScene,
            ClientMessage::SetButtonsSave { on } => Command::SetButtonsSave { on },
            // @req FR-051, FR-055, FR-930, FR-940
            ClientMessage::SaveGroup { name, fixtures } => Command::SaveGroup { name, fixtures },
            ClientMessage::SetGroupFixtures { name, fixtures } => {
                Command::SetGroupFixtures { name, fixtures }
            }
            ClientMessage::RenameGroup { from, to } => Command::RenameGroup { from, to },
            ClientMessage::RenamePalette { from, to } => Command::RenamePalette { from, to },
            ClientMessage::SwitchMasterPalette { palette, change } => {
                Command::SwitchMasterPalette { palette, change }
            }
            ClientMessage::SetPaletteChange { change } => Command::SetPaletteChange { change },
            ClientMessage::NewPalette => Command::NewPalette,
            ClientMessage::DuplicatePalette { name } => Command::DuplicatePalette { name },
            ClientMessage::DeletePalette { name, confirmed } => {
                Command::DeletePalette { name, confirmed }
            }
            ClientMessage::AddColourName { palette } => Command::AddColourName { palette },
            ClientMessage::RenameColourName { from, to } => Command::RenameColourName { from, to },
            ClientMessage::MoveColourName { name, index } => Command::MoveColourName {
                name,
                index: index as usize,
            },
            ClientMessage::RemoveColourName { name, confirmed } => {
                Command::RemoveColourName { name, confirmed }
            }
            ClientMessage::ApplyColourName { fixtures, colour } => {
                Command::ApplyColourName { fixtures, colour }
            }
            ClientMessage::ApplyColourNameToGroup { group, colour } => {
                Command::ApplyColourNameToGroup { group, colour }
            }
            ClientMessage::RemovePaletteColour { palette, colour } => {
                Command::RemovePaletteColour { palette, colour }
            }
            ClientMessage::SetPaletteColour {
                palette,
                colour,
                value,
            } => Command::SetPaletteColour {
                palette,
                colour,
                value,
            },
            ClientMessage::DeleteGroup { name, confirmed } => {
                Command::DeleteGroup { name, confirmed }
            }
            ClientMessage::SetGroup {
                group,
                attribute,
                level,
                source,
                channel,
            } => match (source, channel) {
                (None, None) => Command::SetGroup {
                    group,
                    attribute,
                    level: Percent(level),
                },
                // @req FR-360
                (source, channel) => Command::SendGroupChannel {
                    source: source.unwrap_or_else(|| PROGRAMMER.to_string()),
                    group,
                    channel: channel.unwrap_or_else(|| format!("{attribute:?}")),
                    level: Percent(level),
                },
            },
            ClientMessage::SetByHand {
                fixtures,
                attribute,
                level,
            } => Command::SetByHand {
                fixtures,
                attribute,
                level: Percent(level),
            },
            ClientMessage::ReleaseByHand {
                fixtures,
                attribute,
            } => Command::ReleaseByHand {
                fixtures,
                attribute,
            },
            ClientMessage::SetGroupChannelByHand {
                group,
                channel,
                level,
            } => Command::SetGroupChannelByHand {
                group,
                channel,
                level: Percent(level),
            },
            ClientMessage::ReleaseGroupChannel { group, channel } => {
                Command::ReleaseGroupChannel { group, channel }
            }
            ClientMessage::AddGroupChannel { group, attribute } => {
                Command::AddGroupChannel { group, attribute }
            }
            ClientMessage::CreateGroupChannel { group, name } => {
                Command::CreateGroupChannel { group, name }
            }
            ClientMessage::RenameGroupChannel { group, from, to } => {
                Command::RenameGroupChannel { group, from, to }
            }
            ClientMessage::DeleteGroupChannel { group, channel } => {
                Command::DeleteGroupChannel { group, channel }
            }
            ClientMessage::SetChannelRoute {
                group,
                channel,
                route,
            } => Command::SetChannelRoute {
                group,
                channel,
                route,
            },
            ClientMessage::ResetGroupChannel { group, channel } => {
                Command::ResetGroupChannel { group, channel }
            }
            ClientMessage::SetProcessing {
                group,
                channel,
                processing,
            } => Command::SetProcessing {
                group,
                channel,
                processing,
            },
            ClientMessage::SetMute { target, on } => Command::SetMute { target, on },
            // @req FR-1281, FR-1282, FR-1283, FR-1466
            ClientMessage::SetControlMute { control, on } => {
                Command::SetControlMute { control, on }
            }
            ClientMessage::AddMaster { master } => Command::AddMaster { master },
            ClientMessage::RemoveMaster { master } => Command::RemoveMaster { master },
            ClientMessage::SetEffectMute { instance, on } => {
                Command::SetEffectMute { instance, on }
            }
            ClientMessage::SetSolo { target, on } => Command::SetSolo { target, on },
            // @req FR-1043
            ClientMessage::MoveSource {
                fixture,
                attribute,
                source,
                before,
            } => Command::MoveSource {
                fixture,
                attribute,
                source,
                before,
            },
            // @req FR-1038, FR-1039, FR-1037, FR-1020
            ClientMessage::SetChannelRule {
                fixture,
                attribute,
                rule,
            } => Command::SetChannelRule {
                fixture,
                attribute,
                rule,
            },
            ClientMessage::ApplyRuleToType { fixture, attribute } => {
                Command::ApplyRuleToType { fixture, attribute }
            }
            ClientMessage::SetMixDefault { channel_type, rule } => {
                Command::SetMixDefault { channel_type, rule }
            }
            ClientMessage::SetChannelOrder {
                fixture_type,
                channels,
            } => Command::SetChannelOrder {
                fixture_type,
                channels,
            },
            // @req FR-037
            ClientMessage::SetOrientation {
                fixture,
                invert_pan,
                invert_tilt,
                swap,
            } => Command::SetOrientation {
                fixture,
                orientation: Orientation {
                    invert_pan,
                    invert_tilt,
                    swap,
                },
            },
            // @req FR-038
            ClientMessage::ChooseSlot {
                fixtures,
                attribute,
                name,
            } => Command::ChooseSlot {
                fixtures,
                attribute,
                name,
            },
            ClientMessage::SetGrandMaster { level } => Command::SetGrandMaster {
                level: Percent(level),
            },
            ClientMessage::SetControlLevel { control, level } => {
                Command::SetControlLevel { control, level }
            }
            ClientMessage::SetChannelValue { target, level } => {
                Command::SetChannelValue { target, level }
            }
            // The session puts in the device that holds the flash.
            ClientMessage::PressFlash { target } => Command::PressFlash { holder: 0, target },
            ClientMessage::ReleaseFlash { target } => Command::ReleaseFlash { holder: 0, target },
            ClientMessage::SetSpeedMaster { level } => Command::SetSpeedMaster { level },
            ClientMessage::Launch { column, scene } => Command::Launch { column, scene },
            ClientMessage::LaunchRow { scene } => Command::LaunchRow { scene },
            ClientMessage::NewEffectDefinition { name } => Command::NewEffectDefinition { name },
            ClientMessage::SetEffectDefinition { definition } => {
                Command::SetEffectDefinition { definition }
            }
            ClientMessage::CopyEffectDefinition { from, to } => {
                Command::CopyEffectDefinition { from, to }
            }
            ClientMessage::RenameEffectDefinition { from, to } => {
                Command::RenameEffectDefinition { from, to }
            }
            ClientMessage::DeleteEffectDefinition { name, confirmed } => {
                Command::DeleteEffectDefinition { name, confirmed }
            }
            ClientMessage::RemoveEffectLane {
                definition,
                lane,
                confirmed,
            } => Command::RemoveEffectLane {
                definition,
                lane,
                confirmed,
            },
            ClientMessage::SetEffectInstance { instance } => {
                Command::SetEffectInstance { instance }
            }
            ClientMessage::SetEffectTarget { name, target, on } => {
                Command::SetEffectTarget { name, target, on }
            }
            ClientMessage::SetEffectChannels {
                name,
                output,
                target,
                channels,
            } => Command::SetEffectChannels {
                name,
                output,
                target,
                channels,
            },
            ClientMessage::MoveEffectFixture { name, fixture, to } => Command::MoveEffectFixture {
                name,
                fixture,
                to: to as usize,
            },
            ClientMessage::MoveEffectGroup {
                name,
                group,
                other,
                after,
            } => Command::MoveEffectGroup {
                name,
                group,
                other,
                after,
            },
            ClientMessage::SetEffectDirection { name, direction } => {
                Command::SetEffectDirection { name, direction }
            }
            ClientMessage::SetEffectEachTarget { name, on } => {
                Command::SetEffectEachTarget { name, on }
            }
            ClientMessage::SortEffectByStage { name } => Command::SortEffectByStage { name },
            ClientMessage::RenameEffectInstance { from, to } => {
                Command::RenameEffectInstance { from, to }
            }
            ClientMessage::RemoveEffectInstance { name } => Command::RemoveEffectInstance { name },
            ClientMessage::LaunchEffect { name } => Command::LaunchEffect { name },
            ClientMessage::ReleaseEffect { name } => Command::ReleaseEffect { name },
            ClientMessage::StartEffect { name } => Command::StartEffect { name },
            ClientMessage::StopEffect { name } => Command::StopEffect { name },
            ClientMessage::StopAllEffects => Command::StopAllEffects,
            ClientMessage::StopColumn { column } => Command::StopColumn { column },
            ClientMessage::StopAll => Command::StopAll,
            ClientMessage::SetQuantise { quantise } => Command::SetQuantise { quantise },
            ClientMessage::AddColumn { name } => Command::AddColumn { name },
            ClientMessage::RenameColumn { from, to } => Command::RenameColumn { from, to },
            ClientMessage::DeleteColumn { name } => Command::DeleteColumn { name },
            ClientMessage::SetClip {
                scene,
                column,
                cell,
            } => Command::SetClip {
                scene,
                column,
                cell,
            },
            ClientMessage::SetSceneTiming { scene, timing } => {
                Command::SetSceneTiming { scene, timing }
            }
            ClientMessage::SetMoveInBlack { on } => Command::SetMoveInBlack { on },
            ClientMessage::SetNextScene { crossfader, scene } => {
                Command::SetNextScene { crossfader, scene }
            }
            ClientMessage::MoveCrossfader {
                crossfader,
                position,
            } => Command::MoveCrossfader {
                crossfader,
                position,
            },
            ClientMessage::SetShowTempo { bpm, beat_one } => {
                Command::SetShowTempo { bpm, beat_one }
            }
            ClientMessage::MovePositions { positions, fade_ms } => {
                Command::MovePositions { positions, fade_ms }
            }
            ClientMessage::RestartEffect { name } => Command::RestartEffect { name },
            ClientMessage::SetEffectRate { name, rate, level } => {
                Command::SetEffectRate { name, rate, level }
            }
            ClientMessage::SetRecallFade { fade_ms } => Command::SetRecallFade {
                fade: fade_ms.map(|ms| std::time::Duration::from_millis(u64::from(ms))),
            },
            ClientMessage::ToggleNextInstant => Command::ToggleNextInstant,
            // @req FR-1050
            ClientMessage::Batch { messages } => {
                if messages
                    .iter()
                    .any(|m| matches!(m, ClientMessage::Batch { .. }))
                {
                    return Err(EngineError("a batch holds no batch".into()));
                }
                Command::Batch(
                    messages
                        .into_iter()
                        .map(Command::try_from)
                        .collect::<Result<_, _>>()?,
                )
            }
            ClientMessage::Ping => {
                return Err(EngineError("a ping is not an engine command".into()));
            }
            ClientMessage::WatchFlow { .. }
            | ClientMessage::WatchChannels { .. }
            | ClientMessage::WatchValues { .. }
            | ClientMessage::WatchEffect { .. }
            | ClientMessage::WatchTraffic { .. }
            | ClientMessage::SendState => {
                return Err(EngineError("watching is not an engine command".into()));
            }
            ClientMessage::AddNode { .. }
            | ClientMessage::ConfirmNode { .. }
            | ClientMessage::SetNetwork { .. }
            | ClientMessage::SetHostName { .. } => {
                return Err(EngineError("not an engine command".into()));
            }
        })
    }
}

/// A message to a device.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(tag = "type")]
#[ts(export)]
pub enum ServerMessage {
    /// The complete state, with the run of the server and the number of
    /// the state (FR-1501).
    State {
        state: Box<State>,
        run: u32,
        #[ts(type = "number")]
        seq: u64,
    },
    /// What differs between state `from` and state `to` (FR-1500), for a
    /// device that asked for the subprotocol `dmx-changes` (ADR-0170).
    StateChanges {
        run: u32,
        #[ts(type = "number")]
        from: u64,
        #[ts(type = "number")]
        to: u64,
        #[ts(type = "Array<[Array<string | number>, unknown] | [Array<string | number>]>")]
        changes: Vec<Change>,
    },
    /// What the server sends to each device (FR-1507).
    Traffic {
        devices: Vec<DeviceTraffic>,
    },
    Error {
        message: String,
    },
    /// The project list, the active project and the switch fade time.
    Projects {
        projects: Vec<ProjectRow>,
        active: Option<String>,
        switch_fade_ms: u32,
    },
    /// The master role as this device sees it, and the time left until the
    /// fallback look while the master device has no connection.
    Master {
        master: bool,
        fallback_in_ms: Option<u32>,
    },
    /// The answer to `SearchLibrary` or `LibraryManufacturer`, for the
    /// asking device only.
    LibraryList {
        found: Found,
    },
    /// The answer to `OpenFixtureType`, for the asking device only.
    OpenedFixtureType {
        fixture_type: FixtureType,
    },
    /// The answer to `ListManufacturers`, for the asking device only.
    Manufacturers {
        names: Vec<String>,
    },
    /// The Signal flow report of what the device watches (FR-374 to FR-378).
    Flow {
        report: FlowReport,
    },
    /// The live values of the universe the device watches (FR-330, FR-337,
    /// FR-338).
    Channels {
        report: ChannelsReport,
    },
    /// The values the device watches (ADR-0120).
    Values {
        report: ValuesReport,
    },
    /// One frame of the test run the device watches (FR-999).
    /// The definitions of the shared effect library, to the asking device
    /// (FR-821).
    EffectLibrary {
        names: Vec<String>,
    },
    /// The definition of a test run was renamed to `to`, or deleted (FR-999).
    EffectPreviewMoved {
        from: String,
        to: Option<String>,
    },
    EffectPreview {
        report: EffectPreviewReport,
    },
    /// The node list, sent on every change (FR-085 to FR-090).
    Nodes {
        nodes: NodeList,
    },
    /// The network settings, sent on every change (FR-045, FR-046).
    Network {
        status: NetworkStatus,
    },
}

impl ClientMessage {
    /// Whether the message is a position of a control that moves; such
    /// messages follow one another faster than the engine answers them.
    // @req FR-1505, NFR-131
    fn is_move(&self) -> bool {
        match self {
            ClientMessage::Set { .. }
            | ClientMessage::SetChannel { .. }
            | ClientMessage::SetGroup { .. }
            | ClientMessage::SetGrandMaster { .. }
            | ClientMessage::SetSpeedMaster { .. }
            | ClientMessage::SetControlLevel { .. }
            | ClientMessage::SetChannelValue { .. }
            | ClientMessage::SetByHand { .. }
            | ClientMessage::SetGroupChannelByHand { .. }
            | ClientMessage::SetPaletteColour { .. }
            | ClientMessage::SetEffectRate { .. }
            | ClientMessage::MoveCrossfader { .. }
            | ClientMessage::MovePositions { .. } => true,
            ClientMessage::Batch { messages } => messages.iter().all(ClientMessage::is_move),
            _ => false,
        }
    }

    /// Whether the message asks the fixture library (ADR-0045).
    fn is_library_message(&self) -> bool {
        matches!(
            self,
            ClientMessage::SearchLibrary { .. }
                | ClientMessage::LibraryManufacturer { .. }
                | ClientMessage::OpenFixtureType { .. }
                | ClientMessage::ListManufacturers
        )
    }

    /// Whether the message concerns the projects rather than the show.
    fn is_project_message(&self) -> bool {
        matches!(
            self,
            ClientMessage::ListProjects
                | ClientMessage::SwitchProject { .. }
                | ClientMessage::ImportProject { .. }
                | ClientMessage::CreateProject { .. }
                | ClientMessage::AddDemoProject
                | ClientMessage::RenameProject { .. }
                | ClientMessage::DeleteProject { .. }
                | ClientMessage::AddToLibrary { .. }
                | ClientMessage::ListEffectLibrary
                | ClientMessage::SaveEffectToLibrary { .. }
                | ClientMessage::DeleteEffectFromLibrary { .. }
                | ClientMessage::CopyEffectFromLibrary { .. }
                | ClientMessage::SetSwitchFade { .. }
                | ClientMessage::SetHotspotPassword { .. }
        )
    }
}

/// The projects of the server, shared by every device (building block
/// `projects`).
struct Projects {
    store: Mutex<ProjectStore>,
    folder: Folder,
    /// The newest project list; every connected device gets it.
    list: watch::Sender<Option<Arc<ServerMessage>>>,
}

impl Projects {
    fn store(&self) -> MutexGuard<'_, ProjectStore> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The project list with the files in the folder at this moment.
    // @req FR-152, FR-163
    fn listing(&self) -> Result<ServerMessage, ProjectError> {
        let store = self.store();
        let stored: Vec<(String, SystemTime)> = store
            .list()
            .into_iter()
            .map(|p| (p.name, p.changed))
            .collect();
        let files = self.folder.list()?;
        Ok(ServerMessage::Projects {
            projects: projects::listing(&stored, &files)
                .into_iter()
                .map(ProjectRow::from)
                .collect(),
            active: store.active(),
            switch_fade_ms: u32::try_from(store.switch_fade().as_millis()).unwrap_or(u32::MAX),
        })
    }
}

/// Runs reading, writing and checking of projects on a blocking worker,
/// never on the engine thread or the network threads (NFR-027).
// @req NFR-027
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, ProjectError> + Send + 'static,
) -> Result<T, ProjectError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| ProjectError::Io(e.to_string()))?
}

/// Sends the project list to every connected device.
async fn publish(projects: &Arc<Projects>) {
    let shared = projects.clone();
    match blocking(move || shared.listing()).await {
        Ok(list) => {
            projects.list.send_replace(Some(Arc::new(list)));
        }
        Err(error) => eprintln!("listing the projects failed: {error}"),
    }
}

#[derive(Clone)]
struct App {
    assets: Assets,
    engine: EngineHandle,
    projects: Option<Arc<Projects>>,
    /// The fixture library, searched here and never in the engine thread.
    library: Arc<RwLock<Arc<Library>>>,
    /// The master device and whether it is connected (ADR-0051).
    master: Arc<MasterRole>,
    /// The node list of the discovery (ADR-0031).
    nodes: Option<DiscoveryHandle>,
    /// The web port and the output interface (FR-045, FR-046).
    network: Option<Arc<NetworkControl>>,
    /// No NetworkManager, so no fallback hotspot (FR-1578).
    hotspot_unavailable: bool,
    /// The numbered states of this run (ADR-0170).
    publisher: Arc<Publisher>,
    /// What went to each device (FR-1507).
    traffic: Arc<Traffic>,
}

impl App {
    fn library(&self) -> Arc<Library> {
        self.library
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// Answers a question to the fixture library, for the asking device only.
// @req FR-171, FR-172, FR-174, NFR-030
async fn library_message(app: &App, message: ClientMessage) -> Result<ServerMessage, String> {
    let library = app.library();
    tokio::task::spawn_blocking(move || match message {
        ClientMessage::SearchLibrary { text } => Ok(ServerMessage::LibraryList {
            found: library.search(&text),
        }),
        ClientMessage::LibraryManufacturer { name } => Ok(ServerMessage::LibraryList {
            found: library.of_manufacturer(&name),
        }),
        ClientMessage::ListManufacturers => Ok(ServerMessage::Manufacturers {
            names: library.manufacturers(),
        }),
        ClientMessage::OpenFixtureType { key } => library
            .open(&key)
            .map(|t| ServerMessage::OpenedFixtureType {
                fixture_type: t.clone(),
            })
            .ok_or_else(|| format!("the library has no fixture type '{}'", key.name)),
        _ => Err("not a library message".into()),
    })
    .await
    .map_err(|e| e.to_string())?
}

/// A running web server; stops when dropped.
#[derive(Debug)]
pub struct WebServer {
    addr: SocketAddr,
    shutdown: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl WebServer {
    /// Starts serving the client from `assets` on `addr` (port 0: any free port).
    // @req FR-008
    pub fn start(addr: SocketAddr, assets: Assets, engine: EngineHandle) -> io::Result<Self> {
        Self::start_with(addr, assets, engine, Parts::default())
    }

    /// Like [`WebServer::start`], and sends the node list of `nodes` to
    /// every device and forwards their node commands.
    // @req FR-085, FR-086, FR-088
    pub fn start_with_nodes(
        addr: SocketAddr,
        assets: Assets,
        engine: EngineHandle,
        nodes: DiscoveryHandle,
    ) -> io::Result<Self> {
        Self::start_with(
            addr,
            assets,
            engine,
            Parts {
                nodes: Some(nodes),
                ..Parts::default()
            },
        )
    }

    /// Starts serving as [`WebServer::start`] with the optional parts.
    pub fn start_with(
        addr: SocketAddr,
        assets: Assets,
        engine: EngineHandle,
        parts: Parts,
    ) -> io::Result<Self> {
        let (projects, library, master) = match parts.projects {
            Some((store, folder)) => {
                let (list, _) = watch::channel(None);
                let library = Library::new(store.library());
                let master = MasterRole::new(store.master_device());
                let projects = Projects {
                    store: Mutex::new(store),
                    folder,
                    list,
                };
                (Some(Arc::new(projects)), library, master)
            }
            None => (
                None,
                Library::new(library::builtin()),
                MasterRole::new(None),
            ),
        };
        let network = parts
            .network
            .map(|options| Arc::new(NetworkControl::new(options, addr.ip())));
        Self::serve(
            addr,
            App {
                assets,
                engine,
                projects,
                library: Arc::new(RwLock::new(Arc::new(library))),
                master: Arc::new(master),
                nodes: parts.nodes,
                network,
                hotspot_unavailable: parts.hotspot_unavailable,
                publisher: Arc::default(),
                traffic: Arc::default(),
            },
        )
    }

    fn serve(addr: SocketAddr, app: App) -> io::Result<Self> {
        let listener = std::net::TcpListener::bind(addr)?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            // @req NFR-106
            .worker_threads(threads::budget(threads::cores()).web_workers)
            .max_blocking_threads(threads::budget(threads::cores()).blocking_threads)
            .on_thread_start(threads::lower_priority)
            .enable_all()
            .build()?;
        let (shutdown, stopped) = oneshot::channel::<()>();
        let supervised = app.clone();
        let network = app.network.clone();
        let router = Router::new()
            .route("/ws", get(connect))
            .route("/api/projects/{name}/file", get(download))
            .route("/api/projects/files", post(upload))
            .route("/api/library/files/{name}", post(import_fixture_file))
            .route("/api/about", get(about))
            .route("/api/hotspot", get(hotspot_password))
            .fallback(get(file))
            .with_state(app);
        if let Some(network) = &network {
            let _ = network.router.set(router.clone());
        }
        let port = addr.port();
        let thread = thread::Builder::new().name("web".into()).spawn(move || {
            runtime.block_on(async move {
                tokio::spawn(watch_master(supervised));
                let listener = tokio::net::TcpListener::from_std(listener).expect("listener");
                let stop = listen(router, listener, port);
                // Kept while the server runs: dropping it stops the listener.
                let _stop = match &network {
                    Some(network) => {
                        network.listeners().insert(port, stop);
                        None
                    }
                    None => Some(stop),
                };
                let _ = stopped.await;
            });
        })?;
        Ok(Self {
            addr,
            shutdown: Some(shutdown),
            thread: Some(thread),
        })
    }

    /// Starts serving as [`WebServer::start`], with the projects of `store`,
    /// the project folder and the project file endpoints (ADR-0037).
    // @req FR-008, FR-150, FR-151
    pub fn start_with_projects(
        addr: SocketAddr,
        assets: Assets,
        engine: EngineHandle,
        store: ProjectStore,
        folder: Folder,
    ) -> io::Result<Self> {
        Self::start_with(
            addr,
            assets,
            engine,
            Parts {
                projects: Some((store, folder)),
                ..Parts::default()
            },
        )
    }

    /// The address the server listens on.
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }
}

impl Drop for WebServer {
    fn drop(&mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// What Settings shows about the fallback hotspot.
#[derive(Clone, Debug, Serialize, TS)]
#[ts(export)]
pub struct HotspotPassword {
    /// `None` before this device has one.
    pub password: Option<String>,
    /// Whether this computer can open the fallback hotspot (FR-1578).
    pub available: bool,
}

// @req FR-1319, FR-1578
async fn hotspot_password(Shared(app): Shared<App>) -> axum::Json<HotspotPassword> {
    let password = match app.projects {
        Some(projects) => blocking(move || Ok::<_, ProjectError>(projects.store().hotspot()))
            .await
            .ok()
            .flatten()
            .map(|settings| settings.password().to_string()),
        None => None,
    };
    axum::Json(HotspotPassword {
        password,
        available: !app.hotspot_unavailable,
    })
}

// @req FR-1309
async fn about() -> axum::Json<About> {
    axum::Json(licences::about())
}

// @req FR-008
async fn file(Shared(app): Shared<App>, uri: Uri) -> Response {
    let path = match uri.path().trim_start_matches('/') {
        "" => "index.html",
        path => path,
    };
    match app.assets.load(path) {
        Some(body) => {
            let mime = mime_type(path);
            ([(header::CONTENT_TYPE, mime)], body).into_response()
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

fn mime_type(path: &str) -> &'static str {
    match path.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("ico") => "image/x-icon",
        Some("json") => "application/json",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

async fn connect(
    Shared(app): Shared<App>,
    port: Option<axum::Extension<ListenPort>>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    if !allowed(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let port = port.map(|p| p.0.0);
    // @req FR-1500
    upgrade
        .protocols([CHANGES_PROTOCOL])
        .on_upgrade(move |socket| session(socket, app, port))
}

/// The value of a `Content-Disposition` header that saves `project_name` as
/// a project file.
fn attachment(project_name: &str) -> String {
    let file_name = projects::file_name(project_name);
    let plain: String = file_name
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let encoded: String = file_name
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    format!("attachment; filename=\"{plain}\"; filename*=UTF-8''{encoded}")
}

fn refused(error: &ProjectError) -> Response {
    let status = match error {
        ProjectError::Unknown { .. } => StatusCode::NOT_FOUND,
        ProjectError::TooLarge { .. } => StatusCode::PAYLOAD_TOO_LARGE,
        ProjectError::Io(_) => StatusCode::INTERNAL_SERVER_ERROR,
        _ => StatusCode::UNPROCESSABLE_ENTITY,
    };
    (status, error.to_string()).into_response()
}

/// Delivers a project as a project file (ADR-0037).
// @req FR-150, NFR-028
async fn download(
    Shared(app): Shared<App>,
    UrlPath(name): UrlPath<String>,
    headers: HeaderMap,
) -> Response {
    if !allowed(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(projects) = app.projects.clone() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let state = app.engine.state().borrow().clone();
    let result = blocking(move || {
        let mut store = projects.store();
        if store.active().as_deref() == Some(name.as_str()) {
            store.save_state(&state)?;
        }
        let project = store.load(&name)?;
        Ok((project.name.clone(), projects::to_file(&project)?))
    })
    .await;
    match result {
        Ok((name, file)) => (
            [
                (header::CONTENT_TYPE, "application/json".to_string()),
                (header::CONTENT_DISPOSITION, attachment(&name)),
            ],
            file,
        )
            .into_response(),
        Err(error) => refused(&error),
    }
}

/// Stores an uploaded project file in the project folder (ADR-0037); a body
/// over 50 MB is refused before it is read.
// @req FR-151, NFR-011, NFR-026, NFR-028
async fn upload(Shared(app): Shared<App>, headers: HeaderMap, body: Body) -> Response {
    if !allowed(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(projects) = app.projects.clone() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let length = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    if let Some(bytes) = length.filter(|&l| l > MAX_FILE_BYTES as u64) {
        let bytes = usize::try_from(bytes).unwrap_or(usize::MAX);
        return refused(&ProjectError::TooLarge { bytes });
    }
    let Ok(bytes) = axum::body::to_bytes(body, MAX_FILE_BYTES).await else {
        return refused(&ProjectError::TooLarge {
            bytes: MAX_FILE_BYTES + 1,
        });
    };
    let shared = projects.clone();
    match blocking(move || shared.folder.store_upload(&bytes)).await {
        Ok(entry) => {
            publish(&projects).await;
            let body = serde_json::json!({ "file_name": entry.file_name }).to_string();
            (
                StatusCode::CREATED,
                [(header::CONTENT_TYPE, "application/json")],
                body,
            )
                .into_response()
        }
        Err(error) => refused(&error),
    }
}

/// Imports an uploaded fixture file into the library of the server
/// (ADR-0037, ADR-0069, ADR-0070); answers with the key of the imported
/// type, or refuses with the file name and the reason. A body over 50 MB is
/// refused before it is read. The file is read on a blocking worker, never
/// in the engine (NFR-011).
// @req FR-021, FR-022, FR-023, FR-024, FR-025, NFR-011, NFR-010
async fn import_fixture_file(
    Shared(app): Shared<App>,
    UrlPath(name): UrlPath<String>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    if !allowed(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(projects) = app.projects.clone() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let too_large = || {
        let reason = format!(
            "{name}: the file has more than {} MB",
            MAX_FILE_BYTES / (1024 * 1024)
        );
        (StatusCode::PAYLOAD_TOO_LARGE, reason).into_response()
    };
    let length = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    if length.is_some_and(|l| l > MAX_FILE_BYTES as u64) {
        return too_large();
    }
    let Ok(bytes) = axum::body::to_bytes(body, MAX_FILE_BYTES).await else {
        return too_large();
    };
    let shared = projects.clone();
    let result = blocking(move || {
        let fixture_type =
            import::read(&name, &bytes).map_err(|r| ProjectError::Refused(r.to_string()))?;
        let mut store = shared.store();
        store
            .import_fixture_type(&fixture_type)
            .map_err(|error| match error {
                ProjectError::Refused(reason) => ProjectError::Refused(format!("{name}: {reason}")),
                other => other,
            })?;
        Ok((fixture_type.key(), store.library()))
    })
    .await;
    match result {
        Ok((key, types)) => {
            *app.library.write().unwrap_or_else(PoisonError::into_inner) =
                Arc::new(Library::new(types.clone()));
            if let Err(error) = app.engine.execute(Command::SetLibrary { types }).await {
                eprintln!(
                    "the imported fixture type did not reach the engine: {}",
                    error.0
                );
            }
            let body = serde_json::to_string(&key).unwrap_or_default();
            (
                StatusCode::CREATED,
                [(header::CONTENT_TYPE, "application/json")],
                body,
            )
                .into_response()
        }
        Err(error) => refused(&error),
    }
}

/// Carries out a project message; returns the answer for this device only,
/// and sends the changed project list to every device.
// @req FR-152, FR-153, FR-154, FR-155, FR-160, FR-161, FR-162, FR-164, FR-165
async fn project_message(
    app: &App,
    message: ClientMessage,
) -> Result<Option<ServerMessage>, String> {
    let Some(projects) = app.projects.clone() else {
        return Err("this server keeps no projects".into());
    };
    let state = app.engine.state().borrow().clone();
    let shared = projects.clone();
    let mut command = None;
    let mut notice = None;
    match message {
        ClientMessage::ListProjects => {
            let list = blocking(move || shared.listing()).await;
            return list.map(Some).map_err(|e| e.to_string());
        }
        ClientMessage::SwitchProject { name } => {
            let (project, fade) = blocking(move || {
                let mut store = shared.store();
                store.save_state(&state)?;
                let project = store.set_active(&name)?;
                Ok((project, store.switch_fade()))
            })
            .await
            .map_err(|e| e.to_string())?;
            command = Some(Command::LoadProject {
                project: Box::new(project),
                fade,
            });
        }
        ClientMessage::ImportProject {
            file_name,
            outputs,
            on_clash,
        } => {
            let (reload, left_out) = blocking(move || {
                let project = shared.folder.read(&file_name)?;
                // Storing drops them, so they are kept for the message.
                // @req FR-225
                let messages = project.load_messages.clone();
                let mut store = shared.store();
                store.save_state(&state)?;
                let name = store.import(project, outputs, on_clash)?;
                if store.active().as_deref() != Some(name.as_str()) {
                    return Ok((None, messages));
                }
                let mut stored = store.load(&name)?;
                stored.load_messages = messages;
                Ok((Some((stored, store.switch_fade())), Vec::new()))
            })
            .await
            .map_err(|e| e.to_string())?;
            notice = (!left_out.is_empty()).then(|| ServerMessage::Error {
                message: left_out.join(" "),
            });
            command = reload.map(|(project, fade)| Command::LoadProject {
                project: Box::new(project),
                fade,
            });
        }
        ClientMessage::CreateProject { name } => {
            blocking(move || shared.store().create(&name))
                .await
                .map_err(|e| e.to_string())?;
            // @req FR-205
            command = Some(Command::SetGrandMaster {
                level: Percent(100.0),
            });
        }
        // The open show and its grand master stay as they are.
        // @req FR-1631, US-909
        ClientMessage::AddDemoProject => {
            blocking(move || shared.store().add_demo())
                .await
                .map_err(|e| e.to_string())?;
        }
        ClientMessage::RenameProject { from, to } => {
            let renamed = blocking(move || {
                let mut store = shared.store();
                let was_active = store.active().as_deref() == Some(from.as_str());
                if was_active {
                    store.save_state(&state)?;
                }
                store.rename(&from, &to)?;
                Ok(if was_active { store.active() } else { None })
            })
            .await
            .map_err(|e| e.to_string())?;
            command = renamed.map(|name| Command::SetProjectName { name });
        }
        ClientMessage::DeleteProject { name } => {
            blocking(move || shared.store().delete(&name))
                .await
                .map_err(|e| e.to_string())?;
        }
        // @req FR-821
        ClientMessage::ListEffectLibrary => {
            return effect_library(shared).await.map(Some);
        }
        ClientMessage::SaveEffectToLibrary { name } => {
            let definition = state
                .effects
                .definitions
                .iter()
                .find(|d| d.name == name)
                .cloned()
                .ok_or_else(|| format!("there is no effect '{name}'"))?;
            let store = shared.clone();
            blocking(move || store.store().save_effect(&definition))
                .await
                .map_err(|e| e.to_string())?;
            return effect_library(shared).await.map(Some);
        }
        // @req FR-845
        ClientMessage::DeleteEffectFromLibrary { name, confirmed } => {
            if !confirmed {
                return Err(format!("deleting '{name}' needs a confirmation"));
            }
            let store = shared.clone();
            blocking(move || store.store().delete_effect(&name))
                .await
                .map_err(|e| e.to_string())?;
            return effect_library(shared).await.map(Some);
        }
        ClientMessage::CopyEffectFromLibrary { name, to } => {
            let mut definition = blocking(move || shared.store().library_effect(&name))
                .await
                .map_err(|e| e.to_string())?;
            definition.name = to.trim().to_string();
            command = Some(Command::AddEffectDefinition {
                definition: Box::new(definition),
            });
        }
        ClientMessage::AddToLibrary { project, type_name } => {
            let types = blocking(move || {
                let mut store = shared.store();
                if store.active().as_deref() == Some(project.as_str()) {
                    store.save_state(&state)?;
                }
                store.add_to_library(&project, &type_name)?;
                Ok(store.library())
            })
            .await
            .map_err(|e| e.to_string())?;
            *app.library.write().unwrap_or_else(PoisonError::into_inner) =
                Arc::new(Library::new(types.clone()));
            command = Some(Command::SetLibrary { types });
        }
        ClientMessage::SetSwitchFade { fade_ms } => {
            let fade = Duration::from_millis(u64::from(fade_ms));
            blocking(move || shared.store().set_switch_fade(fade))
                .await
                .map_err(|e| e.to_string())?;
        }
        // @req FR-1318, FR-1550
        ClientMessage::SetHotspotPassword { password } => {
            let settings = HotspotSettings::new(&password).map_err(|e| e.0)?;
            blocking(move || shared.store().set_hotspot(&settings))
                .await
                .map_err(|e| e.to_string())?;
        }
        _ => return Err("not a project message".into()),
    }
    if let Some(command) = command {
        app.engine.execute(command).await.map_err(|e| e.0)?;
    }
    publish(&projects).await;
    Ok(notice)
}

/// The names of the definitions of the effect library.
// @req FR-821
async fn effect_library(projects: Arc<Projects>) -> Result<ServerMessage, String> {
    blocking(move || projects.store().effect_library())
        .await
        .map(|names| ServerMessage::EffectLibrary { names })
        .map_err(|e| e.to_string())
}

/// Whether a WebSocket request comes from a page this server delivered under
/// an accepted host name (ADR-0020).
// @req NFR-010
fn allowed(headers: &HeaderMap) -> bool {
    let Some(host) = headers.get(header::HOST).and_then(|h| h.to_str().ok()) else {
        return false;
    };
    if !accepted_host(host) {
        return false;
    }
    match headers.get(header::ORIGIN) {
        // Browsers always send an origin; other programs on the trusted
        // network (ADR-0017) may leave it out.
        None => true,
        Some(origin) => origin
            .to_str()
            .ok()
            .and_then(|o| o.split_once("://"))
            .is_some_and(|(_, authority)| authority.eq_ignore_ascii_case(host)),
    }
}

/// IP addresses, `localhost` and names in the `.local` domain.
fn accepted_host(host: &str) -> bool {
    let name = if let Some(rest) = host.strip_prefix('[') {
        return rest
            .split(']')
            .next()
            .is_some_and(|ip| ip.parse::<std::net::Ipv6Addr>().is_ok());
    } else {
        host.rsplit_once(':').map_or(host, |(name, _)| name)
    };
    let name = name.to_ascii_lowercase();
    name.parse::<std::net::Ipv4Addr>().is_ok() || name == "localhost" || name.ends_with(".local")
}

/// The subprotocol of a device that applies changes of the state (ADR-0170).
const CHANGES_PROTOCOL: &str = "dmx-changes";

/// How often a device that watches the traffic gets it (FR-1507).
const TRAFFIC_EVERY: Duration = Duration::from_secs(1);

/// How often a device that watches Signal flow gets its report, at most.
const REPORT_EVERY: Duration = Duration::from_millis(100);
/// The frames of a test run of an effect (FR-999).
const PREVIEW_EVERY: Duration = Duration::from_millis(50);

/// How often the server checks whether a device has gone silent.
const CHECK_EVERY: Duration = Duration::from_millis(250);

/// After how long without a message, not even a ping, a device has lost its
/// connection (FR-210, Q-196).
const SILENCE: Duration = Duration::from_secs(5);

/// Gives every connection its own number, so that the engine knows which
/// device holds a flash.
static NEXT_DEVICE: AtomicU64 = AtomicU64::new(1);

/// Serves one device; when its connection ends, for whatever reason, the
/// flashes it holds end with it.
// @req FR-210
async fn session(socket: WebSocket, app: App, port: Option<u16>) {
    // @req FR-046
    if let Some(port) = port {
        confirm_network(&app, port).await;
    }
    let device = NEXT_DEVICE.fetch_add(1, Ordering::Relaxed);
    let engine = app.engine.clone();
    let master = app.master.clone();
    let traffic = app.traffic.clone();
    traffic.join(device);
    serve(socket, app, device).await;
    traffic.leave(device);
    engine.send(Command::ReleaseFlashes { holder: device });
    master.leave(device);
}

/// Has the engine apply `command` and keeps a changed output setting in the
/// show file.
// @req FR-1180, FR-1182
async fn execute(app: &App, command: Command) -> Result<(), String> {
    let frame_rate = match command {
        Command::SetFrameRate { frame_rate } => Some(frame_rate),
        _ => None,
    };
    let sparse_send = match command {
        Command::SetSparseSend { on } => Some(on),
        _ => None,
    };
    app.engine.execute(command).await.map_err(|e| e.0)?;
    if frame_rate.is_none() && sparse_send.is_none() {
        return Ok(());
    }
    let Some(projects) = app.projects.clone() else {
        return Ok(());
    };
    blocking(move || {
        let mut store = projects.store();
        let mut settings = store.output_settings();
        settings.frame_rate = frame_rate.unwrap_or(settings.frame_rate);
        settings.sparse_send = sparse_send.unwrap_or(settings.sparse_send);
        store.set_output_settings(&settings)
    })
    .await
    .map_err(|e| e.to_string())
}

/// A report that was asked for and is not finished yet.
type Pending<T> = Option<Pin<Box<dyn Future<Output = Result<T, EngineError>> + Send>>>;

/// Waits for the pending report; never finishes while none is pending.
async fn finished<T>(pending: &mut Pending<T>) -> Result<T, EngineError> {
    match pending {
        Some(report) => report.as_mut().await,
        None => std::future::pending().await,
    }
}

/// Where the engine answers a move.
type MoveReply = oneshot::Receiver<Result<(), EngineError>>;

/// How many moves of a device wait for the engine at most.
const MOVES_WAITING: usize = 64;

/// The answer to the oldest of `moves`; never finishes while there is none.
async fn first_reply(moves: &mut VecDeque<MoveReply>) -> Result<(), String> {
    match moves.front_mut() {
        Some(reply) => match reply.await {
            Ok(result) => result.map_err(|e| e.0),
            Err(_) => Err("the engine has stopped".into()),
        },
        None => std::future::pending().await,
    }
}

/// Sends the state on every change and forwards the device's commands.
// @req FR-001, FR-004, FR-009, FR-048, FR-065, NFR-004
async fn serve(socket: WebSocket, app: App, device: u64) {
    // @req FR-1500: only a device that asks for it gets changes.
    let applies = socket.protocol().is_some();
    let mut socket = DeviceSocket {
        socket,
        traffic: app.traffic.clone(),
        device,
    };
    let mut state = app.engine.state();
    state.borrow_and_update();
    // The state goes out first, before any answer to the device's messages.
    // @req FR-1501
    let (mut feed, first) = Feed::new(app.publisher.clone(), &state, applies);
    if socket.text(&first, true).await.is_err() {
        return;
    }
    // Whether the device watches the traffic (FR-1507).
    // The moves the engine has not answered yet, oldest first. They are not
    // waited for one by one, so that one frame takes all that arrived.
    let mut moves: VecDeque<MoveReply> = VecDeque::new();
    let mut traffic_watched = false;
    let mut traffic_reports = tokio::time::interval(TRAFFIC_EVERY);
    let mut lists = app.projects.as_ref().map(|p| p.list.subscribe());
    // @req FR-085, FR-087, FR-088, FR-090, NFR-014
    let mut node_lists = app.nodes.as_ref().map(DiscoveryHandle::nodes);
    if let Some(lists) = node_lists.as_mut() {
        let nodes = lists.borrow_and_update().as_ref().clone();
        if send(&mut socket, &ServerMessage::Nodes { nodes })
            .await
            .is_err()
        {
            return;
        }
    }
    // @req FR-045, FR-046
    let mut network_changes = app.network.as_ref().map(|n| n.changed.subscribe());
    if let Some(network) = &app.network {
        network_changes.as_mut().map(|c| c.borrow_and_update());
        let status = network.status();
        if send(&mut socket, &ServerMessage::Network { status })
            .await
            .is_err()
        {
            return;
        }
    }
    // @req FR-210
    // The device pings every second. A device that sends nothing, not even a
    // ping, for `SILENCE` has lost its connection, and its flashes end
    // (Q-196).
    let mut checks = tokio::time::interval(CHECK_EVERY);
    let mut heard = tokio::time::Instant::now();
    let mut released = false;
    // What the device watches in Signal flow, and the report it got last
    // (ADR-0060: at most 10 reports per second).
    let mut watching: Option<FlowQuery> = None;
    let mut last_report: Option<FlowReport> = None;
    let mut reports = tokio::time::interval(REPORT_EVERY);
    reports.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut flow_due: Pending<FlowReport> = None;
    // The universe the device watches in the Channels view, and the report
    // it got last (ADR-0072).
    let mut channels_of: Option<u16> = None;
    let mut last_channels: Option<ChannelsReport> = None;
    let mut channel_reports = tokio::time::interval(REPORT_EVERY);
    channel_reports.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut channels_due: Pending<ChannelsReport> = None;
    // The values the device watches for its Live page, and the report it got
    // last (ADR-0120: at most 10 reports per second, only on change).
    // @req FR-1468, NFR-090
    let mut watched: Option<ValuesQuery> = None;
    let mut last_values: Option<ValuesReport> = None;
    let mut value_reports = tokio::time::interval(REPORT_EVERY);
    value_reports.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut values_due: Pending<ValuesReport> = None;
    // The definition the device test runs, and the memory of that run.
    // @req FR-999
    let mut tested: Option<EffectPreviewQuery> = None;
    let mut preview = Preview::default();
    let mut follow = Follow::default();
    let mut previewed = tokio::time::Instant::now();
    let mut preview_frames = tokio::time::interval(PREVIEW_EVERY);
    // @req FR-073, FR-076
    // The device ID this device named itself with, and the master status it
    // was sent last.
    let mut roles = app.master.changed.subscribe();
    let mut named: Option<String> = None;
    let mut shown: Option<Shown> = None;
    loop {
        tokio::select! {
            // Reports are built on the report thread (ADR-0128); the device
            // is served while one is being built, and a cycle that passes
            // meanwhile is left out.
            // @req FR-1184, FR-1185
            _ = reports.tick(), if watching.is_some() && flow_due.is_none() => {
                let Some(query) = watching.clone() else { continue };
                let engine = app.engine.clone();
                flow_due = Some(Box::pin(async move { engine.report(query).await }));
            }
            report = finished(&mut flow_due), if flow_due.is_some() => {
                flow_due = None;
                let Ok(report) = report else { return };
                if last_report.as_ref() != Some(&report) {
                    last_report = Some(report.clone());
                    if send(&mut socket, &ServerMessage::Flow { report }).await.is_err() {
                        return;
                    }
                }
            }
            _ = value_reports.tick(), if watched.is_some() && values_due.is_none() => {
                let Some(query) = watched.clone() else { continue };
                let engine = app.engine.clone();
                values_due = Some(Box::pin(async move { engine.values(query).await }));
            }
            report = finished(&mut values_due), if values_due.is_some() => {
                values_due = None;
                let Ok(report) = report else { return };
                if last_values.as_ref() != Some(&report) {
                    last_values = Some(report.clone());
                    if send(&mut socket, &ServerMessage::Values { report }).await.is_err() {
                        return;
                    }
                }
            }
            // @req FR-999
            _ = preview_frames.tick(), if tested.is_some() => {
                let Some(query) = &tested else { continue };
                let dt = previewed.elapsed().as_secs_f64().min(1.0);
                previewed = tokio::time::Instant::now();
                // A copy, so that the state is not held while sending.
                let report = {
                    let current = state.borrow();
                    current
                        .effects
                        .definitions
                        .iter()
                        .find(|d| d.name == query.definition)
                        .and_then(|definition| {
                            preview
                                .report(
                                    definition,
                                    &current.shown_colours,
                                    current.show_tempo,
                                    &query.inputs,
                                    dt,
                                )
                                .ok()
                        })
                };
                if let Some(report) = report
                    && send(&mut socket, &ServerMessage::EffectPreview { report }).await.is_err()
                {
                    return;
                }
            }
            // @req FR-337, NFR-042
            _ = channel_reports.tick(), if channels_of.is_some() && channels_due.is_none() => {
                let Some(universe) = channels_of else { continue };
                let engine = app.engine.clone();
                channels_due = Some(Box::pin(async move { engine.channels(universe).await }));
            }
            report = finished(&mut channels_due), if channels_due.is_some() => {
                channels_due = None;
                let Ok(report) = report else { return };
                if last_channels.as_ref() != Some(&report) {
                    last_channels = Some(report.clone());
                    if send(&mut socket, &ServerMessage::Channels { report }).await.is_err() {
                        return;
                    }
                }
            }
            done = first_reply(&mut moves), if !moves.is_empty() => {
                moves.pop_front();
                if let Err(message) = done
                    && send(&mut socket, &ServerMessage::Error { message }).await.is_err()
                {
                    return;
                }
            }
            // @req FR-1507
            _ = traffic_reports.tick(), if traffic_watched => {
                let devices = app.traffic.report(device);
                if send(&mut socket, &ServerMessage::Traffic { devices }).await.is_err() {
                    return;
                }
            }
            changed = roles.changed() => {
                if changed.is_err() {
                    return;
                }
                roles.borrow_and_update();
                if show_master(&mut socket, &app, named.as_deref(), &mut shown).await.is_err() {
                    return;
                }
            }
            _ = checks.tick() => {
                if !released && heard.elapsed() >= SILENCE {
                    released = true;
                    app.engine.send(Command::ReleaseFlashes { holder: device });
                }
            }
            changed = state.changed() => {
                if changed.is_err() {
                    return;
                }
                let current = state.borrow_and_update().clone();
                feed.changed();
                // Told before the state, so that the editor can follow.
                // @req FR-999
                if let Some(query) = &mut tested {
                    let from = query.definition.clone();
                    if let Followed::Moved(to) = follow.find(&current.effects.definitions, &from) {
                        let to = to.map(str::to_string);
                        match &to {
                            Some(to) => query.definition.clone_from(to),
                            None => tested = None,
                        }
                        let moved = ServerMessage::EffectPreviewMoved { from, to };
                        if send(&mut socket, &moved).await.is_err() {
                            return;
                        }
                    }
                }
            }
            // At most one update in 50 ms, and the full state every 10 s.
            // @req FR-1503, FR-1504
            _ = tokio::time::sleep_until(feed.due()) => {
                if let Some((text, full)) = feed.take(&state)
                    && socket.text(&text, full).await.is_err()
                {
                    return;
                }
                // The master timeout or the fallback look may have changed.
                if show_master(&mut socket, &app, named.as_deref(), &mut shown).await.is_err() {
                    return;
                }
            }
            changed = async {
                match node_lists.as_mut() {
                    Some(list) => list.changed().await,
                    None => std::future::pending().await,
                }
            } => {
                if changed.is_err() {
                    node_lists = None;
                    continue;
                }
                let nodes = match node_lists.as_mut() {
                    Some(list) => list.borrow_and_update().as_ref().clone(),
                    None => continue,
                };
                if send(&mut socket, &ServerMessage::Nodes { nodes }).await.is_err() {
                    return;
                }
            }
            changed = async {
                match network_changes.as_mut() {
                    Some(changes) => changes.changed().await,
                    None => std::future::pending().await,
                }
            } => {
                if changed.is_err() {
                    network_changes = None;
                    continue;
                }
                network_changes.as_mut().map(|c| c.borrow_and_update());
                let Some(network) = &app.network else { continue };
                let status = network.status();
                if send(&mut socket, &ServerMessage::Network { status }).await.is_err() {
                    return;
                }
            }
            changed = async {
                match lists.as_mut() {
                    Some(list) => list.changed().await,
                    None => std::future::pending().await,
                }
            } => {
                if changed.is_err() {
                    lists = None;
                    continue;
                }
                let list = lists.as_mut().and_then(|l| l.borrow_and_update().clone());
                if let Some(list) = list
                    && send(&mut socket, &list).await.is_err()
                {
                    return;
                }
            }
            incoming = socket.socket.recv() => {
                let Some(Ok(message)) = incoming else { return };
                heard = tokio::time::Instant::now();
                released = false;
                // @req FR-075
                app.master.heard(device);
                let Message::Text(text) = message else { continue };
                let parsed = serde_json::from_str::<ClientMessage>(&text);
                // Anything else is handled after the moves before it, and
                // only so many of those wait for the engine.
                let follows_moves = match &parsed {
                    Ok(ClientMessage::Ping) => false,
                    Ok(message) => !message.is_move() || moves.len() >= MOVES_WAITING,
                    Err(_) => true,
                };
                while follows_moves && !moves.is_empty() {
                    let done = first_reply(&mut moves).await;
                    moves.pop_front();
                    if let Err(message) = done
                        && send(&mut socket, &ServerMessage::Error { message }).await.is_err()
                    {
                        return;
                    }
                }
                let result = match parsed {
                    Ok(ClientMessage::Ping) => continue,
                    // @req FR-1501, FR-1502
                    Ok(ClientMessage::SendState) => {
                        feed.want_full();
                        continue;
                    }
                    // @req FR-1507
                    Ok(ClientMessage::WatchTraffic { on }) => {
                        traffic_watched = on;
                        traffic_reports.reset_immediately();
                        continue;
                    }
                    // @req FR-374
                    Ok(ClientMessage::WatchFlow { query }) => {
                        watching = query;
                        flow_due = None;
                        last_report = None;
                        continue;
                    }
                    // @req FR-337
                    Ok(ClientMessage::WatchChannels { universe }) => {
                        channels_of = universe;
                        channels_due = None;
                        last_channels = None;
                        channel_reports.reset_immediately();
                        continue;
                    }
                    // @req FR-904, FR-1468
                    Ok(ClientMessage::WatchValues { query }) => {
                        // A page that changes its query is answered at once,
                        // yet no oftener than every interval.
                        let first = watched.is_none();
                        watched = query;
                        values_due = None;
                        last_values = None;
                        if first {
                            value_reports.reset_immediately();
                        }
                        continue;
                    }
                    // @req FR-999
                    Ok(ClientMessage::WatchEffect { preview: query }) => {
                        if tested.as_ref().map(|t| &t.definition)
                            != query.as_ref().map(|q| &q.definition)
                        {
                            preview = Preview::default();
                            follow = Follow::default();
                            previewed = tokio::time::Instant::now();
                            preview_frames.reset_immediately();
                        }
                        tested = query;
                        // Seen now, so that a later rename is noticed.
                        if let Some(query) = &tested {
                            follow.find(&state.borrow().effects.definitions, &query.definition);
                        }
                        continue;
                    }
                    // @req FR-072, FR-079
                    Ok(ClientMessage::Hello { device_id }) => {
                        match master_message(&app, device, ClientMessage::Hello { device_id }).await {
                            Ok(id) => {
                                app.traffic.name(device, &id);
                                named = Some(id);
                                if show_master(&mut socket, &app, named.as_deref(), &mut shown)
                                    .await
                                    .is_err()
                                {
                                    return;
                                }
                                Ok(None)
                            }
                            Err(error) => Err(error),
                        }
                    }
                    // @req FR-074
                    Ok(ClientMessage::TakeMaster) => match &named {
                        Some(id) => take_master(&app, id).await.map(|()| None),
                        None => Err("this device has to name itself with Hello first".into()),
                    },
                    // @req FR-086, FR-088
                    Ok(ClientMessage::AddNode { address }) => match &app.nodes {
                        Some(nodes) => nodes.add(&address).map(|()| None).map_err(|e| e.0),
                        None => Err("this server has no node list".into()),
                    },
                    Ok(ClientMessage::ConfirmNode { id }) => match &app.nodes {
                        Some(nodes) => nodes.confirm(&id).map(|()| None).map_err(|e| e.0),
                        None => Err("this server has no node list".into()),
                    },
                    // @req FR-045, FR-046
                    Ok(ClientMessage::SetNetwork { settings }) => {
                        set_network(&app, settings).await.map(|()| None)
                    }
                    // @req FR-050
                    Ok(ClientMessage::SetHostName { name }) => {
                        set_host_name(&app, &name).await.map(|()| None)
                    }
                    Ok(message) if message.is_project_message() => {
                        project_message(&app, message).await
                    }
                    Ok(message) if message.is_library_message() => {
                        library_message(&app, message).await.map(Some)
                    }
                    Ok(message) if message.is_move() => match Command::try_from(message) {
                        Ok(mut command) => {
                            // @req FR-210
                            command.held_by(device);
                            moves.push_back(app.engine.submit(command));
                            continue;
                        }
                        Err(error) => Err(error.0),
                    },
                    Ok(message) => match Command::try_from(message) {
                        Ok(mut command) => {
                            // @req FR-210
                            command.held_by(device);
                            execute(&app, command).await.map(|()| None)
                        }
                        Err(error) => Err(error.0),
                    },
                    Err(error) => Err(format!("unreadable message: {error}")),
                };
                let answer = match result {
                    Ok(None) => continue,
                    Ok(Some(answer)) => answer,
                    Err(message) => ServerMessage::Error { message },
                };
                if send(&mut socket, &answer).await.is_err() {
                    return;
                }
            }
        }
    }
}

/// The master device and the connections of the named devices, shared by
/// every session (ADR-0051).
struct MasterRole {
    inner: Mutex<MasterState>,
    /// Counts changes of the role or of the countdown, so that every session
    /// sends its device its new status.
    changed: watch::Sender<u64>,
}

#[derive(Debug, Default)]
struct MasterState {
    /// The device ID of the master device.
    device: Option<String>,
    /// The named sessions: their device ID and when they were last heard.
    sessions: HashMap<u64, (String, tokio::time::Instant)>,
    /// Since when the master device has had no connection, while the master
    /// timeout runs.
    lost_since: Option<tokio::time::Instant>,
    /// Whether the fallback look was activated for the current loss.
    fired: bool,
}

/// What a device was told about its master role: whether it is the master
/// device and when the fallback look is due.
type Shown = (bool, Option<tokio::time::Instant>);

impl MasterRole {
    /// The role with the master device kept from before a restart; its
    /// countdown starts at once (Q-185).
    // @req FR-079
    fn new(device: Option<String>) -> Self {
        let lost_since = device.as_ref().map(|_| tokio::time::Instant::now());
        Self {
            inner: Mutex::new(MasterState {
                device,
                lost_since,
                ..MasterState::default()
            }),
            changed: watch::channel(0).0,
        }
    }

    fn lock(&self) -> MutexGuard<'_, MasterState> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn notify(&self) {
        self.changed
            .send_modify(|count| *count = count.wrapping_add(1));
    }

    /// Notes that the session `session` sent a message.
    fn heard(&self, session: u64) {
        if let Some((_, heard)) = self.lock().sessions.get_mut(&session) {
            *heard = tokio::time::Instant::now();
        }
    }

    /// Forgets the session `session` when its connection ends.
    fn leave(&self, session: u64) {
        if self.lock().sessions.remove(&session).is_some() {
            self.notify();
        }
    }

    /// Names the session `session` by `device_id`; the first device becomes
    /// the master device when none is known, kept in `projects`.
    // @req FR-072, FR-079
    fn hello(
        &self,
        session: u64,
        device_id: &str,
        projects: Option<&Projects>,
    ) -> Result<(), ProjectError> {
        let mut role = self.lock();
        role.sessions.insert(
            session,
            (device_id.to_string(), tokio::time::Instant::now()),
        );
        if role.device.is_none() {
            if let Some(projects) = projects {
                projects.store().set_master_device(device_id)?;
            }
            role.device = Some(device_id.to_string());
            role.lost_since = None;
            role.fired = false;
        }
        drop(role);
        self.notify();
        Ok(())
    }

    /// Makes `device_id` the master device, kept in `projects`; a running
    /// countdown ends and the look stays.
    // @req FR-074, FR-079
    fn take(&self, device_id: &str, projects: Option<&Projects>) -> Result<(), ProjectError> {
        let mut role = self.lock();
        if let Some(projects) = projects {
            projects.store().set_master_device(device_id)?;
        }
        role.device = Some(device_id.to_string());
        role.lost_since = None;
        role.fired = false;
        drop(role);
        self.notify();
        Ok(())
    }
}

impl MasterState {
    /// Whether a session of the master device is open and has been heard
    /// within `SILENCE`: the app-level ping of FR-210 (ADR-0051 addendum).
    fn connected(&self) -> bool {
        let Some(master) = &self.device else {
            return false;
        };
        self.sessions
            .values()
            .any(|(id, heard)| id == master && heard.elapsed() < SILENCE)
    }

    /// What the device `device_id` shows: whether it is the master device,
    /// and when the fallback look is due while the master device is away.
    // @req FR-073, FR-076
    fn shown(&self, device_id: &str, timeout: Option<Duration>) -> Shown {
        let master = self.device.as_deref() == Some(device_id);
        let due = match (self.lost_since, timeout) {
            (Some(lost), Some(timeout)) if !master && !self.fired => Some(lost + timeout),
            _ => None,
        };
        (master, due)
    }
}

/// The master timeout that counts: none while it is off or while no
/// fallback look is chosen (Q-270).
fn effective_timeout(app: &App) -> Option<Duration> {
    let state = app.engine.state();
    let state = state.borrow();
    state
        .master_timeout_s
        .filter(|_| state.fallback.is_some())
        .map(|s| Duration::from_secs(u64::from(s)))
}

/// Names the session `session` with the device ID of a `Hello`; gives the
/// checked device ID back.
async fn master_message(app: &App, session: u64, message: ClientMessage) -> Result<String, String> {
    let ClientMessage::Hello { device_id } = message else {
        return Err("not a master message".into());
    };
    let device_id = device_id.trim().to_string();
    if device_id.is_empty() || device_id.chars().count() > MAX_DEVICE_ID {
        return Err(format!("a device ID has 1 to {MAX_DEVICE_ID} characters"));
    }
    let master = app.master.clone();
    let projects = app.projects.clone();
    let id = device_id.clone();
    blocking(move || master.hello(session, &id, projects.as_deref()))
        .await
        .map_err(|e| e.to_string())?;
    Ok(device_id)
}

/// Makes the device `device_id` the master device.
async fn take_master(app: &App, device_id: &str) -> Result<(), String> {
    let master = app.master.clone();
    let projects = app.projects.clone();
    let id = device_id.to_string();
    blocking(move || master.take(&id, projects.as_deref()))
        .await
        .map_err(|e| e.to_string())
}

/// The longest device ID a device may name itself with.
const MAX_DEVICE_ID: usize = 100;

/// Sends the named device its master status if it changed since `shown`.
// @req FR-073, FR-076
async fn show_master(
    socket: &mut DeviceSocket,
    app: &App,
    named: Option<&str>,
    shown: &mut Option<Shown>,
) -> Result<(), axum::Error> {
    let Some(device_id) = named else {
        return Ok(());
    };
    let timeout = effective_timeout(app);
    let now = app.master.lock().shown(device_id, timeout);
    if *shown == Some(now) {
        return Ok(());
    }
    *shown = Some(now);
    let (master, due) = now;
    let fallback_in_ms = due.map(|due| {
        let left = due.saturating_duration_since(tokio::time::Instant::now());
        u32::try_from(left.as_millis()).unwrap_or(u32::MAX)
    });
    send(
        socket,
        &ServerMessage::Master {
            master,
            fallback_in_ms,
        },
    )
    .await
}

/// Watches the connection of the master device: starts the countdown when
/// it is lost, ends it when it is back and activates the fallback look when
/// the master timeout runs out (ADR-0051).
// @req FR-075, FR-076, FR-079
async fn watch_master(app: App) {
    let mut checks = tokio::time::interval(CHECK_EVERY);
    loop {
        checks.tick().await;
        let timeout = effective_timeout(&app);
        let fire = {
            let mut role = app.master.lock();
            let mut changed = false;
            if role.connected() || timeout.is_none() {
                if role.lost_since.is_some() {
                    role.lost_since = None;
                    changed = true;
                }
                if role.connected() && role.fired {
                    role.fired = false;
                }
            } else if role.device.is_some() && role.lost_since.is_none() && !role.fired {
                role.lost_since = Some(tokio::time::Instant::now());
                changed = true;
            }
            let fire = !role.fired
                && role
                    .lost_since
                    .zip(timeout)
                    .is_some_and(|(lost, timeout)| lost.elapsed() >= timeout);
            if fire {
                role.fired = true;
                changed = true;
            }
            drop(role);
            if changed {
                app.master.notify();
            }
            fire
        };
        if fire && let Err(error) = app.engine.execute(Command::ActivateFallback).await {
            eprintln!("the fallback look could not be activated: {error}");
        }
    }
}

/// The connection to one device, whose bytes are counted (FR-1507).
struct DeviceSocket {
    socket: WebSocket,
    traffic: Arc<Traffic>,
    device: u64,
}

impl DeviceSocket {
    async fn text(&mut self, text: &str, full_state: bool) -> Result<(), axum::Error> {
        self.traffic.sent(self.device, text.len(), full_state);
        self.socket.send(Message::Text(text.into())).await
    }
}

async fn send(socket: &mut DeviceSocket, message: &ServerMessage) -> Result<(), axum::Error> {
    let text = serde_json::to_string(message).expect("messages serialise");
    socket.text(&text, false).await
}

/// The parts a server may run with besides the engine.
#[derive(Default)]
pub struct Parts {
    /// The show file and the project folder (ADR-0037).
    pub projects: Option<(ProjectStore, Folder)>,
    /// The node list of the discovery (ADR-0031).
    pub nodes: Option<DiscoveryHandle>,
    /// Lets devices change the web port and the output interface (FR-045).
    pub network: Option<NetworkOptions>,
    /// No NetworkManager, so no fallback hotspot (FR-1578).
    pub hotspot_unavailable: bool,
}

/// How the network settings start and are tried.
pub struct NetworkOptions {
    /// The settings the server started with.
    pub settings: NetworkSettings,
    /// How long new settings wait for a device on the new web port (FR-046).
    pub trial: Duration,
    /// The system asked for the addresses of this computer.
    pub system: Arc<dyn System>,
    /// The name the multicast DNS responder answers to, if one runs (FR-050).
    pub host_name: Option<HostName>,
}

impl Default for NetworkOptions {
    fn default() -> Self {
        Self {
            settings: NetworkSettings::default(),
            trial: network::TRIAL,
            system: Arc::new(HostSystem),
            host_name: None,
        }
    }
}

/// The web port a connection came through.
#[derive(Clone, Copy, Debug)]
struct ListenPort(u16);

/// Serves `router` on `listener` until the returned sender is used or
/// dropped.
fn listen(router: Router, listener: tokio::net::TcpListener, port: u16) -> oneshot::Sender<()> {
    let (stop, stopped) = oneshot::channel::<()>();
    let router = router.layer(axum::Extension(ListenPort(port)));
    tokio::spawn(async move {
        let _ = axum::serve(listener, router)
            .with_graceful_shutdown(async {
                let _ = stopped.await;
            })
            .await;
    });
    stop
}

/// New settings that wait for a device on the new web port.
struct Trial {
    id: u32,
    previous: NetworkSettings,
    deadline: tokio::time::Instant,
}

struct NetworkState {
    settings: NetworkSettings,
    trial: Option<Trial>,
    next_id: u32,
    reverted: bool,
}

/// The network settings, the listeners of the web ports and the trial of
/// new settings (FR-045, FR-046).
struct NetworkControl {
    trial_time: Duration,
    system: Arc<dyn System>,
    host_name: Option<HostName>,
    /// The address the web ports listen on.
    ip: std::net::IpAddr,
    state: Mutex<NetworkState>,
    /// Counts the changes; every session sends the status on each one.
    changed: watch::Sender<u64>,
    router: std::sync::OnceLock<Router>,
    listeners: Mutex<HashMap<u16, oneshot::Sender<()>>>,
}

impl NetworkControl {
    fn new(options: NetworkOptions, ip: std::net::IpAddr) -> Self {
        Self {
            trial_time: options.trial,
            system: options.system,
            host_name: options.host_name,
            ip,
            state: Mutex::new(NetworkState {
                settings: options.settings,
                trial: None,
                next_id: 1,
                reverted: false,
            }),
            changed: watch::channel(0).0,
            router: std::sync::OnceLock::new(),
            listeners: Mutex::new(HashMap::new()),
        }
    }

    fn state(&self) -> MutexGuard<'_, NetworkState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn listeners(&self) -> MutexGuard<'_, HashMap<u16, oneshot::Sender<()>>> {
        self.listeners
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Stops listening on `port`.
    fn close(&self, port: u16) {
        if let Some(stop) = self.listeners().remove(&port) {
            let _ = stop.send(());
        }
    }

    fn notify(&self) {
        self.changed.send_modify(|count| *count += 1);
    }

    // @req FR-045, FR-046
    fn status(&self) -> NetworkStatus {
        let state = self.state();
        let now = tokio::time::Instant::now();
        NetworkStatus {
            settings: state.settings.clone(),
            trial: state.trial.as_ref().map(|t| NetworkTrial {
                id: t.id,
                previous: t.previous.clone(),
                revert_in_ms: u32::try_from(t.deadline.saturating_duration_since(now).as_millis())
                    .unwrap_or(u32::MAX),
            }),
            addresses: self
                .system
                .local_addresses()
                .iter()
                .map(ToString::to_string)
                .collect(),
            host_name: self.host_name.as_ref().map(HostName::get),
            reverted: state.reverted,
        }
    }
}

/// Tries new network settings: listens on the new web port as well, sends
/// DMX from the new interface and tells every device, which then opens the
/// new address; without a device on the new port in time, the previous
/// settings return (FR-046).
// @req FR-045, FR-046
async fn set_network(app: &App, settings: NetworkSettings) -> Result<(), String> {
    let Some(control) = app.network.clone() else {
        return Err("this server cannot change its network settings".into());
    };
    let output_ip = settings.check()?;
    if let Some(ip) = output_ip
        && !control.system.local_addresses().contains(&ip)
    {
        return Err(format!("{ip} is not an address of this computer"));
    }
    let previous = {
        let state = control.state();
        if state.trial.is_some() {
            return Err("other network settings are still being tried".into());
        }
        state.settings.clone()
    };
    if settings == previous {
        return Ok(());
    }
    let new_port = settings.web_port != previous.web_port;
    if new_port {
        let listener = tokio::net::TcpListener::bind((control.ip, settings.web_port))
            .await
            .map_err(|e| format!("the web port {} cannot be used: {e}", settings.web_port))?;
        let router = control
            .router
            .get()
            .cloned()
            .ok_or("the web server is not ready yet")?;
        let stop = listen(router, listener, settings.web_port);
        control.listeners().insert(settings.web_port, stop);
    }
    if settings.output_address != previous.output_address
        && let Err(error) = app
            .engine
            .execute(Command::SetOutputAddress { address: output_ip })
            .await
    {
        if new_port {
            control.close(settings.web_port);
        }
        return Err(error.0);
    }
    let id = {
        let mut state = control.state();
        let id = state.next_id;
        state.next_id = state.next_id.wrapping_add(1);
        state.settings = settings;
        state.reverted = false;
        state.trial = Some(Trial {
            id,
            previous,
            deadline: tokio::time::Instant::now() + control.trial_time,
        });
        id
    };
    control.notify();
    let app = app.clone();
    tokio::spawn(async move {
        tokio::time::sleep(control.trial_time).await;
        revert_network(&app, &control, id).await;
    });
    Ok(())
}

/// Keeps the tried settings once a device connects through their web port.
// @req FR-046
async fn confirm_network(app: &App, port: u16) {
    let Some(control) = &app.network else { return };
    let kept = {
        let mut state = control.state();
        if state.trial.is_none() || state.settings.web_port != port {
            return;
        }
        let trial = state.trial.take().expect("checked above");
        (trial.previous, state.settings.clone())
    };
    let (previous, settings) = kept;
    if previous.web_port != settings.web_port {
        control.close(previous.web_port);
    }
    if let Some(projects) = app.projects.clone() {
        let kept = settings.clone();
        if let Err(error) = blocking(move || projects.store().set_network(&kept)).await {
            eprintln!("keeping the network settings failed: {error}");
        }
    }
    control.notify();
}

/// Returns to the previous settings if trial `id` is still waiting.
// @req FR-046
async fn revert_network(app: &App, control: &NetworkControl, id: u32) {
    let (tried, previous) = {
        let mut state = control.state();
        if state.trial.as_ref().is_none_or(|t| t.id != id) {
            return;
        }
        let trial = state.trial.take().expect("checked above");
        let tried = std::mem::replace(&mut state.settings, trial.previous.clone());
        state.reverted = true;
        (tried, trial.previous)
    };
    if tried.web_port != previous.web_port {
        control.close(tried.web_port);
    }
    if tried.output_address != previous.output_address {
        let address = previous.output_ip().ok().flatten();
        if let Err(error) = app
            .engine
            .execute(Command::SetOutputAddress { address })
            .await
        {
            eprintln!("returning to the previous output interface failed: {error}");
        }
    }
    control.notify();
}

/// Announces the server under a new name at once and keeps it in the show
/// file (FR-050).
// @req FR-050
async fn set_host_name(app: &App, name: &str) -> Result<(), String> {
    let Some(control) = app.network.clone() else {
        return Err("this server does not announce itself".into());
    };
    let Some(host_name) = control.host_name.clone() else {
        return Err("this server does not announce itself".into());
    };
    let name = check_host_name(name)?;
    host_name.set(&name);
    if let Some(projects) = app.projects.clone() {
        let kept = name.clone();
        if let Err(error) = blocking(move || projects.store().set_host_name(&kept)).await {
            eprintln!("keeping the host name failed: {error}");
        }
    }
    control.notify();
    Ok(())
}
