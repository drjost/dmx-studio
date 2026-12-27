//! The priority order of the sources of each output channel and its mix rule
//! (ADR-0124): which sources are connected to a channel, where each stands,
//! the rules of the channel types and the commands that change them.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::channel_value::CHANNEL_VALUE;
use super::{Attribute, Engine, EngineError, Fixture, FixtureId, is_default};
use crate::layouts::{Behaviour, Control, ControlKind, Link};

/// How the sources of a fixture channel are mixed (FR-1035, FR-1036).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum ChannelRule {
    /// The highest row that sends.
    Top,
    /// The row that changed last.
    Latest,
    /// The highest level.
    Highest,
    /// The lowest level.
    Lowest,
    /// All levels added, at most 100 %.
    Add,
    /// The average of all levels.
    Average,
}

/// The types of channel that have a default rule each (FR-1037).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum ChannelType {
    Intensity,
    Colour,
    Position,
    /// Beam, gobo and focus.
    Beam,
    /// Everything else, raw channels included.
    Other,
}

impl ChannelType {
    /// The type of `attribute`.
    // @req FR-1037
    pub fn of(attribute: Attribute) -> Self {
        match attribute {
            Attribute::Intensity => ChannelType::Intensity,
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
            | Attribute::ColorTemperature => ChannelType::Colour,
            Attribute::Pan | Attribute::Tilt => ChannelType::Position,
            Attribute::Zoom
            | Attribute::Focus
            | Attribute::Iris
            | Attribute::Gobo
            | Attribute::Prism
            | Attribute::Shutter
            | Attribute::Frost
            | Attribute::GoboRotation
            | Attribute::PrismRotation => ChannelType::Beam,
            Attribute::Raw(_) => ChannelType::Other,
        }
    }
}

/// The default mix rule of each channel type, kept in the show (FR-1037).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MixDefaults {
    pub intensity: ChannelRule,
    pub colour: ChannelRule,
    pub position: ChannelRule,
    pub beam: ChannelRule,
    pub other: ChannelRule,
}

impl Default for MixDefaults {
    // @req FR-1037
    fn default() -> Self {
        MixDefaults {
            intensity: ChannelRule::Highest,
            colour: ChannelRule::Latest,
            position: ChannelRule::Latest,
            beam: ChannelRule::Latest,
            other: ChannelRule::Latest,
        }
    }
}

impl MixDefaults {
    /// The default rule of the type of `attribute`.
    pub fn of(&self, attribute: Attribute) -> ChannelRule {
        match ChannelType::of(attribute) {
            ChannelType::Intensity => self.intensity,
            ChannelType::Colour => self.colour,
            ChannelType::Position => self.position,
            ChannelType::Beam => self.beam,
            ChannelType::Other => self.other,
        }
    }

    fn set(&mut self, channel_type: ChannelType, rule: ChannelRule) {
        *match channel_type {
            ChannelType::Intensity => &mut self.intensity,
            ChannelType::Colour => &mut self.colour,
            ChannelType::Position => &mut self.position,
            ChannelType::Beam => &mut self.beam,
            ChannelType::Other => &mut self.other,
        } = rule;
    }
}

/// What kind of source a row of a channel stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum RowKind {
    /// The recalled scenes and the changes that no control names, one row
    /// per channel (Q-547).
    Scenes,
    /// The on-screen fader of a scene.
    Fader,
    /// A control, or the channel value.
    Control,
    /// An effect instance.
    Effect,
}

/// The name of one row of the order of a channel (FR-1033). A source that
/// comes through a group channel is a row of its own with that group channel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RowKey {
    pub kind: RowKind,
    /// The scene, control or instance; empty for [`RowKind::Scenes`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(optional, as = "Option<String>")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub channel: Option<String>,
}

impl RowKey {
    pub(super) fn new(kind: RowKind, name: &str, via: Option<(&str, &str)>) -> Self {
        RowKey {
            kind,
            name: name.to_string(),
            group: via.map(|v| v.0.to_string()),
            channel: via.map(|v| v.1.to_string()),
        }
    }

    pub(super) fn is(&self, kind: RowKind, name: &str, via: Option<(&str, &str)>) -> bool {
        self.kind == kind && self.name == name && self.via() == via
    }

    pub(super) fn via(&self) -> Option<(&str, &str)> {
        Some((self.group.as_deref()?, self.channel.as_deref()?))
    }
}

/// The place of a row that the order does not hold: by kind, then by name
/// (FR-839, FR-1044).
// @req FR-1044
pub(super) fn default_order(
    a: (RowKind, &str, Option<(&str, &str)>),
    b: (RowKind, &str, Option<(&str, &str)>),
) -> Ordering {
    let rank = |kind, name: &str| match kind {
        RowKind::Scenes | RowKind::Fader => 1,
        RowKind::Control if name != CHANNEL_VALUE => 2,
        RowKind::Control => 3,
        RowKind::Effect => 5,
    };
    let folded = |name: &str| {
        name.chars()
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    rank(a.0, a.1)
        .cmp(&rank(b.0, b.1))
        // The row of all scenes, without a name, stands above the faders.
        .then_with(|| folded(a.1).cmp(&folded(b.1)))
        .then_with(|| a.1.cmp(b.1))
        .then_with(|| a.2.cmp(&b.2))
}

/// What the show keeps of the mix of one fixture channel.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct ChannelSettings {
    /// The rows in priority order, the highest first. A row whose source is
    /// no longer connected stays, hidden.
    pub(super) order: Vec<RowKey>,
    /// The rule of this channel; none takes the default of its type.
    pub(super) rule: Option<ChannelRule>,
}

/// The order and rule of one fixture channel in the project file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChannelMixSetting {
    pub fixture: FixtureId,
    pub attribute: Attribute,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<RowKey>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub rule: Option<ChannelRule>,
}

/// The sources connected to each fixture channel.
pub(super) type Connected = HashMap<(FixtureId, Attribute), Vec<RowKey>>;

/// What a fader or knob sends, or the channel value of a remote (the client
/// sends for the control in the same way).
fn behaviour_of(control: &Control, targets: &[Link]) -> Behaviour {
    let one_channel = matches!(targets, [Link::GroupChannel { .. } | Link::Channel { .. }]);
    match control.behaviour {
        Some(Behaviour::ChannelValue) if control.kind == ControlKind::Fader && one_channel => {
            Behaviour::ChannelValue
        }
        Some(Behaviour::ChannelValue) => Behaviour::Level,
        Some(behaviour) => behaviour,
        None => match control.kind {
            ControlKind::Fader if control.attribute.is_none() => Behaviour::Level,
            ControlKind::Fader | ControlKind::Knob => Behaviour::Attribute,
            ControlKind::Button if matches!(targets.first(), Some(Link::Flash { .. })) => {
                Behaviour::Flash
            }
            _ => Behaviour::Go,
        },
    }
}

impl Engine {
    /// The rules of the channel types.
    pub fn mix_defaults(&self) -> MixDefaults {
        self.mix_defaults
    }

    /// The display order of the channels per fixture type (FR-1020).
    pub fn channel_orders(&self) -> &BTreeMap<String, Vec<Attribute>> {
        &self.channel_orders
    }

    /// The order and rule of every fixture channel, as the project keeps them.
    pub fn channel_mix(&self) -> Vec<ChannelMixSetting> {
        self.channel_mix
            .iter()
            .map(|(&(fixture, attribute), settings)| ChannelMixSetting {
                fixture,
                attribute,
                order: settings.order.clone(),
                rule: settings.rule,
            })
            .collect()
    }

    /// Takes the orders, rules and defaults of a loaded project, then gives
    /// every channel the sources it does not list yet, which for a show
    /// without orders is every source in the order of FR-839.
    // @req FR-1044
    pub(super) fn load_mix(
        &mut self,
        settings: &[ChannelMixSetting],
        defaults: MixDefaults,
        display: &BTreeMap<String, Vec<Attribute>>,
    ) {
        self.mix_defaults = defaults;
        self.channel_orders = display.clone();
        self.channel_mix = settings
            .iter()
            .map(|s| {
                (
                    (s.fixture, s.attribute),
                    ChannelSettings {
                        order: s.order.clone(),
                        rule: s.rule,
                    },
                )
            })
            .collect();
        self.settle_rows();
    }

    /// Every source that is connected to each fixture channel, whether it
    /// sends or not.
    // @req FR-1023, FR-1033
    pub(super) fn connected_rows(&self) -> Connected {
        let mut rows = Connected::new();
        let mut add = |key: (FixtureId, Attribute), row: RowKey| {
            let list = rows.entry(key).or_default();
            if !list.contains(&row) {
                list.push(row);
            }
        };
        let scenes = || RowKey::new(RowKind::Scenes, "", None);
        for scene in &self.scenes {
            for value in &scene.values {
                add((value.fixture, value.attribute), scenes());
            }
        }
        for &key in self.values.keys() {
            add(key, scenes());
        }
        self.control_rows(&mut add);
        // What controls have sent since the show was opened.
        for (source, values) in &self.controls {
            for &key in values.keys() {
                add(key, RowKey::new(RowKind::Control, source, None));
            }
        }
        for send in self.sends.iter().filter(|s| !s.by_hand) {
            let via = Some((send.group.as_str(), send.channel.as_str()));
            for route in self.send_routes(&send.group, &send.channel) {
                if let Some(attribute) = route.attribute {
                    add(
                        (route.fixture, attribute),
                        RowKey::new(RowKind::Control, &send.source, via),
                    );
                }
            }
        }
        for (universe, channel, source) in self.channel_controls.keys() {
            if let Some(key) = self.fixture_channel(*universe, *channel) {
                add(key, RowKey::new(RowKind::Control, source, None));
            }
        }
        for name in self.scene_faders.keys() {
            self.fader_rows(name, &mut add);
        }
        self.effect_rows(&mut add);
        rows
    }

    /// The rows of the fader of the scene `name`.
    fn fader_rows(&self, name: &str, add: &mut dyn FnMut((FixtureId, Attribute), RowKey)) {
        for scene in self.scenes.iter().filter(|s| s.name == name) {
            for value in &scene.values {
                add(
                    (value.fixture, value.attribute),
                    RowKey::new(RowKind::Fader, name, None),
                );
            }
        }
    }

    /// The rows of the faders and knobs of the control pages, and of the
    /// flash buttons of DMX channels.
    fn control_rows(&self, add: &mut dyn FnMut((FixtureId, Attribute), RowKey)) {
        let controls = self
            .layouts
            .iter()
            .flat_map(|l| &l.pages)
            .flat_map(|p| &p.controls);
        for control in controls {
            let targets: &[Link] = if control.targets.is_empty() {
                control.link.as_slice()
            } else {
                &control.targets
            };
            // @req FR-1056: a flash of a channel is a source of it.
            if control.kind == ControlKind::Button && control.has_actions() {
                for action in control.press.iter().chain(&control.release) {
                    if let &crate::layouts::Action::FlashChannel {
                        universe, channel, ..
                    } = action
                        && let Some(key) = self.fixture_channel(universe, channel)
                    {
                        add(key, RowKey::new(RowKind::Control, &control.name, None));
                    }
                }
                continue;
            }
            if control.kind == ControlKind::ColourGrid {
                self.grid_rows(control, targets, add);
                continue;
            }
            let behaviour = behaviour_of(control, targets);
            let fader = matches!(control.kind, ControlKind::Fader | ControlKind::Knob);
            let colour = |t: &Link| {
                control.kind == ControlKind::ColourPicker
                    && matches!(t, Link::GroupChannel { channel, .. } if channel == "Colour")
            };
            for target in targets {
                let remote = behaviour == Behaviour::ChannelValue || colour(target);
                let name = if remote { CHANNEL_VALUE } else { &control.name };
                let sends = match control.kind {
                    ControlKind::Button => behaviour == Behaviour::Flash,
                    ControlKind::Fader | ControlKind::Knob => {
                        !matches!(behaviour, Behaviour::Speed | Behaviour::Size)
                    }
                    _ => remote,
                };
                if !sends {
                    continue;
                }
                let row = RowKey::new(RowKind::Control, name, None);
                match target {
                    Link::Scene { name } if fader && behaviour == Behaviour::Level => {
                        self.fader_rows(name, add);
                    }
                    &Link::Channel { universe, channel } => {
                        if let Some(key) = self.fixture_channel(universe, channel) {
                            add(key, row);
                        }
                    }
                    Link::GroupChannel { group, channel }
                        if control.kind != ControlKind::Button =>
                    {
                        // The colour of a group is its red, green and blue
                        // channel (FR-726).
                        let parts = if colour(target) {
                            vec!["Red", "Green", "Blue"]
                        } else {
                            vec![channel.as_str()]
                        };
                        for part in parts {
                            self.routed_rows(group, part, name, add);
                        }
                    }
                    Link::Attribute {
                        attribute,
                        group: Some(group),
                    } if fader => {
                        self.routed_rows(group, &format!("{attribute:?}"), name, add);
                    }
                    Link::Group { name: group } if fader && behaviour == Behaviour::Attribute => {
                        let attribute = control.attribute.unwrap_or(Attribute::Intensity);
                        if let Some(group) = self.groups.iter().find(|g| &g.name == group) {
                            for &fixture in &group.fixtures {
                                add((fixture, attribute), row.clone());
                            }
                        }
                    }
                    &Link::Fixture { fixture } if fader => {
                        let attribute = match behaviour {
                            Behaviour::Attribute => {
                                control.attribute.unwrap_or(Attribute::Intensity)
                            }
                            _ => Attribute::Intensity,
                        };
                        add((fixture, attribute), row);
                    }
                    _ => {}
                }
            }
        }
    }

    /// The rows of a colour grid on the channels of its groups and fixtures
    /// that a press sends to.
    // @req FR-1162
    fn grid_rows(
        &self,
        control: &Control,
        targets: &[Link],
        add: &mut dyn FnMut((FixtureId, Attribute), RowKey),
    ) {
        let mut attributes = vec![
            Attribute::Red,
            Attribute::Green,
            Attribute::Blue,
            Attribute::Amber,
            Attribute::White,
            Attribute::UV,
        ];
        if control.grid_intensity.is_some() {
            attributes.push(Attribute::Intensity);
        }
        for target in targets {
            let fixtures: &[FixtureId] = match target {
                Link::Group { name } => self
                    .groups
                    .iter()
                    .find(|g| &g.name == name)
                    .map_or(&[], |g| &g.fixtures),
                Link::Fixture { fixture } => std::slice::from_ref(fixture),
                _ => &[],
            };
            for &fixture in fixtures {
                for &attribute in &attributes {
                    let row = RowKey::new(RowKind::Control, &control.name, None);
                    add((fixture, attribute), row);
                }
            }
        }
    }

    /// The rows of the control `name` on the fixture channels that the group
    /// channel reaches.
    fn routed_rows(
        &self,
        group: &str,
        channel: &str,
        name: &str,
        add: &mut dyn FnMut((FixtureId, Attribute), RowKey),
    ) {
        for route in self.send_routes(group, channel) {
            if let Some(attribute) = route.attribute {
                add(
                    (route.fixture, attribute),
                    RowKey::new(RowKind::Control, name, Some((group, channel))),
                );
            }
        }
    }

    /// Puts every connected source that a channel does not list yet at the
    /// bottom of its order; several new ones by kind, then name.
    // @req FR-1034, FR-1044
    pub(super) fn settle_rows(&mut self) {
        let connected = self.connected_rows();
        let fixtures: HashMap<FixtureId, &Fixture> =
            self.fixtures.iter().map(|f| (f.id, f)).collect();
        for (key, mut rows) in connected {
            if !fixtures
                .get(&key.0)
                .is_some_and(|f| f.channels.contains(&key.1))
            {
                continue;
            }
            rows.sort_by(|a, b| {
                default_order((a.kind, &a.name, a.via()), (b.kind, &b.name, b.via()))
            });
            let order = &mut self.channel_mix.entry(key).or_default().order;
            for row in rows {
                if !order.contains(&row) {
                    order.push(row);
                }
            }
        }
    }

    /// Puts one source at the bottom of the order of a channel, unless the
    /// channel lists it already.
    // @req FR-1034
    pub(super) fn join_row(
        &mut self,
        key: (FixtureId, Attribute),
        kind: RowKind,
        name: &str,
        via: Option<(&str, &str)>,
    ) {
        let order = &mut self.channel_mix.entry(key).or_default().order;
        if !order.iter().any(|r| r.is(kind, name, via)) {
            order.push(RowKey::new(kind, name, via));
        }
    }

    /// Changes the rows of every channel, for a renamed source.
    pub(super) fn rename_rows(&mut self, mut change: impl FnMut(&mut RowKey)) {
        for settings in self.channel_mix.values_mut() {
            settings.order.iter_mut().for_each(&mut change);
        }
    }

    /// Takes the rows of a deleted source out of every order.
    pub(super) fn forget_rows(&mut self, gone: impl Fn(&RowKey) -> bool) {
        for settings in self.channel_mix.values_mut() {
            settings.order.retain(|r| !gone(r));
        }
    }

    /// The key of the channel `attribute` of the fixture `fixture`.
    fn mix_channel(
        &self,
        fixture: FixtureId,
        attribute: Attribute,
    ) -> Result<(FixtureId, Attribute), EngineError> {
        self.fixtures
            .iter()
            .find(|f| f.id == fixture && f.channels.contains(&attribute))
            .map(|_| (fixture, attribute))
            .ok_or_else(|| {
                EngineError(format!(
                    "fixture {} has no channel {attribute:?}",
                    fixture.0
                ))
            })
    }

    /// Moves the source `source` of a channel above its source `before`, or
    /// to the bottom without one. Set by hand is no row and stays on top.
    // @req FR-1043
    pub fn move_source(
        &mut self,
        fixture: FixtureId,
        attribute: Attribute,
        source: &RowKey,
        before: Option<&RowKey>,
    ) -> Result<(), EngineError> {
        let key = self.mix_channel(fixture, attribute)?;
        self.settle_rows();
        let connected = self.connected_rows();
        let known = |row: &RowKey| connected.get(&key).is_some_and(|rows| rows.contains(row));
        if let Some(row) = std::iter::once(source).chain(before).find(|r| !known(r)) {
            return Err(EngineError(format!(
                "'{}' is not a source of this channel",
                row.name
            )));
        }
        if before == Some(source) {
            return Ok(());
        }
        let order = &mut self.channel_mix.entry(key).or_default().order;
        order.retain(|r| r != source);
        let at = before
            .and_then(|b| order.iter().position(|r| r == b))
            .unwrap_or(order.len());
        order.insert(at, source.clone());
        Ok(())
    }

    /// Gives a channel a rule of its own, or with `None` the default of its
    /// type again.
    // @req FR-1038
    pub fn set_channel_rule(
        &mut self,
        fixture: FixtureId,
        attribute: Attribute,
        rule: Option<ChannelRule>,
    ) -> Result<(), EngineError> {
        let key = self.mix_channel(fixture, attribute)?;
        self.channel_mix.entry(key).or_default().rule = rule;
        Ok(())
    }

    /// Gives the same channel of every fixture of the type of `fixture` the
    /// rule of this channel, or the default where it uses the default.
    // @req FR-1039
    pub fn apply_rule_to_type(
        &mut self,
        fixture: FixtureId,
        attribute: Attribute,
    ) -> Result<(), EngineError> {
        let key = self.mix_channel(fixture, attribute)?;
        let rule = self.channel_mix.get(&key).and_then(|s| s.rule);
        let type_name = self
            .fixtures
            .iter()
            .find(|f| f.id == fixture)
            .map(|f| f.type_name.clone());
        for other in self
            .fixtures
            .iter()
            .filter(|f| Some(&f.type_name) == type_name.as_ref())
            .filter(|f| f.channels.contains(&attribute))
        {
            self.channel_mix
                .entry((other.id, attribute))
                .or_default()
                .rule = rule;
        }
        Ok(())
    }

    /// Sets the default rule of a channel type; channels without a rule of
    /// their own follow at once.
    // @req FR-1037
    pub fn set_mix_default(&mut self, channel_type: ChannelType, rule: ChannelRule) {
        self.mix_defaults.set(channel_type, rule);
    }

    /// Stores the order in which devices show the channels of a fixture type;
    /// an empty one goes back to the order of the fixture. The output is not
    /// changed.
    // @req FR-1020
    pub fn set_channel_order(
        &mut self,
        fixture_type: &str,
        channels: Vec<Attribute>,
    ) -> Result<(), EngineError> {
        if !self.fixtures.iter().any(|f| f.type_name == fixture_type) {
            return Err(EngineError(format!(
                "there is no fixture of the type '{fixture_type}'"
            )));
        }
        if channels
            .iter()
            .enumerate()
            .any(|(i, a)| channels[..i].contains(a))
        {
            return Err(EngineError("a channel is listed twice".into()));
        }
        if channels.is_empty() {
            self.channel_orders.remove(fixture_type);
        } else {
            self.channel_orders
                .insert(fixture_type.to_string(), channels);
        }
        Ok(())
    }
}
