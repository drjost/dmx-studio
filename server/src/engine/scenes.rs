//! Scenes as snapshots of the Live controls and the look (ADR-0127): the
//! parts of a scene, what a recall sets, the Default scene, saving and the
//! "modified" marker.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{
    Attribute, Curve, Engine, EngineError, FixtureId, PaletteChange, Percent, Processing, Scene,
    SceneColour, SceneValue, Value, fade_point, scene_length, scene_name,
};
use crate::engine::channel_value::ValueChannel;
use crate::engine::rows::behaviour_of;
use crate::layouts::{Behaviour, Control, ControlKind, Link, Shaping};

/// The name of the scene every show has (FR-1126).
pub const DEFAULT_SCENE: &str = "Default";

/// The fade time of a new Default scene and of a scene saved while none is
/// current.
const NEW_FADE_MS: u32 = 2000;

/// What the colour attributes of a fixture that shows a colour name follow.
const COLOUR_ATTRIBUTES: [Attribute; 7] = [
    Attribute::Red,
    Attribute::Green,
    Attribute::Blue,
    Attribute::White,
    Attribute::Amber,
    Attribute::Lime,
    Attribute::UV,
];

/// The stored setting of an effect instance in a scene (FR-1120).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SceneEffect {
    pub running: bool,
    /// Speed in percent, 0 to 200.
    pub speed: f32,
    /// Size in percent, 0 to 100.
    pub size: f32,
}

/// One part of a scene (FR-1120).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(tag = "type")]
#[ts(export)]
pub enum ScenePart {
    /// The level of a fader or knob.
    Control { name: String },
    /// The running state, speed and size of an effect instance.
    Effect { name: String },
    /// The master palette.
    Palette,
    /// The channel values of a fixture that no control owns.
    Look { fixture: FixtureId },
}

/// The look of one fixture as it is now.
#[derive(Clone, Debug, Default, PartialEq)]
struct Look {
    levels: BTreeMap<Attribute, f32>,
    colour: Option<String>,
}

/// The settings of every part of the show at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
struct Snapshot {
    controls: BTreeMap<String, Option<f32>>,
    effects: BTreeMap<String, SceneEffect>,
    palette: Option<String>,
    looks: BTreeMap<FixtureId, Look>,
}

/// A fader or knob on its way to a recalled level (FR-1122).
#[derive(Clone, Copy, Debug)]
struct Glide {
    from: f32,
    to: f32,
    start: Instant,
    duration: Duration,
    curve: Curve,
}

/// What the engine keeps for scenes besides the scenes themselves.
#[derive(Clone, Debug, Default)]
pub(super) struct SceneState {
    /// The settings when the current scene was recalled or saved.
    baseline: Option<Snapshot>,
    glides: BTreeMap<String, Glide>,
    /// The controls a recall set and no operator has moved since.
    recalled: BTreeSet<String>,
    /// The scene that was current before the last recall (FR-1063).
    previous: Option<String>,
    fade_until: Option<Instant>,
    /// The show setting "Buttons may save scenes" (Q-563).
    pub(super) buttons_save: bool,
    /// The one state slot, for the running session only (FR-1407).
    slot: Option<Scene>,
    /// The values of a left scene on their way out (FR-1418).
    releasing: Vec<Release>,
}

/// A value that is removed once it has faded to what the channel has without
/// it, unless it was set anew meanwhile.
#[derive(Clone, Copy, Debug)]
struct Release {
    key: (FixtureId, Attribute),
    order: u64,
    until: Instant,
}

/// The level of fixture `index` of `count` at the position `level` of a
/// fader (FR-416 to FR-419), as the client computes it.
fn shaped_level(shape: Option<&Shaping>, level: f32, index: usize, count: usize) -> f32 {
    let level = level.clamp(0.0, 100.0);
    let Some(shape) = shape else {
        return level;
    };
    let curve = Processing {
        limit: 100.0,
        curve: shape.curve,
        strength: shape.strength,
        smooth_ms: 0,
    };
    let mut x = curve.shape(level) / 100.0;
    if shape.invert {
        x = 1.0 - x;
    }
    let mut value = shape.low + x * (shape.high - shape.low);
    if count > 1 {
        value += shape.fan * (index as f32 / (count - 1) as f32 - 0.5);
    }
    value.clamp(0.0, 100.0)
}

fn send_of(control: &Control, key: &str) -> f32 {
    control
        .sends
        .iter()
        .find(|s| s.target == key)
        .map_or(100.0, |s| s.amount)
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.1
}

impl Engine {
    // ---- controls --------------------------------------------------------

    /// The faders and knobs of the control pages, each name once.
    fn level_controls(&self) -> BTreeMap<&str, Vec<&Control>> {
        let mut found: BTreeMap<&str, Vec<&Control>> = BTreeMap::new();
        for control in self
            .layouts
            .iter()
            .flat_map(|l| &l.pages)
            .flat_map(|p| &p.controls)
            .filter(|c| matches!(c.kind, ControlKind::Fader | ControlKind::Knob))
        {
            let entry = found.entry(control.name.as_str()).or_default();
            if !entry.contains(&control) {
                entry.push(control);
            }
        }
        found
    }

    /// The last position of the fader or knob `name`, if it has one.
    pub fn control_level(&self, name: &str) -> Option<f32> {
        self.control_levels.get(name).copied()
    }

    /// The position of a fader that was never moved, from what it drives.
    fn derived_level(&self, control: &Control) -> f32 {
        let set = |fixture: FixtureId, attribute: Attribute| {
            self.values.get(&(fixture, attribute)).map(|v| v.level.0)
        };
        match behaviour_of(control, &control.targets) {
            Behaviour::Speed | Behaviour::Size => 100.0,
            Behaviour::ChannelValue => control
                .targets
                .first()
                .and_then(|t| match t {
                    Link::GroupChannel { group, channel } => Some(ValueChannel::Group {
                        group: group.clone(),
                        channel: channel.clone(),
                    }),
                    &Link::Channel { universe, channel } => {
                        Some(ValueChannel::Dmx { universe, channel })
                    }
                    _ => None,
                })
                .and_then(|key| self.channel_values.get(&key).copied())
                .unwrap_or(0.0),
            Behaviour::Level => control
                .targets
                .iter()
                .find_map(|t| match t {
                    Link::Group { name } => self
                        .groups
                        .iter()
                        .find(|g| &g.name == name)
                        .map(|g| g.master),
                    &Link::Fixture { fixture } => set(fixture, Attribute::Intensity),
                    _ => None,
                })
                .unwrap_or(0.0),
            _ => {
                let attribute = control.attribute.unwrap_or(Attribute::Intensity);
                self.control_fixtures(control)
                    .into_iter()
                    .find_map(|id| set(id, attribute))
                    .unwrap_or(0.0)
            }
        }
    }

    /// The setting of the control `name`: where it goes, where it is, or
    /// where what it drives puts it.
    fn control_setting(&self, name: &str) -> f32 {
        if let Some(glide) = self.scene_state.glides.get(name) {
            return glide.to;
        }
        self.control_level(name).unwrap_or_else(|| {
            self.level_controls()
                .get(name)
                .and_then(|c| c.first())
                .map_or(0.0, |c| self.derived_level(c))
        })
    }

    /// The fixtures of the group and fixture targets of a control.
    fn control_fixtures(&self, control: &Control) -> Vec<FixtureId> {
        let mut ids: Vec<FixtureId> = Vec::new();
        for target in &control.targets {
            let found = match target {
                Link::Group { name }
                | Link::Attribute {
                    group: Some(name), ..
                }
                | Link::Palette {
                    group: Some(name), ..
                } => self
                    .groups
                    .iter()
                    .find(|g| &g.name == name)
                    .map(|g| g.fixtures.clone())
                    .unwrap_or_default(),
                &Link::Fixture { fixture } => vec![fixture],
                _ => Vec::new(),
            };
            for id in found {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
        ids
    }

    /// Sends what the fader or knob `name` at `level` sends to its targets,
    /// as a move of it on a device does (FR-401, FR-1122).
    // @req FR-1122
    fn drive_control(&mut self, name: &str, level: f32, now: Instant) {
        let controls: Vec<Control> = self
            .level_controls()
            .get(name)
            .map(|c| c.iter().map(|&c| c.clone()).collect())
            .unwrap_or_default();
        for control in controls {
            self.drive_targets(&control, level, now);
        }
    }

    fn drive_targets(&mut self, control: &Control, level: f32, now: Instant) {
        let behaviour = behaviour_of(control, &control.targets);
        let shape = control.shape.as_ref();
        let name = control.name.as_str();
        match behaviour {
            // A target that is gone takes nothing.
            Behaviour::ChannelValue => {
                if let Some(target) = control.targets.first() {
                    let _ = self.set_channel_value(target, level, now);
                }
                return;
            }
            // The position itself drives the effects (FR-916).
            Behaviour::Speed | Behaviour::Size => return,
            _ => {}
        }
        let shaped = |send: f32| shaped_level(shape, level, 0, 1) * send / 100.0;
        let by_fixture = control
            .targets
            .iter()
            .any(|t| matches!(t, Link::Group { .. } | Link::Fixture { .. }));
        for target in &control.targets {
            match target {
                Link::Group { name: group } if behaviour == Behaviour::Level => {
                    let send = send_of(control, &format!("group:{group}"));
                    let _ = self.set_group_master(group, Percent(shaped(send)));
                }
                Link::GroupChannel { group, channel } => {
                    let send = send_of(control, &format!("groupchannel:{group}/{channel}"));
                    let level = Percent(shaped(send));
                    let _ = self.send_group_channel(name, group, channel, level, now);
                }
                Link::Attribute {
                    attribute,
                    group: Some(group),
                } if !by_fixture => {
                    let level = Percent(shaped(100.0));
                    let channel = format!("{attribute:?}");
                    let _ = self.send_group_channel(name, group, &channel, level, now);
                }
                &Link::Channel { universe, channel } => {
                    let send = send_of(control, &format!("channel:{universe}.{channel}"));
                    let value = (shaped(send) / 100.0 * 255.0).round() as u8;
                    let _ = self.set_channel_from(name, universe, channel, value);
                }
                _ => {}
            }
        }
        let fixtures: Vec<FixtureId> = if behaviour == Behaviour::Attribute {
            if by_fixture {
                self.control_fixtures(control)
            } else {
                Vec::new()
            }
        } else {
            control
                .targets
                .iter()
                .filter_map(|t| match t {
                    &Link::Fixture { fixture } => Some(fixture),
                    _ => None,
                })
                .collect()
        };
        let attribute = match behaviour {
            Behaviour::Attribute => control.attribute.unwrap_or(Attribute::Intensity),
            _ => Attribute::Intensity,
        };
        let count = fixtures.len();
        for (i, fixture) in fixtures.into_iter().enumerate() {
            let own = format!("fixture:{}", fixture.0);
            let send = if control.sends.iter().any(|s| s.target == own) {
                send_of(control, &own)
            } else {
                control
                    .targets
                    .iter()
                    .find_map(|t| match t {
                        Link::Group { name }
                            if self
                                .groups
                                .iter()
                                .any(|g| &g.name == name && g.fixtures.contains(&fixture)) =>
                        {
                            Some(send_of(control, &format!("group:{name}")))
                        }
                        _ => None,
                    })
                    .unwrap_or(100.0)
            };
            let level = Percent(shaped_level(shape, level, i, count) * send / 100.0);
            self.set_from(name, &[fixture], attribute, level);
        }
    }

    /// Keeps the position `level` of a control without a glide or a hand.
    fn place_control(&mut self, name: &str, level: f32) {
        self.control_levels.insert(name.to_string(), level);
        self.drive_effects(name, level);
    }

    /// Remembers the position `level` of the fader or knob `control`, which
    /// the operator moved: a fade of it ends there (FR-1122).
    // @req FR-401, FR-009, FR-916, FR-1122
    pub fn set_control_level(&mut self, control: &str, level: f32) {
        self.scene_state.glides.remove(control);
        self.scene_state.recalled.remove(control);
        self.place_control(control, level.clamp(0.0, 200.0));
    }

    /// The controls a recall set that no operator has moved since: a MIDI
    /// fader without motor picks them up (FR-1124).
    pub fn recalled_controls(&self) -> Vec<String> {
        self.scene_state.recalled.iter().cloned().collect()
    }

    /// Moves the faders on their way to a recalled level; whether one was.
    // @req FR-1122
    pub(super) fn tick_controls(&mut self, now: Instant) -> bool {
        let glides: Vec<(String, Glide)> = self
            .scene_state
            .glides
            .iter()
            .map(|(n, g)| (n.clone(), *g))
            .collect();
        for (name, glide) in &glides {
            let elapsed = now.saturating_duration_since(glide.start);
            let level = fade_point(
                glide.from,
                glide.to,
                Duration::ZERO,
                glide.duration,
                glide.curve,
                elapsed,
            );
            self.place_control(name, level);
            self.drive_control(name, level, now);
            if elapsed >= glide.duration {
                self.scene_state.glides.remove(name);
            }
        }
        !glides.is_empty()
    }

    // ---- snapshots -------------------------------------------------------

    /// The fixture channels that a control sends to.
    fn owned_channels(&self) -> HashSet<(FixtureId, Attribute)> {
        let mut owned: HashSet<(FixtureId, Attribute)> = self
            .controls
            .values()
            .flat_map(|values| values.keys().copied())
            .collect();
        for send in self
            .sends
            .iter()
            .filter(|s| !s.by_hand && s.source != super::PROGRAMMER)
        {
            for route in self.send_routes(&send.group, &send.channel) {
                if let Some(attribute) = route.attribute {
                    owned.insert((route.fixture, attribute));
                }
            }
        }
        for (universe, channel, _) in self.channel_controls.keys() {
            if let Some(key) = self.fixture_channel(*universe, *channel) {
                owned.insert(key);
            }
        }
        owned
    }

    /// The look of every fixture: the values set, by a scene, for selected
    /// fixtures or by hand, a channel set by hand as raw value included.
    // @req FR-1120, FR-1141
    fn looks_now(&self) -> BTreeMap<FixtureId, Look> {
        let mut levels = self.programmed_levels();
        self.fixtures
            .iter()
            .map(|fixture| {
                let mut set = levels.remove(&fixture.id).unwrap_or_default();
                let mut seen: Vec<Attribute> = Vec::new();
                for (offset, &attribute) in fixture.channels.iter().enumerate() {
                    if seen.contains(&attribute) {
                        continue;
                    }
                    seen.push(attribute);
                    let by_hand = u16::try_from(offset)
                        .ok()
                        .and_then(|o| self.overrides.get(&(fixture.universe, fixture.address + o)));
                    if let Some(o) = by_hand {
                        set.insert(attribute, f32::from(o.value) / 255.0 * 100.0);
                    }
                }
                let look = Look {
                    levels: set,
                    colour: self.showing.get(&fixture.id).cloned(),
                };
                (fixture.id, look)
            })
            .collect()
    }

    fn effect_names(&self) -> Vec<String> {
        self.effects()
            .instances
            .iter()
            .map(|i| i.name.clone())
            .collect()
    }

    fn snapshot(&self) -> Snapshot {
        let controls = self
            .level_controls()
            .keys()
            .map(|&name| {
                let level = self
                    .scene_state
                    .glides
                    .get(name)
                    .map(|g| g.to)
                    .or_else(|| self.control_level(name));
                (name.to_string(), level)
            })
            .collect();
        Snapshot {
            controls,
            effects: self
                .effect_names()
                .into_iter()
                .map(|n| {
                    let setting = self.scene_effect(&n);
                    (n, setting)
                })
                .collect(),
            palette: self.master_palette().map(str::to_string),
            looks: self.looks_now(),
        }
    }

    /// Every part the show has.
    fn all_parts(&self) -> Vec<ScenePart> {
        let controls = self
            .level_controls()
            .keys()
            .map(|&name| ScenePart::Control { name: name.into() })
            .collect::<Vec<_>>();
        controls
            .into_iter()
            .chain(
                self.effect_names()
                    .into_iter()
                    .map(|name| ScenePart::Effect { name }),
            )
            .chain(self.master_palette().map(|_| ScenePart::Palette))
            .chain(
                self.fixtures
                    .iter()
                    .map(|f| ScenePart::Look { fixture: f.id }),
            )
            .collect()
    }

    /// The level a channel without a set value has.
    fn rest_level(&self, fixture: FixtureId, attribute: Attribute) -> f32 {
        self.fixtures
            .iter()
            .find(|f| f.id == fixture)
            .and_then(|f| f.channels.iter().position(|a| *a == attribute))
            .and_then(|offset| self.details.get(&fixture)?.get(offset))
            .map_or(0.0, |d| f32::from(d.default) / 255.0 * 100.0)
    }

    /// Whether two looks of a fixture differ on a channel no control owns.
    fn looks_differ(
        &self,
        fixture: FixtureId,
        a: &Look,
        b: &Look,
        owned: &HashSet<(FixtureId, Attribute)>,
    ) -> bool {
        if a.colour != b.colour {
            return true;
        }
        a.levels
            .keys()
            .chain(b.levels.keys())
            .filter(|&&attribute| !owned.contains(&(fixture, attribute)))
            .filter(|attribute| a.colour.is_none() || !COLOUR_ATTRIBUTES.contains(attribute))
            .any(|&attribute| {
                let level = |look: &Look| {
                    look.levels
                        .get(&attribute)
                        .copied()
                        .unwrap_or_else(|| self.rest_level(fixture, attribute))
                };
                !close(level(a), level(b))
            })
    }

    /// Whether `part` differs between two snapshots.
    fn changed(
        &self,
        part: &ScenePart,
        before: &Snapshot,
        now: &Snapshot,
        owned: &HashSet<(FixtureId, Attribute)>,
    ) -> bool {
        match part {
            ScenePart::Control { name } => {
                match (before.controls.get(name), now.controls.get(name)) {
                    (Some(&Some(a)), Some(&Some(b))) => !close(a, b),
                    (Some(None), Some(Some(_))) => true,
                    _ => false,
                }
            }
            ScenePart::Effect { name } => match (before.effects.get(name), now.effects.get(name)) {
                (Some(a), Some(b)) => {
                    a.running != b.running
                        || (b.running && !(close(a.speed, b.speed) && close(a.size, b.size)))
                }
                _ => false,
            },
            ScenePart::Palette => before.palette != now.palette,
            ScenePart::Look { fixture } => {
                match (before.looks.get(fixture), now.looks.get(fixture)) {
                    (Some(a), Some(b)) => self.looks_differ(*fixture, a, b, owned),
                    _ => false,
                }
            }
        }
    }

    /// What `scene` stores for `part`, as a snapshot; `None` if it does not
    /// hold it.
    fn stored(&self, scene: &Scene, part: &ScenePart) -> Option<Snapshot> {
        let mut stored = Snapshot::default();
        match part {
            ScenePart::Control { name } => {
                let level = *scene.controls.get(name)?;
                stored.controls.insert(name.clone(), Some(level));
            }
            ScenePart::Effect { name } => {
                stored
                    .effects
                    .insert(name.clone(), *scene.effects.get(name)?);
            }
            ScenePart::Palette => stored.palette = Some(scene.palette.clone()?),
            ScenePart::Look { fixture } => {
                if !scene.holds_look(*fixture) {
                    return None;
                }
                let look = Look {
                    levels: scene
                        .values
                        .iter()
                        .filter(|v| v.fixture == *fixture)
                        .map(|v| (v.attribute, v.level))
                        .collect(),
                    colour: scene
                        .colours
                        .iter()
                        .find(|c| c.fixture == *fixture)
                        .map(|c| c.colour.clone()),
                };
                stored.looks.insert(*fixture, look);
            }
        }
        Some(stored)
    }

    /// Whether the current scene is modified (FR-1125), and the parts changed
    /// since it was recalled or saved (FR-1130, FR-1135).
    // @req FR-1125, FR-1130
    pub fn scene_changes(&self) -> (bool, Vec<ScenePart>) {
        let Some(baseline) = &self.scene_state.baseline else {
            return (false, Vec::new());
        };
        let Some(scene) = self
            .current_scene
            .as_deref()
            .and_then(|name| self.scenes.iter().find(|s| s.name == name))
        else {
            return (false, Vec::new());
        };
        let now = self.snapshot();
        let owned = self.owned_channels();
        let changed: Vec<ScenePart> = self
            .all_parts()
            .into_iter()
            .filter(|part| self.changed(part, baseline, &now, &owned))
            .collect();
        let modified = changed.iter().any(|part| {
            self.stored(scene, part)
                .is_some_and(|stored| self.changed(part, &stored, &now, &owned))
        });
        (modified, changed)
    }

    /// Whether the current scene is modified (FR-1125).
    pub fn scene_modified(&self) -> bool {
        self.scene_changes().0
    }

    /// The parts changed since the recall of the current scene that it does
    /// not hold or holds with another setting.
    pub fn changed_parts(&self) -> Vec<ScenePart> {
        self.scene_changes().1
    }

    /// The time the latest recall still fades.
    pub fn scene_fading(&self, now: Instant) -> Option<Duration> {
        let left = self.scene_state.fade_until?.checked_duration_since(now)?;
        (!left.is_zero()).then_some(left)
    }

    // ---- storing ---------------------------------------------------------

    /// Stores the present setting of `part` in `scene`.
    fn store_part(
        &self,
        scene: &mut Scene,
        part: &ScenePart,
        now: &Snapshot,
        owned: &HashSet<(FixtureId, Attribute)>,
    ) {
        match part {
            ScenePart::Control { name } => {
                let level = self.control_setting(name);
                scene.controls.insert(name.clone(), level);
            }
            ScenePart::Effect { name } => {
                if let Some(&setting) = now.effects.get(name) {
                    scene.effects.insert(name.clone(), setting);
                }
            }
            ScenePart::Palette => scene.palette.clone_from(&now.palette),
            ScenePart::Look { fixture } => {
                scene.drop_look(*fixture);
                scene.looks.push(*fixture);
                let Some(look) = now.looks.get(fixture) else {
                    return;
                };
                scene.values.extend(
                    look.levels
                        .iter()
                        .filter(|&(&a, _)| !owned.contains(&(*fixture, a)))
                        .map(|(&attribute, &level)| SceneValue {
                            fixture: *fixture,
                            attribute,
                            level,
                        }),
                );
                if let Some(colour) = &look.colour {
                    scene.colours.push(SceneColour {
                        fixture: *fixture,
                        colour: colour.clone(),
                    });
                }
            }
        }
    }

    /// The baseline takes over the present setting of `parts`.
    fn rebase(&mut self, parts: &[ScenePart], now: &Snapshot) {
        let Some(baseline) = &mut self.scene_state.baseline else {
            return;
        };
        for part in parts {
            match part {
                ScenePart::Control { name } => {
                    if let Some(&level) = now.controls.get(name) {
                        baseline.controls.insert(name.clone(), level);
                    }
                }
                ScenePart::Effect { name } => {
                    if let Some(&setting) = now.effects.get(name) {
                        baseline.effects.insert(name.clone(), setting);
                    }
                }
                ScenePart::Palette => baseline.palette.clone_from(&now.palette),
                ScenePart::Look { fixture } => {
                    if let Some(look) = now.looks.get(fixture) {
                        baseline.looks.insert(*fixture, look.clone());
                    }
                }
            }
        }
    }

    /// Stores the parts the current scene holds, and those of `include`, with
    /// their present settings (FR-1129).
    // @req FR-1129
    pub fn save_current_scene(
        &mut self,
        include: &[ScenePart],
        _now: Instant,
    ) -> Result<(), EngineError> {
        let name = self
            .current_scene
            .clone()
            .ok_or_else(|| EngineError("no scene was recalled yet".into()))?;
        let index = self.scene_index(&name)?;
        let present = self.snapshot();
        let owned = self.owned_channels();
        let mut scene = self.scenes[index].clone();
        let parts: Vec<ScenePart> = self
            .all_parts()
            .into_iter()
            .filter(|part| {
                name == DEFAULT_SCENE
                    || include.contains(part)
                    || self.stored(&scene, part).is_some()
            })
            .collect();
        for part in &parts {
            self.store_part(&mut scene, part, &present, &owned);
        }
        self.scenes[index] = scene;
        self.rebase(&parts, &present);
        self.settle_rows();
        Ok(())
    }

    /// Save for a button, where the show allows it (FR-1065).
    // @req FR-1065
    pub fn save_current_scene_from_button(&mut self, now: Instant) -> Result<(), EngineError> {
        if !self.scene_state.buttons_save {
            return Err(EngineError(
                "buttons may not save scenes; allow it under Settings".into(),
            ));
        }
        self.save_current_scene(&[], now)
    }

    /// Whether buttons may save scenes (FR-1065).
    pub fn buttons_save(&self) -> bool {
        self.scene_state.buttons_save
    }

    /// Allows buttons to save scenes, or not (Q-563).
    // @req FR-1065
    pub fn set_buttons_save(&mut self, on: bool) {
        self.scene_state.buttons_save = on;
    }

    /// Stores every part as a new scene "Scene n", which becomes the current
    /// one, and returns its name (FR-1131).
    // @req FR-1131
    pub fn save_scene_as_new(&mut self, _now: Instant) -> Result<String, EngineError> {
        let name = (1..)
            .map(|n| format!("Scene {n}"))
            .find(|name| !self.scenes.iter().any(|s| &s.name == name))
            .expect("a free number");
        let current = self
            .current_scene
            .as_deref()
            .and_then(|c| self.scenes.iter().find(|s| s.name == c));
        let mut scene = Scene {
            name: name.clone(),
            fade_ms: current.map_or(NEW_FADE_MS, |s| s.fade_ms),
            timing: current.map(|s| s.timing).unwrap_or_default(),
            ..Scene::default()
        };
        let present = self.snapshot();
        let owned = self.owned_channels();
        for part in self.all_parts() {
            self.store_part(&mut scene, &part, &present, &owned);
        }
        self.scenes.push(scene);
        self.make_current(&name);
        self.scene_state.baseline = Some(present);
        self.scene_state.fade_until = None;
        self.settle_rows();
        Ok(name)
    }

    fn make_current(&mut self, name: &str) {
        if let Some(before) = self.current_scene.replace(name.to_string())
            && before != name
        {
            self.scene_state.previous = Some(before);
        }
        // @req FR-913
        self.status_recall = Some(name.to_string());
    }

    /// Adds `part` to the scene `scene` with its present setting, or removes
    /// it (FR-1134).
    // @req FR-1126, FR-1134
    pub fn set_scene_part(
        &mut self,
        scene: &str,
        part: &ScenePart,
        on: bool,
        _now: Instant,
    ) -> Result<(), EngineError> {
        let index = self.scene_index(scene)?;
        if scene == DEFAULT_SCENE && !on {
            return Err(EngineError("the Default scene holds every part".into()));
        }
        if on && !self.all_parts().contains(part) {
            return Err(EngineError("the show has no such part".into()));
        }
        let mut changed = self.scenes[index].clone();
        let present = self.snapshot();
        if on {
            let owned = self.owned_channels();
            self.store_part(&mut changed, part, &present, &owned);
        } else {
            changed.drop_part(part);
        }
        self.scenes[index] = changed;
        if self.current_scene.as_deref() == Some(scene) {
            self.rebase(std::slice::from_ref(part), &present);
        }
        self.settle_rows();
        Ok(())
    }

    /// Sets the fade time of a scene (FR-1134).
    // @req FR-1134
    pub fn set_scene_fade(&mut self, scene: &str, fade: Duration) -> Result<(), EngineError> {
        let index = self.scene_index(scene)?;
        self.scenes[index].fade_ms = u32::try_from(fade.as_millis()).unwrap_or(u32::MAX);
        Ok(())
    }

    /// Removes from the scene the looks of the other fixtures and every
    /// control, effect and palette part (FR-1147).
    // @req FR-1147
    pub fn keep_only_fixtures(
        &mut self,
        scene: &str,
        fixtures: &[FixtureId],
    ) -> Result<(), EngineError> {
        let index = self.scene_index(scene)?;
        if scene == DEFAULT_SCENE {
            return Err(EngineError("the Default scene holds every part".into()));
        }
        if fixtures.is_empty() {
            return Err(EngineError("select at least one fixture".into()));
        }
        let scene = &mut self.scenes[index];
        scene.controls.clear();
        scene.effects.clear();
        scene.palette = None;
        scene.looks.retain(|f| fixtures.contains(f));
        scene.values.retain(|v| fixtures.contains(&v.fixture));
        scene.colours.retain(|c| fixtures.contains(&c.fixture));
        self.settle_rows();
        Ok(())
    }

    /// Adds to the Default scene every part the show has gained, and forgets
    /// in every scene what the show has lost (FR-1126).
    // @req FR-1126
    pub(super) fn sync_default(&mut self) {
        let controls: BTreeSet<String> = self
            .level_controls()
            .keys()
            .map(|&n| n.to_string())
            .collect();
        let effects: BTreeSet<String> = self.effect_names().into_iter().collect();
        let fixtures: BTreeSet<FixtureId> = self.fixtures.iter().map(|f| f.id).collect();
        for scene in &mut self.scenes {
            scene.controls.retain(|n, _| controls.contains(n));
            scene.effects.retain(|n, _| effects.contains(n));
            scene.looks.retain(|f| fixtures.contains(f));
        }
        let Some(index) = self.scenes.iter().position(|s| s.name == DEFAULT_SCENE) else {
            return;
        };
        let mut scene = self.scenes[index].clone();
        for name in &controls {
            if !scene.controls.contains_key(name) {
                let level = self.control_setting(name);
                scene.controls.insert(name.clone(), level);
            }
        }
        for name in &effects {
            if !scene.effects.contains_key(name) {
                scene.effects.insert(name.clone(), self.scene_effect(name));
            }
        }
        if scene.palette.is_none() {
            scene.palette = self.master_palette().map(str::to_string);
        }
        for fixture in &self.fixtures {
            if scene.holds_look(fixture.id) {
                continue;
            }
            // A fixture that is new has at most values set for it.
            scene.looks.push(fixture.id);
            scene
                .values
                .extend(fixture.channels.iter().filter_map(|&attribute| {
                    let value = self.values.get(&(fixture.id, attribute))?;
                    Some(SceneValue {
                        fixture: fixture.id,
                        attribute,
                        level: value.level.0,
                    })
                }));
        }
        self.scenes[index] = scene;
    }

    /// Gives a loaded show its Default scene, with every part as it is, if it
    /// has none, and starts the scene state anew.
    // @req FR-1126
    pub(super) fn load_scene_state(&mut self, buttons_save: bool) {
        self.scene_state = SceneState {
            buttons_save,
            ..SceneState::default()
        };
        if !self.scenes.iter().any(|s| s.name == DEFAULT_SCENE) {
            let mut scene = Scene {
                name: DEFAULT_SCENE.into(),
                fade_ms: NEW_FADE_MS,
                ..Scene::default()
            };
            let present = self.snapshot();
            let owned = self.owned_channels();
            for part in self.all_parts() {
                self.store_part(&mut scene, &part, &present, &owned);
            }
            self.scenes.insert(0, scene);
        }
        self.sync_default();
    }

    // ---- recall ----------------------------------------------------------

    /// Starts or stops the effect instance and sets its speed and size.
    // @req FR-1123
    fn apply_scene_effect(
        &mut self,
        name: &str,
        setting: SceneEffect,
        now: Instant,
        at_once: bool,
    ) {
        let present = self.scene_effect(name);
        if setting.running {
            if !present.running {
                // Refused only while the most instances run.
                let _ = if at_once {
                    self.run_effect(name, false, now)
                } else {
                    self.launch_effect(name, now)
                };
            }
            if !close(setting.speed, present.speed) || !present.running {
                let _ = self.set_effect_rate(name, super::EffectRate::Speed, setting.speed);
            }
            if !close(setting.size, present.size) || !present.running {
                let _ = self.set_effect_rate(name, super::EffectRate::Size, setting.size);
            }
        } else if present.running {
            let _ = if at_once {
                self.stop_effect(name)
            } else {
                self.release_effect(name, now)
            };
        }
    }

    /// Ends the hold of every channel set by hand that the look of `scene`
    /// holds; the fade to the stored value starts from the value held.
    // @req FR-1148
    fn release_holds(&mut self, scene: &Scene) {
        let held: HashSet<(FixtureId, Attribute)> = scene
            .values
            .iter()
            .map(|v| (v.fixture, v.attribute))
            .collect();
        let mut from: BTreeMap<(FixtureId, Attribute), f32> = BTreeMap::new();
        // Group channels set by hand that reach a held channel: the other
        // channels stay held by hand one by one.
        let sends = std::mem::take(&mut self.sends);
        for send in sends {
            let routes = if send.by_hand {
                self.send_routes(&send.group, &send.channel)
            } else {
                Vec::new()
            };
            let touched = routes
                .iter()
                .any(|r| r.attribute.is_some_and(|a| held.contains(&(r.fixture, a))));
            if !touched {
                self.sends.push(send);
                continue;
            }
            for route in routes {
                let Some(attribute) = route.attribute else {
                    continue;
                };
                let key = (route.fixture, attribute);
                let level = route.pass(send.level);
                if held.contains(&key) {
                    from.insert(key, level);
                } else {
                    self.hand.insert(key, (level, send.order));
                }
            }
        }
        for &key in &held {
            if let Some((level, _)) = self.hand.remove(&key) {
                from.insert(key, level);
            }
        }
        let overrides: Vec<(u16, u16)> = self.overrides.keys().copied().collect();
        for (universe, channel) in overrides {
            let Some(key) = self.fixture_channel(universe, channel) else {
                continue;
            };
            if held.contains(&key)
                && let Some(o) = self.overrides.remove(&(universe, channel))
            {
                from.insert(key, f32::from(o.value) / 255.0 * 100.0);
            }
        }
        for (key, level) in from {
            self.values.insert(
                key,
                Value {
                    level: Percent(level),
                    order: self.order,
                },
            );
            self.fades.remove(&key);
        }
    }

    /// Recalls the scene `name` at `now`, with its fades or, if `at_once`,
    /// without them: every part it holds is set to its stored setting, and
    /// nothing else changes.
    // @req FR-1121, FR-1122, FR-1123, FR-013, FR-110, FR-111, FR-112
    pub(super) fn recall(
        &mut self,
        name: &str,
        now: Instant,
        at_once: bool,
    ) -> Result<(), EngineError> {
        let scene = self.scenes[self.scene_index(name)?].clone();
        let moving = self.apply_parts(&scene, now, at_once);
        // @req FR-400
        self.make_current(&scene.name);
        self.scene_state.baseline = Some(self.snapshot());
        let look = if at_once || scene.values.is_empty() {
            Duration::ZERO
        } else {
            self.recall_override()
                .unwrap_or_else(|| scene_length(&scene))
        };
        self.fade_for(now, look.max(moving));
        Ok(())
    }

    fn fade_for(&mut self, now: Instant, time: Duration) {
        self.scene_state.fade_until = (!time.is_zero()).then(|| now + time);
    }

    /// Sets every part `scene` holds to its stored setting; the time the
    /// faders take.
    // @req FR-1121, FR-1122, FR-1148
    fn apply_parts(&mut self, scene: &Scene, now: Instant, at_once: bool) -> Duration {
        for (effect, setting) in scene.effects.clone() {
            if self.instance_index(&effect).is_ok() {
                self.apply_scene_effect(&effect, setting, now, at_once);
            }
        }
        if let Some(palette) = scene.palette.clone() {
            let cut = PaletteChange {
                fade: false,
                ..PaletteChange::default()
            };
            // A palette that is gone leaves the master as it is.
            let _ = self.switch_master(&palette, at_once.then_some(cut), now);
        }
        self.release_holds(scene);
        self.apply_values(scene, |_| true, now, at_once);
        self.recall_clips(scene, now);
        let fade = self
            .recall_override()
            .unwrap_or(Duration::from_millis(u64::from(scene.fade_ms)));
        let fade = if at_once { Duration::ZERO } else { fade };
        let mut moving = Duration::ZERO;
        for (control, &to) in &scene.controls {
            if !self.level_controls().contains_key(control.as_str()) {
                continue;
            }
            let from = self.control_setting(control);
            self.scene_state.glides.remove(control);
            self.scene_state.recalled.insert(control.clone());
            if close(from, to) {
                self.place_control(control, to);
            } else if fade.is_zero() {
                self.place_control(control, to);
                self.drive_control(control, to, now);
            } else {
                self.place_control(control, from);
                self.scene_state.glides.insert(
                    control.clone(),
                    Glide {
                        from,
                        to,
                        start: now,
                        duration: fade,
                        curve: scene.timing.curve,
                    },
                );
                moving = fade;
            }
        }
        moving
    }

    // ---- the state slot and leaving a scene ------------------------------

    /// Stores the present setting of every part in the state slot, in place
    /// of what it held (FR-1407).
    // @req FR-1407
    pub fn save_state(&mut self, _now: Instant) {
        let mut slot = Scene::default();
        let present = self.snapshot();
        let owned = self.owned_channels();
        for part in self.all_parts() {
            self.store_part(&mut slot, &part, &present, &owned);
        }
        self.scene_state.slot = Some(slot);
    }

    /// Whether the state slot holds a state.
    pub fn state_saved(&self) -> bool {
        self.scene_state.slot.is_some()
    }

    /// Sets every part to what the state slot holds, at once or over the
    /// "Fade time"; the current scene stays. Nothing changes while the slot
    /// is empty.
    // @req FR-1408, FR-1409
    pub fn recall_state(&mut self, now: Instant) {
        let Some(slot) = self.scene_state.slot.clone() else {
            return;
        };
        let moving = self.apply_parts(&slot, now, false);
        // The values count for the current scene, not for a scene of their own.
        let current = self.current_scene.clone();
        for value in &slot.values {
            let key = (value.fixture, value.attribute);
            match &current {
                Some(name) => self.origins.insert(key, name.clone()),
                None => self.origins.remove(&key),
            };
        }
        let look = self.recall_override().unwrap_or_default();
        self.fade_for(now, look.max(moving));
    }

    /// Makes no scene current and releases the look of the one that was, over
    /// its fade time or the "Fade time"; controls, effects and the palette
    /// stay (FR-1418).
    // @req FR-1418, FR-1420
    pub fn leave_scene(&mut self, now: Instant) {
        self.status_recall = None;
        self.scene_state.baseline = None;
        let Some(name) = self.current_scene.take() else {
            return;
        };
        self.end_fallback();
        let Some(scene) = self.scenes.iter().find(|s| s.name == name).cloned() else {
            return;
        };
        let fade = self
            .recall_fade
            .unwrap_or(Duration::from_millis(u64::from(scene.fade_ms)));
        let mut keys: BTreeSet<(FixtureId, Attribute)> = scene
            .values
            .iter()
            .map(|v| (v.fixture, v.attribute))
            .collect();
        for colour in &scene.colours {
            keys.extend(COLOUR_ATTRIBUTES.map(|a| (colour.fixture, a)));
            if self.showing.get(&colour.fixture) == Some(&colour.colour) {
                self.showing.remove(&colour.fixture);
            }
        }
        self.release_values(keys, now, fade, scene.timing.curve);
    }

    /// Fades the set values of `keys` to what their channels have without
    /// them, and removes them then; a stepped one at once.
    fn release_values(
        &mut self,
        keys: BTreeSet<(FixtureId, Attribute)>,
        now: Instant,
        fade: Duration,
        curve: Curve,
    ) {
        let held: Vec<((FixtureId, Attribute), Value, f32)> = keys
            .into_iter()
            .filter_map(|key| {
                let value = *self.values.get(&key)?;
                Some((key, value, self.current(key, now)))
            })
            .collect();
        for (key, ..) in &held {
            self.values.remove(key);
            self.fades.remove(key);
            self.origins.remove(key);
        }
        if fade.is_zero() {
            return;
        }
        let without = self.programmed_levels();
        for (key, value, from) in held {
            if key.1.is_stepped() {
                continue;
            }
            let to = without
                .get(&key.0)
                .and_then(|levels| levels.get(&key.1))
                .copied()
                .unwrap_or_else(|| self.rest_level(key.0, key.1));
            // The order stays, so that the value wins only where it did.
            self.values.insert(
                key,
                Value {
                    level: Percent(to),
                    order: value.order,
                },
            );
            self.fades.insert(
                key,
                super::Fade {
                    from,
                    start: now,
                    delay: Duration::ZERO,
                    duration: fade,
                    curve,
                    order: value.order,
                },
            );
            self.scene_state.releasing.push(Release {
                key,
                order: value.order,
                until: now + fade,
            });
        }
        self.fade_for(now, fade);
    }

    /// Removes the released values whose fade has ended; whether one was.
    // @req FR-1418
    pub(super) fn tick_releases(&mut self, now: Instant) -> bool {
        let (done, running): (Vec<Release>, Vec<Release>) = self
            .scene_state
            .releasing
            .iter()
            .partition(|r| now >= r.until);
        self.scene_state.releasing = running;
        for release in &done {
            let same = |v: &Value| v.order == release.order;
            if self.values.get(&release.key).is_some_and(same) {
                self.values.remove(&release.key);
                self.fades.remove(&release.key);
            }
        }
        !done.is_empty()
    }

    /// Recalls the scene that was current before the last recall (FR-1063).
    // @req FR-1063
    pub fn recall_previous_scene(&mut self, now: Instant) -> Result<(), EngineError> {
        let name = self
            .scene_state
            .previous
            .clone()
            .ok_or_else(|| EngineError("there is no previous scene".into()))?;
        self.recall_scene(&name, now)
    }

    /// Opens a show: loads it and recalls its Default scene without a fade;
    /// a restart of the server loads it only (FR-1127, Q-585).
    // @req FR-1127
    pub fn open_project(
        &mut self,
        project: &crate::projects::Project,
        now: Instant,
        fade: Duration,
    ) -> Result<(), EngineError> {
        self.load_project(project, now, fade)?;
        // Default holds the look of every fixture, so nothing set before
        // stays.
        self.values.clear();
        self.origins.clear();
        self.fades.clear();
        self.recall(DEFAULT_SCENE, now, true)
    }

    /// Moves the controls of the next scene of a crossfader from `from`
    /// towards it, as far as `share` of the travel (FR-1145).
    // @req FR-1145
    pub(super) fn crossfade_controls(
        &mut self,
        scene: &Scene,
        from: &BTreeMap<String, f32>,
        share: f32,
        now: Instant,
    ) {
        for (control, &to) in &scene.controls {
            let Some(&start) = from.get(control) else {
                continue;
            };
            let level = fade_point(
                start,
                to,
                Duration::ZERO,
                Duration::from_secs(1),
                scene.timing.curve,
                Duration::from_secs_f32(share),
            );
            if !close(self.control_setting(control), level) {
                self.scene_state.glides.remove(control);
                self.place_control(control, level);
                self.drive_control(control, level, now);
            }
        }
    }

    /// The present positions of the controls `scene` holds.
    pub(super) fn control_positions(&self, scene: &Scene) -> BTreeMap<String, f32> {
        scene
            .controls
            .keys()
            .map(|n| (n.clone(), self.control_setting(n)))
            .collect()
    }

    /// Keeps the parts of a renamed effect instance.
    pub(super) fn rename_effect_parts(&mut self, from: &str, to: &str) {
        for scene in self.scenes.iter_mut().chain(&mut self.scene_state.slot) {
            if let Some(setting) = scene.effects.remove(from) {
                scene.effects.insert(to.to_string(), setting);
            }
        }
        if let Some(baseline) = &mut self.scene_state.baseline
            && let Some(setting) = baseline.effects.remove(from)
        {
            baseline.effects.insert(to.to_string(), setting);
        }
    }

    /// Keeps the palette part of a renamed or deleted palette.
    pub(super) fn rename_palette_parts(&mut self, from: &str, to: Option<&str>) {
        for scene in self.scenes.iter_mut().chain(&mut self.scene_state.slot) {
            if scene.palette.as_deref() == Some(from) {
                scene.palette = to.map(str::to_string);
            }
        }
        if let Some(baseline) = &mut self.scene_state.baseline
            && baseline.palette.as_deref() == Some(from)
        {
            baseline.palette = to.map(str::to_string);
        }
    }

    /// Refuses to rename or delete the Default scene (FR-1126).
    // @req FR-1126
    pub(super) fn check_not_default(name: &str) -> Result<(), EngineError> {
        if scene_name(name)? == DEFAULT_SCENE {
            return Err(EngineError(
                "the Default scene cannot be renamed, deleted or replaced".into(),
            ));
        }
        Ok(())
    }
}

impl Scene {
    /// Whether the scene holds the look of `fixture`.
    pub fn holds_look(&self, fixture: FixtureId) -> bool {
        self.looks.contains(&fixture)
            || self.values.iter().any(|v| v.fixture == fixture)
            || self.colours.iter().any(|c| c.fixture == fixture)
    }

    fn drop_look(&mut self, fixture: FixtureId) {
        self.looks.retain(|&f| f != fixture);
        self.values.retain(|v| v.fixture != fixture);
        self.colours.retain(|c| c.fixture != fixture);
    }

    fn drop_part(&mut self, part: &ScenePart) {
        match part {
            ScenePart::Control { name } => {
                self.controls.remove(name);
            }
            ScenePart::Effect { name } => {
                self.effects.remove(name);
            }
            ScenePart::Palette => self.palette = None,
            ScenePart::Look { fixture } => self.drop_look(*fixture),
        }
    }
}
