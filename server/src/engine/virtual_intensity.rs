//! The virtual Intensity of fixtures that have additive colours and no
//! Intensity channel (ADR-0186). It is mixed like any fixture channel and has
//! no address; the masters stage scales the colours by it.

use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

use super::{
    Attribute, CHANNELS, ChannelDetail, Engine, Fixture, FixtureId, Frame, MixMode, Value,
};
use crate::shared::KeyMap;

/// Whether more of `attribute` adds light of its colour.
// @req FR-1606
pub(super) fn is_additive(attribute: Attribute) -> bool {
    matches!(
        attribute,
        Attribute::Red
            | Attribute::Green
            | Attribute::Blue
            | Attribute::White
            | Attribute::Amber
            | Attribute::Lime
            | Attribute::UV
    )
}

impl Fixture {
    /// Whether the fixture has an additive colour and no Intensity channel.
    // @req FR-1605
    pub(super) fn has_virtual_intensity(&self) -> bool {
        !self.channels.contains(&Attribute::Intensity)
            && self.channels.iter().any(|&a| is_additive(a))
    }

    /// Every attribute of the fixture with the offset of its channel: first
    /// the virtual Intensity, which has none, then the channels as patched.
    /// Whoever asks what a fixture has asks here or [`Fixture::has`].
    // @req FR-1605, FR-1607, FR-1608
    pub(super) fn slots(&self) -> impl Iterator<Item = (Option<usize>, Attribute)> + '_ {
        let first = self
            .has_virtual_intensity()
            .then_some((None, Attribute::Intensity));
        let patched = self.channels.iter().enumerate();
        first
            .into_iter()
            .chain(patched.map(|(offset, &a)| (Some(offset), a)))
    }

    /// The attributes of [`Fixture::slots`].
    pub(super) fn attributes(&self) -> impl Iterator<Item = Attribute> + '_ {
        self.slots().map(|(_, attribute)| attribute)
    }

    /// Whether the fixture has `attribute`, as a channel or virtually.
    // @req FR-1607
    pub(super) fn has(&self, attribute: Attribute) -> bool {
        self.channels.contains(&attribute)
            || (attribute == Attribute::Intensity && self.has_virtual_intensity())
    }
}

/// What the virtual Intensity makes of the value at one address.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Dimmed {
    /// The share (0 to 1) it leaves.
    share: f32,
    /// The mixed value before it was rounded into the frame, so that the
    /// output is rounded once; below 0 if nothing sends to the address.
    exact: f32,
}

impl Dimmed {
    /// The value as it is in the frame.
    pub(super) const FULL: Self = Self {
        share: 1.0,
        exact: -1.0,
    };
}

/// What the virtual Intensity makes of each address, by universe; a universe
/// that is not listed is at full. Of fixtures at the same address the one
/// whose value is sent counts.
#[derive(Clone, Debug, Default)]
pub(super) struct Dimmers(BTreeMap<u16, Box<[Dimmed; CHANNELS]>>);

impl Dimmers {
    /// Notes the Intensity among the `levels` of `fixture` that are written
    /// to the frame; it is at full while nothing sends to it or `full` holds
    /// it there.
    // @req FR-1605, FR-1606
    pub(super) fn set(
        &mut self,
        fixture: &Fixture,
        details: &[ChannelDetail],
        levels: &KeyMap<Attribute, (f32, u64)>,
        full: bool,
    ) {
        let share = match levels.get(&Attribute::Intensity) {
            Some(&(level, _)) if !full && level < 100.0 && fixture.has_virtual_intensity() => {
                level.max(0.0) / 100.0
            }
            _ => 1.0,
        };
        if share >= 1.0 && !self.0.contains_key(&fixture.universe) {
            return;
        }
        let dimmed = self
            .0
            .entry(fixture.universe)
            .or_insert_with(|| Box::new([Dimmed::FULL; CHANNELS]));
        let base = usize::from(fixture.address) - 1;
        for (offset, &attribute) in fixture.channels.iter().enumerate() {
            dimmed[base + offset] = if share < 1.0 && is_additive(attribute) {
                let wide = details
                    .iter()
                    .any(|d| d.fine_of.map(usize::from) == Some(offset));
                let most = if wide { 65535.0 } else { 255.0 };
                let exact = levels
                    .get(&attribute)
                    .map_or(-1.0, |l| l.0.clamp(0.0, 100.0) / 100.0 * most);
                Dimmed { share, exact }
            } else {
                Dimmed::FULL
            };
        }
    }

    /// The addresses of `universe`. Whoever applies one puts [`Dimmed::FULL`]
    /// in its place, so that it acts once where fixtures overlap.
    pub(super) fn universe(&mut self, universe: u16) -> Option<&mut [Dimmed; CHANNELS]> {
        self.0.get_mut(&universe).map(|dimmed| &mut **dimmed)
    }
}

/// The values of a frame before the masters, and what the virtual Intensity
/// leaves of them.
#[derive(Clone, Debug, Default)]
pub(super) struct Mixed {
    pub(super) frame: Frame,
    pub(super) dimmers: Dimmers,
}

/// Multiplies the value at `at`, with its fine part at `fine` as one 16-bit
/// value (ADR-0044), by `factor` and by what the virtual Intensity leaves.
// @req FR-1606
pub(super) fn scale(
    data: &mut [u8; CHANNELS],
    at: usize,
    fine: Option<usize>,
    factor: f32,
    dimmed: Dimmed,
) {
    let factor = factor * dimmed.share;
    if factor >= 1.0 {
        return;
    }
    let scaled = |held: f32| {
        // A value set on the address itself is not the one that was mixed.
        let mixed = dimmed.exact.round() == held;
        ((if mixed { dimmed.exact } else { held }) * factor).round()
    };
    if let Some(fine) = fine {
        let wide = scaled(f32::from(u16::from_be_bytes([data[at], data[fine]]))) as u16;
        [data[at], data[fine]] = wide.to_be_bytes();
    } else {
        data[at] = scaled(f32::from(data[at])) as u8;
    }
}

impl Engine {
    /// The level that `attribute` of a fixture has while no scene and no
    /// unnamed change sets it: 100 % for a virtual Intensity.
    // @req FR-1605
    pub(super) fn unset_level(&self, (id, attribute): (FixtureId, Attribute)) -> f32 {
        let full = attribute == Attribute::Intensity
            && self
                .fixtures
                .iter()
                .any(|f| f.id == id && f.has_virtual_intensity());
        if full { 100.0 } else { 0.0 }
    }

    /// The level of a channel that nothing sends to: its starting value, or
    /// 100 % for a virtual Intensity.
    // @req FR-1605
    pub(super) fn resting_level(&self, fixture: &Fixture, attribute: Attribute) -> f32 {
        match fixture.slots().find(|&(_, a)| a == attribute) {
            Some((None, _)) => 100.0,
            Some((Some(offset), _)) => self
                .details
                .get(&fixture.id)
                .and_then(|details| details.get(offset))
                .map_or(0.0, |d| f32::from(d.default) / 255.0 * 100.0),
            None => 0.0,
        }
    }

    /// Whether locate holds the virtual Intensity of `fixture` at full, over
    /// the masters, as it holds an Intensity channel (FR-214).
    pub(super) fn held_full(&self, fixture: &Fixture) -> bool {
        self.located.contains(&fixture.id) && fixture.has_virtual_intensity()
    }

    /// The level of the virtual Intensity of `fixture` before the masters:
    /// that of a held flash, or `mixed`.
    pub(super) fn virtual_level(
        &self,
        fixture: &Fixture,
        mixed: Option<f32>,
        flashes: &HashMap<(FixtureId, Attribute), Value>,
    ) -> f32 {
        flashes
            .get(&(fixture.id, Attribute::Intensity))
            .map(|flash| flash.level.0)
            .or(mixed)
            .unwrap_or(100.0)
            .clamp(0.0, 100.0)
    }

    /// What the virtual Intensity of `fixture`, at the place `at` of the
    /// patch and at `level` before the masters, leaves of the colours, in
    /// percent.
    // @req FR-1606, FR-1608
    pub(super) fn virtual_output(&self, at: usize, fixture: &Fixture, level: f32) -> f32 {
        if self.blackout {
            return 0.0;
        }
        if self.frozen.is_some()
            && let Some(&held) = self.frozen_virtual.get(&fixture.id)
        {
            return held;
        }
        self.live_virtual_output(at, fixture, level)
    }

    fn live_virtual_output(&self, at: usize, fixture: &Fixture, level: f32) -> f32 {
        if self.held_full(fixture) {
            return 100.0;
        }
        level * self.master_factor(fixture.id) * self.virtual_masters(at)
    }

    /// The output of every virtual Intensity at `now`, for freeze to hold.
    pub(super) fn virtual_outputs(&self, now: Instant) -> BTreeMap<FixtureId, f32> {
        let flashes = self.flash_values(now);
        let mut tables = self.prepare(MixMode::Frame, now);
        let mut found = BTreeMap::new();
        for (at, fixture) in self.fixtures.iter().enumerate() {
            if !fixture.has_virtual_intensity() {
                continue;
            }
            let mixed = self
                .mix_fixture(fixture, &mut tables, MixMode::Frame, now)
                .into_iter()
                .find(|mix| mix.attribute == Attribute::Intensity)
                .and_then(|mix| mix.level)
                .map(|(level, _)| level);
            let level = self.virtual_level(fixture, mixed, &flashes);
            found.insert(fixture.id, self.live_virtual_output(at, fixture, level));
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{GroupChannelKind, Percent};

    /// An RGB fixture at address 1 in the group "Wash".
    fn wash() -> (Engine, FixtureId) {
        let mut engine = Engine::new();
        let types = crate::library::generic();
        let (par, mode) = types
            .iter()
            .flat_map(|t| t.modes.iter().map(move |m| (t, m)))
            .find(|(_, m)| m.channels[..] == [Attribute::Red, Attribute::Green, Attribute::Blue])
            .expect("a generic RGB fixture");
        let id = engine.add_fixture("PAR", par, &mode.name, 1, 1).unwrap();
        engine.save_group("Wash", &[id]).unwrap();
        (engine, id)
    }

    /// The client lists group channels by name, so that two of one name break it.
    // @req FR-1607
    #[test]
    fn an_own_group_channel_named_intensity_stays_the_only_one() {
        let (mut engine, _) = wash();
        engine.create_group_channel("Wash", "Other").unwrap();
        engine.groups[0].channels[0].name = "Intensity".into();

        let found = engine.group_channels("Wash").unwrap();

        let kinds: Vec<GroupChannelKind> = found
            .iter()
            .filter(|c| c.name == "Intensity")
            .map(|c| c.kind)
            .collect();
        assert_eq!(kinds, [GroupChannelKind::Own]);
    }

    // @req FR-1606, FR-339
    #[test]
    fn it_scales_the_mixed_value_and_a_channel_set_by_hand() {
        let (mut engine, id) = wash();
        engine.set(&[id], Attribute::Red, Percent(70.0));
        engine.set(&[id], Attribute::Intensity, Percent(40.0));
        let red = |engine: &Engine| engine.frame_at(Instant::now()).universe(1)[0];
        assert_eq!(red(&engine), 71, "28 % of 255, rounded once");

        engine.set_channel(1, 1, 200).unwrap();
        assert_eq!(red(&engine), 80);
    }
}
