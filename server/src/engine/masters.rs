//! Connected inputs that multiply a fixture channel after its mix.

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::mixing::FlowMaster;
use super::virtual_intensity::{Dimmed, Dimmers, scale};
use super::{
    Attribute, ControlLevel, Engine, EngineError, Fixture, FixtureId, Frame, RowKind, State,
    ValueChannel, check_channel,
};
use crate::effects::{EffectConnection, EffectInstance};
use crate::layouts::{Control, Layout, Link, RowDrive};
use crate::shared::{KeyMap, KeySet};

/// A Live control, group fader or effect output used as a master.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(tag = "from")]
#[ts(export)]
pub enum MasterInput {
    Control { control: String },
    GroupChannel { group: String, channel: String },
    Output { instance: String, output: String },
}

/// The fixture channels reached by a connection.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(tag = "type")]
#[ts(export)]
pub enum MasterTarget {
    Group { group: String },
    Fixture { fixture: FixtureId },
}

/// A saved connection, independent of the current group membership.
// @req FR-1596, FR-1599, FR-1603
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Master {
    pub input: MasterInput,
    pub target: MasterTarget,
    pub attribute: Attribute,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub enum MasterOff {
    Muted,
    Released,
    NotRunning,
}

/// A channel of a fixture of the show.
pub(super) type Key = (FixtureId, Attribute);

/// The connections as the frame uses them, and the values of their inputs.
/// Both are brought up to date from the generations of what they were read
/// from, so no command has to say that it changed something they use.
#[derive(Clone, Debug, Default)]
pub(super) struct MasterState {
    /// What `plan` was resolved from; none before the first time.
    resolved: Option<[u64; 7]>,
    /// What the positions in `values` were read from.
    read: [u64; 5],
    plan: Arc<MasterPlan>,
    /// One value for each distinct input of the plan.
    values: Vec<InputValue>,
}

/// The connections that act, resolved to places, once per change.
#[derive(Debug, Default)]
struct MasterPlan {
    /// The first connection of each distinct input.
    inputs: Vec<usize>,
    /// The channels that masters scale, by the place of the fixture.
    fixtures: Vec<Vec<MasterChannel>>,
    /// Whether a connection has lost its input or target.
    dead: bool,
    /// The lanes that are inputs, by the place of the effect instance.
    lanes: Vec<Vec<LaneInput>>,
}

#[derive(Debug)]
struct MasterChannel {
    attribute: Attribute,
    /// None for the virtual Intensity, whose masters act on each colour.
    offset: Option<usize>,
    fine: Option<usize>,
    /// Whether the masters of the light act on it too (FR-200).
    light: bool,
    acting: Vec<Acting>,
}

/// An input that acts on a channel, and the connection that says so.
#[derive(Clone, Copy, Debug)]
struct Acting {
    input: usize,
    master: usize,
}

#[derive(Clone, Copy, Debug)]
struct LaneInput {
    slot: usize,
    input: usize,
}

#[derive(Clone, Copy, Debug)]
struct InputValue {
    percent: f32,
    off: Option<MasterOff>,
    /// Whether the frame has given the lane a value.
    seen: bool,
}

impl InputValue {
    fn at(percent: f32) -> Self {
        InputValue {
            percent: percent.clamp(0.0, 100.0),
            off: None,
            seen: false,
        }
    }

    /// An input without a value does not dim (FR-1602).
    fn off(off: Option<MasterOff>) -> Self {
        InputValue {
            off,
            ..InputValue::at(100.0)
        }
    }
}

/// Whether `attribute` is a channel that less of makes darker.
// @req FR-1598
fn takes_master(attribute: Attribute) -> bool {
    matches!(
        attribute,
        Attribute::Intensity
            | Attribute::Red
            | Attribute::Green
            | Attribute::Blue
            | Attribute::White
            | Attribute::Amber
            | Attribute::Lime
            | Attribute::UV
    )
}

/// The channel whose shared value the fader `control` shows instead of a
/// position of its own (FR-722).
fn shared_value(control: &Control) -> Option<&Link> {
    let row = control.rows.first()?;
    (row.drive == RowDrive::ChannelValue).then_some(&row.target)
}

impl State {
    /// Where the Live faders and knobs that are masters stand, by name; those
    /// that were never moved are left out.
    // @req FR-1611
    pub fn master_positions(&self) -> Vec<ControlLevel> {
        let names: BTreeSet<&str> = self
            .masters
            .iter()
            .filter_map(|m| match &m.input {
                MasterInput::Control { control } => Some(control.as_str()),
                _ => None,
            })
            .collect();
        let position = |name: &str| {
            let control = self
                .layouts
                .iter()
                .flat_map(|l| &l.pages)
                .flat_map(|p| &p.controls)
                .find(|c| c.name == name)?;
            match shared_value(control) {
                Some(target) => {
                    let value = self.channel_values.iter().find(|v| v.target == *target)?;
                    Some(value.level)
                }
                None => {
                    let own = self.control_levels.iter().find(|l| l.control == name)?;
                    Some(own.level)
                }
            }
        };
        names
            .into_iter()
            .filter_map(|name| {
                Some(ControlLevel {
                    control: name.to_string(),
                    level: position(name)?,
                })
            })
            .collect()
    }
}

impl Engine {
    /// Puts the Live faders and knobs that are still masters where they stood
    /// before a restart. Like the rest of the start this moves nothing: what
    /// they send besides comes from the saved levels.
    // @req FR-1611
    pub fn restore_master_positions(&mut self, kept: &[ControlLevel]) {
        for ControlLevel { control, level } in kept {
            if !level.is_finite() || !self.is_master_control(control) {
                continue;
            }
            let Some(found) = self.all_controls().find(|c| c.name == *control) else {
                continue;
            };
            let Some(target) = shared_value(found) else {
                let level = level.clamp(0.0, 200.0);
                self.control_levels.insert(control.clone(), level);
                continue;
            };
            let Some(channel) = ValueChannel::of(target) else {
                continue;
            };
            if let ValueChannel::Dmx { universe, channel } = channel
                && check_channel(universe, channel).is_err()
            {
                continue;
            }
            let level = level.clamp(0.0, 100.0);
            self.channel_values.insert(channel, level);
        }
    }

    pub fn masters(&self) -> &[Master] {
        &self.masters
    }

    /// The inputs that are masters of the group `group` itself.
    // @req FR-056, FR-1603
    pub(super) fn master_inputs_of_group<'a>(
        &'a self,
        group: &'a str,
    ) -> impl Iterator<Item = &'a MasterInput> {
        self.masters
            .iter()
            .filter(move |m| matches!(&m.target, MasterTarget::Group { group: g } if g == group))
            .map(|m| &m.input)
    }

    // ---- the connections --------------------------------------------------

    /// Add a connection after validating its ends and avoiding a source cycle.
    // @req FR-1596, FR-1598, FR-1599
    pub fn add_master(&mut self, master: Master) -> Result<(), EngineError> {
        if !takes_master(master.attribute) {
            return Err(EngineError("this channel does not take a master".into()));
        }
        self.check_master_input(&master.input)?;
        let fixtures = self.master_fixtures(&master.target)?;
        let sources = self.input_sources(&master.input);
        let by_id = self.fixture_index();
        if fixtures.iter().any(|&id| {
            sources.contains(&(id, master.attribute))
                && by_id.get(&id).is_some_and(|f| f.has(master.attribute))
        }) {
            return Err(EngineError(
                "the input is already a source of this channel".into(),
            ));
        }
        if !self.masters.contains(&master) {
            self.masters.push(master);
        }
        Ok(())
    }

    /// End just the chosen connection.
    // @req FR-1600
    pub fn remove_master(&mut self, master: &Master) -> Result<(), EngineError> {
        if !self.masters.contains(master) {
            return Err(EngineError("there is no such master".into()));
        }
        self.masters.retain(|m| m != master);
        Ok(())
    }

    /// Takes the connections of a loaded show: those of channels that take a
    /// master and whose ends the show has.
    // @req FR-1598, FR-1603
    pub(super) fn load_masters(&mut self, masters: &[Master]) {
        self.masters = masters
            .iter()
            .filter(|m| takes_master(m.attribute))
            .cloned()
            .collect::<Vec<_>>()
            .into();
        self.settle_masters();
    }

    /// Changes the names in every connection, for a renamed end.
    // @req FR-1603
    pub(super) fn rename_masters(&mut self, change: impl FnMut(&mut Master)) {
        if !self.masters.is_empty() {
            self.masters.iter_mut().for_each(change);
        }
    }

    /// The old and the new name of the master input that `layout` renames:
    /// the only control that goes, for the only one that comes, of the same
    /// kind in the same places. Anything else is no rename.
    // @req FR-1603
    pub(super) fn renamed_master_control(&self, layout: &Layout) -> Option<(String, String)> {
        if self.masters.is_empty() {
            return None;
        }
        let old = self.layouts.iter().find(|l| l.name == layout.name)?;
        let controls = |l: &'_ Layout| -> Vec<(usize, Control)> {
            l.pages
                .iter()
                .enumerate()
                .flat_map(|(page, p)| p.controls.iter().map(move |c| (page, c.clone())))
                .collect()
        };
        let (was, is) = (controls(old), controls(layout));
        fn only<'a>(list: &'a [(usize, Control)], others: &[(usize, Control)]) -> Option<&'a str> {
            let mut names: Vec<&str> = list
                .iter()
                .map(|(_, c)| c.name.as_str())
                .filter(|name| !others.iter().any(|(_, c)| c.name == *name))
                .collect();
            names.sort_unstable();
            names.dedup();
            (names.len() == 1).then(|| names[0])
        }
        let (from, to) = (only(&was, &is)?, only(&is, &was)?);
        let elsewhere = self
            .layouts
            .iter()
            .filter(|l| l.name != layout.name)
            .flat_map(|l| &l.pages)
            .flat_map(|p| &p.controls)
            .any(|c| c.name == from || c.name == to);
        let places = |list: &[(usize, Control)], name: &str| -> Vec<_> {
            list.iter()
                .filter(|(_, c)| c.name == name)
                .map(|(page, c)| (*page, c.kind, c.x, c.y, c.w, c.h))
                .collect()
        };
        let master = self
            .masters
            .iter()
            .any(|m| matches!(&m.input, MasterInput::Control { control } if control == from));
        (master && !elsewhere && places(&was, from) == places(&is, to))
            .then(|| (from.to_string(), to.to_string()))
    }

    /// Renames a master fader in the stored layouts and in everything that is
    /// kept by its name: connections, sends, row orders and position.
    // @req FR-1603
    pub(super) fn rename_master_control(&mut self, from: &str, to: &str) {
        for control in self.controls_mut().filter(|c| c.name == from) {
            control.name = to.to_string();
        }
        for instance in &mut self.effects.show.instances {
            for connection in instance.inputs.values_mut() {
                if let EffectConnection::Control { control } = connection
                    && control == from
                {
                    *control = to.to_string();
                }
            }
        }
        for settings in self.channel_mix.values_mut() {
            let renamed: Vec<_> = settings
                .order
                .iter()
                .filter(|row| row.kind == RowKind::Control && row.name == from)
                .map(|row| {
                    let mut row = row.clone();
                    row.name = to.to_string();
                    row
                })
                .collect();
            settings.order.retain(|row| !renamed.contains(row));
        }
        self.rename_rows(|row| {
            if row.kind == RowKind::Control && row.name == from {
                row.name = to.to_string();
            }
        });
        if let Some(level) = self.control_levels.remove(from) {
            self.control_levels.insert(to.to_string(), level);
        }
        self.rename_control_point(from, to);
        let mut moved_send = false;
        if let Some(values) = self.controls.remove(from) {
            self.controls.insert(to.to_string(), values);
            moved_send = true;
        }
        let moved_groups: HashSet<_> = self
            .sends
            .iter()
            .filter(|s| !s.fader && s.source == from)
            .map(|s| (s.group.clone(), s.channel.clone()))
            .collect();
        self.retain_sends(|s| {
            s.fader
                || s.source != to
                || !moved_groups.contains(&(s.group.clone(), s.channel.clone()))
        });
        for send in self
            .sends
            .iter_mut()
            .filter(|s| !s.fader && s.source == from)
        {
            send.source = to.to_string();
            moved_send = true;
        }
        let raw_keys: Vec<_> = self
            .channel_controls
            .keys()
            .filter(|(_, _, source)| source == from)
            .cloned()
            .collect();
        for (universe, channel, source) in raw_keys {
            if let Some(value) = self.channel_controls.remove(&(universe, channel, source)) {
                self.channel_controls
                    .insert((universe, channel, to.to_string()), value);
                moved_send = true;
            }
        }
        if moved_send {
            self.sent_keys += 1;
        }
        self.rename_masters(|master| {
            if let MasterInput::Control { control } = &mut master.input
                && control == from
            {
                *control = to.to_string();
            }
        });
    }

    fn master_fixtures(&self, target: &MasterTarget) -> Result<Vec<FixtureId>, EngineError> {
        match target {
            MasterTarget::Group { group } => self
                .groups
                .iter()
                .find(|g| g.name == *group)
                .map(|g| g.fixtures.clone())
                .ok_or_else(|| EngineError(format!("there is no group '{group}'"))),
            MasterTarget::Fixture { fixture } => self
                .fixtures
                .iter()
                .any(|f| f.id == *fixture)
                .then_some(vec![*fixture])
                .ok_or_else(|| EngineError(format!("there is no fixture {}", fixture.0))),
        }
    }

    fn check_master_input(&self, input: &MasterInput) -> Result<(), EngineError> {
        match input {
            MasterInput::Control { control } => self
                .all_controls()
                .any(|c| c.name == *control && c.is_level())
                .then_some(())
                .ok_or_else(|| EngineError(format!("there is no fader or knob '{control}'"))),
            MasterInput::GroupChannel { group, channel } => self
                .routing()
                .get(group)
                .is_some_and(|channels| channels.iter().any(|c| c.name == *channel))
                .then_some(())
                .ok_or_else(|| {
                    EngineError(format!(
                        "the group '{group}' has no group fader '{channel}'"
                    ))
                }),
            MasterInput::Output { instance, output } => {
                let effect = self.instance(instance)?;
                (self.output_of(&effect.definition, output)? == *output)
                    .then_some(())
                    .ok_or_else(|| EngineError(format!("'{instance}' has no output '{output}'")))
            }
        }
    }

    // ---- sources and masters ------------------------------------------------

    /// The channels that the input is a source of, whether it sends or not.
    // @req FR-1596
    fn input_sources(&self, input: &MasterInput) -> KeySet<Key> {
        let mut keys = KeySet::default();
        match input {
            MasterInput::Control { control: name } => {
                for control in self.all_controls().filter(|c| c.name == *name) {
                    self.link_rows(control, &mut |key, _| {
                        keys.insert(key);
                    });
                }
                // What it sent without a link row.
                keys.extend(self.controls.get(name).iter().flat_map(|v| v.keys()));
                for send in self.sends.iter().filter(|s| !s.fader && s.source == *name) {
                    keys.extend(self.routed_keys(&send.group, &send.channel));
                }
                keys.extend(
                    self.channel_controls
                        .keys()
                        .filter(|(_, _, source)| source == name)
                        .filter_map(|&(universe, channel, _)| {
                            self.fixture_channel(universe, channel)
                        }),
                );
            }
            MasterInput::GroupChannel { group, channel } => {
                keys.extend(self.routed_keys(group, channel));
            }
            MasterInput::Output { instance, output } => {
                if let Ok(instance) = self.instance(instance) {
                    keys = self.output_channels(instance, output);
                }
            }
        }
        keys
    }

    /// The fixture channels that the group channel reaches.
    pub(super) fn routed_keys(&self, group: &str, channel: &str) -> Vec<Key> {
        self.send_routes(group, channel)
            .iter()
            .filter_map(|r| Some((r.fixture, r.attribute?)))
            .collect()
    }

    /// Refuses to make `input` a source of `keys` where it is a master. A
    /// channel that it already is a source of, through a group that changed,
    /// has no such master and is no conflict.
    // @req FR-1596
    fn check_new_sources(
        &self,
        input: &MasterInput,
        keys: impl IntoIterator<Item = Key>,
    ) -> Result<(), EngineError> {
        self.update_masters();
        let plan = self.master_state.borrow().plan.clone();
        let Some(input) = plan
            .inputs
            .iter()
            .position(|&i| self.masters.get(i).is_some_and(|m| m.input == *input))
        else {
            return Ok(());
        };
        let mastered: KeySet<Key> = self
            .fixtures
            .iter()
            .zip(&plan.fixtures)
            .flat_map(|(f, channels)| channels.iter().map(move |c| (f.id, c)))
            .filter(|(_, c)| c.acting.iter().any(|a| a.input == input))
            .map(|(id, c)| (id, c.attribute))
            .collect();
        if keys.into_iter().any(|key| mastered.contains(&key)) {
            return Err(EngineError(
                "an input cannot source a channel it masters".into(),
            ));
        }
        Ok(())
    }

    fn is_master_control(&self, name: &str) -> bool {
        self.masters
            .iter()
            .any(|m| matches!(&m.input, MasterInput::Control { control } if control == name))
    }

    /// Refuses the link rows of `control` where it, still known as `name`, is
    /// a master.
    // @req FR-1596
    pub(super) fn check_control_rows(
        &self,
        name: &str,
        control: &Control,
    ) -> Result<(), EngineError> {
        if !self.is_master_control(name) {
            return Ok(());
        }
        let mut keys = Vec::new();
        self.link_rows(control, &mut |key, _| keys.push(key));
        let control = name.to_string();
        self.check_new_sources(&MasterInput::Control { control }, keys)
    }

    /// Refuses the targets and channels of `instance` where one of its
    /// outputs is a master.
    // @req FR-1596
    pub(super) fn check_instance_channels(
        &self,
        instance: &EffectInstance,
    ) -> Result<(), EngineError> {
        let mut checked: HashSet<&str> = HashSet::new();
        for master in self.masters.iter() {
            if let MasterInput::Output {
                instance: name,
                output,
            } = &master.input
                && *name == instance.name
                && checked.insert(output)
            {
                let keys = self.output_channels(instance, output);
                self.check_new_sources(&master.input, keys)?;
            }
        }
        Ok(())
    }

    // ---- keeping up with the show -------------------------------------------

    /// What the plan is resolved from.
    fn master_structure(&self) -> [u64; 7] {
        [
            self.masters.generation(),
            self.layouts.generation(),
            self.groups.generation(),
            self.fixtures.generation(),
            self.details.generation(),
            self.effects.show.generation(),
            self.sent_keys,
        ]
    }

    /// Ends the connections whose input or target is gone and brings the rest
    /// up to date: at the end of every command and tick.
    // @req FR-1599, FR-1602, FR-1603
    pub(super) fn settle_masters(&mut self) {
        self.update_masters();
        if self.master_state.borrow().plan.dead {
            let alive: Vec<bool> = self.masters.iter().map(|m| self.master_lives(m)).collect();
            let mut alive = alive.into_iter();
            self.masters.retain(|_| alive.next() == Some(true));
            self.update_masters();
        }
    }

    fn master_lives(&self, master: &Master) -> bool {
        self.check_master_input(&master.input).is_ok()
            && self.master_fixtures(&master.target).is_ok()
    }

    /// Resolves the connections if the show changed and reads the inputs if a
    /// position changed. Otherwise it compares a few numbers, so that every
    /// frame can make sure.
    // @req FR-1597, FR-1599, FR-1602
    pub(super) fn update_masters(&self) {
        let structure = self.master_structure();
        let read = [
            self.control_levels.generation(),
            self.hand.generation(),
            self.values.generation(),
            self.channel_values.generation(),
            self.sends.generation(),
        ];
        let kept = {
            let state = self.master_state.borrow();
            let same = state.resolved == Some(structure);
            if same && state.read == read {
                return;
            }
            same.then(|| state.plan.clone())
        };
        let plan = kept.unwrap_or_else(|| Arc::new(self.resolve_masters()));
        let values = plan
            .inputs
            .iter()
            .map(|&i| self.input_value(&self.masters[i].input))
            .collect();
        *self.master_state.borrow_mut() = MasterState {
            resolved: Some(structure),
            read,
            plan,
            values,
        };
    }

    // @req FR-1597, FR-1599
    fn resolve_masters(&self) -> MasterPlan {
        if self.masters.is_empty() {
            return MasterPlan::default();
        }
        let by_id = self.fixture_index();
        let mut dead = false;
        let mut inputs: Vec<usize> = Vec::new();
        let mut sources: Vec<KeySet<Key>> = Vec::new();
        let mut acting: KeyMap<Key, Vec<Acting>> = KeyMap::default();
        for (index, master) in self.masters.iter().enumerate() {
            if !self.master_lives(master) {
                dead = true;
                continue;
            }
            let fixtures = self.master_fixtures(&master.target).unwrap_or_default();
            let known = inputs
                .iter()
                .position(|&i| self.masters[i].input == master.input);
            let input = known.unwrap_or_else(|| {
                inputs.push(index);
                sources.push(self.input_sources(&master.input));
                inputs.len() - 1
            });
            let attribute = master.attribute;
            for id in fixtures {
                let key = (id, attribute);
                let has = by_id.get(&id).is_some_and(|f| f.has(attribute));
                // A changed group or route may make the input a source. The
                // saved connection acts again when that goes away.
                if !has || sources[input].contains(&key) {
                    continue;
                }
                // The same input counts once.
                let list = acting.entry(key).or_default();
                if !list.iter().any(|a| a.input == input) {
                    list.push(Acting {
                        input,
                        master: index,
                    });
                }
            }
        }
        MasterPlan {
            fixtures: self
                .fixtures
                .iter()
                .map(|f| self.master_channels(f, &acting))
                .collect(),
            lanes: self.master_lanes(&inputs),
            dead,
            inputs,
        }
    }

    fn master_channels(
        &self,
        fixture: &Fixture,
        acting: &KeyMap<Key, Vec<Acting>>,
    ) -> Vec<MasterChannel> {
        let details = self.details.get(&fixture.id).map_or(&[][..], Vec::as_slice);
        let coarse = |offset: usize| details.get(offset).is_none_or(|d| d.fine_of.is_none());
        fixture
            .slots()
            .filter(|(offset, _)| offset.is_none_or(coarse))
            .filter_map(|(offset, attribute)| {
                let acting = acting.get(&(fixture.id, attribute));
                let light = offset.is_none() || super::lights(fixture, attribute);
                (light || acting.is_some()).then(|| MasterChannel {
                    attribute,
                    offset,
                    fine: details
                        .iter()
                        .position(|d| offset.is_some() && d.fine_of.map(usize::from) == offset),
                    light,
                    acting: acting.cloned().unwrap_or_default(),
                })
            })
            .collect()
    }

    /// The lanes among `inputs`, by the place of their instance.
    fn master_lanes(&self, inputs: &[usize]) -> Vec<Vec<LaneInput>> {
        let mut lanes: Vec<Vec<LaneInput>> = Vec::new();
        for (input, &index) in inputs.iter().enumerate() {
            if let MasterInput::Output { instance, output } = &self.masters[index].input
                && let Ok(at) = self.instance_index(instance)
                && let Some(slot) = self.output_slot(at, output)
            {
                if lanes.len() <= at {
                    lanes.resize_with(at + 1, Vec::new);
                }
                lanes[at].push(LaneInput { slot, input });
            }
        }
        lanes
    }

    /// What a fader, knob or group fader gives now; an effect output gives
    /// its value while the frame is mixed.
    // @req FR-1602
    fn input_value(&self, input: &MasterInput) -> InputValue {
        match input {
            MasterInput::Control { control } => {
                if self.all_controls().any(|c| c.name == *control && c.muted) {
                    InputValue::off(Some(MasterOff::Muted))
                } else {
                    InputValue::at(self.shown_position(control))
                }
            }
            MasterInput::GroupChannel { group, channel } => self
                .sends
                .iter()
                .find(|s| s.fader && s.group == *group && s.channel == *channel)
                .map_or(InputValue::off(Some(MasterOff::Released)), |s| {
                    InputValue::at(s.level)
                }),
            MasterInput::Output { .. } => InputValue::off(None),
        }
    }

    // ---- the frame ------------------------------------------------------------

    /// Makes the masters ready for the mix of a frame: effect outputs count as
    /// full until the effects run.
    // @req FR-1602
    pub(super) fn begin_masters(&self) {
        self.update_masters();
        let mut state = self.master_state.borrow_mut();
        let MasterState { plan, values, .. } = &mut *state;
        for lane in plan.lanes.iter().flatten() {
            values[lane.input] = InputValue::off(None);
        }
    }

    /// Takes what the instance at the place `instance` publishes: `level`
    /// gives the share of the lane at a slot, or none if it was not run. The
    /// highest of a frame counts.
    // @req FR-1597, FR-1602
    pub(super) fn record_lanes(&self, instance: usize, level: impl Fn(usize) -> Option<f32>) {
        let mut state = self.master_state.borrow_mut();
        let MasterState { plan, values, .. } = &mut *state;
        for lane in plan.lanes.get(instance).into_iter().flatten() {
            let value = &mut values[lane.input];
            if let Some(level) = level(lane.slot) {
                let before = if value.seen { value.percent } else { 0.0 };
                *value = InputValue {
                    seen: true,
                    ..InputValue::at((level * 100.0).max(before))
                };
            }
        }
    }

    /// Scale each DMX channel from the mixed frame, preserving 16 bit precision.
    /// The virtual Intensity comes first among the channels of its fixture.
    // @req FR-1597, FR-1606
    pub(super) fn apply_connected_masters(&self, frame: &mut Frame, mut dimmers: Dimmers) {
        let state = self.master_state.borrow();
        for (fixture, channels) in self.fixtures.iter().zip(&state.plan.fixtures) {
            let Some(data) = frame.universes.get_mut(&fixture.universe) else {
                continue;
            };
            let base = usize::from(fixture.address) - 1;
            let mut light = self.light_factor(fixture);
            let mut dimmed = dimmers.universe(fixture.universe);
            for channel in channels {
                let mut factor = if channel.light { light } else { 1.0 };
                for acting in &channel.acting {
                    factor *= state.values[acting.input].percent / 100.0;
                }
                let Some(offset) = channel.offset else {
                    if !self.held_full(fixture) {
                        light = factor;
                    }
                    continue;
                };
                let at = base + offset;
                let dimmed = match dimmed.as_mut() {
                    Some(dimmed) if channel.light => {
                        std::mem::replace(&mut dimmed[at], Dimmed::FULL)
                    }
                    _ => Dimmed::FULL,
                };
                scale(
                    data,
                    at,
                    channel.fine.map(|fine| base + fine),
                    factor,
                    dimmed,
                );
            }
        }
    }

    /// What the connected masters leave of the virtual Intensity of the
    /// fixture at the place `at`.
    // @req FR-1606, FR-1608
    pub(super) fn virtual_masters(&self, at: usize) -> f32 {
        let state = self.master_state.borrow();
        let channels = state.plan.fixtures.get(at).map_or(&[][..], Vec::as_slice);
        let acting = channels.first().filter(|c| c.offset.is_none());
        acting
            .into_iter()
            .flat_map(|c| &c.acting)
            .map(|a| state.values[a.input].percent / 100.0)
            .product()
    }

    // ---- the report -------------------------------------------------------------

    /// The inputs that act on `attribute` of the fixture at the place `at`,
    /// with the values the frame used.
    // @req FR-1601, FR-1602
    pub(super) fn connected_masters(&self, at: usize, attribute: Attribute) -> Vec<FlowMaster> {
        let state = self.master_state.borrow();
        let channels = state.plan.fixtures.get(at).map_or(&[][..], Vec::as_slice);
        let Some(channel) = channels.iter().find(|c| c.attribute == attribute) else {
            return Vec::new();
        };
        channel
            .acting
            .iter()
            .map(|acting| {
                let master = &self.masters[acting.master];
                let value = state.values[acting.input];
                let (name, off) = match &master.input {
                    MasterInput::Control { control } => (control.clone(), value.off),
                    MasterInput::GroupChannel { group, channel } => {
                        (format!("{group} / {channel}"), value.off)
                    }
                    MasterInput::Output { instance, output } => (
                        format!("{instance} / {output}"),
                        if self.effect_muted(instance) {
                            Some(MasterOff::Muted)
                        } else {
                            (!self.runs(instance)).then_some(MasterOff::NotRunning)
                        },
                    ),
                };
                FlowMaster::Input {
                    input: master.input.clone(),
                    name,
                    percent: value.percent,
                    target: master.target.clone(),
                    off,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;
    use crate::effects::{EffectConnection, EffectDefinition};
    use crate::engine::{FlowQuery, Percent};
    use crate::layouts::{COLUMNS, ControlKind, Link, LinkRow, Page, ROWS, RowDrive};

    const INTENSITY: Attribute = Attribute::Intensity;

    fn row(target: Link, drive: RowDrive, send: f32) -> LinkRow {
        LinkRow {
            target,
            drive,
            send,
        }
    }

    fn fader(name: &str, x: u8, rows: Vec<LinkRow>) -> Control {
        let mut control = Control::new(name, ControlKind::Fader, x, 1, 1, 3);
        control.rows = rows;
        control
    }

    /// Two dimmers at full in the groups "One" and "Two" and these controls.
    fn show(controls: Vec<Control>) -> (Engine, Vec<FixtureId>) {
        let mut engine = Engine::new();
        let dimmer = crate::library::generic().remove(0);
        let mode = dimmer.modes[0].name.clone();
        let ids: Vec<FixtureId> = [("One", 1), ("Two", 2)]
            .map(|(name, address)| {
                let id = engine.add_fixture(name, &dimmer, &mode, 1, address);
                let id = id.unwrap();
                engine.save_group(name, &[id]).unwrap();
                id
            })
            .to_vec();
        engine.set(&ids, INTENSITY, Percent(100.0));
        engine
            .set_layout(Layout {
                name: "Desk".into(),
                columns: COLUMNS,
                rows: ROWS,
                pages: vec![Page {
                    columns: None,
                    rows: None,
                    name: "Show".into(),
                    controls,
                    left_out: Vec::new(),
                }],
            })
            .unwrap();
        (engine, ids)
    }

    fn control(name: &str) -> MasterInput {
        MasterInput::Control {
            control: name.into(),
        }
    }

    fn on_group(input: MasterInput, group: &str) -> Master {
        Master {
            input,
            target: MasterTarget::Group {
                group: group.into(),
            },
            attribute: INTENSITY,
        }
    }

    fn output(instance: &str) -> MasterInput {
        MasterInput::Output {
            instance: instance.into(),
            output: "Level".into(),
        }
    }

    /// Adds a running instance without targets that publishes 40 %.
    fn untargeted(engine: &mut Engine, name: &str) {
        let mut definition = EffectDefinition::new(name);
        definition.inputs[0].name = "Level".into();
        definition.inputs[0].default = 102.0;
        definition.outputs[0].name = "Level".into();
        definition.outputs[0].lane = Some("Level".into());
        engine.set_effect_definition(definition).unwrap();
        engine
            .set_effect_instance(EffectInstance {
                name: name.into(),
                definition: name.into(),
                ..EffectInstance::default()
            })
            .unwrap();
        engine.start_effect(name, Instant::now()).unwrap();
    }

    // @req FR-1596
    #[test]
    fn a_channel_value_fader_is_a_source_of_its_own_channel() {
        let value = |target| row(target, RowDrive::ChannelValue, 100.0);
        let group = Link::GroupChannel {
            group: "One".into(),
            channel: "Intensity".into(),
        };
        let raw = Link::Channel {
            universe: 1,
            channel: 2,
        };
        let (mut engine, _) = show(vec![
            fader("Group value", 1, vec![value(group)]),
            fader("Raw value", 2, vec![value(raw)]),
        ]);

        for (name, own, other) in [("Group value", "One", "Two"), ("Raw value", "Two", "One")] {
            assert!(engine.add_master(on_group(control(name), own)).is_err());
            engine.add_master(on_group(control(name), other)).unwrap();
        }
    }

    // @req FR-1602
    #[test]
    fn a_running_effect_without_targets_publishes_what_its_master_uses() {
        let (mut engine, ids) = show(Vec::new());
        untargeted(&mut engine, "Beat");
        engine.add_master(on_group(output("Beat"), "One")).unwrap();
        let now = Instant::now();

        assert_eq!(engine.frame_at(now).universe(1)[..2], [102, 255]);
        let level = engine.output_level("Beat", "Level").unwrap();
        assert!((level - 40.0).abs() < 0.01, "{level}");
        let report = engine.flow(
            &FlowQuery::Fixtures {
                fixtures: vec![ids[0]],
            },
            now,
        );
        assert!(matches!(
            &report.fixtures[0].channels[0].masters[0],
            FlowMaster::Input { percent, off: None, .. } if (percent - level).abs() < 0.01
        ));
    }

    // @req FR-817, FR-1602
    #[test]
    fn an_effect_without_targets_still_feeds_no_other_effect() {
        let (mut engine, _) = show(Vec::new());
        untargeted(&mut engine, "Beat");
        untargeted(&mut engine, "Reader");
        let mut reader = engine.instance("Reader").unwrap().clone();
        reader.inputs.insert(
            "Level".into(),
            EffectConnection::Output {
                instance: "Beat".into(),
                output: "Level".into(),
            },
        );
        engine.set_effect_instance(reader).unwrap();
        let mut beat = engine.effects.show.definitions[0].clone();
        beat.inputs[0].default = 255.0;
        engine.set_effect_definition(beat).unwrap();
        engine.frame();

        let level = engine.output_level("Reader", "Level").unwrap();
        assert!((level - 40.0).abs() < 0.01, "its own default: {level}");
    }

    // @req FR-1602
    #[test]
    fn a_never_moved_intensity_fader_behind_a_send_amount_shows_its_source() {
        let two = || Link::Group { name: "Two".into() };
        let (mut engine, _) = show(vec![
            fader(
                "Plain",
                1,
                vec![row(
                    two(),
                    RowDrive::Attribute {
                        attribute: INTENSITY,
                    },
                    100.0,
                )],
            ),
            fader(
                "Half",
                2,
                vec![row(
                    two(),
                    RowDrive::Attribute {
                        attribute: INTENSITY,
                    },
                    50.0,
                )],
            ),
        ]);

        assert_eq!(engine.shown_position("Plain"), 100.0);
        assert_eq!(engine.shown_position("Half"), 100.0);
        engine.add_master(on_group(control("Half"), "One")).unwrap();
        assert_eq!(engine.frame().universe(1)[0], 255);
    }

    // @req FR-722, FR-1602
    #[test]
    fn a_master_of_a_shared_channel_value_follows_the_fader_moved_last() {
        let shared = || {
            let target = Link::Channel {
                universe: 1,
                channel: 300,
            };
            vec![row(target, RowDrive::ChannelValue, 100.0)]
        };
        let (mut engine, _) = show(vec![fader("A", 1, shared()), fader("B", 2, shared())]);
        engine.add_master(on_group(control("B"), "One")).unwrap();
        engine.set_control_level("B", 20.0);
        engine.set_control_level("A", 60.0);

        assert_eq!(engine.frame().universe(1)[0], 153);
    }

    // @req FR-1599, FR-1601
    #[test]
    fn the_report_names_the_connection_of_the_fixture_it_shows() {
        let (mut engine, ids) = show(vec![fader("Dim", 1, Vec::new())]);
        for group in ["One", "Two"] {
            engine.add_master(on_group(control("Dim"), group)).unwrap();
        }
        let fixtures = vec![ids[1]];
        let report = engine.flow(&FlowQuery::Fixtures { fixtures }, Instant::now());

        assert!(matches!(
            &report.fixtures[0].channels[0].masters[0],
            FlowMaster::Input { target: MasterTarget::Group { group }, .. } if group == "Two"
        ));
    }

    // @req FR-1603
    #[test]
    fn a_frame_before_the_end_of_a_command_ignores_dead_connections() {
        let (mut engine, ids) = show(vec![fader("Dim", 1, Vec::new())]);
        engine.add_master(on_group(control("Dim"), "One")).unwrap();
        assert_eq!(engine.frame().universe(1)[0], 0);

        engine.delete_layout("Desk").unwrap();
        assert_eq!(engine.frame().universe(1)[0], 255, "the fader is gone");
        engine.remove_fixtures(&ids[..1], true).unwrap();
        assert_eq!(engine.frame().universe(1)[1], 255, "the first is gone");
        engine.settle_masters();
        assert!(engine.masters().is_empty());
    }

    // @req FR-1599
    #[test]
    fn nothing_is_resolved_again_while_nothing_changes() {
        let (mut engine, ids) = show(vec![fader("Dim", 1, Vec::new())]);
        engine.add_master(on_group(control("Dim"), "One")).unwrap();
        engine.set_control_level("Dim", 50.0);
        engine.settle_masters();
        let plan = engine.master_state.borrow().plan.clone();
        let same = |engine: &Engine| Arc::ptr_eq(&plan, &engine.master_state.borrow().plan);

        // A moved fader and a set value read the positions only.
        let now = Instant::now();
        engine.set_control_level("Dim", 20.0);
        engine.set(&ids, INTENSITY, Percent(50.0));
        engine
            .set_group_channel_by_hand("Two", "Intensity", Percent(10.0), now)
            .unwrap();
        engine.drop_dead_indicators();
        engine.tick(now + Duration::from_secs(1));
        assert!(same(&engine));
        assert_eq!(engine.frame().universe(1)[0], 26, "50 % at 20 %");

        engine.save_group("Both", &ids).unwrap();
        engine.settle_masters();
        assert!(!same(&engine));
    }

    // @req FR-1596, FR-1599
    #[test]
    fn a_live_send_is_resolved_when_it_starts_and_ends_not_when_it_moves() {
        let (mut engine, ids) = show(vec![fader("Dim", 1, Vec::new())]);
        engine.add_master(on_group(control("Dim"), "Two")).unwrap();
        engine.set_control_level("Dim", 50.0);
        let now = Instant::now();
        let plan = |engine: &Engine| {
            engine.update_masters();
            engine.master_state.borrow().plan.clone()
        };
        let sweep = |engine: &mut Engine, level: f32| {
            let value = Percent(level);
            engine.set_from("Dim", &ids[..1], INTENSITY, value);
            engine
                .send_group_channel("Dim", "One", "Intensity", value, now)
                .unwrap();
            let raw = value.to_dmx();
            engine.set_channel_from("Dim", 1, 1, raw).unwrap();
        };

        let before = plan(&engine);
        sweep(&mut engine, 10.0);
        let sending = plan(&engine);
        assert!(!Arc::ptr_eq(&before, &sending), "the first values");
        for level in [20.0, 30.0, 40.0] {
            sweep(&mut engine, level);
            assert!(Arc::ptr_eq(&sending, &plan(&engine)), "at {level} %");
        }
        engine.release_channel_from("Dim", 1, 1).unwrap();
        let released = plan(&engine);
        assert!(!Arc::ptr_eq(&sending, &released), "the release");
        engine.release_channel_from("Dim", 1, 1).unwrap();
        assert!(Arc::ptr_eq(&released, &plan(&engine)), "nothing to release");
    }

    // @req FR-1611, FR-722
    #[test]
    fn a_master_of_a_shared_channel_value_is_restored_without_sending_it() {
        let own = Link::GroupChannel {
            group: "One".into(),
            channel: "Intensity".into(),
        };
        let shared = row(own.clone(), RowDrive::ChannelValue, 100.0);
        let (mut engine, _) = show(vec![fader("Value", 1, vec![shared])]);
        engine
            .add_master(on_group(control("Value"), "Two"))
            .unwrap();
        let now = Instant::now();
        let mut stopped = engine.clone();
        stopped.set_channel_value(&own, 40.0, now).unwrap();
        let state = State {
            masters: stopped.masters().to_vec(),
            layouts: stopped.layouts.to_vec(),
            control_levels: stopped.control_levels(),
            channel_values: stopped.channel_values(now),
            ..State::default()
        };
        let kept = state.master_positions();
        assert_eq!(kept.len(), 1);

        engine.restore_master_positions(&kept);

        assert_eq!(engine.frame().universe(1)[..2], [255, 102]);
        assert!(engine.controls.is_empty() && engine.sends.is_empty());
    }

    // @req FR-1603
    #[test]
    fn a_renamed_control_that_is_no_master_changes_nothing_else() {
        let (mut engine, _) = show(vec![fader("Dim", 1, vec![]), fader("Haze", 2, vec![])]);
        engine.add_master(on_group(control("Dim"), "One")).unwrap();
        engine.set_control_level("Haze", 50.0);
        let mut layout = engine.layouts()[0].clone();
        layout.pages[0].controls[1].name = "Fog".into();
        engine.set_layout(layout).unwrap();

        assert_eq!(engine.control_level("Fog"), None);
        assert_eq!(engine.control_level("Haze"), Some(50.0));
        assert_eq!(engine.masters().len(), 1);
    }
}
