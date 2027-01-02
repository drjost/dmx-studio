//! Fades from one mix of a channel to another (FR-1634). Between "not set" and
//! a level a source has no level to fade from. So where a recall or crossfader
//! starts or ends sources of a virtual Intensity, the sources go to their goal
//! at once and the channel moves from the mix before to the mix after. All
//! other channels have no entry here.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use super::mixing::{Kept, Mode};
use super::{
    Attribute, Curve, Engine, FixtureId, RowKey, RowKind, Scene, Split, fade_point, split_of,
};

pub(super) type Key = (FixtureId, Attribute);

/// A row of a channel; `None` is the value set by hand.
pub(super) type Row = Option<RowKey>;

/// Whether the row is that of the look or of a value set by hand.
fn is_look(row: &Row) -> bool {
    row.as_ref().is_none_or(|r| r.kind == RowKind::Scenes)
}

#[derive(Clone, Copy, Debug)]
struct Timing {
    start: Instant,
    split: Split,
    curve: Curve,
}

impl Timing {
    fn end(&self) -> Instant {
        self.start + self.split.delay + self.split.fade
    }

    fn way(&self, now: Instant) -> f32 {
        let Split { delay, fade } = self.split;
        let elapsed = now.saturating_duration_since(self.start);
        fade_point(0.0, 1.0, delay, fade, self.curve, elapsed)
    }
}

/// How far (0 to 1) the light is from the mix before to the mix after.
#[derive(Clone, Copy, Debug)]
enum Way {
    Timed(Timing),
    /// Where a crossfader or an interrupted fade stands.
    Held(f32),
}

/// What one recall or crossfader changes on one channel. A later one lies on
/// top and moves on from the light that those below give.
#[derive(Clone, Debug)]
pub(super) struct Layer {
    moved: Vec<Row>,
    /// What the moved rows gave before.
    before: Vec<Kept>,
    /// What they give after.
    after: Vec<Kept>,
    way: Way,
    /// The crossfader that still moves it.
    crossfader: Option<u32>,
}

impl Layer {
    pub(super) fn way(&self, now: Instant) -> f32 {
        match &self.way {
            Way::Timed(timing) => timing.way(now),
            Way::Held(way) => *way,
        }
    }

    pub(super) fn is_timed(&self) -> bool {
        matches!(self.way, Way::Timed(_))
    }

    fn is_over(&self, now: Instant) -> bool {
        matches!(&self.way, Way::Timed(timing) if timing.end() <= now)
    }
}

/// The rows that the `layers` decide in the mix after the first `done` of
/// them, and what these rows give in it.
pub(super) fn mix_after(layers: &[Layer], done: usize) -> (Vec<&Row>, Vec<&Kept>) {
    let (past, next) = layers.split_at(done);
    let after = past.last().map(|l| (&l.moved, &l.after));
    let before = next.iter().map(|l| (&l.moved, &l.before));
    let (mut rows, mut sent): (Vec<&Row>, Vec<&Kept>) = (Vec::new(), Vec::new());
    for (moved, kept) in after.into_iter().chain(before) {
        sent.extend(kept.iter().filter(|k| !rows.contains(&&k.row)));
        rows.extend(moved);
    }
    (rows, sent)
}

/// The rows that differ: everything that is sent again has a new order.
fn moved_rows(a: &[Kept], b: &[Kept]) -> Vec<Row> {
    let orders = |kept: &[Kept], row: &Row| -> Vec<u64> {
        let of_row = kept.iter().filter(|k| k.row == *row);
        of_row.map(|k| k.order).collect()
    };
    let mut moved: Vec<Row> = Vec::new();
    for Kept { row, .. } in a.iter().chain(b) {
        if !moved.contains(row) && orders(a, row) != orders(b, row) {
            moved.push(row.clone());
        }
    }
    moved
}

fn of_rows(mut kept: Vec<Kept>, rows: &[Row]) -> Vec<Kept> {
    kept.retain(|k| rows.contains(&k.row));
    kept
}

impl Engine {
    /// The changes that are on their way on a channel, if there are any.
    pub(super) fn light_layers(&self, key: Key) -> Option<&[Layer]> {
        if self.light_fades.is_empty() {
            return None;
        }
        self.light_fades.get(&key).map(Vec::as_slice)
    }

    /// The fade of the Intensities of `scene` in a recall.
    pub(super) fn look_split(&self, scene: &Scene, at_once: bool) -> Split {
        let fade = if at_once {
            Some(Duration::ZERO)
        } else {
            self.recall_override()
        };
        fade.map_or_else(
            || split_of(scene, Attribute::Intensity),
            |fade| Split {
                delay: Duration::ZERO,
                fade,
            },
        )
    }

    /// The channels on which a recall of `scene` may start or end a source:
    /// the virtual Intensities it moves, all that its faders with "not set"
    /// reach, and those with a fade on its way.
    fn blended_channels(&self, scene: &Scene) -> BTreeSet<Key> {
        let mut keys: BTreeSet<Key> = self.light_fades.keys().copied().collect();
        keys.extend(self.virtual_looks(scene).into_iter().map(|(key, _)| key));
        for name in scene.control_names() {
            let reached = self.reached(name);
            if scene.unset_controls.contains(name) || reached.iter().any(|&k| self.is_virtual(k)) {
                keys.extend(reached);
            }
        }
        for fader in &scene.group_faders {
            let routes = self.send_routes(&fader.group, &fader.channel);
            let reached = routes
                .iter()
                .filter_map(|r| r.attribute.map(|a| (r.fixture, a)));
            keys.extend(reached.filter(|&key| self.is_virtual(key)));
        }
        keys
    }

    /// What the channels that `scene` may blend are sent now, for
    /// [`Engine::hold_mix`].
    pub(super) fn mix_before(&self, scene: &Scene, now: Instant) -> BTreeMap<Key, Vec<Kept>> {
        self.rows_at(&self.blended_channels(scene), Mode::Frame, now)
    }

    /// Recalls `scene` by `recall` and moves the light from the mix before it
    /// to the mix after it.
    // @req FR-1634
    pub(super) fn fade_mix<T>(
        &mut self,
        scene: &Scene,
        now: Instant,
        at_once: bool,
        recall: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let look = self.look_split(scene, at_once);
        let fade = if at_once {
            Duration::ZERO
        } else {
            self.recall_override()
                .unwrap_or(Duration::from_millis(u64::from(scene.fade_ms)))
        };
        let parts = Split {
            delay: Duration::ZERO,
            fade,
        };
        let cuts = (look.delay + look.fade + fade).is_zero();
        if cuts && self.light_fades.is_empty() {
            return recall(self);
        }
        let before = self.mix_before(scene, now);
        let done = recall(self);
        if before.is_empty() {
            return done;
        }
        let keys = before.keys().copied().collect();
        let mut after = self.clone();
        after.finish_fades(now);
        let goals = after.rows_at(&keys, Mode::Programmed, now);
        // What is changed from now on comes after the goals.
        self.order = after.order;
        self.start_fades(before, goals, now, |engine, key, moved| {
            let on_way = engine.light_fades.get(&key).into_iter().flatten();
            let held = on_way
                .flat_map(|l| &l.moved)
                .filter(|row| engine.scene_moves(scene, key, row));
            let timing = |row: &Row| Timing {
                start: now,
                split: if is_look(row) { look } else { parts },
                curve: scene.timing.curve,
            };
            let all = moved.iter().chain(held).map(timing);
            all.max_by_key(Timing::end)
        });
        done
    }

    /// Fades the looks that a clip starts or ends on the channels `keys` in
    /// the same way.
    // @req FR-1634, FR-459
    pub(super) fn fade_clip<T>(
        &mut self,
        keys: Vec<Key>,
        split: Split,
        curve: Curve,
        at: Instant,
        change: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let keys = keys.into_iter().filter(|&k| self.is_virtual(k)).collect();
        let before = self.rows_at(&keys, Mode::Frame, at);
        let done = change(self);
        if before.is_empty() {
            return done;
        }
        let goals = self.rows_at(&keys, Mode::Programmed, at);
        let timing = Timing {
            start: at,
            split,
            curve,
        };
        self.start_fades(before, goals, at, |_, _, moved| {
            (!moved.is_empty()).then_some(timing)
        });
        done
    }

    /// Moves every channel from the mix `before` to that of the `goals` in
    /// its `timing`; one without a timing stays as it is.
    fn start_fades(
        &mut self,
        before: BTreeMap<Key, Vec<Kept>>,
        mut goals: BTreeMap<Key, Vec<Kept>>,
        now: Instant,
        timing: impl Fn(&Self, Key, &[Row]) -> Option<Timing>,
    ) {
        for (key, before) in before {
            let goal = goals.remove(&key).unwrap_or_default();
            let moved = moved_rows(&before, &goal);
            let Some(timing) = timing(self, key, &moved) else {
                continue;
            };
            if timing.end() <= now {
                self.light_fades.remove(&key);
            } else if self.blends(key, &moved, &before, &goal) {
                let layer = Layer {
                    before: of_rows(before, &moved),
                    after: of_rows(goal, &moved),
                    moved,
                    way: Way::Timed(timing),
                    crossfader: None,
                };
                self.add_layer(key, layer, now);
            }
        }
    }

    /// Holds the light where the crossfader `number` stands on its way from
    /// the mix `before` to that after a recall of `scene`: at `look` (0 to 1)
    /// where only the look moves, else at `parts`.
    // @req FR-1634, FR-1145
    pub(super) fn hold_mix(
        &mut self,
        number: u32,
        before: BTreeMap<Key, Vec<Kept>>,
        scene: &Scene,
        (look, parts): (f32, f32),
        now: Instant,
    ) {
        if before.is_empty() {
            return;
        }
        let keys = before.keys().copied().collect();
        let present = self.rows_at(&keys, Mode::Programmed, now);
        let mut after = self.clone();
        after.light_fades.clear();
        after.apply_parts(scene, now, true);
        let mut goals = after.rows_at(&keys, Mode::Programmed, now);
        self.order = after.order;
        for (key, before) in before {
            if let Some(layers) = self.light_fades.get_mut(&key) {
                layers.retain(|l| l.crossfader != Some(number));
                if layers.is_empty() {
                    self.light_fades.remove(&key);
                }
            }
            let goal = goals.remove(&key).unwrap_or_default();
            let present = present.get(&key).map_or(&[][..], Vec::as_slice);
            let moved = moved_rows(present, &goal);
            let before = of_rows(before, &moved);
            let way = if moved.iter().all(is_look) {
                look
            } else {
                parts
            };
            let back = way <= 0.0 && {
                let present = of_rows(present.to_vec(), &moved);
                moved_rows(&before, &present).is_empty()
            };
            if moved.is_empty() || back || !self.blends(key, &moved, &before, &goal) {
                continue;
            }
            for Kept { row, .. } in &goal {
                if let Some(row) = row
                    && moved.iter().flatten().any(|m| m == row)
                {
                    self.join_row(key, row.kind, &row.name, row.via());
                }
            }
            self.add_layer(
                key,
                Layer {
                    before,
                    after: of_rows(goal, &moved),
                    moved,
                    way: Way::Held(way),
                    crossfader: Some(number),
                },
                now,
            );
        }
    }

    /// Leaves the light where the crossfader `number` holds it.
    pub(super) fn leave_mix(&mut self, number: u32) {
        for layer in self.light_fades.values_mut().flatten() {
            if layer.crossfader == Some(number) {
                layer.crossfader = None;
            }
        }
    }

    /// Whether `scene` holds a setting for the row `row` of a channel.
    fn scene_moves(&self, scene: &Scene, key: Key, row: &Row) -> bool {
        let Some(row) = row.as_ref().filter(|r| r.kind != RowKind::Scenes) else {
            let mut values = scene.values.iter();
            return values.any(|v| (v.fixture, v.attribute) == key)
                || self.is_virtual(key) && scene.holds_look(key.0);
        };
        match (row.kind, row.via()) {
            (RowKind::Control, _) => scene.control_names().any(|name| name == row.name),
            (RowKind::GroupFader, Some((group, channel))) => {
                let mut faders = scene.group_faders.iter();
                faders.any(|f| f.group == group && f.channel == channel)
            }
            _ => false,
        }
    }

    /// Whether the channel moves from mix to mix: where a source starts or
    /// ends, or where such a fade is still on its way. Everywhere else the
    /// levels of the sources fade.
    fn blends(&self, key: Key, moved: &[Row], before: &[Kept], after: &[Kept]) -> bool {
        let sends = |kept: &[Kept], row: &Row| kept.iter().any(|k| k.row == *row);
        self.light_fades.contains_key(&key)
            || moved.iter().any(|row| {
                let turned = sends(before, row) != sends(after, row);
                let moving = row.as_ref().is_some_and(|r| {
                    r.kind == RowKind::Control && self.control_sent.contains_key(&r.name)
                });
                moving || turned && self.is_virtual(key)
            })
    }

    /// Puts `layer` on top; what was on its way stops where it is.
    fn add_layer(&mut self, key: Key, layer: Layer, now: Instant) {
        let layers = self.light_fades.entry(key).or_default();
        if let Some(over) = layers.iter().rposition(|l| l.is_over(now)) {
            layers.drain(..=over);
        }
        for below in layers.iter_mut() {
            below.way = Way::Held(below.way(now));
        }
        layers.push(layer);
    }

    /// Forgets the fades that are over.
    pub(super) fn end_light_fades(&mut self, now: Instant) {
        if self.light_fades.is_empty() {
            return;
        }
        self.light_fades.retain(|_, layers| {
            if let Some(over) = layers.iter().rposition(|l| l.is_over(now)) {
                layers.drain(..=over);
            }
            !layers.is_empty()
        });
    }

    /// Takes the rows that `free` names out of the fades: the operator moved
    /// them, or they are gone. They count as they are from then on.
    // @req FR-1122
    pub(super) fn free_rows(&mut self, free: impl Fn(Key, &Row) -> bool) {
        self.light_fades.retain(|&key, layers| {
            for layer in layers.iter_mut() {
                layer.moved.retain(|row| !free(key, row));
                layer.before.retain(|k| !free(key, &k.row));
                layer.after.retain(|k| !free(key, &k.row));
            }
            layers.iter().any(|l| !l.moved.is_empty())
        });
    }

    /// Takes the look of a channel out of its fade.
    pub(super) fn free_look(&mut self, key: Key) {
        if !self.light_fades.is_empty() {
            self.free_rows(|k, row| k == key && is_look(row));
        }
    }

    /// Takes a fader or knob out of the fades.
    pub(super) fn free_control(&mut self, name: &str) {
        self.free_rows(|_, row| {
            row.as_ref()
                .is_some_and(|r| r.kind == RowKind::Control && r.name == name)
        });
    }

    /// Takes a group fader out of the fades.
    pub(super) fn free_group_fader(&mut self, group: &str, channel: &str) {
        self.free_rows(|_, row| {
            row.as_ref()
                .is_some_and(|r| r.is(RowKind::GroupFader, "", Some((group, channel))))
        });
    }

    /// Keeps the fades of a renamed source.
    pub(super) fn rename_fading_rows(&mut self, mut change: impl FnMut(&mut RowKey)) {
        let layers = self.light_fades.values_mut().flatten();
        let fading = layers.flat_map(|l| {
            l.moved.iter_mut().flatten().for_each(&mut change);
            l.before.iter_mut().chain(&mut l.after)
        });
        let picked = self.crossfaders.values_mut().flat_map(|c| &mut c.before);
        let kept: Vec<&mut Kept> = fading.chain(picked.flat_map(|(_, kept)| kept)).collect();
        for kept in kept {
            kept.rename(&mut change);
        }
    }

    /// Whether a crossfader holds the look of a channel part of the way.
    pub(super) fn partly_set(&self, key: Key) -> bool {
        let layer = self.light_layers(key).and_then(<[Layer]>::last);
        layer.is_some_and(|l| {
            matches!(l.way, Way::Held(way) if way > 0.0) && l.moved.iter().any(is_look)
        })
    }

    pub(super) fn any_partly_set(&self) -> bool {
        self.light_fades.keys().any(|&key| self.partly_set(key))
    }
}
