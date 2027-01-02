//! Group channels, the sources of each fixture channel and the mix of them
//! by the rule of the channel (ADR-0060, ADR-0124), with the report that the
//! Signal flow view shows.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::light_fades::{Key, Layer, Row as MovedRow, mix_after};
use super::rows::{ChannelSettings, Connected, default_order};
use super::source_mute::Muted;
use super::{
    Attribute, ChannelRule, ChannelType, Engine, EngineError, Fixture, FixtureId, Group, Percent,
    RowKey, RowKind, is_additive, is_default,
};
use crate::shared::KeyMap;

/// Name of the source of changes that no control names: the property panel
/// for several fixtures, palettes and older clients (Q-280).
pub const PROGRAMMER: &str = "Programmer";

/// The response curve of a processing step (FR-363, Q-251).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum ResponseCurve {
    #[default]
    Linear,
    SCurve,
    Square,
    Root,
}

/// Limit, curve and smoothing of a group channel, applied in this order
/// (FR-362 to FR-365, FR-543).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Processing {
    /// Highest value passed on, in percent; 100 is no limit.
    pub limit: f32,
    pub curve: ResponseCurve,
    /// How far the curve reshapes the value, in percent.
    pub strength: f32,
    /// Glide time to a new value in milliseconds; 0 is off.
    pub smooth_ms: u32,
}

impl Default for Processing {
    fn default() -> Self {
        Processing {
            limit: 100.0,
            curve: ResponseCurve::Linear,
            strength: 100.0,
            smooth_ms: 0,
        }
    }
}

impl Processing {
    /// `level` after the limit and the curve, in percent.
    // @req FR-362, FR-363, FR-365
    pub fn shape(&self, level: f32) -> f32 {
        let limited = level.min(self.limit).clamp(0.0, 100.0);
        if self.curve == ResponseCurve::Linear || self.strength <= 0.0 {
            return limited;
        }
        let x = limited / 100.0;
        let f = match self.curve {
            ResponseCurve::Linear => x,
            ResponseCurve::SCurve => 3.0 * x * x - 2.0 * x * x * x,
            ResponseCurve::Square => x * x,
            ResponseCurve::Root => x.sqrt(),
        };
        let s = self.strength.clamp(0.0, 100.0) / 100.0;
        ((1.0 - s) * x + s * f) * 100.0
    }

    /// The level that `shape` turns into `output`, or into the nearest value
    /// it can give.
    // @req FR-1594, FR-362, FR-363
    pub(super) fn unshape(&self, output: f32) -> f32 {
        let (mut low, mut high) = (0.0, self.limit.clamp(0.0, 100.0));
        if self.shape(high) <= output {
            return high;
        }
        // Every curve rises, so halving finds the level.
        for _ in 0..24 {
            let middle = (low + high) / 2.0;
            if self.shape(middle) < output {
                low = middle;
            } else {
                high = middle;
            }
        }
        high
    }

    fn check(&self) -> Result<(), EngineError> {
        let percent = |v: f32| (0.0..=100.0).contains(&v);
        if !percent(self.limit) || !percent(self.strength) {
            return Err(EngineError(
                "limit and strength must be between 0 and 100 %".into(),
            ));
        }
        if self.smooth_ms > 60_000 {
            return Err(EngineError("smoothing must be at most 60 s".into()));
        }
        Ok(())
    }
}

/// Where a group channel passes its value on one fixture (FR-357 to FR-359).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ChannelRoute {
    pub fixture: FixtureId,
    /// The channel of the fixture it drives; `None` is not routed.
    pub attribute: Option<Attribute>,
    /// Scale in percent.
    pub scale: f32,
    pub invert: bool,
}

impl ChannelRoute {
    /// `level` as this route passes it to the fixture channel.
    // @req FR-358, FR-359
    pub(super) fn pass(&self, level: f32) -> f32 {
        let scaled = level * self.scale.clamp(0.0, 100.0) / 100.0;
        if self.invert { 100.0 - scaled } else { scaled }
    }

    /// The level that `pass` turns into `level`, or the nearest one; `None`
    /// where the route passes nothing on.
    // @req FR-1594, FR-358, FR-359
    pub(super) fn unpass(&self, level: f32) -> Option<f32> {
        let scale = self.scale.clamp(0.0, 100.0);
        let scaled = if self.invert { 100.0 - level } else { level };
        (scale > 0.0).then(|| (scaled * 100.0 / scale).clamp(0.0, 100.0))
    }
}

/// A stored group channel: an own channel, an added one, or an automatic one
/// whose routing or processing was changed (ADR-0060).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GroupChannel {
    pub name: String,
    /// The attribute of an automatic or added channel; none for an own one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub attribute: Option<Attribute>,
    /// Whether the operator added it for an attribute of some fixtures.
    #[serde(default, skip_serializing_if = "is_default")]
    #[ts(optional, as = "Option<bool>")]
    pub added: bool,
    /// The routing per fixture, if changed; fixtures not listed keep the
    /// automatic route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub routes: Option<Vec<ChannelRoute>>,
    #[serde(default, skip_serializing_if = "is_default")]
    #[ts(optional, as = "Option<Processing>")]
    pub processing: Processing,
}

/// The kind of a group channel (FR-356).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum GroupChannelKind {
    Automatic,
    Added,
    Own,
}

/// A group channel as devices show it, with a route for every fixture of
/// the group.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct GroupChannelState {
    /// The name that links, routes and stored settings use; for a raw
    /// channel it stays "Raw(n)" (FR-714).
    pub name: String,
    /// The name shown where it differs from `name`: that of a raw channel
    /// in the fixture definition (FR-714).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub label: Option<String>,
    pub kind: GroupChannelKind,
    /// Whether the routing differs from the automatic one.
    pub changed: bool,
    pub attribute: Option<Attribute>,
    pub routes: Vec<ChannelRoute>,
    pub processing: Processing,
}

/// An attribute that only some fixtures of a group have (FR-352).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct OfferedAttribute {
    pub attribute: Attribute,
    /// The name it gets as a group channel where it differs from the
    /// attribute: that of a raw channel in the fixture definition (FR-714).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub label: Option<String>,
    pub fixtures: usize,
    pub of: usize,
}

/// The group channels of one group, as devices show them.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct GroupChannels {
    pub group: String,
    pub channels: Vec<GroupChannelState>,
    pub offered: Vec<OfferedAttribute>,
}

/// A group or a fixture that is muted or soloed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind")]
#[ts(export)]
pub enum MuteTarget {
    Group { name: String },
    Fixture { id: FixtureId },
}

/// The groups and fixtures that are muted or soloed (FR-366, FR-1609).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MuteSolo {
    pub muted: Vec<MuteTarget>,
    pub soloed: Vec<MuteTarget>,
}

/// A fixture channel set by hand (FR-371).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct HandSet {
    pub fixture: FixtureId,
    pub attribute: Attribute,
}

/// A group fader that sends, with its level (FR-1584).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct GroupHandSet {
    pub group: String,
    pub channel: String,
    pub level: f32,
}

/// The rule that decided the value of a fixture channel (FR-375).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub enum MixRule {
    ByHand,
    Highest,
    Latest,
    OneSource,
    Nothing,
    Top,
    Lowest,
    Add,
    Average,
}

/// What one row of a channel does in the mix (FR-1023).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub enum RowState {
    /// Its value is the output of the mix.
    Counts,
    /// A higher row sends (Top of list wins).
    Below,
    /// Another row changed later (Last changed wins).
    Older,
    /// Another row has a higher level (Highest wins).
    Lower,
    /// Another row has a lower level (Lowest wins).
    Higher,
    /// Its level is part of the sum (Add up).
    Adds,
    /// Its level is part of the average (Average).
    InAverage,
    /// Connected, but it gives no value now (FR-839).
    NotSending,
    /// Its source is muted (FR-1284).
    Muted,
    /// Set by hand overrules it (FR-371).
    ByHandWins,
}

/// What kind of source gives a value (FR-374).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub enum SourceKind {
    ByHand,
    Scene,
    Control,
    /// The fader of a group channel (FR-1584).
    GroupFader,
    /// An output of a running effect instance (FR-815).
    Effect,
    /// Changes that no control names (Q-280).
    Programmer,
}

/// One source of a fixture channel in the report.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct FlowSource {
    pub kind: SourceKind,
    pub name: String,
    /// The group and group channel it comes through, if any.
    pub group: Option<String>,
    pub channel: Option<String>,
    /// The value sent, in percent.
    pub sent: f32,
    /// The value after processing and route, in percent.
    pub level: f32,
    /// Whether this value counts; the others are overruled.
    pub counts: bool,
    /// The row of the order, by which it is moved; none for set by hand and
    /// for an effect instance that acts after the mix.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub key: Option<RowKey>,
    #[ts(optional, as = "Option<RowState>")]
    pub state: RowState,
    /// The number of its last change, a later change has a higher one; none
    /// while it sends nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional, type = "number")]
    pub changed: Option<u64>,
    /// Whether it acts on the output of the mix, as an effect instance that
    /// reads the value before it does (FR-816).
    #[ts(optional, as = "Option<bool>")]
    pub after_mix: bool,
}

/// The processing of the group channel that the counting value passes.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct FlowProcessing {
    pub group: String,
    pub channel: String,
    pub processing: Processing,
}

/// A master that changes the output of a channel (FR-1585).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(tag = "kind")]
#[ts(export)]
pub enum FlowMaster {
    /// An input connected to this fixture channel (FR-1601, FR-1602).
    Input {
        input: super::MasterInput,
        name: String,
        percent: f32,
        target: super::MasterTarget,
        off: Option<super::masters::MasterOff>,
    },
    Muted,
    NotSoloed,
    Solo,
    GrandMaster {
        percent: f32,
    },
    /// The virtual Intensity of the fixture, after its own masters, on each
    /// colour it scales (FR-1608).
    Intensity {
        percent: f32,
    },
    Blackout,
    Flash,
    Locate,
    Frozen,
}

/// The report of one fixture channel (FR-374 to FR-377).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct FlowChannel {
    pub attribute: Attribute,
    /// What decided the value (FR-375).
    pub rule: MixRule,
    /// The mix rule of the channel.
    #[ts(optional, as = "Option<ChannelRule>")]
    pub mix_rule: ChannelRule,
    /// Whether `mix_rule` is the default of the type of the channel.
    #[ts(optional, as = "Option<bool>")]
    pub default_rule: bool,
    #[ts(optional, as = "Option<ChannelType>")]
    pub channel_type: ChannelType,
    /// Set by hand first, then the rows in priority order, then what acts
    /// after the mix (FR-1023).
    pub sources: Vec<FlowSource>,
    pub processing: Option<FlowProcessing>,
    pub masters: Vec<FlowMaster>,
    /// The mixed value in percent, before the masters.
    pub level: Option<f32>,
    /// What a virtual Intensity leaves of the colours after its masters, in
    /// percent; absent on every channel with an address (FR-1608).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub virtual_output: Option<f32>,
    pub universe: u16,
    /// The DMX addresses, coarse first; empty for a virtual Intensity.
    pub addresses: Vec<u16>,
    /// The values sent on these addresses.
    pub dmx: Vec<u8>,
}

/// The report of one fixture.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct FixtureFlow {
    pub fixture: FixtureId,
    pub name: String,
    pub channels: Vec<FlowChannel>,
}

/// What a device watches in the Signal flow view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum FlowQuery {
    /// These fixtures, with every channel (FR-374).
    Fixtures { fixtures: Vec<FixtureId> },
    /// The fixture channels a control reaches (FR-378).
    Source { name: String },
}

/// The answer to a [`FlowQuery`].
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct FlowReport {
    pub query: FlowQuery,
    pub fixtures: Vec<FixtureFlow>,
}

/// The live values of one universe for the Channels view (ADR-0072).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct ChannelsReport {
    pub universe: u16,
    /// The 512 values before the masters (FR-330).
    pub before: Vec<u8>,
    /// The 512 values sent, after the masters.
    pub output: Vec<u8>,
    /// The source that gives each used channel its value (FR-338).
    pub sources: Vec<ChannelSource>,
    /// The virtual Intensity of each fixture of the universe that has one
    /// (FR-1608).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<VirtualIntensity>>")]
    pub virtual_intensity: Vec<VirtualIntensity>,
    /// Where the fixtures of each group channel are, in every universe
    /// (FR-1405); a group channel that nothing reaches is left out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<GroupLevel>>")]
    pub group_levels: Vec<GroupLevel>,
}

/// The virtual Intensity of one fixture, in percent (FR-1608).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct VirtualIntensity {
    pub fixture: FixtureId,
    /// Before the masters; 100 while nothing sends to it.
    pub before: f32,
    /// After its masters, the grand master, mute and solo.
    pub output: f32,
    /// The source that gives the value; absent while nothing sends to it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub source: Option<VirtualSource>,
}

/// The source of a virtual Intensity: a [`ChannelSource`] without an address.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct VirtualSource {
    pub kind: SourceKind,
    pub name: String,
    /// The group whose group fader gives the value (FR-1584).
    pub group: Option<String>,
    /// The group channel of that group fader.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub channel: Option<String>,
}

/// The lowest and highest level the fixture channels of a group channel send,
/// after the mix and before the masters, in percent of the group channel
/// (FR-1405).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct GroupLevel {
    pub group: String,
    pub channel: String,
    pub low: f32,
    pub high: f32,
}

/// The source that gives one DMX channel its value (FR-338).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct ChannelSource {
    /// The DMX address, 1 to 512.
    pub address: u16,
    pub kind: SourceKind,
    pub name: String,
    /// The group whose group fader gives the value (FR-1584).
    pub group: Option<String>,
    /// The group channel of that group fader.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub channel: Option<String>,
}

/// A value sent to a group channel, by its group fader or by a control, with
/// its glide (FR-364, FR-1584).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct GroupSend {
    /// The control that sends it; empty for the group fader.
    pub(super) source: String,
    /// Sent by the fader of the group channel itself (FR-1584).
    pub(super) fader: bool,
    pub(super) group: String,
    pub(super) channel: String,
    pub(super) level: f32,
    pub(super) order: u64,
    /// The output when the value changed, after processing.
    pub(super) from: f32,
    pub(super) start: Instant,
    /// A recalled scene fades this send in place, without a frame lookup.
    pub(super) fade: Option<super::scenes::GroupFade>,
    /// The order of the look values recalled with this group fader: they
    /// count as changed after it (FR-1594).
    pub(super) look: Option<u64>,
}

/// Which values the mix uses: those of the frame at a time, the values set,
/// without fades and glides, or those without the group faders, which own no
/// channel of a look (FR-1594).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Frame,
    Programmed,
    Look,
}

/// A group channel that a value passes.
#[derive(Clone, Copy, Debug)]
pub(super) struct Via<'a> {
    group: &'a str,
    channel: &'a str,
    processing: Processing,
}

/// One source's value for one fixture channel.
#[derive(Clone, Debug)]
pub(super) struct Contribution<'a> {
    kind: SourceKind,
    name: &'a str,
    via: Option<Via<'a>>,
    sent: f32,
    level: f32,
    order: u64,
    /// Below 1 while an effect instance fades in or out (FR-818).
    weight: f32,
    /// Put there by an effect instance after the mix (FR-816).
    after: bool,
    /// Its source is muted: it stays out of the mix (FR-1590).
    muted: bool,
}

/// The kind, name and group channel that name a row.
type Row<'a> = (RowKind, &'a str, Option<(&'a str, &'a str)>);

impl<'a> Contribution<'a> {
    /// The row of the order; none for a value set by hand.
    fn row(&self) -> Option<Row<'a>> {
        let kind = match self.kind {
            SourceKind::ByHand => return None,
            SourceKind::Scene | SourceKind::Programmer => RowKind::Scenes,
            SourceKind::Control => RowKind::Control,
            SourceKind::GroupFader => RowKind::GroupFader,
            SourceKind::Effect => RowKind::Effect,
        };
        let name = if kind == RowKind::Scenes {
            ""
        } else {
            self.name
        };
        Some((kind, name, self.via.map(|v| (v.group, v.channel))))
    }

    fn is_row(&self, row: &MovedRow) -> bool {
        match (self.row(), row) {
            (None, None) => true,
            (Some((kind, name, via)), Some(row)) => row.is(kind, name, via),
            _ => false,
        }
    }
}

/// What one source sent to a channel, kept for a fade between two mixes.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Kept {
    pub(super) row: MovedRow,
    kind: SourceKind,
    name: String,
    processing: Processing,
    sent: f32,
    level: f32,
    pub(super) order: u64,
}

impl Kept {
    fn of(source: &Contribution<'_>) -> Self {
        Kept {
            row: source.row().map(|(k, name, via)| RowKey::new(k, name, via)),
            kind: source.kind,
            name: source.name.to_string(),
            processing: source.via.map(|v| v.processing).unwrap_or_default(),
            sent: source.sent,
            level: source.level,
            order: source.order,
        }
    }

    fn contribution(&self, muted: bool) -> Contribution<'_> {
        let via = self.row.as_ref().and_then(RowKey::via);
        Contribution {
            kind: self.kind,
            name: &self.name,
            via: via.map(|(group, channel)| Via {
                group,
                channel,
                processing: self.processing,
            }),
            sent: self.sent,
            level: self.level,
            order: self.order,
            weight: 1.0,
            after: false,
            muted,
        }
    }

    /// Keeps the row and the name of a renamed source.
    pub(super) fn rename(&mut self, change: impl FnOnce(&mut RowKey)) {
        if let Some(row) = &mut self.row {
            change(row);
            if row.kind != RowKind::Scenes {
                self.name.clone_from(&row.name);
            }
        }
    }
}

/// The name of a counting source, the group channel it comes through and
/// whether it was set by hand.
pub(super) type Counting<'a> = (&'a str, Option<(&'a str, &'a str)>, bool);

/// Every contribution of one fixture channel and the result of the mix.
#[derive(Clone, Debug)]
pub(super) struct ChannelMix<'a> {
    pub(super) attribute: Attribute,
    sources: Vec<Contribution<'a>>,
    /// The contributions of muted sources, for the report only.
    muted: Vec<Contribution<'a>>,
    winner: Option<usize>,
    /// The winner of the mix, which an effect after it does not change.
    mixed: Option<usize>,
    rule: MixRule,
    /// The mix rule of the channel.
    chosen: ChannelRule,
    /// The order of the channel, if the show has one.
    settings: Option<&'a ChannelSettings>,
    /// The mixed value and the order of its last change.
    pub(super) level: Option<(f32, u64)>,
    by_hand: bool,
    /// The value of the channel where nothing drives it, which a fading
    /// instance blends from.
    rest: f32,
}

impl<'a> ChannelMix<'a> {
    fn new(
        attribute: Attribute,
        chosen: ChannelRule,
        settings: Option<&'a ChannelSettings>,
    ) -> Self {
        ChannelMix {
            attribute,
            sources: Vec::new(),
            muted: Vec::new(),
            winner: None,
            mixed: None,
            rule: MixRule::Nothing,
            chosen,
            settings,
            level: None,
            by_hand: false,
            rest: 0.0,
        }
    }

    /// The name of the source that counts, the group channel it comes
    /// through and whether it was set by hand.
    pub(super) fn counting(&self) -> Option<Counting<'_>> {
        let source = &self.sources[self.winner?];
        let via = source.via.map(|v| (v.group, v.channel));
        let hand = source.kind == SourceKind::ByHand;
        Some((source.name, via, hand))
    }

    /// The source that counts, for the report of a virtual Intensity.
    // @req FR-1608
    fn winning(&self) -> Option<VirtualSource> {
        let winner = &self.sources[self.winner?];
        let via = winner.via.filter(|_| winner.kind == SourceKind::GroupFader);
        Some(VirtualSource {
            kind: winner.kind,
            name: winner.name.to_string(),
            group: via.map(|v| v.group.to_string()),
            channel: via.map(|v| v.channel.to_string()),
        })
    }

    /// Whether the rule combines all sources instead of picking one.
    fn combines(&self) -> bool {
        matches!(self.chosen, ChannelRule::Add | ChannelRule::Average)
    }

    /// The place of a row in the order; rows it does not hold come last.
    fn place(&self, (kind, name, via): Row<'_>) -> usize {
        self.settings
            .and_then(|s| s.order.iter().position(|r| r.is(kind, name, via)))
            .unwrap_or(usize::MAX)
    }

    /// `Less` where the row `a` stands above the row `b`.
    fn by_order(&self, a: Row<'_>, b: Row<'_>) -> Ordering {
        self.place(a)
            .cmp(&self.place(b))
            .then_with(|| default_order(a, b))
    }

    /// `Greater` where the contribution `a` wins over `b`; between equal
    /// ones the higher row does (FR-1035).
    // @req FR-1035, FR-1040
    fn beats(&self, a: &Contribution<'a>, b: &Contribution<'a>) -> Ordering {
        let higher_row = || match (a.row(), b.row()) {
            (Some(a), Some(b)) => self.by_order(b, a),
            _ => Ordering::Equal,
        };
        match self.chosen {
            ChannelRule::Latest => a.order.cmp(&b.order).then_with(higher_row),
            ChannelRule::Highest => a.level.total_cmp(&b.level).then_with(higher_row),
            ChannelRule::Lowest => b.level.total_cmp(&a.level).then_with(higher_row),
            ChannelRule::Top | ChannelRule::Add | ChannelRule::Average => higher_row(),
        }
    }

    /// The contribution that wins among those `keep` accepts.
    fn strongest(&self, keep: impl Fn(&Contribution<'a>) -> bool) -> Option<usize> {
        self.sources
            .iter()
            .enumerate()
            .filter(|(_, c)| keep(c))
            .max_by(|(_, a), (_, b)| self.beats(a, b))
            .map(|(i, _)| i)
    }

    /// Leaves one contribution per row, where two outputs of a source give a
    /// value to the channel.
    // @req FR-1033
    fn one_per_row(&mut self) {
        let mut i = 0;
        while i < self.sources.len() {
            let mut j = i + 1;
            while j < self.sources.len() {
                let (a, b) = (&self.sources[i], &self.sources[j]);
                if a.row().is_none() || a.row() != b.row() {
                    j += 1;
                    continue;
                }
                let later = if self.combines() {
                    b.level.total_cmp(&a.level)
                } else {
                    self.beats(b, a)
                };
                if later != Ordering::Less {
                    self.sources.swap(i, j);
                }
                self.sources.remove(j);
            }
            i += 1;
        }
    }

    /// Applies the mix of the channel: set by hand wins, else the rule of the
    /// channel.
    // @req FR-339, FR-371, FR-1035, FR-1036, FR-1041, FR-1584
    fn decide(&mut self) {
        // @req FR-1590
        if self.sources.iter().any(|c| c.muted) {
            let (muted, sources) = std::mem::take(&mut self.sources)
                .into_iter()
                .partition(|c| c.muted);
            self.muted = muted;
            self.sources = sources;
        }
        if self.sources.len() > 1 {
            self.one_per_row();
        }
        let by_hand = self
            .sources
            .iter()
            .position(|c| c.kind == SourceKind::ByHand);
        if let Some(hand) = by_hand {
            self.by_hand = true;
            self.winner = Some(hand);
            self.level = Some((self.sources[hand].level, self.sources[hand].order));
        } else if self.combines() {
            self.combine();
        } else {
            self.pick();
        }
        self.mixed = self.winner;
        self.name_rule();
    }

    /// The mix while sources start or end: the light moves from the mix
    /// before each of the `layers` to the one after it, each mixed by the rule
    /// of the channel (see [`super::light_fades`]).
    // @req FR-1634
    fn blend(&mut self, layers: &'a [Layer], muted: &Muted<'_>, mode: Mode, now: Instant) {
        let by_hand = |c: &Contribution<'_>| c.kind == SourceKind::ByHand && !c.muted;
        // A timed fade is no value that was set.
        let over = mode != Mode::Frame && layers.last().is_some_and(Layer::is_timed);
        if over || self.attribute.is_stepped() || self.sources.iter().any(by_hand) {
            self.decide();
            return;
        }
        let present = std::mem::take(&mut self.sources);
        let ways: Vec<f32> = layers.iter().map(|l| l.way(now)).collect();
        let first = ways.iter().rposition(|&w| w >= 1.0).map_or(0, |i| i + 1);
        let mut light = None;
        let mut shown: Option<Self> = None;
        for done in first..=layers.len() {
            let way = if done == first { 1.0 } else { ways[done - 1] };
            if way <= 0.0 && done < layers.len() {
                continue;
            }
            let mut mix = ChannelMix::new(self.attribute, self.chosen, self.settings);
            mix.rest = self.rest;
            let (rows, sent) = mix_after(layers, done);
            let stays = |c: &&Contribution<'a>| !rows.iter().any(|row| c.is_row(row));
            mix.sources.extend(present.iter().filter(stays).cloned());
            for kept in sent {
                if kept.kind == SourceKind::GroupFader && mode == Mode::Look {
                    continue;
                }
                let via = kept.row.as_ref().and_then(RowKey::via);
                let mute = match via {
                    Some((group, channel)) => muted.send(&kept.name, group, channel),
                    None => muted.control(&kept.name) && kept.kind == SourceKind::Control,
                };
                let mute = mute || present.iter().any(|c| c.muted && c.is_row(&kept.row));
                mix.sources.push(kept.contribution(mute));
            }
            mix.decide();
            let value = mix.value();
            light = Some(light.map_or(value, |l: f32| l + way * (value - l)));
            // Without a source after the fade the last ones are shown.
            if shown.is_none() || !mix.sources.is_empty() {
                shown = Some(mix);
            }
        }
        if let (Some(mut mix), Some(light)) = (shown, light) {
            mix.level = mix.level.map(|(_, order)| (light, order));
            *self = mix;
        }
    }

    /// Add up and Average, each source with the share of its fade; while the
    /// shares do not make up one whole source, the channel's own value fills
    /// the rest.
    // @req FR-1036, FR-1041
    fn combine(&mut self) {
        self.winner = self.strongest(|_| true);
        let (mut shares, mut sum, mut order) = (0.0, 0.0, 0);
        for source in &self.sources {
            let share = source.weight.clamp(0.0, 1.0);
            shares += share;
            sum += share * source.level;
            order = order.max(source.order);
        }
        sum += self.rest * (1.0 - shares).max(0.0);
        let level = if self.chosen == ChannelRule::Add {
            sum.min(100.0)
        } else {
            sum / shares.max(1.0)
        };
        self.level = self.winner.map(|_| (level, order));
    }

    /// The rules that pick one source. Where it fades in or out, the fading
    /// sources that win over the best full one blend from that one's value,
    /// the strongest last.
    // @req FR-818, FR-1035, FR-1041, FR-1123
    fn pick(&mut self) {
        self.winner = self.strongest(|_| true);
        let Some(winner) = self.winner.map(|w| &self.sources[w]) else {
            self.level = None;
            return;
        };
        if winner.weight >= 1.0 {
            self.level = Some((winner.level, winner.order));
            return;
        }
        let under = self
            .strongest(|c| c.weight >= 1.0)
            .map(|i| &self.sources[i]);
        let mut level = under.map_or(self.rest, |c| c.level);
        let mut fading: Vec<&Contribution<'a>> = self
            .sources
            .iter()
            .filter(|c| c.weight < 1.0)
            .filter(|c| under.is_none_or(|u| self.beats(c, u) == Ordering::Greater))
            .collect();
        fading.sort_by(|a, b| self.beats(a, b));
        for source in fading {
            level += source.weight * (source.level - level);
        }
        self.level = Some((level, winner.order));
    }

    /// Keeps what a muted instance would have put after the mix, for the
    /// report.
    // @req FR-1590, FR-1284
    pub(super) fn hold_muted(&mut self, name: &'a str, order: u64, result: f32) {
        self.muted.push(Contribution {
            kind: SourceKind::Effect,
            name,
            via: None,
            sent: result,
            level: result,
            order,
            weight: 1.0,
            after: true,
            muted: true,
        });
    }

    fn name_rule(&mut self) {
        self.rule = if self.by_hand {
            MixRule::ByHand
        } else {
            match (self.sources.len(), self.chosen) {
                (0, _) => MixRule::Nothing,
                (1, _) => MixRule::OneSource,
                (_, ChannelRule::Top) => MixRule::Top,
                (_, ChannelRule::Latest) => MixRule::Latest,
                (_, ChannelRule::Highest) => MixRule::Highest,
                (_, ChannelRule::Lowest) => MixRule::Lowest,
                (_, ChannelRule::Add) => MixRule::Add,
                (_, ChannelRule::Average) => MixRule::Average,
            }
        };
    }

    /// What the contribution `i` does in the mix.
    // @req FR-1023
    fn state_of(&self, i: usize) -> RowState {
        if self.sources[i].after {
            RowState::Counts
        } else if self.by_hand {
            if self.mixed == Some(i) {
                RowState::Counts
            } else {
                RowState::ByHandWins
            }
        } else {
            match self.chosen {
                ChannelRule::Add => RowState::Adds,
                ChannelRule::Average => RowState::InAverage,
                _ if self.mixed == Some(i) => RowState::Counts,
                ChannelRule::Top => RowState::Below,
                ChannelRule::Latest => RowState::Older,
                ChannelRule::Highest => RowState::Lower,
                ChannelRule::Lowest => RowState::Higher,
            }
        }
    }

    /// The mixed value, or that of the channel where nothing drives it.
    pub(super) fn value(&self) -> f32 {
        self.level.map_or(self.rest, |l| l.0)
    }

    /// Puts the result of an effect instance that read the mixed value in
    /// its place, over its share while it fades; a channel set by hand
    /// keeps its value (FR-371).
    // @req FR-816
    pub(super) fn replace(&mut self, name: &'a str, order: u64, result: f32, weight: f32) {
        if self.by_hand {
            return;
        }
        let under = self.value();
        let level = (under + weight * (result - under)).clamp(0.0, 100.0);
        let order = self.level.map_or(order, |l| l.1.max(order));
        self.sources.push(Contribution {
            kind: SourceKind::Effect,
            name,
            via: None,
            sent: result,
            level,
            order,
            weight: 1.0,
            after: true,
            muted: false,
        });
        self.winner = Some(self.sources.len() - 1);
        self.level = Some((level, order));
        self.name_rule();
    }
}

/// Group channels of every group, as the routing of one frame uses them.
pub(super) type Routing = HashMap<String, Vec<GroupChannelState>>;

/// The routing as it was built last, with the generations of the groups,
/// fixtures and channel details it was built from (ADR-0129).
#[derive(Debug, Default)]
pub(super) struct RoutingCache(Mutex<Option<([u64; 3], Arc<Routing>)>>);

impl Clone for RoutingCache {
    fn clone(&self) -> Self {
        let built = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        RoutingCache(Mutex::new(built.clone()))
    }
}

/// The tables one frame or report needs.
pub(super) struct Tables<'a> {
    pub(super) routing: Arc<Routing>,
    table: KeyMap<(FixtureId, Attribute), Vec<Contribution<'a>>>,
    /// What is muted, while the light of a channel fades from mix to mix.
    muted: Option<Muted<'a>>,
}

/// The attribute name that is the name of an automatic or added channel.
fn attribute_name(attribute: Attribute) -> String {
    format!("{attribute:?}")
}

impl Engine {
    /// The fixtures by id.
    pub(super) fn fixture_index(&self) -> HashMap<FixtureId, &Fixture> {
        self.fixtures.iter().map(|f| (f.id, f)).collect()
    }

    /// The fixtures of `group` that exist, in its order.
    fn members<'a>(&'a self, group: &'a Group) -> Vec<&'a Fixture> {
        Self::members_in(group, &self.fixture_index())
    }

    fn members_in<'a>(group: &Group, index: &HashMap<FixtureId, &'a Fixture>) -> Vec<&'a Fixture> {
        group
            .fixtures
            .iter()
            .filter_map(|id| index.get(id).copied())
            .collect()
    }

    /// The attributes of `members` in the order they first appear, each
    /// with the number of fixtures that have it.
    fn attribute_counts(members: &[&Fixture]) -> Vec<(Attribute, usize)> {
        let mut counts: Vec<(Attribute, usize)> = Vec::new();
        for fixture in members {
            let mut seen: Vec<Attribute> = Vec::new();
            for attribute in fixture.attributes() {
                if seen.contains(&attribute) {
                    continue;
                }
                seen.push(attribute);
                match counts.iter_mut().find(|(a, _)| *a == attribute) {
                    Some((_, count)) => *count += 1,
                    None => counts.push((attribute, 1)),
                }
            }
        }
        counts
    }

    /// The group channels of `group` with a route for each of its fixtures.
    // @req FR-350, FR-351, FR-353, FR-354, FR-356
    pub(super) fn channels_of(&self, group: &Group) -> Vec<GroupChannelState> {
        let members = self.members(group);
        let mut channels = Self::channels_in(group, &members);
        self.label_channels(&members, &mut channels, &mut []);
        channels
    }

    /// The names that the fixture definitions of `members` give the raw
    /// channel `attribute`, each once, joined by " / "; `None` for other
    /// channels or where no definition names it (FR-714).
    fn raw_name(&self, members: &[&Fixture], attribute: Attribute) -> Option<String> {
        let Attribute::Raw(number) = attribute else {
            return None;
        };
        let position = usize::from(number).checked_sub(1)?;
        let mut names: Vec<&str> = Vec::new();
        for fixture in members.iter().filter(|f| f.channels.contains(&attribute)) {
            let name = self
                .details
                .get(&fixture.id)
                .and_then(|d| d.get(position))
                .map_or("", |d| d.name.trim());
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
        }
        (!names.is_empty()).then(|| names.join(" / "))
    }

    /// Gives the group channels and offered attributes of raw channels the
    /// name from the fixture definition, followed by the channel number
    /// where another group channel of the group has that name (FR-714).
    // @req FR-714
    fn label_channels(
        &self,
        members: &[&Fixture],
        channels: &mut [GroupChannelState],
        offered: &mut [OfferedAttribute],
    ) {
        for channel in channels.iter_mut() {
            channel.label = channel.attribute.and_then(|a| self.raw_name(members, a));
        }
        for attribute in offered.iter_mut() {
            attribute.label = self.raw_name(members, attribute.attribute);
        }
        let shown: Vec<String> = channels
            .iter()
            .map(|c| c.label.clone().unwrap_or_else(|| c.name.clone()))
            .chain(offered.iter().map(|o| {
                o.label
                    .clone()
                    .unwrap_or_else(|| attribute_name(o.attribute))
            }))
            .collect();
        let taken = |own: usize, name: &str| {
            shown
                .iter()
                .enumerate()
                .any(|(i, other)| i != own && other == name)
        };
        let numbered = |label: &mut Option<String>, attribute: Option<Attribute>, own: usize| {
            if let (Some(name), Some(Attribute::Raw(number))) = (label.as_mut(), attribute)
                && taken(own, name)
            {
                *name = format!("{name} ({number})");
            }
        };
        let count = channels.len();
        for (i, channel) in channels.iter_mut().enumerate() {
            numbered(&mut channel.label, channel.attribute, i);
        }
        for (i, attribute) in offered.iter_mut().enumerate() {
            numbered(&mut attribute.label, Some(attribute.attribute), count + i);
        }
    }

    fn channels_in(group: &Group, members: &[&Fixture]) -> Vec<GroupChannelState> {
        let total = members.len();
        let stored = |name: &str| group.channels.iter().find(|c| c.name == name);
        let state = |name: String, kind, attribute: Option<Attribute>| {
            let entry = stored(&name);
            let routes = members
                .iter()
                .map(|f| {
                    entry
                        .and_then(|e| e.routes.as_ref())
                        .and_then(|r| r.iter().find(|r| r.fixture == f.id))
                        .copied()
                        .unwrap_or(ChannelRoute {
                            fixture: f.id,
                            attribute: attribute.filter(|&a| f.has(a)),
                            scale: 100.0,
                            invert: false,
                        })
                })
                .collect();
            GroupChannelState {
                label: None,
                changed: kind != GroupChannelKind::Own && entry.is_some_and(|e| e.routes.is_some()),
                processing: entry.map(|e| e.processing).unwrap_or_default(),
                name,
                kind,
                attribute,
                routes,
            }
        };
        let mut channels = Vec::new();
        let own = |name: &str| stored(name).is_some_and(|c| c.attribute.is_none());
        for (attribute, count) in Self::attribute_counts(members) {
            let name = attribute_name(attribute);
            // A name stands for one channel: the operator's own one stays, such
            // as an "Intensity" made before the fixtures had a virtual one.
            if own(&name) {
                continue;
            }
            let kind = if count == total {
                GroupChannelKind::Automatic
            } else if stored(&name).is_some_and(|e| e.added) {
                GroupChannelKind::Added
            } else {
                continue;
            };
            channels.push(state(name, kind, Some(attribute)));
        }
        for own in group.channels.iter().filter(|c| c.attribute.is_none()) {
            channels.push(state(own.name.clone(), GroupChannelKind::Own, None));
        }
        channels
    }

    /// The group channels of the group `name`.
    pub fn group_channels(&self, name: &str) -> Result<Vec<GroupChannelState>, EngineError> {
        Ok(self.channels_of(&self.groups[self.group_index(name)?]))
    }

    /// The attributes that only some fixtures of the group `name` have and
    /// that are not yet group channels, with their count (FR-352).
    // @req FR-352
    pub fn offered_attributes(&self, name: &str) -> Result<Vec<OfferedAttribute>, EngineError> {
        let group = &self.groups[self.group_index(name)?];
        let members = self.members(group);
        let total = members.len();
        let mut channels = Self::channels_in(group, &members);
        let mut offered: Vec<OfferedAttribute> = Self::attribute_counts(&members)
            .into_iter()
            .filter(|&(a, count)| count < total && !channels.iter().any(|c| c.attribute == Some(a)))
            .map(|(attribute, fixtures)| OfferedAttribute {
                attribute,
                label: None,
                fixtures,
                of: total,
            })
            .collect();
        self.label_channels(&members, &mut channels, &mut offered);
        Ok(offered)
    }

    /// The group channels of every group, for devices.
    pub fn all_group_channels(&self) -> Vec<GroupChannels> {
        self.groups
            .iter()
            .map(|g| GroupChannels {
                group: g.name.clone(),
                channels: self.channels_of(g),
                offered: self.offered_attributes(&g.name).unwrap_or_default(),
            })
            .collect()
    }

    fn channel_state(&self, group: &str, channel: &str) -> Result<GroupChannelState, EngineError> {
        self.group_channels(group)?
            .into_iter()
            .find(|c| c.name == channel)
            .ok_or_else(|| {
                EngineError(format!(
                    "the group '{group}' has no group channel '{channel}'"
                ))
            })
    }

    /// The stored entry of a group channel, created if needed.
    fn stored_channel(&mut self, group: &str, state: &GroupChannelState) -> &mut GroupChannel {
        let index = self.group_index(group).expect("checked group");
        let channels = &mut self.groups[index].channels;
        let position = match channels.iter().position(|c| c.name == state.name) {
            Some(position) => position,
            None => {
                channels.push(GroupChannel {
                    name: state.name.clone(),
                    attribute: state.attribute,
                    added: false,
                    routes: None,
                    processing: Processing::default(),
                });
                channels.len() - 1
            }
        };
        &mut channels[position]
    }

    /// Adds a group channel for `attribute`, which only some fixtures of the
    /// group have; it drives that attribute on each of them.
    // @req FR-353
    pub fn add_group_channel(
        &mut self,
        group: &str,
        attribute: Attribute,
    ) -> Result<(), EngineError> {
        if !self
            .offered_attributes(group)?
            .iter()
            .any(|o| o.attribute == attribute)
        {
            return Err(EngineError(format!(
                "{attribute:?} is not an attribute of only some fixtures of '{group}'"
            )));
        }
        let state = GroupChannelState {
            name: attribute_name(attribute),
            label: None,
            kind: GroupChannelKind::Added,
            changed: false,
            attribute: Some(attribute),
            routes: Vec::new(),
            processing: Processing::default(),
        };
        self.stored_channel(group, &state).added = true;
        self.settle_rows();
        Ok(())
    }

    /// Creates an own group channel called `name` that drives nothing until
    /// it is routed, and returns its name.
    // @req FR-354
    pub fn create_group_channel(&mut self, group: &str, name: &str) -> Result<String, EngineError> {
        let name = self.free_channel_name(group, name)?;
        let index = self.group_index(group)?;
        self.groups[index].channels.push(GroupChannel {
            name: name.clone(),
            attribute: None,
            added: false,
            routes: Some(Vec::new()),
            processing: Processing::default(),
        });
        Ok(name)
    }

    // @req FR-725
    fn free_channel_name(&self, group: &str, name: &str) -> Result<String, EngineError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(EngineError("a group channel needs a name".into()));
        }
        let taken = self.group_channels(group)?.iter().any(|c| c.name == name)
            || self.groups[self.group_index(group)?]
                .channels
                .iter()
                .any(|c| c.name == name);
        // The automatic channel Colour of a group of RGB fixtures (FR-725).
        let colour = name == "Colour" && {
            let members = self.members(&self.groups[self.group_index(group)?]);
            !members.is_empty()
                && [Attribute::Red, Attribute::Green, Attribute::Blue]
                    .iter()
                    .all(|a| members.iter().all(|f| f.channels.contains(a)))
        };
        if taken || colour {
            return Err(EngineError(format!(
                "the group '{group}' already has a channel '{name}'"
            )));
        }
        Ok(name.to_string())
    }

    /// Gives the own group channel `from` the name `to`.
    // @req FR-354
    pub fn rename_group_channel(
        &mut self,
        group: &str,
        from: &str,
        to: &str,
    ) -> Result<(), EngineError> {
        let state = self.channel_state(group, from)?;
        if state.kind != GroupChannelKind::Own {
            return Err(EngineError(
                "only an own group channel can be renamed".into(),
            ));
        }
        let to = self.free_channel_name(group, to)?;
        for send in self
            .sends
            .iter_mut()
            .filter(|s| s.group == group && s.channel == from)
        {
            send.channel = to.clone();
        }
        self.rename_value_channel(group, from, &to);
        self.rename_fader_parts(|g, channel| {
            if g == group && channel == from {
                *channel = to.clone();
            }
        });
        self.rename_rows(|row| {
            if row.via() == Some((group, from)) {
                row.channel = Some(to.clone());
            }
        });
        self.rename_channel_in_layouts(group, from, &to);
        self.stored_channel(group, &state).name = to.clone();
        self.rename_effect_channel(group, from, &to);
        self.rename_masters(|master| {
            if let super::MasterInput::GroupChannel { group: g, channel } = &mut master.input
                && g == group
                && channel == from
            {
                channel.clone_from(&to);
            }
        });
        Ok(())
    }

    /// Deletes an added or own group channel with its routing and processing;
    /// an automatic one cannot be deleted.
    // @req FR-355
    pub fn delete_group_channel(&mut self, group: &str, channel: &str) -> Result<(), EngineError> {
        let state = self.channel_state(group, channel)?;
        if state.kind == GroupChannelKind::Automatic {
            return Err(EngineError(format!(
                "'{channel}' is an automatic group channel and cannot be deleted"
            )));
        }
        let index = self.group_index(group)?;
        self.groups[index].channels.retain(|c| c.name != channel);
        self.retain_sends(|s| !(s.group == group && s.channel == channel));
        self.forget_value_group(group, Some(channel));
        self.forget_fader_parts(|g, c| g == group && c == channel);
        // @req FR-998
        self.forget_effect_group(group, Some(channel));
        self.settle_effects();
        self.forget_rows(|row| row.via() == Some((group, channel)));
        Ok(())
    }

    /// Sets the route of one fixture of a group channel: the channel it
    /// drives, its scale and whether it is inverted.
    // @req FR-357, FR-358, FR-359
    pub fn set_channel_route(
        &mut self,
        group: &str,
        channel: &str,
        route: ChannelRoute,
    ) -> Result<(), EngineError> {
        let state = self.channel_state(group, channel)?;
        let fixture = self
            .fixtures
            .iter()
            .find(|f| f.id == route.fixture)
            .filter(|_| state.routes.iter().any(|r| r.fixture == route.fixture))
            .ok_or_else(|| {
                EngineError(format!(
                    "fixture {} is not in the group '{group}'",
                    route.fixture.0
                ))
            })?;
        if route.attribute.is_some_and(|a| !fixture.has(a)) {
            return Err(EngineError(format!(
                "'{}' has no such channel",
                fixture.name
            )));
        }
        if !(0.0..=100.0).contains(&route.scale) {
            return Err(EngineError("the scale must be between 0 and 100 %".into()));
        }
        let mut routes = state.routes.clone();
        for r in &mut routes {
            if r.fixture == route.fixture {
                *r = route;
            }
        }
        self.stored_channel(group, &state).routes = Some(routes);
        // @req FR-1034
        self.settle_rows();
        Ok(())
    }

    /// Returns an automatic or added group channel to automatic routing.
    // @req FR-361
    pub fn reset_group_channel(&mut self, group: &str, channel: &str) -> Result<(), EngineError> {
        let state = self.channel_state(group, channel)?;
        if state.kind == GroupChannelKind::Own {
            return Err(EngineError(
                "an own group channel has no automatic routing".into(),
            ));
        }
        let entry = self.stored_channel(group, &state);
        entry.routes = None;
        let empty = !entry.added && entry.processing == Processing::default();
        if empty {
            let index = self.group_index(group)?;
            self.groups[index].channels.retain(|c| c.name != channel);
        }
        self.settle_rows();
        Ok(())
    }

    /// Sets limit, curve and smoothing of a group channel.
    // @req FR-362, FR-363, FR-364, FR-543
    pub fn set_processing(
        &mut self,
        group: &str,
        channel: &str,
        processing: Processing,
    ) -> Result<(), EngineError> {
        processing.check()?;
        let state = self.channel_state(group, channel)?;
        self.stored_channel(group, &state).processing = processing;
        self.process_group_fade(group, channel, processing);
        Ok(())
    }

    /// Sends `level` from the control `source` to a group channel at `now`.
    // @req FR-360, FR-364
    pub fn send_group_channel(
        &mut self,
        source: &str,
        group: &str,
        channel: &str,
        level: Percent,
        now: Instant,
    ) -> Result<(), EngineError> {
        self.send(source, false, group, channel, level, now)
    }

    /// Moves the fader of a group channel: an ordinary source with a row of
    /// its own, mixed by the rule of each channel (FR-1584). The Default
    /// scene gets the fader at its first move (FR-1594).
    // @req FR-1584, FR-1594
    pub fn set_group_channel_by_hand(
        &mut self,
        group: &str,
        channel: &str,
        level: Percent,
        now: Instant,
    ) -> Result<(), EngineError> {
        self.send("", true, group, channel, level, now)?;
        self.end_group_fade(group, channel);
        self.free_group_fader(group, channel);
        self.default_takes_group_fader(group, channel, level.0.clamp(0.0, 100.0));
        Ok(())
    }

    /// Releases a group fader: it stops sending and keeps its place in the
    /// order (FR-1593).
    // @req FR-1593
    pub fn release_group_channel(&mut self, group: &str, channel: &str) -> Result<(), EngineError> {
        self.group_index(group)?;
        self.end_group_fade(group, channel);
        self.free_group_fader(group, channel);
        self.sends
            .retain(|s| !(s.fader && s.group == group && s.channel == channel));
        Ok(())
    }

    /// The group faders that send.
    pub fn group_channels_by_hand(&self) -> Vec<GroupHandSet> {
        self.sends
            .iter()
            .filter(|s| s.fader)
            .map(|s| GroupHandSet {
                group: s.group.clone(),
                channel: s.channel.clone(),
                level: s.level,
            })
            .collect()
    }

    /// Ends the sends to group channels that `keep` does not keep.
    pub(super) fn retain_sends(&mut self, keep: impl FnMut(&GroupSend) -> bool) {
        let before = self.sends.len();
        self.sends.retain(keep);
        if self.sends.len() != before {
            self.sent_keys += 1;
        }
    }

    pub(super) fn send(
        &mut self,
        source: &str,
        fader: bool,
        group: &str,
        channel: &str,
        level: Percent,
        now: Instant,
    ) -> Result<(), EngineError> {
        let index = self.group_index(group)?;
        let known = self
            .channels_of(&self.groups[index])
            .iter()
            .any(|c| c.name == channel)
            || self.implicit_attribute(channel).is_some();
        if !known {
            return Err(EngineError(format!(
                "the group '{group}' has no group channel '{channel}'"
            )));
        }
        let processing = self.processing_of(group, channel);
        self.order += 1;
        let order = self.order;
        let level = level.0.clamp(0.0, 100.0);
        let position = self.sends.iter().position(|s| {
            s.fader == fader && s.source == source && s.group == group && s.channel == channel
        });
        // A group fader is a source of its channel whether it sends or not.
        if position.is_none() && !fader {
            self.sent_keys += 1;
        }
        // @req FR-1034, FR-1584
        if position.is_none() {
            let kind = if fader {
                RowKind::GroupFader
            } else {
                RowKind::Control
            };
            for route in self.send_routes(group, channel) {
                if let Some(attribute) = route.attribute {
                    self.join_row(
                        (route.fixture, attribute),
                        kind,
                        source,
                        Some((group, channel)),
                    );
                }
            }
        }
        match position {
            Some(position) => {
                let from = glide(&self.sends[position], processing, now);
                let send = &mut self.sends[position];
                send.from = from;
                send.start = now;
                send.level = level;
                send.order = order;
                send.fade = None;
                send.look = None;
            }
            None => self.sends.push(GroupSend {
                source: source.to_string(),
                fader,
                group: group.to_string(),
                channel: channel.to_string(),
                level,
                order,
                from: 0.0,
                start: now,
                fade: None,
                look: None,
            }),
        }
        Ok(())
    }

    /// The routes of a group that has no group channel of this name: to the
    /// fixtures that have the attribute the name stands for (FR-054).
    fn implicit_routes(&self, group: &str, channel: &str) -> Vec<ChannelRoute> {
        let Some(attribute) = self.implicit_attribute(channel) else {
            return Vec::new();
        };
        let Some(group) = self.groups.iter().find(|g| g.name == group) else {
            return Vec::new();
        };
        self.members(group)
            .iter()
            .filter(|f| f.has(attribute))
            .map(|f| ChannelRoute {
                fixture: f.id,
                attribute: Some(attribute),
                scale: 100.0,
                invert: false,
            })
            .collect()
    }

    /// Where a value sent to the group channel `channel` of `group` goes.
    pub(super) fn send_routes(&self, group: &str, channel: &str) -> Vec<ChannelRoute> {
        self.routing()
            .get(group)
            .and_then(|channels| channels.iter().find(|c| c.name == channel))
            .map_or_else(
                || self.implicit_routes(group, channel),
                |c| c.routes.clone(),
            )
    }

    /// The attribute a channel name stands for when the group has no channel
    /// of that name, so that a control still reaches the fixtures that have
    /// it (FR-054).
    fn implicit_attribute(&self, channel: &str) -> Option<Attribute> {
        ALL_ATTRIBUTES
            .iter()
            .copied()
            .find(|&a| attribute_name(a) == channel)
    }

    pub(super) fn processing_of(&self, group: &str, channel: &str) -> Processing {
        self.groups
            .iter()
            .find(|g| g.name == group)
            .and_then(|g| g.channels.iter().find(|c| c.name == channel))
            .map(|c| c.processing)
            .unwrap_or_default()
    }

    /// Sets a value by hand on every given fixture that has `attribute`; it
    /// wins until it is released (FR-535, FR-371).
    // @req FR-535, FR-371
    pub fn set_by_hand(&mut self, fixtures: &[FixtureId], attribute: Attribute, level: Percent) {
        self.order += 1;
        for fixture in self.fixtures.iter().filter(|f| fixtures.contains(&f.id)) {
            if fixture.has(attribute) {
                self.hand.insert(
                    (fixture.id, attribute),
                    (level.0.clamp(0.0, 100.0), self.order),
                );
            }
        }
    }

    /// Releases every channel of the given fixtures that is set by hand, and
    /// ends the live sends to them.
    // @req FR-339, FR-1612
    pub fn release_by_hand(&mut self, fixtures: &[FixtureId]) {
        self.release_where(|(f, _)| fixtures.contains(&f));
    }

    /// Releases `attribute` of the given fixtures, which the virtual Intensity
    /// needs as it has no address, and ends the live sends to it.
    // @req FR-1605, FR-1612
    pub fn release_attribute(&mut self, fixtures: &[FixtureId], attribute: Attribute) {
        self.release_where(|(f, a)| a == attribute && fixtures.contains(&f));
    }

    fn release_where(&mut self, released: impl Fn((FixtureId, Attribute)) -> bool) {
        self.hand.retain(|&key, _| !released(key));
        self.end_live_sends(released);
    }

    /// Ends the live sends to the fixture channels that `released` names: the
    /// entries of `controls` that no row of their control writes.
    // @req FR-1612
    pub(super) fn end_live_sends(&mut self, released: impl Fn((FixtureId, Attribute)) -> bool) {
        // Only the rows of controls that send to a released channel are
        // resolved: "Release all" sends one command per channel.
        let names: Vec<String> = self
            .controls
            .iter()
            .filter(|(_, values)| values.keys().any(|&key| released(key)))
            .map(|(name, _)| name.clone())
            .collect();
        for name in names {
            let written = self.written_by_rows(&name);
            if let Some(values) = self.controls.get_mut(&name) {
                let before = values.len();
                values.retain(|key, _| written.contains(key) || !released(*key));
                if values.len() != before {
                    self.sent_keys += 1;
                }
            }
        }
    }

    /// The fixture channels with a live send, each once, by fixture and
    /// attribute.
    // @req FR-1612
    pub fn live_channels(&self) -> Vec<(FixtureId, Attribute)> {
        let mut found = BTreeSet::new();
        for (name, values) in self.controls.iter().filter(|(_, v)| !v.is_empty()) {
            let written = self.written_by_rows(name);
            found.extend(values.keys().filter(|key| !written.contains(key)));
        }
        found.into_iter().collect()
    }

    /// The fixture channels set by hand, by fixture and attribute.
    pub fn by_hand(&self) -> Vec<(FixtureId, Attribute)> {
        let mut set: Vec<(FixtureId, Attribute)> = self.hand.keys().copied().collect();
        set.sort();
        set
    }

    /// Sends `level` from the control `source` to `attribute` of the given
    /// fixtures; it mixes with the other sources by the rule of each channel.
    // @req FR-1034, FR-1040
    pub fn set_from(
        &mut self,
        source: &str,
        fixtures: &[FixtureId],
        attribute: Attribute,
        level: Percent,
    ) {
        self.order += 1;
        let order = self.order;
        let values = self.controls.entry(source.to_string()).or_default();
        let mut joined = Vec::new();
        for fixture in self.fixtures.iter().filter(|f| fixtures.contains(&f.id)) {
            if fixture.has(attribute) {
                let value = super::Value {
                    level: Percent(level.0.clamp(0.0, 100.0)),
                    order,
                };
                if values.insert((fixture.id, attribute), value).is_none() {
                    joined.push((fixture.id, attribute));
                }
            }
        }
        if !joined.is_empty() {
            self.sent_keys += 1;
        }
        for key in joined {
            self.join_row(key, RowKind::Control, source, None);
        }
    }

    /// Mutes or unmutes a group or a fixture (FR-366).
    // @req FR-366, FR-369
    pub fn set_mute(&mut self, target: MuteTarget, on: bool) {
        toggle(&mut self.mute_solo.muted, target, on);
    }

    /// Solos or ends the solo of a group or a fixture (FR-1609).
    // @req FR-1609, FR-369
    pub fn set_solo(&mut self, target: MuteTarget, on: bool) {
        toggle(&mut self.mute_solo.soloed, target, on);
    }

    /// The groups and fixtures that are muted or soloed.
    pub fn mute_solo(&self) -> MuteSolo {
        self.mute_solo.clone()
    }

    /// Restores mute and solo, after a restart (FR-540).
    // @req FR-540
    pub fn restore_mute_solo(&mut self, kept: MuteSolo) {
        self.mute_solo = kept;
    }

    /// Renames a group in sends and in mute and solo.
    pub(super) fn rename_group_uses(&mut self, from: &str, to: &str) {
        for send in self.sends.iter_mut().filter(|s| s.group == from) {
            send.group = to.to_string();
        }
        self.rename_fader_parts(|group, _| {
            if group == from {
                *group = to.to_string();
            }
        });
        for target in self
            .mute_solo
            .muted
            .iter_mut()
            .chain(self.mute_solo.soloed.iter_mut())
        {
            if let MuteTarget::Group { name } = target
                && name == from
            {
                *name = to.to_string();
            }
        }
    }

    /// Forgets the sends and the mute and solo of a deleted group.
    pub(super) fn forget_group_uses(&mut self, name: &str) {
        self.retain_sends(|s| s.group != name);
        self.forget_fader_parts(|group, _| group == name);
        let other = |t: &MuteTarget| !matches!(t, MuteTarget::Group { name: n } if n == name);
        self.mute_solo.muted.retain(other);
        self.mute_solo.soloed.retain(other);
    }

    /// Whether `fixture` is muted, and whether solo leaves it dark (FR-366
    /// to FR-368).
    fn darkness(&self, fixture: FixtureId) -> (bool, bool, bool) {
        let hits = |list: &[MuteTarget]| {
            list.iter().any(|t| match t {
                MuteTarget::Fixture { id } => *id == fixture,
                MuteTarget::Group { name } => self
                    .groups
                    .iter()
                    .any(|g| &g.name == name && g.fixtures.contains(&fixture)),
            })
        };
        let muted = hits(&self.mute_solo.muted);
        let soloed = hits(&self.mute_solo.soloed);
        // A soloed group without fixtures is no solo (FR-1609).
        let soloing = || {
            self.mute_solo.soloed.iter().any(|t| match t {
                MuteTarget::Fixture { .. } => true,
                MuteTarget::Group { name } => self
                    .groups
                    .iter()
                    .any(|g| &g.name == name && !g.fixtures.is_empty()),
            })
        };
        let not_soloed = !soloed && soloing();
        (muted, not_soloed, soloed)
    }

    /// The share of light each fixture keeps after mute, solo and the grand master.
    // @req FR-366, FR-1609, FR-368, FR-200
    // @req FR-1286: after the mix, whatever the mute of the sources.
    pub(super) fn master_factor(&self, fixture: FixtureId) -> f32 {
        let (muted, not_soloed, _) = self.darkness(fixture);
        if muted || not_soloed {
            return 0.0;
        }
        self.grand_master.0 / 100.0
    }

    /// The share of light the masters of the whole fixture leave; locate
    /// holds a virtual Intensity at full over them.
    // @req FR-1606, FR-214
    pub(super) fn light_factor(&self, fixture: &Fixture) -> f32 {
        if self.held_full(fixture) {
            1.0
        } else {
            self.master_factor(fixture.id)
        }
    }

    /// The group channels of every group for one frame, built once per
    /// change of the groups or the patch.
    // @req NFR-102
    pub(super) fn routing(&self) -> Arc<Routing> {
        let key = [
            self.groups.generation(),
            self.fixtures.generation(),
            self.details.generation(),
        ];
        let mut built = self
            .routing_cache
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some((from, routing)) = built.as_ref()
            && *from == key
        {
            return routing.clone();
        }
        let index = self.fixture_index();
        let routing: Routing = self
            .groups
            .iter()
            .map(|g| {
                let members = Self::members_in(g, &index);
                (g.name.clone(), Self::channels_in(g, &members))
            })
            .collect();
        let routing = Arc::new(routing);
        *built = Some((key, routing.clone()));
        routing
    }

    /// The fixture and attribute of the channel `channel` of `universe`, if a fixture has it.
    pub(super) fn fixture_channel(
        &self,
        universe: u16,
        channel: u16,
    ) -> Option<(FixtureId, Attribute)> {
        self.fixtures.iter().find_map(|f| {
            let offset = usize::from(channel.checked_sub(f.address)?);
            (f.universe == universe)
                .then(|| f.channels.get(offset))
                .flatten()
                .map(|&a| (f.id, a))
        })
    }

    /// The contributions of every source but the scenes, by fixture channel,
    /// at `now`.
    fn contributions<'a>(
        &'a self,
        routing: &Routing,
        mode: Mode,
        now: Instant,
    ) -> KeyMap<(FixtureId, Attribute), Vec<Contribution<'a>>> {
        let mut table: KeyMap<(FixtureId, Attribute), Vec<Contribution<'a>>> = KeyMap::default();
        let mut add = |key, contribution| table.entry(key).or_default().push(contribution);
        for (&key, &(level, order)) in &self.hand {
            add(
                key,
                Contribution {
                    kind: SourceKind::ByHand,
                    name: "",
                    via: None,
                    sent: level,
                    level,
                    order,
                    weight: 1.0,
                    after: false,
                    muted: false,
                },
            );
        }
        // @req FR-1590
        let muted = self.source_mute();
        for (source, values) in &self.controls {
            let mute = muted.control(source);
            for (&key, value) in values {
                add(
                    key,
                    Contribution {
                        kind: SourceKind::Control,
                        name: source,
                        via: None,
                        sent: value.level.0,
                        level: value.level.0,
                        order: value.order,
                        weight: 1.0,
                        after: false,
                        muted: mute,
                    },
                );
            }
        }
        // A raw channel that a control drives is a control source on the
        // fixture channel that lies there; a value set by hand wins (FR-420, FR-371).
        for ((universe, channel, source), o) in &self.channel_controls {
            let Some((fixture, attribute)) = self.fixture_channel(*universe, *channel) else {
                continue;
            };
            let level = f32::from(o.value) / 255.0 * 100.0;
            add(
                (fixture, attribute),
                Contribution {
                    kind: SourceKind::Control,
                    name: source,
                    via: None,
                    sent: level,
                    level,
                    order: o.order,
                    weight: 1.0,
                    after: false,
                    muted: muted.dmx(source, *universe, *channel),
                },
            );
        }
        // @req FR-360, FR-365
        for send in &self.sends {
            if send.fader && mode == Mode::Look {
                continue;
            }
            let channels = routing.get(send.group.as_str());
            let channel = channels.and_then(|c| c.iter().find(|c| c.name == send.channel));
            let processing = channel.map(|c| c.processing).unwrap_or_default();
            let level = match mode {
                Mode::Frame => glide(send, processing, now),
                Mode::Programmed | Mode::Look => processing.shape(send.level),
            };
            let routes: Cow<'_, [ChannelRoute]> = match channel {
                Some(channel) => Cow::Borrowed(&channel.routes),
                None => Cow::Owned(self.implicit_routes(&send.group, &send.channel)),
            };
            let via = Via {
                group: &send.group,
                channel: &send.channel,
                processing,
            };
            let mute = muted.send(&send.source, &send.group, &send.channel);
            for route in routes.iter() {
                let Some(attribute) = route.attribute else {
                    continue;
                };
                let key = (route.fixture, attribute);
                // @req FR-1594
                let order = match send.look {
                    Some(look) if self.values.get(&key).is_some_and(|v| v.order == look) => {
                        send.order.min(look.saturating_sub(1))
                    }
                    _ => send.order,
                };
                add(
                    key,
                    Contribution {
                        kind: if send.fader {
                            SourceKind::GroupFader
                        } else {
                            SourceKind::Control
                        },
                        name: &send.source,
                        via: Some(via),
                        sent: send.level,
                        level: route.pass(level),
                        order,
                        weight: 1.0,
                        after: false,
                        muted: mute,
                    },
                );
            }
        }
        table
    }

    /// What the scenes and unnamed changes send to a channel at `now`.
    fn own_contribution(&self, key: Key, mode: Mode, now: Instant) -> Option<Contribution<'_>> {
        let value = self.values.get(&key)?;
        let level = match mode {
            Mode::Frame => self.current(key, now),
            Mode::Programmed | Mode::Look => value.level.0,
        };
        let origin = self.origins.get(&key);
        Some(Contribution {
            kind: if origin.is_some() {
                SourceKind::Scene
            } else {
                SourceKind::Programmer
            },
            name: origin.map_or(PROGRAMMER, String::as_str),
            via: None,
            sent: level,
            level,
            order: value.order,
            weight: 1.0,
            after: false,
            muted: false,
        })
    }

    /// What every source but the effects sends to the channels `keys`.
    pub(super) fn rows_at(
        &self,
        keys: &BTreeSet<Key>,
        mode: Mode,
        now: Instant,
    ) -> BTreeMap<Key, Vec<Kept>> {
        if keys.is_empty() {
            return BTreeMap::new();
        }
        let mut table = self.contributions(&self.routing(), mode, now);
        let kept = |&key| {
            let own = self.own_contribution(key, mode, now);
            let sources = own
                .into_iter()
                .chain(table.remove(&key).unwrap_or_default());
            (key, sources.map(|c| Kept::of(&c)).collect())
        };
        keys.iter().map(kept).collect()
    }

    /// What is muted, if a channel fades from mix to mix.
    fn mute_of_fades(&self) -> Option<Muted<'_>> {
        (!self.light_fades.is_empty()).then(|| self.source_mute())
    }

    /// The contributions of the sources to every channel of `fixture`, mixed
    /// by the rule of each channel (ADR-0060, steps 1 to 3; ADR-0124).
    // @req FR-371, FR-1037, FR-1038, FR-1586
    fn mix_sources<'a>(
        &'a self,
        fixture: &Fixture,
        tables: &mut Tables<'a>,
        mode: Mode,
        now: Instant,
    ) -> Vec<ChannelMix<'a>> {
        let mut channels: Vec<ChannelMix<'a>> = Vec::new();
        for attribute in fixture.attributes() {
            if channels.iter().any(|c| c.attribute == attribute) {
                continue;
            }
            let key = (fixture.id, attribute);
            let settings = self.channel_mix.get(&key);
            let chosen = settings
                .and_then(|s| s.rule)
                .unwrap_or_else(|| self.mix_defaults.of(attribute));
            let mut mix = ChannelMix::new(attribute, chosen, settings);
            mix.rest = self.resting_level(fixture, attribute);
            mix.sources.extend(self.own_contribution(key, mode, now));
            if let Some(more) = tables.table.remove(&key) {
                mix.sources.extend(more);
            }
            match (self.light_layers(key), &tables.muted) {
                (Some(layers), Some(muted)) => mix.blend(layers, muted, mode, now),
                _ => mix.decide(),
            }
            channels.push(mix);
        }
        channels
    }

    /// The mixed channels of `fixture` at `now`, with the effects: the one
    /// function behind the frame and the report (ADR-0060).
    pub(super) fn mix_fixture<'a>(
        &'a self,
        fixture: &'a Fixture,
        tables: &mut Tables<'a>,
        mode: Mode,
        now: Instant,
    ) -> Vec<ChannelMix<'a>> {
        let mut channels = self.mix_sources(fixture, tables, mode, now);
        if mode == Mode::Frame {
            // @req FR-816
            self.effect_modify(fixture, &mut channels, &tables.routing, now);
        }
        channels
    }

    /// The tables of every source but the effects.
    pub(super) fn prepare_sources(&self, now: Instant) -> Tables<'_> {
        let routing = self.routing();
        let table = self.contributions(&routing, Mode::Frame, now);
        let muted = self.mute_of_fades();
        Tables {
            routing,
            table,
            muted,
        }
    }

    /// The Intensity that the sources of `tables` give `fixture` at `now`.
    pub(super) fn sent_intensity<'a>(
        &'a self,
        fixture: &Fixture,
        tables: &mut Tables<'a>,
        now: Instant,
    ) -> f32 {
        self.mix_sources(fixture, tables, Mode::Frame, now)
            .iter()
            .find(|mix| mix.attribute == Attribute::Intensity)
            .map_or(0.0, ChannelMix::value)
    }

    /// The tables one frame needs.
    pub(super) fn prepare(&self, mode: Mode, now: Instant) -> Tables<'_> {
        let routing = self.routing();
        let mut table = self.contributions(&routing, mode, now);
        // Effects are sources of the frame only, never of the levels a
        // project saves (FR-815).
        if mode == Mode::Frame {
            self.effect_sources(&routing, now, &mut |source| {
                table
                    .entry((source.fixture, source.attribute))
                    .or_default()
                    .push(Contribution {
                        kind: SourceKind::Effect,
                        name: source.name,
                        via: source.via.map(|(group, channel, processing)| Via {
                            group,
                            channel,
                            processing,
                        }),
                        sent: source.sent,
                        // The Size of an intensity effect scales it; its
                        // fade blends it in the mix.
                        // @req FR-916, FR-1041
                        level: if source.attribute == Attribute::Intensity {
                            source.level * source.size
                        } else {
                            source.level
                        },
                        order: source.order,
                        weight: if source.attribute == Attribute::Intensity {
                            source.fade
                        } else {
                            source.fade * source.size
                        },
                        after: false,
                        muted: source.muted,
                    });
            });
        }
        let muted = self.mute_of_fades();
        Tables {
            routing,
            table,
            muted,
        }
    }

    /// The levels set on every fixture, without fades and effects.
    pub fn programmed_levels(&self) -> BTreeMap<FixtureId, BTreeMap<Attribute, f32>> {
        self.levels_set(Mode::Programmed)
    }

    /// The values set for the channels of every fixture, as `mode` mixes them.
    pub(super) fn levels_set(&self, mode: Mode) -> BTreeMap<FixtureId, BTreeMap<Attribute, f32>> {
        let now = Instant::now();
        let mut tables = self.prepare(mode, now);
        // A virtual Intensity part of the way to its value counts as what it
        // gives with the group faders, which a look leaves out otherwise.
        // @req FR-1605
        let partly = (mode == Mode::Look && self.any_partly_set())
            .then(|| self.levels_set(Mode::Programmed));
        self.fixtures
            .iter()
            .map(|f| {
                let mut levels: BTreeMap<Attribute, f32> = self
                    .mix_sources(f, &mut tables, mode, now)
                    .into_iter()
                    .filter_map(|c| c.level.map(|l| (c.attribute, l.0)))
                    .collect();
                if self.partly_set((f.id, Attribute::Intensity))
                    && let Some(level) = partly.as_ref().and_then(|p| p.get(&f.id))
                    && let Some(&level) = level.get(&Attribute::Intensity)
                {
                    levels.insert(Attribute::Intensity, level);
                }
                (f.id, levels)
            })
            .collect()
    }

    /// The report of the fixture channels that `query` asks for at `now`
    /// (FR-374 to FR-378); its DMX values are those of the frame.
    // @req FR-374, FR-375, FR-1585, FR-377, FR-1023, FR-1140, NFR-044
    pub fn flow(&self, query: &FlowQuery, now: Instant) -> FlowReport {
        let frame = self.frame_at(now);
        if self.frozen.is_some() {
            // A held frame mixes nothing; the masters show their values now.
            self.mixed_frame(now);
        }
        let mut tables = self.prepare(Mode::Frame, now);
        let flashes = self.flash_values(now);
        let connected: Connected = self.connected_rows();
        let rows = |key: (FixtureId, Attribute)| connected.get(&key).map_or(&[][..], Vec::as_slice);
        let mut fixtures = Vec::new();
        for (at, fixture) in self.fixtures.iter().enumerate() {
            let wanted = match query {
                FlowQuery::Fixtures { fixtures } => fixtures.contains(&fixture.id),
                FlowQuery::Source { .. } => true,
            };
            if !wanted {
                continue;
            }
            let mixed = self.mix_fixture(fixture, &mut tables, Mode::Frame, now);
            let data = frame.universe(fixture.universe);
            // @req FR-1608
            let virtual_output = fixture.has_virtual_intensity().then(|| {
                let level = mixed
                    .iter()
                    .find(|mix| mix.attribute == Attribute::Intensity)
                    .and_then(|mix| mix.level)
                    .map(|l| l.0);
                self.virtual_output(at, fixture, self.virtual_level(fixture, level, &flashes))
            });
            let channels: Vec<FlowChannel> = mixed
                .into_iter()
                .filter(|mix| match query {
                    FlowQuery::Fixtures { .. } => true,
                    FlowQuery::Source { name } => {
                        mix.sources.iter().chain(&mix.muted).any(|s| {
                            s.name == name
                                && matches!(s.kind, SourceKind::Control | SourceKind::Effect)
                        }) || rows((fixture.id, mix.attribute))
                            .iter()
                            .any(|r| r.name == *name && r.kind != RowKind::Scenes)
                    }
                })
                .map(|mix| {
                    let connected = rows((fixture.id, mix.attribute));
                    self.report_channel((at, fixture), mix, &data, connected, virtual_output)
                })
                .collect();
            if !channels.is_empty() {
                fixtures.push(FixtureFlow {
                    fixture: fixture.id,
                    name: fixture.name.clone(),
                    channels,
                });
            }
        }
        FlowReport {
            query: query.clone(),
            fixtures,
        }
    }

    /// The values of `universe` before and after the masters at `now` and
    /// the source of each used channel (FR-330, FR-337, FR-338; ADR-0072).
    // @req FR-330, FR-337, FR-338
    pub fn channels(&self, universe: u16, now: Instant) -> ChannelsReport {
        let before = self.mixed_frame(now).frame.universe(universe).to_vec();
        let output = self.frame_at(now).universe(universe).to_vec();
        let mut tables = self.prepare(Mode::Frame, now);
        let mut found: BTreeMap<u16, ChannelSource> = BTreeMap::new();
        let mut virtual_intensity = Vec::new();
        let flashes = self.flash_values(now);
        for (at, fixture) in self.fixtures.iter().enumerate() {
            if fixture.universe != universe {
                continue;
            }
            let is_virtual = fixture.has_virtual_intensity();
            for mix in self.mix_fixture(fixture, &mut tables, Mode::Frame, now) {
                if is_virtual && mix.attribute == Attribute::Intensity {
                    let level = self.virtual_level(fixture, mix.level.map(|l| l.0), &flashes);
                    virtual_intensity.push(VirtualIntensity {
                        fixture: fixture.id,
                        before: level,
                        output: self.virtual_output(at, fixture, level),
                        source: mix.winning(),
                    });
                    continue;
                }
                let Some(winner) = mix.winner.map(|w| &mix.sources[w]) else {
                    continue;
                };
                let via = winner.via.filter(|_| winner.kind == SourceKind::GroupFader);
                for (offset, _) in fixture
                    .channels
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| **a == mix.attribute)
                {
                    let address = fixture.address + offset as u16;
                    found.entry(address).or_insert_with(|| ChannelSource {
                        address,
                        kind: winner.kind,
                        name: winner.name.to_string(),
                        group: via.map(|v| v.group.to_string()),
                        channel: via.map(|v| v.channel.to_string()),
                    });
                }
            }
        }
        // A DMX channel that a control drives names the control (FR-420).
        for (u, address) in self
            .channel_controls
            .keys()
            .map(|(u, c, _)| (*u, *c))
            .collect::<std::collections::BTreeSet<_>>()
        {
            if u != universe {
                continue;
            }
            if self.fixture_channel(u, address).is_some() {
                continue;
            }
            if let Some((name, _)) = self.control_on_channel(u, address) {
                found.insert(
                    address,
                    ChannelSource {
                        address,
                        kind: SourceKind::Control,
                        name: name.to_string(),
                        group: None,
                        channel: None,
                    },
                );
            }
        }
        // A DMX channel set by hand wins over every source (FR-339).
        for &(u, address) in self.overrides.keys() {
            if u == universe {
                found.insert(
                    address,
                    ChannelSource {
                        address,
                        kind: SourceKind::ByHand,
                        name: String::new(),
                        group: None,
                        channel: None,
                    },
                );
            }
        }
        ChannelsReport {
            universe,
            before,
            output,
            sources: found.into_values().collect(),
            virtual_intensity,
            group_levels: self.group_levels(now),
        }
    }

    /// The level of every group channel as its fixtures send it, taken as the
    /// mark of a channel value is (FR-722): scale and invert of each route
    /// are undone. A fixture that nothing sends to stands at the starting
    /// value of its channel.
    // @req FR-1405, FR-1406
    fn group_levels(&self, now: Instant) -> Vec<GroupLevel> {
        let groups: Vec<(&str, Vec<GroupChannelState>)> = self
            .groups
            .iter()
            .map(|g| (g.name.as_str(), self.channels_of(g)))
            .collect();
        let routed: BTreeSet<FixtureId> = groups
            .iter()
            .flat_map(|(_, channels)| channels)
            .flat_map(|c| &c.routes)
            .filter(|r| r.attribute.is_some())
            .map(|r| r.fixture)
            .collect();
        let mut tables = self.prepare(Mode::Frame, now);
        // The level of each fixture channel and whether a source sends it.
        let mut levels: BTreeMap<(FixtureId, Attribute), (f32, bool)> = BTreeMap::new();
        for fixture in self.fixtures.iter().filter(|f| routed.contains(&f.id)) {
            for mix in self.mix_fixture(fixture, &mut tables, Mode::Frame, now) {
                levels.insert(
                    (fixture.id, mix.attribute),
                    (mix.value(), mix.level.is_some()),
                );
            }
        }
        let mut found = Vec::new();
        for (group, channels) in &groups {
            for channel in channels {
                let mut range: Option<(f32, f32)> = None;
                let mut sent = false;
                for route in &channel.routes {
                    let Some(&(level, sends)) = route
                        .attribute
                        .and_then(|a| levels.get(&(route.fixture, a)))
                    else {
                        continue;
                    };
                    sent |= sends;
                    let level = if route.invert { 100.0 - level } else { level };
                    let position = (level * 100.0 / route.scale.max(1.0)).clamp(0.0, 100.0);
                    let position = (position * 10.0).round() / 10.0;
                    let (low, high) = range.unwrap_or((position, position));
                    range = Some((low.min(position), high.max(position)));
                }
                if let (true, Some((low, high))) = (sent, range) {
                    found.push(GroupLevel {
                        group: (*group).to_string(),
                        channel: channel.name.clone(),
                        low,
                        high,
                    });
                }
            }
        }
        found
    }

    // @req FR-1023
    fn report_channel(
        &self,
        (at, fixture): (usize, &Fixture),
        mix: ChannelMix<'_>,
        data: &[u8],
        connected: &[RowKey],
        virtual_output: Option<f32>,
    ) -> FlowChannel {
        let addresses: Vec<u16> = fixture
            .channels
            .iter()
            .enumerate()
            .filter(|(_, a)| **a == mix.attribute)
            .map(|(offset, _)| fixture.address + offset as u16)
            .collect();
        let dmx = addresses
            .iter()
            .map(|&a| data[usize::from(a) - 1])
            .collect();
        // A raw channel set by hand in the channel view counts as set by
        // hand on its fixture channel (FR-339).
        let hand = addresses
            .first()
            .and_then(|&a| self.overrides.get(&(fixture.universe, a)));
        let rule = if hand.is_some() {
            MixRule::ByHand
        } else {
            mix.rule
        };
        // Every contribution counts in a sum or an average, unless an effect
        // after the mix gives the value.
        let all_count = mix.combines() && !mix.by_hand && mix.winner == mix.mixed;
        let mut sources: Vec<FlowSource> = mix
            .sources
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let (state, counts) = match hand {
                    Some(_) if !c.after => (RowState::ByHandWins, false),
                    Some(_) => (mix.state_of(i), false),
                    None => (mix.state_of(i), all_count || mix.winner == Some(i)),
                };
                FlowSource {
                    kind: c.kind,
                    name: c.name.to_string(),
                    group: c.via.map(|v| v.group.to_string()),
                    channel: c.via.map(|v| v.channel.to_string()),
                    sent: c.sent,
                    level: c.level,
                    counts,
                    key: c
                        .row()
                        .filter(|_| !c.after)
                        .map(|(kind, name, via)| RowKey::new(kind, name, via)),
                    state,
                    changed: Some(c.order),
                    after_mix: c.after,
                }
            })
            .collect();
        // A muted source keeps its row and its place, once per row.
        // @req FR-1284
        for c in &mix.muted {
            let key = c
                .row()
                .filter(|_| !c.after)
                .map(|(kind, name, via)| RowKey::new(kind, name, via));
            if key.is_some() && sources.iter().any(|s| s.key == key) {
                continue;
            }
            sources.push(FlowSource {
                kind: c.kind,
                name: c.name.to_string(),
                group: c.via.map(|v| v.group.to_string()),
                channel: c.via.map(|v| v.channel.to_string()),
                sent: c.sent,
                level: c.level,
                counts: false,
                key,
                state: RowState::Muted,
                changed: Some(c.order),
                after_mix: c.after,
            });
        }
        let silent: Vec<FlowSource> = connected
            .iter()
            .filter(|row| !sources.iter().any(|s| s.key.as_ref() == Some(*row)))
            .map(|row| FlowSource {
                kind: match row.kind {
                    RowKind::Scenes => SourceKind::Scene,
                    RowKind::Control => SourceKind::Control,
                    RowKind::GroupFader => SourceKind::GroupFader,
                    RowKind::Effect => SourceKind::Effect,
                },
                name: if row.kind == RowKind::Scenes {
                    "Scenes".to_string()
                } else {
                    row.name.clone()
                },
                group: row.group.clone(),
                channel: row.channel.clone(),
                sent: 0.0,
                level: 0.0,
                counts: false,
                key: Some(row.clone()),
                state: RowState::NotSending,
                changed: None,
                after_mix: false,
            })
            .collect();
        sources.extend(silent);
        // Set by hand on top, then the rows in their order, then what acts
        // after the mix.
        sources.sort_by(|a, b| {
            let part = |s: &FlowSource| match (&s.key, s.after_mix) {
                (_, true) => 2,
                (Some(_), false) => 1,
                (None, false) => 0,
            };
            part(a).cmp(&part(b)).then_with(|| match (&a.key, &b.key) {
                (Some(a), Some(b)) => {
                    mix.by_order((a.kind, &a.name, a.via()), (b.kind, &b.name, b.via()))
                }
                _ => Ordering::Equal,
            })
        });
        if let Some(set) = hand {
            let level = f32::from(set.value) / 255.0 * 100.0;
            sources.insert(
                0,
                FlowSource {
                    kind: SourceKind::ByHand,
                    name: String::new(),
                    group: None,
                    channel: None,
                    sent: level,
                    level,
                    counts: true,
                    key: None,
                    state: RowState::Counts,
                    changed: Some(set.order),
                    after_mix: false,
                },
            );
        }
        let processing = match (hand, mix.winner) {
            (None, Some(w)) => mix.sources[w].via.map(|v| FlowProcessing {
                group: v.group.to_string(),
                channel: v.channel.to_string(),
                processing: v.processing,
            }),
            _ => None,
        };
        FlowChannel {
            attribute: mix.attribute,
            rule,
            mix_rule: mix.chosen,
            default_rule: mix.chosen == self.mix_defaults.of(mix.attribute),
            channel_type: ChannelType::of(mix.attribute),
            sources,
            processing,
            masters: self.masters_of(at, fixture, mix.attribute, virtual_output),
            level: mix.level.map(|l| l.0),
            virtual_output: virtual_output.filter(|_| mix.attribute == Attribute::Intensity),
            universe: fixture.universe,
            addresses,
            dmx,
        }
    }

    /// The masters that change `attribute` of `fixture`, which stands at the
    /// place `at` of the patch. The masters of the whole fixture stand on its
    /// Intensity; a colour names the virtual one, at `virtual_output`.
    // @req FR-1585, FR-1606, FR-1608
    fn masters_of(
        &self,
        at: usize,
        fixture: &Fixture,
        attribute: Attribute,
        virtual_output: Option<f32>,
    ) -> Vec<FlowMaster> {
        // @req FR-1601, FR-1602
        let mut masters = Vec::new();
        let light = attribute == Attribute::Intensity;
        if light {
            let (muted, not_soloed, soloed) = self.darkness(fixture.id);
            if muted {
                masters.push(FlowMaster::Muted);
            }
            if not_soloed {
                masters.push(FlowMaster::NotSoloed);
            }
            if soloed {
                masters.push(FlowMaster::Solo);
            }
        }
        masters.extend(self.connected_masters(at, attribute));
        if let Some(percent) = virtual_output.filter(|_| is_additive(attribute)) {
            masters.push(FlowMaster::Intensity { percent });
        }
        if light {
            masters.push(FlowMaster::GrandMaster {
                percent: self.grand_master.0,
            });
            if self.blackout {
                masters.push(FlowMaster::Blackout);
            }
        }
        if self.flash_holds(fixture.id, attribute) {
            masters.push(FlowMaster::Flash);
        }
        if self.located.contains(&fixture.id) {
            masters.push(FlowMaster::Locate);
        }
        if self.frozen.is_some() {
            masters.push(FlowMaster::Frozen);
        }
        masters
    }
}

/// The output of a send at `now`: its processed value, gliding from the
/// output at its last change over the smoothing time (FR-364).
// @req FR-364
pub(super) fn glide(send: &GroupSend, processing: Processing, now: Instant) -> f32 {
    let target = processing.shape(send.level);
    let time = Duration::from_millis(u64::from(processing.smooth_ms));
    let elapsed = now.saturating_duration_since(send.start);
    if time.is_zero() || elapsed >= time {
        return target;
    }
    let progress = elapsed.as_secs_f32() / time.as_secs_f32();
    send.from + (target - send.from) * progress
}

fn toggle(list: &mut Vec<MuteTarget>, target: MuteTarget, on: bool) {
    list.retain(|t| *t != target);
    if on {
        list.push(target);
    }
}

/// Every attribute, for names of implicit group channels.
pub(super) const ALL_ATTRIBUTES: [Attribute; 24] = [
    Attribute::Intensity,
    Attribute::Red,
    Attribute::Green,
    Attribute::Blue,
    Attribute::White,
    Attribute::Zoom,
    Attribute::Focus,
    Attribute::Iris,
    Attribute::Gobo,
    Attribute::Pan,
    Attribute::Tilt,
    Attribute::ColorWheel,
    Attribute::Prism,
    Attribute::Shutter,
    Attribute::Amber,
    Attribute::Lime,
    Attribute::UV,
    Attribute::Cyan,
    Attribute::Magenta,
    Attribute::Yellow,
    Attribute::ColorTemperature,
    Attribute::Frost,
    Attribute::GoboRotation,
    Attribute::PrismRotation,
];
