//! The mute of a Live control or an effect instance as a source of the mix
//! (ADR-0137): a muted source is left out before the mix, so that the next
//! source in the order counts. It is kept with the control or the instance in
//! the show, apart from the mute of fixtures and from the scenes.

use std::collections::{BTreeSet, HashSet};

use super::channel_value::{CHANNEL_VALUE, ValueChannel};
use super::{Engine, EngineError};
use crate::effects::EffectConnection;
use crate::layouts::{Control, ControlKind, Layout, Link, RowDrive};

/// What the muted controls take out of the mix.
#[derive(Debug, Default)]
pub(super) struct Muted<'a> {
    controls: HashSet<&'a str>,
    /// The channel values whose faders are all muted.
    values: BTreeSet<ValueChannel>,
}

impl Muted<'_> {
    pub(super) fn control(&self, name: &str) -> bool {
        self.controls.contains(name)
    }

    /// Whether what `source` sends to the group channel is left out.
    pub(super) fn send(&self, source: &str, group: &str, channel: &str) -> bool {
        self.control(source)
            || source == CHANNEL_VALUE
                && !self.values.is_empty()
                && self.values.contains(&ValueChannel::Group {
                    group: group.to_string(),
                    channel: channel.to_string(),
                })
    }

    /// Whether what `source` sends to the DMX channel is left out.
    pub(super) fn dmx(&self, source: &str, universe: u16, channel: u16) -> bool {
        self.control(source)
            || source == CHANNEL_VALUE
                && self
                    .values
                    .contains(&ValueChannel::Dmx { universe, channel })
    }
}

/// The channel values that `control` sets (FR-721, FR-726).
fn value_channels(control: &Control) -> Vec<ValueChannel> {
    let rows = control
        .rows
        .iter()
        .filter(|r| r.drive == RowDrive::ChannelValue)
        .map(|r| &r.target);
    let picked = control
        .targets
        .iter()
        .filter(|_| control.kind == ControlKind::ColourPicker);
    let mut found = Vec::new();
    for target in rows.chain(picked) {
        match target {
            Link::GroupChannel { group, channel } => {
                // The colour of a group is its red, green and blue channel.
                let colour =
                    control.kind == ControlKind::ColourPicker && channel.as_str() == "Colour";
                let parts = if colour {
                    vec!["Red", "Green", "Blue"]
                } else {
                    vec![channel.as_str()]
                };
                found.extend(parts.into_iter().map(|part| ValueChannel::Group {
                    group: group.clone(),
                    channel: part.to_string(),
                }));
            }
            &Link::Channel { universe, channel } => {
                found.push(ValueChannel::Dmx { universe, channel });
            }
            _ => {}
        }
    }
    found
}

impl Engine {
    pub(super) fn all_controls(&self) -> impl Iterator<Item = &Control> {
        self.layouts
            .iter()
            .flat_map(|l| &l.pages)
            .flat_map(|p| &p.controls)
    }

    /// Whether this control currently contributes a value before masters.
    // @req FR-1540
    fn control_is_source(&self, control: &Control) -> bool {
        if control.kind.is_display() || control.kind == ControlKind::Label || control.can_mute() {
            return false;
        }
        let rows_drive = control.rows.iter().any(|row| {
            !matches!(
                &row.drive,
                RowDrive::GroupMaster | RowDrive::Speed | RowDrive::Size
            )
        });
        let rows_are_source = match control.kind {
            ControlKind::Fader
            | ControlKind::Knob
            | ControlKind::PositionPad
            | ControlKind::ColourMixer
            | ControlKind::ColourPicker => rows_drive,
            _ => false,
        };
        if rows_are_source
            || control.kind == ControlKind::ColourGrid && !control.targets.is_empty()
            || control.kind == ControlKind::ColourPicker && control.targets.iter().any(|target| {
                matches!(target, Link::GroupChannel { channel, .. } if channel == "Colour")
            })
        {
            return true;
        }
        self.effects.show.instances.iter().any(|instance| {
            instance.inputs.values().any(|input| {
                matches!(input, EffectConnection::Control { control: name } if name == &control.name)
            })
        })
    }

    fn control_can_mute(&self, control: &Control) -> bool {
        !control.kind.is_display()
            && control.kind != ControlKind::Label
            && (control.can_mute()
                || control.muted
                || self.control_is_source(control)
                || self.masters.iter().any(|m| {
                    matches!(&m.input,
                    super::MasterInput::Control { control: name } if name == &control.name)
                }))
    }

    /// What is muted now.
    // @req FR-1278, FR-1541
    pub(super) fn source_mute(&self) -> Muted<'_> {
        let controls: HashSet<&str> = self
            .all_controls()
            .filter(|c| c.muted && self.control_is_source(c))
            .map(|c| c.name.as_str())
            .collect();
        if controls.is_empty() {
            return Muted::default();
        }
        let mut values = BTreeSet::new();
        let mut counting = BTreeSet::new();
        for control in self.all_controls() {
            let found = value_channels(control);
            if controls.contains(control.name.as_str()) {
                values.extend(found);
            } else {
                counting.extend(found);
            }
        }
        values.retain(|v| !counting.contains(v));
        Muted { controls, values }
    }

    /// Whether the instance `name` is muted.
    pub(super) fn effect_muted(&self, name: &str) -> bool {
        self.effects
            .show
            .instances
            .iter()
            .any(|i| i.muted && i.name == name)
    }

    /// Mutes or unmutes the control `name`, with every placement of it.
    /// Sources leave the mix; buttons, scene lists and colour rows ignore presses.
    // @req FR-1278, FR-1279, FR-1280, FR-1282, FR-1466, FR-1540
    pub fn set_control_mute(&mut self, name: &str, on: bool) -> Result<(), EngineError> {
        if !self
            .all_controls()
            .any(|c| c.name == name && self.control_can_mute(c))
        {
            return Err(EngineError(format!("there is no control '{name}' to mute")));
        }
        self.layouts
            .iter_mut()
            .flat_map(|l| &mut l.pages)
            .flat_map(|p| &mut p.controls)
            .filter(|c| c.name == name)
            .for_each(|c| c.muted = on);
        self.refresh_master_controls();
        Ok(())
    }

    /// Mutes or unmutes the effect instance `name`; it goes on running.
    // @req FR-1278, FR-1279, FR-1280, FR-1283
    pub fn set_effect_mute(&mut self, name: &str, on: bool) -> Result<(), EngineError> {
        let index = self.instance_index(name)?;
        self.effects.show.instances[index].muted = on;
        Ok(())
    }

    /// Gives the controls of a changed layout the mute the show has for their
    /// name: it changes by its own command only. A name the show does not have
    /// keeps what it brings, so that a renamed control stays muted.
    // @req FR-1285, FR-1466
    pub(super) fn keep_control_mutes(&self, layout: &mut Layout) {
        for control in layout.pages.iter_mut().flat_map(|p| &mut p.controls) {
            if let Some(old) = self.all_controls().find(|c| c.name == control.name) {
                control.muted = old.muted;
            }
            control.muted &= !control.kind.is_display() && control.kind != ControlKind::Label;
        }
    }
}
