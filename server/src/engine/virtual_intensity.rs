//! The virtual Intensity of fixtures that have additive colours and no
//! Intensity channel (ADR-0186). It is mixed like any fixture channel and has
//! no address; the masters stage scales the colours by it.

use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

use super::{
    Attribute, CHANNELS, ChannelDetail, Curve, Engine, Fade, Fixture, FixtureId, Frame, MixMode,
    Scene, SceneValue, Split, Value, fade_point, split_of,
};
use crate::layouts::{Link, RowDrive};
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

/// What the scenes and unnamed changes send to a channel, or a fader to all
/// that it drives: `level`, of which the `share` (0 to 1) counts over what the
/// other sources give.
///
/// A channel without a value is at 0, which every fade can start from or end
/// at. A virtual Intensity without a value is not at any level: the other
/// sources decide, and 100 % is only what it gives without them. So a fade
/// between no value and a value moves the share, not the level. The same holds
/// for a fader that reaches a virtual Intensity. Everywhere else the share is 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Point {
    pub(super) level: f32,
    pub(super) share: f32,
}

impl Point {
    pub(super) const fn full(level: f32) -> Self {
        Point { level, share: 1.0 }
    }

    /// The point after `way` (0 to 1) of a fade to `to`; what it adds to the
    /// light changes evenly.
    pub(super) fn towards(self, to: Self, way: f32) -> Self {
        let share = self.share + (to.share - self.share) * way;
        if share <= 0.0 {
            return Point { share: 0.0, ..to };
        }
        let (from, end) = (self.level * self.share, to.level * to.share);
        Point {
            level: (from + (end - from) * way) / share,
            share,
        }
    }
}

impl Fade {
    /// The point at `now` of the fade to a value of `to`.
    pub(super) fn at(&self, to: f32, now: Instant) -> Point {
        let elapsed = now.saturating_duration_since(self.start);
        let way = |from, to| fade_point(from, to, self.delay, self.duration, self.curve, elapsed);
        if self.from.share >= 1.0 && self.share >= 1.0 {
            return Point::full(way(self.from.level, to));
        }
        let end = Point {
            level: to,
            share: self.share,
        };
        self.from.towards(end, way(0.0, 1.0))
    }
}

impl Engine {
    /// Whether the channel is a virtual Intensity.
    // @req FR-1605
    pub(super) fn is_virtual(&self, (id, attribute): (FixtureId, Attribute)) -> bool {
        attribute == Attribute::Intensity
            && self
                .fixtures
                .iter()
                .any(|f| f.id == id && f.has_virtual_intensity())
    }

    /// The level that a channel shows while nothing at all sends to it: 100 %
    /// for a virtual Intensity. It is not a value to store or to fade from;
    /// see [`Point`].
    // @req FR-1605
    pub(super) fn unset_level(&self, key: (FixtureId, Attribute)) -> f32 {
        if self.is_virtual(key) { 100.0 } else { 0.0 }
    }

    /// What a channel without a value is sent: 0, or nothing for a virtual
    /// Intensity.
    // @req FR-1605
    pub(super) fn neutral(&self, key: (FixtureId, Attribute)) -> Option<Point> {
        (!self.is_virtual(key)).then_some(Point::full(0.0))
    }

    /// What scenes and unnamed changes send to a channel at `now`, with its
    /// fade, and the order of it; also a value that was taken back and still
    /// fades out.
    pub(super) fn sent_point(
        &self,
        key: (FixtureId, Attribute),
        now: Instant,
    ) -> Option<(Point, u64)> {
        let fade = self.fades.get(&key);
        if let Some(value) = self.values.get(&key) {
            let point = match fade {
                Some(fade) if fade.order == value.order => fade.at(value.level.0, now),
                _ => Point::full(value.level.0),
            };
            return Some((point, value.order));
        }
        let fade = fade.filter(|f| f.share <= 0.0)?;
        let point = fade.at(fade.from.level, now);
        (point.share > 0.0).then_some((point, fade.order))
    }

    /// The same without running fades.
    pub(super) fn set_point(&self, key: (FixtureId, Attribute)) -> Option<(Point, u64)> {
        let value = self.values.get(&key)?;
        let share = match self.fades.get(&key) {
            Some(fade) if fade.order == value.order => fade.share,
            _ => 1.0,
        };
        let level = value.level.0;
        Some((Point { level, share }, value.order))
    }

    /// What a channel is sent at `now`; `None` for a virtual Intensity
    /// without a value.
    // @req FR-1605
    pub(super) fn point(&self, key: (FixtureId, Attribute), now: Instant) -> Option<Point> {
        self.sent_point(key, now)
            .map(|(point, _)| point)
            .or_else(|| self.neutral(key))
    }

    /// Where a fade of a channel to `level` starts at `now`.
    // @req FR-1605
    pub(super) fn fade_start(
        &self,
        key: (FixtureId, Attribute),
        level: f32,
        now: Instant,
    ) -> Point {
        self.point(key, now).unwrap_or(Point { level, share: 0.0 })
    }

    /// Takes the value of a channel back at `at`; over `fade` it leaves the
    /// channel to the other sources.
    // @req FR-1605
    pub(super) fn fade_out(&mut self, key: (FixtureId, Attribute), fade: Duration, at: Instant) {
        let split = Split {
            delay: Duration::ZERO,
            fade,
        };
        self.fade_out_in(key, split, Curve::Linear, at);
    }

    /// The same after a delay and along a curve.
    fn fade_out_in(
        &mut self,
        key: (FixtureId, Attribute),
        Split { delay, fade }: Split,
        curve: Curve,
        at: Instant,
    ) {
        let sent = self.sent_point(key, at);
        self.values.remove(&key);
        self.origins.remove(&key);
        self.fades.remove(&key);
        if let Some((from, order)) = sent
            && !(delay + fade).is_zero()
        {
            self.fades.insert(
                key,
                Fade {
                    from,
                    share: 0.0,
                    start: at,
                    delay,
                    duration: fade,
                    curve,
                    order,
                },
            );
        }
    }

    /// The virtual Intensities that `scene` holds as "not set" by the look of
    /// their fixture, and that have a value from an earlier scene.
    // @req FR-1633
    pub(super) fn ended_intensities(&self, scene: &Scene) -> Vec<(FixtureId, Attribute)> {
        self.fixtures
            .iter()
            .filter(|f| f.has_virtual_intensity() && scene.holds_look(f.id))
            .map(|f| (f.id, Attribute::Intensity))
            .filter(|key| self.origins.contains_key(key))
            .filter(|&(id, attribute)| {
                let mut values = scene.values.iter();
                !values.any(|v| v.fixture == id && v.attribute == attribute)
            })
            .collect()
    }

    /// Ends these values with the recall of `scene`; the time it takes.
    // @req FR-1633, FR-1634
    pub(super) fn end_intensities(
        &mut self,
        scene: &Scene,
        now: Instant,
        at_once: bool,
    ) -> Duration {
        let ended = self.ended_intensities(scene);
        if ended.is_empty() {
            return Duration::ZERO;
        }
        let fade = at_once.then_some(Duration::ZERO);
        let split = match fade.or_else(|| self.recall_override()) {
            Some(fade) => Split {
                delay: Duration::ZERO,
                fade,
            },
            None => split_of(scene, Attribute::Intensity),
        };
        for key in ended {
            self.fade_out_in(key, split, scene.timing.curve, now);
        }
        split.delay + split.fade
    }

    /// Holds a value that a crossfader ends at the point `way` (0 to 1) from
    /// `from` to no value. It keeps its scene and its order, so that it does
    /// not come before a source that was changed later.
    // @req FR-1634
    pub(super) fn fade_share_out(
        &mut self,
        key: (FixtureId, Attribute),
        from: Point,
        way: f32,
        now: Instant,
    ) {
        let (Some(origin), Some(value)) = (self.origins.get(&key).cloned(), self.values.get(&key))
        else {
            return;
        };
        let order = value.order;
        let point = from.towards(Point { share: 0.0, ..from }, way);
        // At the end of the way the value stays, without effect, until the
        // recall ends it or the crossfader comes back.
        let share = point.share.max(f32::MIN_POSITIVE);
        self.put_share(key, Point { share, ..from }, order, &origin, now);
    }

    /// Whether "not set" is a state of its own for the fader or knob `name`:
    /// whether a row of it drives a virtual Intensity. Other faders that were
    /// never moved stand where their channels are.
    // @req FR-1633
    pub(super) fn can_be_unset(&self, name: &str) -> bool {
        self.all_controls()
            .filter(|c| c.name == name && c.is_level())
            .flat_map(|c| &c.rows)
            .any(|row| match (&row.drive, &row.target) {
                (&RowDrive::Attribute { attribute }, target) => self
                    .row_fixtures(target)
                    .into_iter()
                    .any(|id| self.is_virtual((id, attribute))),
                (RowDrive::Value, Link::GroupChannel { group, channel }) => self
                    .send_routes(group, channel)
                    .iter()
                    .any(|r| r.attribute.is_some_and(|a| self.is_virtual((r.fixture, a)))),
                _ => false,
            })
    }

    /// The share with which all that the fader or knob `name` sends counts.
    // @req FR-1634
    pub(super) fn control_share(&self, name: &str) -> f32 {
        self.control_points.get(name).map_or(1.0, |p| p.share)
    }

    /// What the fader or knob `name` sends; `None` if it was never moved.
    // @req FR-1634
    pub(super) fn control_point(&self, name: &str) -> Option<Point> {
        let partly = self.control_points.get(name).copied();
        partly.or_else(|| self.control_level(name).map(Point::full))
    }

    /// Forgets the values that have faded out.
    // @req FR-1605
    pub(super) fn end_fades_out(&mut self, now: Instant) {
        let over = |f: &Fade| {
            f.share <= 0.0 && now.saturating_duration_since(f.start) >= f.delay + f.duration
        };
        if self.fades.values().any(over) {
            self.fades.retain(|_, fade| !over(fade));
        }
    }

    /// Holds a virtual Intensity part of the way from no value to the one of
    /// `scene`, as a crossfader does; without a share it has no value.
    // @req FR-1605, FR-116
    pub(super) fn put_share(
        &mut self,
        key: (FixtureId, Attribute),
        point: Point,
        order: u64,
        scene: &str,
        now: Instant,
    ) {
        if point.share <= 0.0 {
            self.fade_out(key, Duration::ZERO, now);
            return;
        }
        let (fixture, attribute) = key;
        let level = point.level;
        let value = SceneValue {
            fixture,
            attribute,
            level,
        };
        self.put(&value, order, scene);
        if point.share < 1.0 {
            self.fades.insert(
                key,
                Fade {
                    from: point,
                    share: point.share,
                    start: now,
                    delay: Duration::ZERO,
                    duration: Duration::ZERO,
                    curve: Curve::Linear,
                    order,
                },
            );
        }
    }

    /// Whether a crossfader holds the value of a channel part of the way.
    pub(super) fn partly_set(&self, key: (FixtureId, Attribute)) -> bool {
        self.set_point(key)
            .is_some_and(|(point, _)| point.share < 1.0)
    }

    pub(super) fn any_partly_set(&self) -> bool {
        self.fades
            .iter()
            .any(|(&key, fade)| fade.share < 1.0 && self.partly_set(key))
    }

    /// The level set on a channel, without fades; for one that is partly set,
    /// what it gives with the other sources.
    pub(super) fn set_level(&self, key: (FixtureId, Attribute)) -> Option<f32> {
        if self.partly_set(key) {
            return self.level(key.0, key.1).map(|level| level.0);
        }
        self.values.get(&key).map(|value| value.level.0)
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

    /// A wash at full red that the group fader holds at 20 %, and the scene
    /// "Look" with an Intensity of 40 % and a fade of 2 s.
    fn held_wash(now: Instant) -> (Engine, FixtureId) {
        let (mut engine, id) = wash();
        engine.set(&[id], Attribute::Red, Percent(100.0));
        engine.set(&[id], Attribute::Intensity, Percent(40.0));
        engine
            .save_scene("Look", &[id], Duration::from_secs(2))
            .unwrap();
        engine.fade_out((id, Attribute::Intensity), Duration::ZERO, now);
        engine
            .set_group_channel_by_hand("Wash", "Intensity", Percent(20.0), now)
            .unwrap();
        (engine, id)
    }

    fn light(engine: &Engine, now: Instant) -> f32 {
        f32::from(engine.frame_at(now).universe(1)[0]) / 2.55
    }

    #[track_caller]
    fn assert_light(engine: &Engine, now: Instant, expected: f32) {
        let found = light(engine, now);
        assert!(
            (found - expected).abs() <= 1.0,
            "{found} %, not {expected} %"
        );
    }

    // @req FR-1605, FR-116
    #[test]
    fn a_crossfader_back_at_its_start_leaves_no_value() {
        let now = Instant::now();
        let (mut engine, id) = held_wash(now);
        let key = (id, Attribute::Intensity);
        engine.set_next_scene(1, Some("Look"), now).unwrap();

        engine.move_crossfader(1, Percent(50.0), now).unwrap();
        assert_light(&engine, now, 30.0);

        engine.move_crossfader(1, Percent(0.0), now).unwrap();
        assert_light(&engine, now, 20.0);
        assert!(!engine.values.contains_key(&key));
    }

    // @req FR-1605, FR-116
    #[test]
    fn a_value_part_of_the_way_is_stored_and_taken_on_as_the_light_shows_it() {
        let now = Instant::now();
        let (mut engine, id) = held_wash(now);
        engine.set_next_scene(1, Some("Look"), now).unwrap();
        engine.move_crossfader(1, Percent(50.0), now).unwrap();

        let name = engine.save_scene_as_new(now).unwrap();
        let stored = engine.scenes().iter().find(|s| s.name == name).unwrap();
        let level = stored
            .values
            .iter()
            .find(|v| v.fixture == id && v.attribute == Attribute::Intensity)
            .map(|v| v.level);
        assert_eq!(level, Some(30.0));

        engine.recall_scene("Look", now).unwrap();
        for (ms, expected) in [(0, 30.0), (1000, 35.0), (2000, 40.0)] {
            assert_light(&engine, now + Duration::from_millis(ms), expected);
        }
    }

    // @req FR-1605, FR-1125
    #[test]
    fn a_scene_at_full_is_modified_once_it_has_no_value() {
        let now = Instant::now();
        let (mut engine, id) = wash();
        engine.set(&[id], Attribute::Intensity, Percent(100.0));
        let name = engine.save_scene_as_new(now).unwrap();
        engine.recall_scene(&name, now).unwrap();
        assert!(!engine.scene_modified());

        engine.fade_out((id, Attribute::Intensity), Duration::ZERO, now);

        assert!(engine.scene_modified(), "another source could dim it now");
    }

    /// Adds the fader "Dim" with one row.
    fn add_dim(engine: &mut Engine, target: Link, drive: RowDrive, send: f32) {
        use crate::layouts::{COLUMNS, Control, ControlKind, Layout, LinkRow, Page, ROWS};
        let mut control = Control::new("Dim", ControlKind::Fader, 1, 1, 1, 3);
        control.rows = vec![LinkRow {
            target,
            drive,
            send,
        }];
        engine
            .set_layout(Layout {
                name: "Desk".into(),
                columns: COLUMNS,
                rows: ROWS,
                pages: vec![Page {
                    columns: None,
                    rows: None,
                    name: "Show".into(),
                    controls: vec![control],
                    left_out: Vec::new(),
                }],
            })
            .unwrap();
    }

    // @req FR-1605, FR-1122
    #[test]
    fn a_fader_never_moved_starts_from_the_light_of_another_source() {
        let now = Instant::now();
        let (mut engine, _) = held_wash(now);
        add_dim(
            &mut engine,
            Link::Group {
                name: "Wash".into(),
            },
            RowDrive::Attribute {
                attribute: Attribute::Intensity,
            },
            50.0,
        );
        let mut scene = engine.scenes()[0].clone();
        scene.values.clear();
        scene.looks.clear();
        scene.controls.insert("Dim".into(), 80.0);
        engine.restore_scenes(vec![scene]);

        engine.recall_scene("Look", now).unwrap();

        // Half is sent: the fader goes from 40 to 80 %.
        for (ms, expected) in [(0, 20.0), (1000, 30.0), (2000, 40.0)] {
            let at = now + Duration::from_millis(ms);
            engine.tick(at);
            assert_light(&engine, at, expected);
        }
    }

    // @req FR-1633, FR-1634
    #[test]
    fn a_fader_on_a_group_channel_can_be_not_set_too() {
        let now = Instant::now();
        let (mut engine, _) = held_wash(now);
        engine.release_group_channel("Wash", "Intensity").unwrap();
        let target = Link::GroupChannel {
            group: "Wash".into(),
            channel: "Intensity".into(),
        };
        add_dim(&mut engine, target, RowDrive::Value, 100.0);
        let name = engine.save_scene_as_new(now).unwrap();
        engine.set_control_level("Dim", 40.0);
        assert_light(&engine, now, 40.0);

        engine.recall_scene(&name, now).unwrap();

        for (ms, expected) in [(0, 40.0), (1000, 70.0), (2000, 100.0)] {
            let at = now + Duration::from_millis(ms);
            engine.tick(at);
            assert_light(&engine, at, expected);
        }
        assert_eq!(engine.control_level("Dim"), None);
        assert!(engine.sends.is_empty() && engine.control_points.is_empty());
    }

    // @req FR-1634
    #[test]
    fn a_fader_that_ends_does_not_come_before_a_later_source() {
        let now = Instant::now();
        let (mut engine, _) = held_wash(now);
        let target = Link::Group {
            name: "Wash".into(),
        };
        let attribute = Attribute::Intensity;
        add_dim(
            &mut engine,
            target,
            RowDrive::Attribute { attribute },
            100.0,
        );
        engine.mix_defaults.intensity = crate::engine::ChannelRule::Latest;
        let name = engine.save_scene_as_new(now).unwrap();
        engine.set_control_level("Dim", 80.0);
        engine
            .set_group_channel_by_hand("Wash", "Intensity", Percent(20.0), now)
            .unwrap();
        let mut scene = engine
            .scenes()
            .iter()
            .find(|s| s.name == name)
            .unwrap()
            .clone();
        // The group fader is not part of it, so that only "Dim" moves.
        scene.group_faders.clear();
        engine.restore_scenes(vec![scene]);

        engine.recall_scene(&name, now).unwrap();

        for ms in [0, 500, 1000, 1999, 2000] {
            let at = now + Duration::from_millis(ms);
            engine.tick(at);
            assert_light(&engine, at, 20.0);
        }
    }
}
