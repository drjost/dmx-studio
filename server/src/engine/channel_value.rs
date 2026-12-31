//! The values of the faders with the behaviour Channel value: one plain value
//! per group channel or DMX channel, which competes in the mix like any
//! source, named [`CHANNEL_VALUE`] (FR-721, FR-722).

use std::collections::BTreeMap;
use std::time::Instant;

use serde::Serialize;
use ts_rs::TS;

use super::{Engine, EngineError, FixtureId, MixMode, Percent};
use crate::layouts::Link;

/// The name of the source of every channel value in the mix.
pub(super) const CHANNEL_VALUE: &str = "Channel value";

/// The channel a value belongs to.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum ValueChannel {
    Group { group: String, channel: String },
    Dmx { universe: u16, channel: u16 },
}

impl ValueChannel {
    /// The channel that `target` names, if it is one.
    pub(super) fn of(target: &Link) -> Option<Self> {
        match target {
            Link::GroupChannel { group, channel } => Some(ValueChannel::Group {
                group: group.clone(),
                channel: channel.clone(),
            }),
            &Link::Channel { universe, channel } => Some(ValueChannel::Dmx { universe, channel }),
            _ => None,
        }
    }
}

/// The value of one channel as devices show it.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct ChannelValue {
    /// A `GroupChannel` or a `Channel` link.
    pub target: Link,
    /// The position of its faders in percent.
    pub level: f32,
    /// The output of the channel in percent while another source wins.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub output: Option<f32>,
}

impl Engine {
    /// Sets the value of the group channel or DMX channel `target`; it is not
    /// set by hand and mixes like any source.
    // @req FR-721, FR-371, FR-1036, FR-1037, FR-1040
    pub fn set_channel_value(
        &mut self,
        target: &Link,
        level: f32,
        now: Instant,
    ) -> Result<(), EngineError> {
        let level = level.clamp(0.0, 100.0);
        let key = match target {
            Link::GroupChannel { group, channel } => {
                self.send_group_channel(CHANNEL_VALUE, group, channel, Percent(level), now)?;
                ValueChannel::Group {
                    group: group.clone(),
                    channel: channel.clone(),
                }
            }
            &Link::Channel { universe, channel } => {
                let value = (level / 100.0 * 255.0).round() as u8;
                self.set_channel_from(CHANNEL_VALUE, universe, channel, value)?;
                ValueChannel::Dmx { universe, channel }
            }
            _ => {
                return Err(EngineError(
                    "a channel value needs a group channel or a DMX channel".into(),
                ));
            }
        };
        self.channel_values.insert(key, level);
        Ok(())
    }

    /// Every channel value, with the output of the channel where another
    /// source wins.
    // @req FR-722
    pub fn channel_values(&self, now: Instant) -> Vec<ChannelValue> {
        if self.channel_values.is_empty() {
            return Vec::new();
        }
        let frame = self.frame_at(now);
        self.channel_values
            .iter()
            .map(|(key, &level)| match key {
                ValueChannel::Group { group, channel } => ChannelValue {
                    target: Link::GroupChannel {
                        group: group.clone(),
                        channel: channel.clone(),
                    },
                    level,
                    output: self.overruled_group(group, channel, now),
                },
                &ValueChannel::Dmx { universe, channel } => {
                    let sent = frame.universe(universe)[usize::from(channel) - 1];
                    ChannelValue {
                        target: Link::Channel { universe, channel },
                        level,
                        output: self
                            .overruled_channel(universe, channel, now)
                            .then(|| (f32::from(sent) / 255.0 * 1000.0).round() / 10.0),
                    }
                }
            })
            .collect()
    }

    /// Whether another source than the channel value decides a DMX channel.
    fn overruled_channel(&self, universe: u16, channel: u16, now: Instant) -> bool {
        if self.overrides.contains_key(&(universe, channel)) {
            return true;
        }
        match self.fixture_channel(universe, channel) {
            Some((fixture, attribute)) => self.mixed(fixture, now).iter().any(|mix| {
                mix.attribute == attribute
                    && mix
                        .counting()
                        .is_some_and(|(name, _, hand)| hand || name != CHANNEL_VALUE)
            }),
            None => self
                .control_on_channel(universe, channel)
                .is_some_and(|(source, _)| source != CHANNEL_VALUE),
        }
    }

    /// The value of the first fixture channel of a group channel that another
    /// source wins, as a position of the group channel.
    fn overruled_group(&self, group: &str, channel: &str, now: Instant) -> Option<f32> {
        let owner = self.groups.iter().find(|g| g.name == group)?;
        let state = self
            .channels_of(owner)
            .into_iter()
            .find(|c| c.name == channel)?;
        state.routes.iter().find_map(|route| {
            let attribute = route.attribute?;
            let mixed = self.mixed(route.fixture, now);
            let mix = mixed.iter().find(|m| m.attribute == attribute)?;
            let (name, via, hand) = mix.counting()?;
            if !hand && name == CHANNEL_VALUE && via == Some((group, channel)) {
                return None;
            }
            let (level, _) = mix.level?;
            let level = if route.invert { 100.0 - level } else { level };
            let position = level * 100.0 / route.scale.max(1.0);
            Some((position.clamp(0.0, 100.0) * 10.0).round() / 10.0)
        })
    }

    pub(super) fn mixed(&self, fixture: FixtureId, now: Instant) -> Vec<super::ChannelMix<'_>> {
        let Some(fixture) = self.fixtures.iter().find(|f| f.id == fixture) else {
            return Vec::new();
        };
        let mut tables = self.prepare(MixMode::Frame, now);
        self.mix_fixture(fixture, &mut tables, MixMode::Frame, now)
    }

    /// Keeps the values of a renamed group with it.
    pub(super) fn rename_value_group(&mut self, from: &str, to: &str) {
        self.rekey(|key| {
            if let ValueChannel::Group { group, .. } = key
                && group == from
            {
                *group = to.to_string();
            }
        });
    }

    /// Keeps the value of a renamed group channel with it.
    pub(super) fn rename_value_channel(&mut self, group: &str, from: &str, to: &str) {
        self.rekey(|key| {
            if let ValueChannel::Group {
                group: g,
                channel: c,
            } = key
                && g == group
                && c == from
            {
                *c = to.to_string();
            }
        });
    }

    fn rekey(&mut self, change: impl Fn(&mut ValueChannel)) {
        self.channel_values = std::mem::take(&mut *self.channel_values)
            .into_iter()
            .map(|(mut key, level)| {
                change(&mut key);
                (key, level)
            })
            .collect::<BTreeMap<_, _>>()
            .into();
    }

    /// Forgets the values of a deleted group, or of one of its channels.
    pub(super) fn forget_value_group(&mut self, name: &str, channel: Option<&str>) {
        self.channel_values.retain(|key, _| {
            !matches!(key, ValueChannel::Group { group, channel: c }
                if group == name && channel.is_none_or(|x| x == c))
        });
    }
}
