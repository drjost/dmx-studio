//! Connected inputs that multiply a fixture channel after its mix.

use std::cell::Cell;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::rows::RowKind;
use super::{Attribute, Engine, EngineError, FixtureId, Frame};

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

#[derive(Clone, Copy, Debug)]
pub(super) enum MasterBinding {
    Control,
    GroupSend(Option<usize>),
    Output,
}

#[derive(Clone, Debug)]
pub(super) struct MasterChannel {
    pub(super) offset: usize,
    pub(super) fine: Option<usize>,
    pub(super) inputs: Vec<usize>,
    pub(super) light: bool,
}

impl Engine {
    /// Keep a control connection when its placement is renamed in a layout.
    // @req FR-1603
    pub(super) fn rename_layout_masters(&mut self, layout: &crate::layouts::Layout) {
        let Some(old) = self.layouts.iter().find(|l| l.name == layout.name) else {
            return;
        };
        for (old_page, page) in old.pages.iter().zip(&layout.pages) {
            for (old_control, control) in old_page.controls.iter().zip(&page.controls) {
                if old_control.name == control.name {
                    continue;
                }
                if old_page.controls.iter().any(|c| c.name == control.name)
                    || page.controls.iter().any(|c| c.name == old_control.name)
                {
                    continue;
                }
                if let Some(level) = self.control_levels.remove(&old_control.name) {
                    self.control_levels.insert(control.name.clone(), level);
                }
                for master in &mut self.masters {
                    if let MasterInput::Control { control: name } = &mut master.input
                        && *name == old_control.name
                    {
                        name.clone_from(&control.name);
                    }
                }
            }
        }
    }

    /// Drop connections whose input or target was deleted, then rebind groups.
    // @req FR-1603
    pub(super) fn reconcile_masters(&mut self) {
        let old = std::mem::take(&mut self.masters);
        self.masters = old
            .into_iter()
            .filter(|m| {
                self.check_master_input(&m.input).is_ok() && self.master_fixtures(&m.target).is_ok()
            })
            .collect();
        self.resolve_masters();
    }
    pub fn masters(&self) -> &[Master] {
        &self.masters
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
                .any(|c| {
                    c.name == *control
                        && matches!(
                            c.kind,
                            crate::layouts::ControlKind::Fader | crate::layouts::ControlKind::Knob
                        )
                })
                .then_some(())
                .ok_or_else(|| EngineError(format!("there is no fader or knob '{control}'"))),
            MasterInput::GroupChannel { group, channel } => {
                self.channel_state(group, channel).map(|_| ())
            }
            MasterInput::Output { instance, output } => {
                let effect = self.instance(instance)?;
                self.output_of(&effect.definition, output).map(|_| ())
            }
        }
    }

    fn master_source_on(
        &self,
        input: &MasterInput,
        fixture: FixtureId,
        attribute: Attribute,
    ) -> bool {
        if let MasterInput::GroupChannel { group, channel } = input {
            return self.channel_state(group, channel).is_ok_and(|state| {
                state
                    .routes
                    .iter()
                    .any(|r| r.fixture == fixture && r.attribute == Some(attribute))
            });
        }
        if let MasterInput::Output { instance, output } = input {
            return self.effect_output_sources(instance, output, fixture, attribute);
        }
        self.connected_rows()
            .get(&(fixture, attribute))
            .is_some_and(|rows| {
                rows.iter().any(|row| match input {
                    MasterInput::Control { control } => {
                        row.kind == RowKind::Control && row.name == *control
                    }
                    MasterInput::GroupChannel { group, channel } => {
                        row.kind == RowKind::GroupFader
                            && row.via() == Some((group.as_str(), channel.as_str()))
                    }
                    MasterInput::Output { .. } => false,
                })
            })
    }

    fn master_keys(&self, master: &Master) -> Result<Vec<(FixtureId, Attribute)>, EngineError> {
        let fixtures = self.master_fixtures(&master.target)?;
        Ok(fixtures
            .into_iter()
            .filter(|id| {
                self.fixtures
                    .iter()
                    .any(|f| f.id == *id && f.channels.contains(&master.attribute))
            })
            .map(|id| (id, master.attribute))
            .collect())
    }

    /// Resolve connections when they or the show graph change, outside the frame loop.
    // @req FR-1597, FR-1599
    pub(super) fn resolve_masters(&mut self) {
        let mut routes: BTreeMap<(FixtureId, Attribute), Vec<usize>> = BTreeMap::new();
        let mut unique: Vec<usize> = Vec::new();
        for (index, master) in self.masters.iter().enumerate() {
            let first = unique
                .iter()
                .copied()
                .find(|&old| self.masters[old].input == master.input)
                .unwrap_or_else(|| {
                    unique.push(index);
                    index
                });
            if let Ok(keys) = self.master_keys(master) {
                for key in keys {
                    // Indirect routing changes may make the input a source.
                    // The saved connection returns when that route goes away.
                    if self.master_source_on(&master.input, key.0, key.1) {
                        continue;
                    }
                    let at = routes.entry(key).or_default();
                    if !at
                        .iter()
                        .any(|&old| self.masters[old].input == master.input)
                    {
                        at.push(first);
                    }
                }
            }
        }
        let bindings = self
            .masters
            .iter()
            .map(|master| match &master.input {
                MasterInput::Control { .. } => MasterBinding::Control,
                MasterInput::GroupChannel { group, channel } => MasterBinding::GroupSend(
                    self.sends
                        .iter()
                        .position(|s| s.fader && s.group == *group && s.channel == *channel),
                ),
                MasterInput::Output { .. } => MasterBinding::Output,
            })
            .collect();
        let channels = self
            .fixtures
            .iter()
            .map(|fixture| {
                let details = self.details.get(&fixture.id).map_or(&[][..], Vec::as_slice);
                fixture
                    .channels
                    .iter()
                    .enumerate()
                    .filter(|(offset, _)| {
                        !details.get(*offset).is_some_and(|d| d.fine_of.is_some())
                    })
                    .filter_map(|(offset, attribute)| {
                        let inputs = routes
                            .get(&(fixture.id, *attribute))
                            .cloned()
                            .unwrap_or_default();
                        let light = super::lights(fixture, *attribute);
                        (light || !inputs.is_empty()).then(|| MasterChannel {
                            offset,
                            fine: details
                                .iter()
                                .position(|d| d.fine_of.map(usize::from) == Some(offset)),
                            inputs,
                            light,
                        })
                    })
                    .collect()
            })
            .collect();
        self.master_routes = routes;
        self.master_unique = unique;
        self.master_bindings = bindings;
        self.master_channels = channels;
        self.master_levels = (0..self.masters.len()).map(|_| Cell::new(1.0)).collect();
        self.master_effect_seen = (0..self.masters.len()).map(|_| Cell::new(false)).collect();
        self.master_effect_slots = self.resolve_master_effect_slots();
        self.refresh_master_controls();
    }

    /// Add a connection after validating its ends and avoiding a source cycle.
    // @req FR-1596, FR-1598, FR-1599
    pub fn add_master(&mut self, master: Master) -> Result<(), EngineError> {
        if !matches!(
            master.attribute,
            Attribute::Intensity
                | Attribute::Red
                | Attribute::Green
                | Attribute::Blue
                | Attribute::White
                | Attribute::Amber
                | Attribute::Lime
                | Attribute::UV
        ) {
            return Err(EngineError("this channel does not take a master".into()));
        }
        self.check_master_input(&master.input)?;
        let keys = self.master_keys(&master)?;
        if keys
            .iter()
            .any(|&(id, attribute)| self.master_source_on(&master.input, id, attribute))
        {
            return Err(EngineError(
                "the input is already a source of this channel".into(),
            ));
        }
        if !self.masters.contains(&master) {
            self.masters.push(master);
            self.resolve_masters();
        }
        Ok(())
    }

    /// End just the chosen connection.
    // @req FR-1600
    pub fn remove_master(&mut self, master: &Master) -> Result<(), EngineError> {
        let before = self.masters.len();
        self.masters.retain(|m| m != master);
        if self.masters.len() == before {
            return Err(EngineError("there is no such master".into()));
        }
        self.resolve_masters();
        Ok(())
    }

    /// Reject new source links that would make an input its own master.
    // @req FR-1596
    pub(super) fn master_source_conflict(&self) -> bool {
        self.master_routes
            .iter()
            .any(|(&(id, attribute), indices)| {
                indices
                    .iter()
                    .any(|&index| self.master_source_on(&self.masters[index].input, id, attribute))
            })
    }

    pub(super) fn master_value(&self, input: &MasterInput) -> (f32, Option<MasterOff>) {
        match input {
            MasterInput::Control { control } => {
                if self.all_controls().any(|c| c.name == *control && c.muted) {
                    (100.0, Some(MasterOff::Muted))
                } else {
                    (
                        self.master_control_position(control).clamp(0.0, 100.0),
                        None,
                    )
                }
            }
            MasterInput::GroupChannel { group, channel } => self
                .sends
                .iter()
                .find(|s| s.fader && s.group == *group && s.channel == *channel)
                .map_or((100.0, Some(MasterOff::Released)), |s| {
                    (s.level.clamp(0.0, 100.0), None)
                }),
            MasterInput::Output { instance, .. } => {
                if self.effect_muted(instance) {
                    (100.0, Some(MasterOff::Muted))
                } else if !self.runs(instance) {
                    (100.0, Some(MasterOff::NotRunning))
                } else {
                    let level = self
                        .master_unique
                        .iter()
                        .copied()
                        .find(|&index| self.masters[index].input == *input)
                        .filter(|&index| self.master_effect_seen[index].get())
                        .map_or(100.0, |index| self.master_levels[index].get() * 100.0);
                    (level, None)
                }
            }
        }
    }

    /// Refresh control positions when commands, scene fades or hand values
    /// change them. The output path reads these cells without a name lookup.
    pub(super) fn refresh_master_controls(&self) {
        for &index in &self.master_unique {
            if let MasterInput::Control { .. } = &self.masters[index].input {
                self.master_levels[index]
                    .set(self.master_value(&self.masters[index].input).0 / 100.0);
            }
        }
    }

    /// Effect evaluation writes resolved output slots directly into the
    /// reusable value cells. An inactive output starts each mix at full.
    pub(super) fn reset_master_effect_levels(&self) {
        for &index in &self.master_unique {
            if matches!(self.master_bindings[index], MasterBinding::Output) {
                self.master_levels[index].set(1.0);
                self.master_effect_seen[index].set(false);
            }
        }
    }

    /// Capture one resolved effect slot as the effect engine evaluates it.
    pub(super) fn record_master_effect_output(&self, instance: usize, slot: usize, level: f32) {
        for &(index, output_slot) in &self.master_effect_slots[instance] {
            if output_slot == slot {
                let level = level.clamp(0.0, 1.0);
                if self.master_effect_seen[index].get() {
                    self.master_levels[index].set(self.master_levels[index].get().max(level));
                } else {
                    self.master_levels[index].set(level);
                    self.master_effect_seen[index].set(true);
                }
            }
        }
    }

    /// Scale each DMX channel from the mixed frame, preserving 16 bit precision.
    // @req FR-1597
    pub(super) fn apply_connected_masters(&self, frame: &mut Frame) {
        // Read every distinct input once. The channel lists refer to these
        // reusable cells, including when a group and fixture share an input.
        for &index in &self.master_unique {
            if let MasterBinding::GroupSend(send) = self.master_bindings[index] {
                self.master_levels[index].set(send.map_or(1.0, |at| self.sends[at].level / 100.0));
            }
        }
        for (fixture_index, fixture) in self.fixtures.iter().enumerate() {
            let Some(data) = frame.universes.get_mut(&fixture.universe) else {
                continue;
            };
            let base = usize::from(fixture.address) - 1;
            let fixture_factor = self.master_factor(fixture.id);
            for channel in &self.master_channels[fixture_index] {
                let mut factor = if channel.light { fixture_factor } else { 1.0 };
                for &index in &channel.inputs {
                    factor *= self.master_levels[index].get();
                }
                if factor >= 1.0 {
                    continue;
                }
                let offset = channel.offset;
                if let Some(fine) = channel.fine {
                    let wide = u16::from_be_bytes([data[base + offset], data[base + fine]]);
                    let scaled = (f32::from(wide) * factor).round() as u16;
                    let bytes = scaled.to_be_bytes();
                    data[base + offset] = bytes[0];
                    data[base + fine] = bytes[1];
                } else {
                    data[base + offset] = (f32::from(data[base + offset]) * factor).round() as u8;
                }
            }
        }
    }
}
