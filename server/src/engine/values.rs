//! The values a Live page watches for its displays and fader stripes
//! (ADR-0120).
//!
//! A device sends `WatchValues` with a [`ValuesQuery`] that names everything
//! its shown page needs; each query replaces the one before, and `null` ends
//! the watch. It gets `Values` with a [`ValuesReport`] at once and then when
//! the report changed, at most 10 times per second. "Before" values are
//! those after the mix and before the masters (FR-330), "output" values
//! those sent. What the query names and the show does not have is left out.
//!
//! @req FR-904, FR-1468, NFR-090

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::{ChannelSource, Engine, FixtureId, Frame};
use crate::layouts::Indicator;

/// A DMX channel, universe from 1, channel 1 to 512.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WatchedChannel {
    pub universe: u16,
    pub channel: u16,
}

/// A group channel of a group.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WatchedGroupChannel {
    pub group: String,
    pub channel: String,
}

/// An output of an effect instance.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WatchedOutput {
    pub instance: String,
    pub output: String,
}

/// Everything the shown page of a device needs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ValuesQuery {
    #[serde(default)]
    #[ts(optional, as = "Option<Vec<FixtureId>>")]
    pub fixtures: Vec<FixtureId>,
    #[serde(default)]
    #[ts(optional, as = "Option<Vec<WatchedChannel>>")]
    pub channels: Vec<WatchedChannel>,
    #[serde(default)]
    #[ts(optional, as = "Option<Vec<WatchedGroupChannel>>")]
    pub group_channels: Vec<WatchedGroupChannel>,
    #[serde(default)]
    #[ts(optional, as = "Option<Vec<WatchedOutput>>")]
    pub outputs: Vec<WatchedOutput>,
    /// Whether the report names the winning source of each channel of the
    /// fixtures and of each channel (FR-338).
    #[serde(default)]
    #[ts(optional, as = "Option<bool>")]
    pub sources: bool,
}

/// The values of one fixture, one per channel from its start address.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct FixtureValues {
    pub fixture: FixtureId,
    pub before: Vec<u8>,
    pub output: Vec<u8>,
    /// The winning sources of its channels, by DMX address; empty unless the
    /// query asks for sources.
    pub sources: Vec<ChannelSource>,
}

/// The value of one DMX channel.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct ChannelLevel {
    pub universe: u16,
    pub channel: u16,
    pub before: u8,
    pub output: u8,
    /// `null` unless the query asks for sources and one drives the channel.
    pub source: Option<ChannelSource>,
}

/// The highest values among the fixture channels a group channel reaches
/// (Q-524).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct GroupChannelLevel {
    pub group: String,
    pub channel: String,
    pub before: u8,
    pub output: u8,
}

/// The level an output of an effect instance publishes, in percent: the
/// highest over the fixtures of its group, 0 while the instance does not
/// run. Masters do not act on it (FR-901).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct OutputLevel {
    pub instance: String,
    pub output: String,
    pub level: f32,
}

/// The answer to a [`ValuesQuery`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct ValuesReport {
    pub fixtures: Vec<FixtureValues>,
    pub channels: Vec<ChannelLevel>,
    pub group_channels: Vec<GroupChannelLevel>,
    pub outputs: Vec<OutputLevel>,
}

impl Engine {
    /// The values `query` asks for at `now`.
    // @req FR-900, FR-904, FR-1468
    pub fn values(&self, query: &ValuesQuery, now: Instant) -> ValuesReport {
        let mixed = self.mixed_frame(now);
        let before = mixed.frame.clone();
        let output = self.frame_on(mixed, now);
        let by_id: HashMap<FixtureId, &super::Fixture> =
            self.fixtures.iter().map(|f| (f.id, f)).collect();
        let sources = self.watched_sources(query, &by_id, now);
        let of = |frame: &Frame, universe: u16, address: u16| {
            frame.universe(universe)[usize::from(address) - 1]
        };

        let fixtures = query
            .fixtures
            .iter()
            .filter_map(|id| by_id.get(id))
            .map(|f| {
                let addresses = f.address..f.address + f.channels.len() as u16;
                let values = |frame: &Frame| {
                    let data = frame.universe(f.universe);
                    addresses
                        .clone()
                        .map(|a| data[usize::from(a) - 1])
                        .collect()
                };
                FixtureValues {
                    fixture: f.id,
                    before: values(&before),
                    output: values(&output),
                    sources: sources.get(&f.universe).map_or_else(Vec::new, |found| {
                        found
                            .range(addresses.clone())
                            .map(|(_, s)| s.clone())
                            .collect()
                    }),
                }
            })
            .collect();
        let channels = query
            .channels
            .iter()
            .filter(|c| c.universe >= 1 && (1..=512).contains(&c.channel))
            .map(|c| ChannelLevel {
                universe: c.universe,
                channel: c.channel,
                before: of(&before, c.universe, c.channel),
                output: of(&output, c.universe, c.channel),
                source: sources
                    .get(&c.universe)
                    .and_then(|found| found.get(&c.channel))
                    .cloned(),
            })
            .collect();

        let routing = self.routing();
        let group_channels = query
            .group_channels
            .iter()
            .filter_map(|wanted| {
                let list = routing.get(wanted.group.as_str())?;
                let channel = list.iter().find(|c| c.name == wanted.channel)?;
                let mut level = GroupChannelLevel {
                    group: wanted.group.clone(),
                    channel: wanted.channel.clone(),
                    before: 0,
                    output: 0,
                };
                let (mut reached, mut virtual_only) = (false, false);
                for route in &channel.routes {
                    let Some(f) = by_id.get(&route.fixture) else {
                        continue;
                    };
                    let offset = f.channels.iter().position(|&a| Some(a) == route.attribute);
                    let Some(offset) = offset else {
                        virtual_only |= route.attribute.is_some_and(|a| f.has(a));
                        continue;
                    };
                    reached = true;
                    let address = f.address + offset as u16;
                    level.before = level.before.max(of(&before, f.universe, address));
                    level.output = level.output.max(of(&output, f.universe, address));
                }
                // A virtual Intensity has no DMX value to show (ADR-0186).
                (reached || !virtual_only).then_some(level)
            })
            .collect();

        let outputs = query
            .outputs
            .iter()
            .filter_map(|wanted| {
                Some(OutputLevel {
                    instance: wanted.instance.clone(),
                    output: wanted.output.clone(),
                    level: self.output_level(&wanted.instance, &wanted.output)?,
                })
            })
            .collect();

        ValuesReport {
            fixtures,
            channels,
            group_channels,
            outputs,
        }
    }

    /// The winning sources by universe and address, where the query asks.
    fn watched_sources(
        &self,
        query: &ValuesQuery,
        by_id: &HashMap<FixtureId, &super::Fixture>,
        now: Instant,
    ) -> BTreeMap<u16, BTreeMap<u16, ChannelSource>> {
        if !query.sources {
            return BTreeMap::new();
        }
        let universes: BTreeSet<u16> = query
            .fixtures
            .iter()
            .filter_map(|id| by_id.get(id).map(|f| f.universe))
            .chain(query.channels.iter().map(|c| c.universe))
            .collect();
        universes
            .into_iter()
            .map(|universe| {
                let found = self.channels(universe, now).sources;
                (
                    universe,
                    found.into_iter().map(|s| (s.address, s)).collect(),
                )
            })
            .collect()
    }

    /// Returns the indicator of every fader whose source no longer exists to
    /// Automatic.
    // @req FR-904
    pub(super) fn drop_dead_indicators(&mut self) {
        // The layouts count as changed only if one goes.
        let dead = |i: &Indicator| !self.indicator_exists(i);
        if !self
            .all_controls()
            .any(|c| c.indicator.as_ref().is_some_and(dead))
        {
            return;
        }
        let mut layouts = std::mem::take(&mut self.layouts);
        for control in layouts
            .iter_mut()
            .flat_map(|l| &mut l.pages)
            .flat_map(|p| &mut p.controls)
        {
            if control
                .indicator
                .as_ref()
                .is_some_and(|i| !self.indicator_exists(i))
            {
                control.indicator = None;
            }
        }
        self.layouts = layouts;
    }

    fn indicator_exists(&self, indicator: &Indicator) -> bool {
        let group_channel = |group: &str, channel: &str| {
            self.group_channels(group)
                .is_ok_and(|list| list.iter().any(|c| c.name == channel))
        };
        match indicator {
            Indicator::Off | Indicator::FirstFixture => true,
            // The group channel Colour needs red, green and blue (FR-725).
            Indicator::GroupColour { group } => ["Red", "Green", "Blue"]
                .iter()
                .all(|c| group_channel(group, c)),
            Indicator::Fixture { fixture } => self.fixtures.iter().any(|f| f.id == *fixture),
            Indicator::Channel { universe, channel } => {
                self.fixture_channel(*universe, *channel).is_some()
            }
            Indicator::GroupChannel { group, channel } => group_channel(group, channel),
            Indicator::Output { instance, output } => {
                let effects = self.effects();
                effects.instances.iter().any(|i| {
                    &i.name == instance
                        && effects.definitions.iter().any(|d| {
                            d.name == i.definition && d.outputs.iter().any(|o| &o.name == output)
                        })
                })
            }
        }
    }
}
