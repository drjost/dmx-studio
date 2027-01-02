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
use crate::layouts::{Control, ControlKind, Link, OutputValue, RowDrive, RowOutput, Shaping};

/// The values of the outputs of one control.
type Outputs = BTreeMap<RowOutput, f32>;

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

/// The level of a group fader in a scene (FR-1594).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SceneGroupFader {
    pub group: String,
    pub channel: String,
    pub level: f32,
}

/// One part of a scene (FR-1120).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(tag = "type")]
#[ts(export)]
pub enum ScenePart {
    /// The level of a fader or knob, or the outputs of an XY pad, a colour
    /// mixer or the sliders of a colour picker.
    Control { name: String },
    /// The running state, speed and size of an effect instance.
    Effect { name: String },
    /// The master palette.
    Palette,
    /// The channel values of a fixture that no control owns.
    Look { fixture: FixtureId },
    /// The level of the fader of a group channel (FR-1594).
    GroupFader { group: String, channel: String },
}

/// A group fader by group and group channel.
pub(super) type FaderKey = (String, String);

fn fader_key(group: &str, channel: &str) -> FaderKey {
    (group.to_string(), channel.to_string())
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
    /// No level for a fader that is not set.
    controls: BTreeMap<String, Option<f32>>,
    outputs: BTreeMap<String, Option<Outputs>>,
    effects: BTreeMap<String, SceneEffect>,
    palette: Option<String>,
    looks: BTreeMap<FixtureId, Look>,
    /// The group faders that send.
    group_faders: BTreeMap<FaderKey, f32>,
}

/// A fader or knob on its way to a recalled level, or to "not set" (FR-1122,
/// FR-1634).
#[derive(Clone, Copy, Debug)]
struct ControlGlide {
    from: f32,
    /// None for "not set".
    to: Option<f32>,
    start: Instant,
    duration: Duration,
    curve: Curve,
    /// Only the position moves: to or from "not set" the light fades from mix
    /// to mix, and what the control sends is at its goal at once.
    position_only: bool,
}

/// The way of a group fader to a recalled level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Glide {
    from: f32,
    to: f32,
    start: Instant,
    duration: Duration,
    curve: Curve,
}

/// A group fader on its way to a recalled level (FR-1594).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct GroupFade {
    glide: Glide,
    /// That of its group channel, kept here so that no frame looks it up.
    processing: Processing,
}

/// Outputs of a control on their way to recalled values (FR-1521); a control
/// has one of these for each recall whose outputs are still moving.
#[derive(Clone, Debug)]
struct OutputGlide {
    from: Outputs,
    to: Outputs,
    start: Instant,
    duration: Duration,
    curve: Curve,
}

impl OutputGlide {
    fn at(&self, now: Instant) -> Outputs {
        let elapsed = now.saturating_duration_since(self.start);
        between(&self.from, &self.to, self.duration, self.curve, elapsed)
    }
}

/// The values `elapsed` into a fade of `duration` from `from` to `to`.
fn between(
    from: &Outputs,
    to: &Outputs,
    duration: Duration,
    curve: Curve,
    elapsed: Duration,
) -> Outputs {
    to.iter()
        .map(|(&output, &to)| {
            let from = from.get(&output).copied().unwrap_or(to);
            let level = fade_point(from, to, Duration::ZERO, duration, curve, elapsed);
            (output, level)
        })
        .collect()
}

fn all_close(a: &Outputs, b: &Outputs) -> bool {
    a.len() == b.len()
        && a.iter()
            .all(|(output, &level)| b.get(output).is_some_and(|&other| close(level, other)))
}

/// What the engine keeps for scenes besides the scenes themselves.
#[derive(Clone, Debug, Default)]
pub(super) struct SceneState {
    /// The settings when the current scene was recalled or saved.
    baseline: Option<Snapshot>,
    glides: BTreeMap<String, ControlGlide>,
    output_glides: BTreeMap<String, Vec<OutputGlide>>,
    /// The controls a recall set and no operator has moved since.
    recalled: BTreeSet<String>,
    /// The scene that was current before the last recall (FR-1063).
    previous: Option<String>,
    fade_until: Option<Instant>,
    /// The show setting "Buttons may save scenes" (Q-563).
    pub(super) buttons_save: bool,
    /// The one state slot, for the running session only (FR-1407).
    slot: Option<Scene>,
}

/// The level of fixture `index` of `count` at the position `level` of a
/// fader (FR-416 to FR-419), as the client computes it.
pub(super) fn shaped_level(shape: Option<&Shaping>, level: f32, index: usize, count: usize) -> f32 {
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

    /// The XY pads, colour mixers and colour pickers with link rows, each name
    /// once: their outputs are parts of scenes (FR-1520).
    // @req FR-1520
    fn output_controls(&self) -> BTreeMap<&str, &Control> {
        let mut found = BTreeMap::new();
        for control in self
            .layouts
            .iter()
            .flat_map(|l| &l.pages)
            .flat_map(|p| &p.controls)
            .filter(|c| !c.rows.is_empty() && !c.outputs().is_empty())
        {
            found.entry(control.name.as_str()).or_insert(control);
        }
        found
    }

    /// The values of the outputs of the control `name`: where they go, or as
    /// they are now.
    fn output_setting(&self, name: &str) -> Outputs {
        let mut values = self.present_outputs(name);
        for glide in self
            .scene_state
            .output_glides
            .get(name)
            .into_iter()
            .flatten()
        {
            values.extend(glide.to.iter().map(|(&output, &level)| (output, level)));
        }
        values
    }

    /// The values of the outputs of the control `name` as they are now: where
    /// they are, or where what they drive puts them.
    fn present_outputs(&self, name: &str) -> Outputs {
        let Some(control) = self.output_controls().get(name).copied() else {
            return Outputs::new();
        };
        let kept = self.control_outputs.get(name);
        control
            .outputs()
            .into_iter()
            .map(|output| {
                let level = kept
                    .and_then(|k| k.get(&output).copied())
                    .unwrap_or_else(|| self.derived_output(control, output));
                (output, level)
            })
            .collect()
    }

    /// The value of an output that was never moved, from what it drives; else
    /// the middle of a pad and a dark colour.
    fn derived_output(&self, control: &Control, output: RowOutput) -> f32 {
        let driven = control.rows.iter().find_map(|r| match r.drive {
            RowDrive::Output {
                output: o,
                attribute,
            } if o == output => self
                .row_fixtures(&r.target)
                .into_iter()
                .find_map(|id| self.values.get(&(id, attribute)).map(|v| v.level.0))
                .or_else(|| {
                    let rest = self.rest_position(&r.target, attribute);
                    (rest > 0.0).then_some(rest)
                }),
            _ => None,
        });
        driven.unwrap_or(match output {
            RowOutput::X | RowOutput::Y => 50.0,
            _ => 0.0,
        })
    }

    /// Feeds the rows of a control with `values` and what its other outputs
    /// are at, as a move of it does: a colour mixer mixes white and amber
    /// from the outputs of one call.
    // @req FR-1521
    fn feed_outputs(&mut self, name: &str, values: &Outputs) {
        let mut all = self.present_outputs(name);
        all.extend(values.iter().map(|(&output, &level)| (output, level)));
        let values: Vec<OutputValue> = all
            .iter()
            .map(|(&output, &level)| OutputValue { output, level })
            .collect();
        // A control without rows any more takes nothing.
        let _ = self.drive_outputs(name, &values);
    }

    /// Ends the fade of the outputs of a control the operator moved.
    pub(super) fn end_output_fade(&mut self, name: &str) {
        self.scene_state.output_glides.remove(name);
    }

    /// Ends the fades of the outputs `driven` of a control; its other outputs
    /// go on.
    // @req FR-1122, FR-1521
    fn end_output_fades_of(&mut self, name: &str, driven: &Outputs) {
        let Some(glides) = self.scene_state.output_glides.get_mut(name) else {
            return;
        };
        for glide in glides.iter_mut() {
            glide.to.retain(|output, _| !driven.contains_key(output));
        }
        glides.retain(|glide| !glide.to.is_empty());
        if glides.is_empty() {
            self.scene_state.output_glides.remove(name);
        }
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
        let Some(row) = control.rows.first() else {
            return 0.0;
        };
        match &row.drive {
            // 100 % speed stands at the middle (Q-634).
            RowDrive::Speed => 50.0,
            RowDrive::Size => 100.0,
            RowDrive::ChannelValue => ValueChannel::of(&row.target)
                .and_then(|key| self.channel_values.get(&key).copied())
                .unwrap_or(0.0),
            &RowDrive::Attribute { attribute } => self
                .row_fixtures(&row.target)
                .into_iter()
                .find_map(|id| set(id, attribute))
                .unwrap_or_else(|| self.rest_position(&row.target, attribute)),
            _ => 0.0,
        }
    }

    /// The position of a fader for `attribute` while no value is set on the
    /// fixtures of `target`: that of the first one that has the attribute,
    /// which is full for a virtual Intensity, as devices show it.
    // @req FR-1605, FR-1607
    fn rest_position(&self, target: &Link, attribute: Attribute) -> f32 {
        self.first_with(target, attribute)
            .map_or(0.0, |id| self.unset_level((id, attribute)))
    }

    fn first_with(&self, target: &Link, attribute: Attribute) -> Option<FixtureId> {
        self.row_fixtures(target)
            .into_iter()
            .find(|&id| self.fixtures.iter().any(|f| f.id == id && f.has(attribute)))
    }

    /// The setting of the control `name`: where it goes, where it is, or
    /// where what it drives puts it; `None` for one that is not set.
    // @req FR-1633
    fn control_setting(&self, name: &str) -> Option<f32> {
        if let Some(glide) = self.scene_state.glides.get(name) {
            return glide.to;
        }
        self.control_level(name).or_else(|| {
            if self.can_be_unset(name) {
                return None;
            }
            let controls = self.level_controls();
            let control = controls.get(name).and_then(|c| c.first());
            Some(control.map_or(0.0, |c| self.derived_level(c)))
        })
    }

    /// What the fader or knob `name` sends now: its position, unless that is
    /// part of the way to or from "not set". `None` if it is not set.
    // @req FR-1634
    pub(super) fn sent_level(&self, name: &str) -> Option<f32> {
        let sent = self.control_sent.get(name).copied();
        sent.unwrap_or_else(|| self.control_level(name))
    }

    /// Where a fade of the control `name` starts: what it sends now if it can
    /// be "not set", else its setting.
    // @req FR-1634, FR-1122
    fn control_start(&self, name: &str) -> Option<f32> {
        if self.control_sent.contains_key(name) || self.can_be_unset(name) {
            return self.sent_level(name);
        }
        self.control_setting(name)
    }

    /// The position that devices show for the fader or knob `name`. A hand
    /// value can set it, but scene snapshots keep their programmed value.
    // @req FR-1602
    pub(super) fn shown_position(&self, name: &str) -> f32 {
        let control = self.all_controls().find(|c| c.name == name);
        let row = control.and_then(|c| c.rows.first());
        let shared = row.is_some_and(|r| r.drive == RowDrive::ChannelValue);
        // The faders of a channel show its value, whichever was moved (FR-722).
        if let Some(level) = self.control_level(name)
            && !shared
        {
            return level;
        }
        self.unset_position(name)
    }

    /// The position that devices show for the fader or knob `name` while it
    /// has none of its own.
    fn unset_position(&self, name: &str) -> f32 {
        let control = self.all_controls().find(|c| c.name == name);
        let (Some(control), Some(row)) = (control, control.and_then(|c| c.rows.first())) else {
            return 0.0;
        };
        match row.drive {
            RowDrive::Attribute { attribute } => self
                .row_fixtures(&row.target)
                .into_iter()
                .find_map(|id| {
                    let key = (id, attribute);
                    let hand = self.hand.get(&key).map(|h| h.0);
                    hand.or_else(|| self.values.get(&key).map(|v| v.level.0))
                })
                .unwrap_or_else(|| self.rest_position(&row.target, attribute)),
            _ => self.derived_level(control),
        }
    }

    /// Sends what the fader or knob `name` at `level` sends to its targets,
    /// as a move of it on a device does (FR-1588, FR-1122).
    // @req FR-1122
    fn drive_control(&mut self, name: &str, level: f32, now: Instant) {
        let controls: Vec<Control> = self
            .level_controls()
            .get(name)
            .map(|c| c.iter().map(|&c| c.clone()).collect())
            .unwrap_or_default();
        for control in controls {
            self.drive_rows(&control, level, true, now);
        }
    }

    /// Keeps the position `level` of a control without a glide or a hand.
    fn place_control(&mut self, name: &str, level: f32) {
        self.control_levels.insert(name.to_string(), level);
        self.drive_effects(name, level);
    }

    /// Sends what the fader or knob `name` sends at `level`, or nothing for
    /// "not set"; its position stays.
    // @req FR-1633, FR-1634
    fn send_position(&mut self, name: &str, level: Option<f32>, now: Instant) {
        self.control_sent.insert(name.to_string(), level);
        if let Some(level) = level {
            self.drive_control(name, level, now);
            return;
        }
        let rows = self.rows_by_control().remove(name).unwrap_or_default();
        self.release_rows(name, &rows, &[]);
        // What it sent without a row goes too.
        if self.controls.remove(name).is_some() {
            self.sent_keys += 1;
        }
    }

    /// Ends a way to or from "not set": the position is that of `level`, which
    /// the control sends already.
    // @req FR-1633
    fn arrive(&mut self, name: &str, level: Option<f32>) {
        self.scene_state.glides.remove(name);
        self.control_sent.remove(name);
        match level {
            Some(level) => self.place_control(name, level),
            None => {
                self.control_levels.remove(name);
            }
        }
    }

    /// Keeps a fade to or from "not set" of a renamed control.
    pub(super) fn rename_control_fade(&mut self, from: &str, to: &str) {
        if let Some(sent) = self.control_sent.remove(from) {
            self.control_sent.insert(to.to_string(), sent);
            if let Some(glide) = self.scene_state.glides.remove(from) {
                self.scene_state.glides.insert(to.to_string(), glide);
            }
        }
    }

    /// Brings what the recall at `now` moves on its own to its end, to see
    /// the mix there.
    pub(super) fn finish_fades(&mut self, now: Instant) {
        let glides = self.scene_state.glides.iter();
        let goals: Vec<(String, f32)> = glides
            .filter(|(_, g)| !g.position_only && g.start == now)
            .filter_map(|(name, g)| Some((name.clone(), g.to?)))
            .collect();
        for (name, level) in goals {
            self.drive_control(&name, level, now);
        }
        for send in self.sends.iter_mut() {
            if let Some(fade) = send.fade.filter(|f| f.glide.start == now) {
                send.level = fade.glide.to;
            }
        }
    }

    /// Remembers the position `level` of the fader or knob `control`, which
    /// the operator moved: a fade of it ends there (FR-1122).
    // @req FR-1588, FR-009, FR-916, FR-1122
    pub fn set_control_level(&mut self, control: &str, level: f32) {
        self.scene_state.glides.remove(control);
        self.scene_state.recalled.remove(control);
        self.control_sent.remove(control);
        self.free_control(control);
        let level = level.clamp(0.0, 200.0);
        self.place_control(control, level);
        self.drive_control(control, level, Instant::now());
    }

    /// The controls a recall set that no operator has moved since: a MIDI
    /// fader without motor picks them up (FR-1124).
    pub fn recalled_controls(&self) -> Vec<String> {
        self.scene_state.recalled.iter().cloned().collect()
    }

    /// Moves the faders on their way to a recalled level; whether one was.
    // @req FR-1122
    pub(super) fn tick_controls(&mut self, now: Instant) -> bool {
        // @req FR-1521
        let outputs: Vec<(String, Vec<OutputGlide>)> =
            self.scene_state.output_glides.clone().into_iter().collect();
        for (name, glides) in &outputs {
            let values = glides.iter().flat_map(|g| g.at(now)).collect();
            self.feed_outputs(name, &values);
            if let Some(moving) = self.scene_state.output_glides.get_mut(name) {
                moving.retain(|g| now.saturating_duration_since(g.start) < g.duration);
                if moving.is_empty() {
                    self.scene_state.output_glides.remove(name);
                }
            }
        }
        let glides: Vec<(String, ControlGlide)> = self
            .scene_state
            .glides
            .iter()
            .map(|(n, g)| (n.clone(), *g))
            .collect();
        for (name, glide) in &glides {
            let elapsed = now.saturating_duration_since(glide.start);
            let to = glide.to.unwrap_or_else(|| self.unset_position(name));
            let duration = glide.duration;
            let level = fade_point(
                glide.from,
                to,
                Duration::ZERO,
                duration,
                glide.curve,
                elapsed,
            );
            let ended = elapsed >= duration;
            if glide.position_only {
                if ended {
                    self.arrive(name, glide.to);
                } else {
                    self.control_levels.insert(name.clone(), level);
                }
                continue;
            }
            self.place_control(name, level);
            self.drive_control(name, level, now);
            if ended {
                self.scene_state.glides.remove(name);
            }
        }
        // @req FR-1594
        let moving_groups = self.sends.iter().any(|s| s.fade.is_some());
        let sends = moving_groups.then_some(&mut self.sends);
        for send in sends.into_iter().flatten() {
            let Some(GroupFade { glide, processing }) = send.fade else {
                continue;
            };
            let elapsed = now.saturating_duration_since(glide.start);
            let level = fade_point(
                glide.from,
                glide.to,
                Duration::ZERO,
                glide.duration,
                glide.curve,
                elapsed,
            );
            self.order += 1;
            send.order = self.order;
            send.from = super::mixing::glide(send, processing, now);
            send.level = level;
            send.start = now;
            if elapsed >= glide.duration {
                send.fade = None;
            }
        }
        !glides.is_empty() || !outputs.is_empty() || moving_groups
    }

    // ---- group faders ----------------------------------------------------

    /// The level of a group fader that sends: where it goes, or where it is.
    fn group_fader_level(&self, group: &str, channel: &str) -> Option<f32> {
        let sent = self
            .sends
            .iter()
            .find(|s| s.fader && s.group == group && s.channel == channel)?;
        Some(sent.fade.map_or(sent.level, |f| f.glide.to))
    }

    /// The send of a group fader that sends.
    fn fader_send(&mut self, group: &str, channel: &str) -> Option<&mut super::mixing::GroupSend> {
        self.sends
            .iter_mut()
            .find(|s| s.fader && s.group == group && s.channel == channel)
    }

    /// Where a group fader stands now: a released one where it would give the
    /// value of the first fixture channel it reaches, or the nearest to it.
    // @req FR-1594
    fn group_fader_position(&self, group: &str, channel: &str, now: Instant) -> f32 {
        if let Some(sent) = self
            .sends
            .iter()
            .find(|s| s.fader && s.group == group && s.channel == channel)
        {
            return sent.level;
        }
        let processing = self.processing_of(group, channel);
        self.send_routes(group, channel)
            .iter()
            .find_map(|route| {
                let attribute = route.attribute?;
                let mixed = self.mixed(route.fixture, now);
                let level = mixed.iter().find(|m| m.attribute == attribute)?.value();
                Some(processing.unshape(route.unpass(level)?))
            })
            .unwrap_or(0.0)
    }

    /// The present positions of the group faders `scene` holds.
    pub(super) fn group_positions(&self, scene: &Scene, now: Instant) -> BTreeMap<FaderKey, f32> {
        scene
            .group_faders
            .iter()
            .map(|f| {
                let position = self.group_fader_position(&f.group, &f.channel, now);
                (fader_key(&f.group, &f.channel), position)
            })
            .collect()
    }

    /// Ends the fade of a group fader the operator moved or released.
    pub(super) fn end_group_fade(&mut self, group: &str, channel: &str) {
        if let Some(send) = self.fader_send(group, channel) {
            send.fade = None;
        }
    }

    /// Takes over the changed processing of a group channel in the running
    /// fade of its fader.
    // @req FR-1594
    pub(super) fn process_group_fade(
        &mut self,
        group: &str,
        channel: &str,
        processing: Processing,
    ) {
        if let Some(fade) = self
            .fader_send(group, channel)
            .and_then(|s| s.fade.as_mut())
        {
            fade.processing = processing;
        }
    }

    /// Lets a released group fader send from `level` on, where it stands, so
    /// that smoothing starts there and not at zero.
    // @req FR-1594, FR-364
    fn start_group_fader(&mut self, group: &str, channel: &str, level: f32, now: Instant) {
        if self.group_fader_level(group, channel).is_some() {
            return;
        }
        self.place_group_fader(group, channel, level, now);
        let from = self.processing_of(group, channel).shape(level);
        if let Some(send) = self.fader_send(group, channel) {
            send.from = from;
        }
    }

    /// The look values of `order` were recalled with this group fader and
    /// count as changed after it.
    // @req FR-1594
    fn look_after_group_fader(&mut self, group: &str, channel: &str, order: u64) {
        if let Some(send) = self.fader_send(group, channel) {
            send.look = Some(order);
        }
    }

    /// Puts a group fader at `level`; one whose group channel is gone stays.
    fn place_group_fader(&mut self, group: &str, channel: &str, level: f32, now: Instant) {
        let _ = self.send("", true, group, channel, Percent(level), now);
    }

    /// Gives the Default scene a group fader it does not hold yet.
    // @req FR-1594, FR-1126
    pub(super) fn default_takes_group_fader(&mut self, group: &str, channel: &str, level: f32) {
        if let Some(scene) = self.scenes.iter_mut().find(|s| s.name == DEFAULT_SCENE)
            && scene.group_fader(group, channel).is_none()
        {
            scene.set_group_fader(group, channel, level);
        }
    }

    /// Renames group faders in scenes, the state slot and running fades.
    pub(super) fn rename_fader_parts(&mut self, change: impl Fn(&mut String, &mut String)) {
        for scene in self.scenes.iter_mut().chain(&mut self.scene_state.slot) {
            for fader in &mut scene.group_faders {
                change(&mut fader.group, &mut fader.channel);
            }
        }
        let renamed = |(mut group, mut channel): FaderKey| {
            change(&mut group, &mut channel);
            (group, channel)
        };
        if let Some(baseline) = &mut self.scene_state.baseline {
            let faders = std::mem::take(&mut baseline.group_faders);
            baseline.group_faders = faders.into_iter().map(|(k, l)| (renamed(k), l)).collect();
        }
        for crossfader in self.crossfaders.values_mut() {
            let faders = std::mem::take(&mut crossfader.group_faders);
            crossfader.group_faders = faders.into_iter().map(|(k, l)| (renamed(k), l)).collect();
        }
    }

    /// Takes deleted group faders out of scenes, the state slot and running
    /// fades.
    pub(super) fn forget_fader_parts(&mut self, gone: impl Fn(&str, &str) -> bool) {
        for scene in self.scenes.iter_mut().chain(&mut self.scene_state.slot) {
            scene.group_faders.retain(|f| !gone(&f.group, &f.channel));
        }
        if let Some(baseline) = &mut self.scene_state.baseline {
            baseline.group_faders.retain(|(g, c), _| !gone(g, c));
        }
    }

    // ---- snapshots -------------------------------------------------------

    /// The fixture channels that a control sends to; a group fader owns none.
    // @req FR-1141, FR-1594
    fn owned_channels(&self) -> HashSet<(FixtureId, Attribute)> {
        let mut owned: HashSet<(FixtureId, Attribute)> = self
            .controls
            .values()
            .flat_map(|values| values.keys().copied())
            .collect();
        for send in self
            .sends
            .iter()
            .filter(|s| !s.fader && s.source != super::PROGRAMMER)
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
    /// fixtures or by hand, a channel set by hand as raw value included, the
    /// levels of the group faders not.
    // @req FR-1120, FR-1141, FR-1542, FR-1594
    fn looks_now(&self) -> BTreeMap<FixtureId, Look> {
        let mut levels = self.levels_set(super::mixing::Mode::Look);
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
                let level = match self.scene_state.glides.get(name) {
                    Some(glide) => glide.to,
                    None => self.control_level(name),
                };
                (name.to_string(), level)
            })
            .collect();
        let outputs = self
            .output_controls()
            .keys()
            .map(|&name| {
                let moved = self.control_outputs.contains_key(name)
                    || self.scene_state.output_glides.contains_key(name);
                (name.to_string(), moved.then(|| self.output_setting(name)))
            })
            .collect();
        Snapshot {
            controls,
            outputs,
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
            group_faders: self
                .sends
                .iter()
                .filter(|s| s.fader)
                .filter_map(|s| {
                    let level = self.group_fader_level(&s.group, &s.channel)?;
                    Some((fader_key(&s.group, &s.channel), level))
                })
                .collect(),
        }
    }

    /// Every part the show has.
    fn all_parts(&self) -> Vec<ScenePart> {
        let names: BTreeSet<&str> = self
            .level_controls()
            .keys()
            .chain(self.output_controls().keys())
            .copied()
            .collect();
        let controls = names
            .into_iter()
            .map(|name| ScenePart::Control { name: name.into() })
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
            .chain(self.group_fader_parts())
            .collect()
    }

    /// A part for every group fader that sends or that the current scene
    /// holds.
    // @req FR-1594
    fn group_fader_parts(&self) -> impl Iterator<Item = ScenePart> + use<> {
        let held = self
            .current_scene
            .as_deref()
            .and_then(|name| self.scenes.iter().find(|s| s.name == name))
            .into_iter()
            .flat_map(|s| &s.group_faders)
            .map(|f| fader_key(&f.group, &f.channel));
        let keys: BTreeSet<FaderKey> = self
            .sends
            .iter()
            .filter(|s| s.fader)
            .map(|s| fader_key(&s.group, &s.channel))
            .chain(held)
            .collect();
        keys.into_iter()
            .map(|(group, channel)| ScenePart::GroupFader { group, channel })
    }

    /// The level a channel without a set value has.
    fn rest_level(&self, fixture: FixtureId, attribute: Attribute) -> f32 {
        self.fixtures
            .iter()
            .find(|f| f.id == fixture)
            .map_or(0.0, |f| self.resting_level(f, attribute))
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
                // Full and no value give another light beside other sources.
                // @req FR-1605
                if a.levels.contains_key(&attribute) != b.levels.contains_key(&attribute)
                    && self.is_virtual((fixture, attribute))
                {
                    return true;
                }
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
                let level = match (before.controls.get(name), now.controls.get(name)) {
                    (Some(&Some(a)), Some(&Some(b))) => !close(a, b),
                    (Some(None), Some(Some(_))) => true,
                    // @req FR-1633
                    (Some(Some(_)), Some(None)) => self.can_be_unset(name),
                    _ => false,
                };
                level
                    || match (before.outputs.get(name), now.outputs.get(name)) {
                        (Some(Some(a)), Some(Some(b))) => !all_close(a, b),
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
            // A release is a change too.
            // @req FR-1594, FR-1125
            ScenePart::GroupFader { group, channel } => {
                let key = fader_key(group, channel);
                match (before.group_faders.get(&key), now.group_faders.get(&key)) {
                    (Some(&a), Some(&b)) => !close(a, b),
                    (a, b) => a.is_some() != b.is_some(),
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
                let level = scene.control(name);
                let outputs = scene.outputs.get(name);
                if level.is_none() && outputs.is_none() {
                    return None;
                }
                if let Some(level) = level {
                    stored.controls.insert(name.clone(), level);
                }
                if let Some(outputs) = outputs {
                    stored.outputs.insert(name.clone(), Some(outputs.clone()));
                }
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
            ScenePart::GroupFader { group, channel } => {
                let level = scene.group_fader(group, channel)?;
                stored.group_faders.insert(fader_key(group, channel), level);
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

    /// Forgets the fade of the latest recall once it is over; whether it
    /// was just then, so that a state without the time left goes out once.
    // @req FR-1128, FR-1139
    pub(super) fn end_scene_fade(&mut self, now: Instant) -> bool {
        self.scene_state
            .fade_until
            .take_if(|end| *end <= now)
            .is_some()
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
                if self.level_controls().contains_key(name.as_str()) {
                    scene.set_control(name, self.control_setting(name));
                }
                // @req FR-1520
                if self.output_controls().contains_key(name.as_str()) {
                    let outputs = self.output_setting(name);
                    scene.outputs.insert(name.clone(), outputs);
                }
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
            // A released fader has no level to store.
            // @req FR-1594
            ScenePart::GroupFader { group, channel } => {
                if let Some(level) = self.group_fader_level(group, channel) {
                    scene.set_group_fader(group, channel, level);
                }
            }
        }
    }

    /// Whether `part` is a group fader released since the current scene was
    /// recalled or saved: saving then takes it out of the scene.
    fn released_since_recall(&self, part: &ScenePart) -> bool {
        let ScenePart::GroupFader { group, channel } = part else {
            return false;
        };
        self.group_fader_level(group, channel).is_none()
            && self
                .scene_state
                .baseline
                .as_ref()
                .is_some_and(|b| b.group_faders.contains_key(&fader_key(group, channel)))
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
                    if let Some(outputs) = now.outputs.get(name) {
                        baseline.outputs.insert(name.clone(), outputs.clone());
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
                ScenePart::GroupFader { group, channel } => {
                    let key = fader_key(group, channel);
                    match now.group_faders.get(&key) {
                        Some(&level) => baseline.group_faders.insert(key, level),
                        None => baseline.group_faders.remove(&key),
                    };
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
            if self.released_since_recall(part) {
                scene.drop_part(part);
            } else {
                self.store_part(&mut scene, part, &present, &owned);
            }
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
        let released = matches!(
            part,
            ScenePart::GroupFader { group, channel }
                if self.group_fader_level(group, channel).is_none()
        );
        if on && (released || !self.all_parts().contains(part)) {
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
        scene.unset_controls.clear();
        scene.outputs.clear();
        scene.effects.clear();
        scene.palette = None;
        scene.group_faders.clear();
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
        let outputs: BTreeSet<String> = self
            .output_controls()
            .keys()
            .map(|&n| n.to_string())
            .collect();
        let effects: BTreeSet<String> = self.effect_names().into_iter().collect();
        let fixtures: BTreeSet<FixtureId> = self.fixtures.iter().map(|f| f.id).collect();
        for scene in &mut self.scenes {
            scene.controls.retain(|n, _| controls.contains(n));
            scene.unset_controls.retain(|n| controls.contains(n));
            scene.outputs.retain(|n, _| outputs.contains(n));
            scene.effects.retain(|n, _| effects.contains(n));
            scene.looks.retain(|f| fixtures.contains(f));
        }
        let Some(index) = self.scenes.iter().position(|s| s.name == DEFAULT_SCENE) else {
            return;
        };
        let mut scene = self.scenes[index].clone();
        for name in &controls {
            if scene.control(name).is_none() {
                scene.set_control(name, self.control_setting(name));
            }
        }
        for name in &outputs {
            if !scene.outputs.contains_key(name) {
                scene
                    .outputs
                    .insert(name.clone(), self.output_setting(name));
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
                .extend(fixture.attributes().filter_map(|attribute| {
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
        // At once, nothing waits for its beat or bar.
        // @req FR-1637
        if at_once {
            self.drop_waiting_effect(name);
        }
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
    pub(super) fn apply_parts(&mut self, scene: &Scene, now: Instant, at_once: bool) -> Duration {
        self.fade_mix(scene, now, at_once, |engine| {
            engine.set_parts(scene, now, at_once)
        })
    }

    fn set_parts(&mut self, scene: &Scene, now: Instant, at_once: bool) -> Duration {
        // Where the group faders stand before anything of the scene applies.
        let group_from = self.group_positions(scene, now);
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
        let look = self.apply_values(scene, |_| true, now, at_once);
        let ending = self.end_intensities(scene, at_once);
        self.recall_clips(scene, now);
        let fade = self
            .recall_override()
            .unwrap_or(Duration::from_millis(u64::from(scene.fade_ms)));
        let fade = if at_once { Duration::ZERO } else { fade };
        let mut moving = ending;
        for (control, to) in scene.control_parts() {
            if !self.level_controls().contains_key(control) {
                continue;
            }
            // A control on its way goes on from where it is, not from where
            // it was going.
            // @req FR-1122
            let gliding = self.scene_state.glides.contains_key(control);
            let from = if gliding {
                self.sent_level(control)
            } else {
                self.control_start(control)
            };
            self.scene_state.recalled.insert(control.to_string());
            let turning = self.control_sent.contains_key(control);
            let (from, position_only) = match (from, to) {
                (None, None) if !turning => continue,
                (Some(from), Some(_)) if !turning => (from, false),
                _ => {
                    // @req FR-1634
                    let shown = self.control_level(control);
                    let shown = shown.unwrap_or_else(|| self.unset_position(control));
                    self.send_position(control, to, now);
                    (shown, true)
                }
            };
            self.scene_state.glides.remove(control);
            let goal = to.filter(|_| !position_only);
            // One that was on its way has not driven its goal yet.
            if let Some(level) = goal.filter(|&level| !gliding && close(from, level)) {
                self.place_control(control, level);
            } else if !fade.is_zero() {
                if position_only {
                    self.control_levels.insert(control.to_string(), from);
                } else {
                    self.place_control(control, from);
                }
                let glide = ControlGlide {
                    from,
                    to,
                    start: now,
                    duration: fade,
                    curve: scene.timing.curve,
                    position_only,
                };
                self.scene_state.glides.insert(control.to_string(), glide);
                moving = moving.max(fade);
            } else if let Some(level) = goal {
                self.place_control(control, level);
                self.drive_control(control, level, now);
            } else {
                self.arrive(control, to);
            }
        }
        // @req FR-1521
        for (control, to) in &scene.outputs {
            if !self.output_controls().contains_key(control.as_str()) {
                continue;
            }
            let mut moves = self.scene_state.output_glides.remove(control);
            let gliding = moves.is_some();
            let from = self.present_outputs(control);
            // Outputs the scene does not hold stay; those on their way from an
            // earlier recall go on to its goal.
            // @req FR-1122
            let mut to_all = from.clone();
            let moves = moves.get_or_insert_default();
            for glide in moves.iter_mut() {
                glide.to.retain(|output, _| !to.contains_key(output));
                to_all.retain(|output, _| !glide.to.contains_key(output));
            }
            moves.retain(|glide| !glide.to.is_empty());
            let mut moves = std::mem::take(moves);
            to_all.extend(to.iter().map(|(&o, &level)| (o, level)));
            if !gliding && all_close(&from, &to_all) {
                self.control_outputs.insert(control.clone(), to_all);
            } else if fade.is_zero() {
                self.feed_outputs(control, &to_all);
            } else {
                self.control_outputs.insert(control.clone(), from.clone());
                moves.push(OutputGlide {
                    from,
                    to: to_all,
                    start: now,
                    duration: fade,
                    curve: scene.timing.curve,
                });
                moving = moving.max(fade);
            }
            if !moves.is_empty() {
                let glides = &mut self.scene_state.output_glides;
                glides.insert(control.clone(), moves);
            }
        }
        // @req FR-1594, FR-1122
        for fader in &scene.group_faders {
            let (group, channel, to) = (&fader.group, &fader.channel, fader.level);
            let from = group_from
                .get(&fader_key(group, channel))
                .copied()
                .unwrap_or(to);
            let sent = self.fader_send(group, channel);
            let gliding = sent.is_some_and(|s| s.fade.take().is_some());
            let sending = self.group_fader_level(group, channel).is_some();
            if sending && !gliding && close(from, to) {
                continue;
            }
            self.start_group_fader(group, channel, from, now);
            if fade.is_zero() || close(from, to) {
                self.place_group_fader(group, channel, to, now);
            } else {
                self.place_group_fader(group, channel, from, now);
                let processing = self.processing_of(group, channel);
                if let Some(send) = self.fader_send(group, channel) {
                    send.fade = Some(GroupFade {
                        glide: Glide {
                            from,
                            to,
                            start: now,
                            duration: fade,
                            curve: scene.timing.curve,
                        },
                        processing,
                    });
                }
                moving = moving.max(fade);
            }
            self.look_after_group_fader(group, channel, look);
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
    // @req FR-1408, FR-1615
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

    /// Makes no scene current, so that none can be saved or overwritten; no
    /// value, fade or source changes (FR-1509).
    // @req FR-1509, FR-1420
    pub fn leave_scene(&mut self) {
        self.current_scene = None;
        self.status_recall = None;
        self.scene_state.baseline = None;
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
        self.set_by_operator.clear();
        self.recall(DEFAULT_SCENE, now, true)
    }

    /// Moves the controls of the next scene of a crossfader from `from`
    /// towards it, as far as `share` of the travel (FR-1145).
    // @req FR-1145, FR-1634
    pub(super) fn crossfade_controls(
        &mut self,
        scene: &Scene,
        from: &BTreeMap<String, Option<f32>>,
        share: f32,
        now: Instant,
    ) {
        let way = |from, to| {
            fade_point(
                from,
                to,
                Duration::ZERO,
                Duration::from_secs(1),
                scene.timing.curve,
                Duration::from_secs_f32(share),
            )
        };
        for (control, to) in scene.control_parts() {
            let Some(&start) = from.get(control) else {
                continue;
            };
            if let (Some(start), Some(to)) = (start, to) {
                let level = way(start, to);
                let sent = self.control_start(control);
                if sent.is_none_or(|sent| !close(sent, level)) {
                    self.scene_state.glides.remove(control);
                    self.control_sent.remove(control);
                    self.place_control(control, level);
                    self.drive_control(control, level, now);
                }
                continue;
            }
            if start.is_none() && to.is_none() {
                continue;
            }
            // To or from "not set" only the position moves here; the control
            // sends what it sent until the scene is recalled.
            // @req FR-1634
            self.scene_state.glides.remove(control);
            if self.sent_level(control) != start {
                self.send_position(control, start, now);
            }
            if share <= 0.0 {
                self.arrive(control, start);
                continue;
            }
            let unset = self.unset_position(control);
            let level = way(start.unwrap_or(unset), to.unwrap_or(unset));
            self.control_sent.insert(control.to_string(), start);
            self.control_levels.insert(control.to_string(), level);
        }
    }

    /// Moves the group faders of the next scene of a crossfader from `from`
    /// towards it, as far as `share` of the travel (FR-1145); `look` is the
    /// order of its look values.
    // @req FR-1594, FR-1145
    pub(super) fn crossfade_group_faders(
        &mut self,
        scene: &Scene,
        from: &BTreeMap<FaderKey, f32>,
        share: f32,
        look: u64,
        now: Instant,
    ) {
        for fader in &scene.group_faders {
            let Some(&start) = from.get(&fader_key(&fader.group, &fader.channel)) else {
                continue;
            };
            let level = fade_point(
                start,
                fader.level,
                Duration::ZERO,
                Duration::from_secs(1),
                scene.timing.curve,
                Duration::from_secs_f32(share),
            );
            let present = self.group_fader_level(&fader.group, &fader.channel);
            if present.is_none_or(|p| !close(p, level)) {
                self.start_group_fader(&fader.group, &fader.channel, start, now);
                self.end_group_fade(&fader.group, &fader.channel);
                self.place_group_fader(&fader.group, &fader.channel, level, now);
            }
            self.look_after_group_fader(&fader.group, &fader.channel, look);
        }
    }

    /// Moves the outputs of the next scene of a crossfader from `from`
    /// towards it, as far as `share` of the travel (FR-1145).
    // @req FR-1521, FR-1145
    pub(super) fn crossfade_outputs(
        &mut self,
        scene: &Scene,
        from: &BTreeMap<String, Outputs>,
        share: f32,
    ) {
        for (control, to) in &scene.outputs {
            let Some(start) = from.get(control) else {
                continue;
            };
            let values = between(
                start,
                to,
                Duration::from_secs(1),
                scene.timing.curve,
                Duration::from_secs_f32(share),
            );
            let present = self.output_setting(control);
            if values
                .iter()
                .any(|(o, &level)| present.get(o).is_none_or(|&p| !close(p, level)))
            {
                self.end_output_fades_of(control, to);
                self.feed_outputs(control, &values);
            }
        }
    }

    /// The present values of the outputs `scene` holds.
    pub(super) fn output_positions(&self, scene: &Scene) -> BTreeMap<String, Outputs> {
        scene
            .outputs
            .keys()
            .map(|n| (n.clone(), self.output_setting(n)))
            .collect()
    }

    /// The levels that the controls `scene` holds move from.
    pub(super) fn control_positions(&self, scene: &Scene) -> BTreeMap<String, Option<f32>> {
        scene
            .control_parts()
            .map(|(name, _)| (name.to_string(), self.control_start(name)))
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

    /// What the scene holds for a fader or knob: a level or, as the inner
    /// `None`, "not set".
    // @req FR-1633
    fn control(&self, name: &str) -> Option<Option<f32>> {
        match self.controls.get(name) {
            Some(&level) => Some(Some(level)),
            None => self.unset_controls.contains(name).then_some(None),
        }
    }

    /// The faders and knobs the scene holds, with their level or `None` for
    /// "not set".
    // @req FR-1633
    fn control_parts(&self) -> impl Iterator<Item = (&str, Option<f32>)> {
        let levels = self.controls.iter().map(|(n, &l)| (n.as_str(), Some(l)));
        levels.chain(self.unset_controls.iter().map(|n| (n.as_str(), None)))
    }

    pub(super) fn control_names(&self) -> impl Iterator<Item = &str> {
        self.control_parts().map(|(name, _)| name)
    }

    /// Stores a fader or knob with its level or as "not set".
    // @req FR-1633
    fn set_control(&mut self, name: &str, level: Option<f32>) {
        self.controls.remove(name);
        self.unset_controls.remove(name);
        match level {
            Some(level) => {
                self.controls.insert(name.to_string(), level);
            }
            None => {
                self.unset_controls.insert(name.to_string());
            }
        }
    }

    /// The level the scene holds for a group fader.
    pub(super) fn group_fader(&self, group: &str, channel: &str) -> Option<f32> {
        self.group_faders
            .iter()
            .find(|f| f.group == group && f.channel == channel)
            .map(|f| f.level)
    }

    /// Stores the level of a group fader, the faders in the order of their
    /// names.
    fn set_group_fader(&mut self, group: &str, channel: &str, level: f32) {
        self.group_faders
            .retain(|f| !(f.group == group && f.channel == channel));
        self.group_faders.push(SceneGroupFader {
            group: group.to_string(),
            channel: channel.to_string(),
            level,
        });
        self.group_faders
            .sort_by(|a, b| (&a.group, &a.channel).cmp(&(&b.group, &b.channel)));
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
                self.unset_controls.remove(name);
                self.outputs.remove(name);
            }
            ScenePart::Effect { name } => {
                self.effects.remove(name);
            }
            ScenePart::Palette => self.palette = None,
            ScenePart::Look { fixture } => self.drop_look(*fixture),
            ScenePart::GroupFader { group, channel } => self
                .group_faders
                .retain(|f| !(&f.group == group && &f.channel == channel)),
        }
    }
}
