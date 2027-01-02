//! The virtual Intensity of fixtures that have additive colours and no
//! Intensity channel (ADR-0186). It is mixed like any fixture channel and has
//! no address; the masters stage scales the colours by it.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::{Duration, Instant};

use super::light_fades::Key;
use super::{
    Attribute, CHANNELS, ChannelDetail, Engine, Fixture, FixtureId, Frame, MixMode, Scene, Value,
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

impl Engine {
    /// Whether the channel is a virtual Intensity.
    // @req FR-1605
    pub(super) fn is_virtual(&self, (id, attribute): Key) -> bool {
        attribute == Attribute::Intensity
            && self
                .fixtures
                .iter()
                .any(|f| f.id == id && f.has_virtual_intensity())
    }

    /// The level that a channel shows while nothing at all sends to it: 100 %
    /// for a virtual Intensity. It is not a value to store or to fade from.
    // @req FR-1605
    pub(super) fn unset_level(&self, key: Key) -> f32 {
        if self.is_virtual(key) { 100.0 } else { 0.0 }
    }

    /// Where the fade of a channel to a new value starts at `now`; `None` for
    /// a virtual Intensity without a value, which is at no level.
    // @req FR-1605
    pub(super) fn fade_start(&self, key: Key, now: Instant) -> Option<f32> {
        let set = self.values.contains_key(&key) || !self.is_virtual(key);
        set.then(|| self.current(key, now))
    }

    /// The virtual Intensities whose look `scene` holds, and whether it has a
    /// value for them or holds them as "not set".
    // @req FR-1633
    pub(super) fn virtual_looks(&self, scene: &Scene) -> Vec<(Key, bool)> {
        let virtuals = self.fixtures.iter().filter(|f| f.has_virtual_intensity());
        let mut found = Vec::new();
        for id in virtuals.map(|f| f.id).filter(|&id| scene.holds_look(id)) {
            let mut values = scene.values.iter();
            let set = values.any(|v| v.fixture == id && v.attribute == Attribute::Intensity);
            found.push(((id, Attribute::Intensity), set));
        }
        found
    }

    /// The virtual Intensities that the looks of `scene` hold as "not set" and
    /// that have a value, but not one that the operator set since the start.
    // @req FR-1633
    pub(super) fn ended_intensities(&self, scene: &Scene) -> Vec<Key> {
        let looks = self.virtual_looks(scene).into_iter();
        looks
            .filter(|&(key, set)| !set && self.values.contains_key(&key))
            .map(|(key, _)| key)
            .filter(|key| !self.set_by_operator.contains(key))
            .collect()
    }

    /// Ends these values with the recall of `scene`; the time it takes.
    // @req FR-1633, FR-1634
    pub(super) fn end_intensities(&mut self, scene: &Scene, at_once: bool) -> Duration {
        let ended = self.ended_intensities(scene);
        if ended.is_empty() {
            return Duration::ZERO;
        }
        for key in ended {
            self.unset(key);
        }
        let split = self.look_split(scene, at_once);
        split.delay + split.fade
    }

    /// Takes the value of a channel back.
    // @req FR-1605
    pub(super) fn unset(&mut self, key: Key) {
        self.values.remove(&key);
        self.origins.remove(&key);
        self.fades.remove(&key);
        self.set_by_operator.remove(&key);
    }

    /// The channels that the rows of the fader or knob `name` reach.
    pub(super) fn reached(&self, name: &str) -> BTreeSet<Key> {
        let mut found = BTreeSet::new();
        let controls = self
            .all_controls()
            .filter(|c| c.name == name && c.is_level());
        for row in controls.flat_map(|c| &c.rows) {
            match (&row.drive, &row.target) {
                (&RowDrive::Attribute { attribute }, target) => {
                    let fixtures = self.row_fixtures(target).into_iter();
                    found.extend(fixtures.map(|id| (id, attribute)));
                }
                (RowDrive::Value, Link::GroupChannel { group, channel }) => {
                    let routes = self.send_routes(group, channel);
                    let routes = routes.iter();
                    found.extend(routes.filter_map(|r| Some((r.fixture, r.attribute?))));
                }
                (RowDrive::Value, &Link::Channel { universe, channel }) => {
                    found.extend(self.fixture_channel(universe, channel));
                }
                _ => {}
            }
        }
        found
    }

    /// Whether "not set" is a state of its own for the fader or knob `name`:
    /// whether a row of it drives a virtual Intensity. Other faders that were
    /// never moved stand where their channels are.
    // @req FR-1633
    pub(super) fn can_be_unset(&self, name: &str) -> bool {
        self.reached(name).into_iter().any(|k| self.is_virtual(k))
    }

    /// The level set on a channel, without fades; for one that a crossfader
    /// holds part of the way, what it gives with the other sources.
    pub(super) fn set_level(&self, key: Key) -> Option<f32> {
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
        engine.unset((id, Attribute::Intensity));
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

        engine.unset((id, Attribute::Intensity));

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
        assert!(engine.sends.is_empty() && engine.control_sent.is_empty());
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

    /// Most frames have no such fade, so they may hold nothing of it.
    // @req FR-1634
    #[test]
    fn a_channel_has_an_entry_only_while_it_fades_from_mix_to_mix() {
        let now = Instant::now();
        let (mut engine, _) = held_wash(now);
        assert!(engine.light_fades.is_empty());

        engine.recall_scene("Look", now).unwrap();
        assert_eq!(engine.light_fades.len(), 1);
        engine.tick(now + Duration::from_millis(1000));
        assert_eq!(engine.light_fades.len(), 1);

        engine.tick(now + Duration::from_millis(2000));
        assert!(engine.light_fades.is_empty());
        assert_light(&engine, now + Duration::from_millis(2000), 40.0);
    }

    /// A show that is saved with its Default scene, as each show is.
    // @req FR-1633, FR-1126
    #[test]
    fn the_default_scene_ends_a_level_from_before_a_restart() {
        let now = Instant::now();
        let (mut engine, id) = wash();
        let key = (id, Attribute::Intensity);
        engine.set(&[id], Attribute::Red, Percent(100.0));
        engine.load_scene_state(false);
        engine.set(&[id], Attribute::Intensity, Percent(40.0));
        // A loaded level knows neither a scene nor the operator.
        engine.set_by_operator.clear();
        assert!(!engine.origins.contains_key(&key));

        engine
            .recall(crate::engine::DEFAULT_SCENE, now, true)
            .unwrap();

        assert_light(&engine, now, 100.0);
        assert!(!engine.values.contains_key(&key));
    }
}
