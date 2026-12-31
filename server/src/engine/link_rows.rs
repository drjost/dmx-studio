//! The link rows of Live controls (ADR-0136): what a move of a control sends
//! on each row, what a change of the rows releases or connects, and the
//! commands that add, change, duplicate and remove rows.

use std::collections::{BTreeMap, HashSet};
use std::time::Instant;

use super::channel_value::{CHANNEL_VALUE, ValueChannel};
use super::mixing::ALL_ATTRIBUTES;
use super::{Attribute, Engine, EngineError, FixtureId, Percent, Rgb, colour_extras, shaped_level};
use crate::effects::{EffectConnection, LaneType};
use crate::layouts::{Control, ControlKind, Link, LinkRow, OutputValue, RowDrive, RowOutput};

/// The rows of every control name and its send shaping, over all layouts.
pub(super) type RowsByControl = BTreeMap<String, Vec<LinkRow>>;

/// What the rows of one control write to.
#[derive(Default)]
struct Driven {
    channels: HashSet<(FixtureId, Attribute)>,
    groups: HashSet<(String, String)>,
    dmx: HashSet<(u16, u16)>,
}

impl Engine {
    /// The fixtures of a group or the fixture of a row.
    pub(super) fn row_fixtures(&self, target: &Link) -> Vec<FixtureId> {
        match target {
            Link::Group { name } => self
                .groups
                .iter()
                .find(|g| &g.name == name)
                .map_or_else(Vec::new, |g| g.fixtures.clone()),
            &Link::Fixture { fixture } => vec![fixture],
            _ => Vec::new(),
        }
    }

    /// The fixtures each attribute reaches with its send amount: a fixture
    /// with a row of its own takes that one, not that of its group.
    // @req FR-1227
    fn reach<'a>(
        &self,
        rows: impl Iterator<Item = (&'a LinkRow, Attribute, f32)>,
    ) -> Vec<(Attribute, Vec<(FixtureId, f32)>)> {
        let mut found: Vec<(Attribute, Vec<(FixtureId, f32)>)> = Vec::new();
        for (row, attribute, level) in rows {
            let own = matches!(row.target, Link::Fixture { .. });
            let at = found.iter().position(|f| f.0 == attribute);
            let at = at.unwrap_or_else(|| {
                found.push((attribute, Vec::new()));
                found.len() - 1
            });
            let value = level * row.send.clamp(0.0, 100.0) / 100.0;
            for fixture in self.row_fixtures(&row.target) {
                match found[at].1.iter_mut().find(|f| f.0 == fixture) {
                    Some(entry) if own => entry.1 = value,
                    Some(_) => {}
                    None => found[at].1.push((fixture, value)),
                }
            }
        }
        found
    }

    /// Sends what the rows of the fader or knob `control` at the position
    /// `level` send. Speed and Size rows drive the effects, input rows are
    /// read by their instance.
    // @req FR-1228, FR-1224, FR-1227, FR-1230, FR-416, FR-419
    pub(super) fn drive_rows(
        &mut self,
        control: &Control,
        level: f32,
        channel_values: bool,
        now: Instant,
    ) {
        let shape = control.shape.as_ref();
        let name = control.name.as_str();
        let single = shaped_level(shape, level, 0, 1);
        let attributes = self.reach(control.rows.iter().filter_map(|r| match r.drive {
            RowDrive::Attribute { attribute } => Some((r, attribute, 1.0)),
            _ => None,
        }));
        for (attribute, fixtures) in attributes {
            let count = fixtures.len();
            for (i, (fixture, factor)) in fixtures.into_iter().enumerate() {
                // `factor` is the share of the send amount of the row.
                let value = shaped_level(shape, level, i, count) * factor;
                self.set_from(name, &[fixture], attribute, Percent(value));
            }
        }
        for row in &control.rows {
            let value = single * row.send.clamp(0.0, 100.0) / 100.0;
            // A target that is gone takes nothing.
            match (&row.drive, &row.target) {
                (RowDrive::GroupMaster, Link::Group { name: group }) => {
                    let _ = self.set_group_master(group, Percent(value));
                }
                (RowDrive::Value, Link::GroupChannel { group, channel }) => {
                    let _ = self.send_group_channel(name, group, channel, Percent(value), now);
                }
                (RowDrive::Value, &Link::Channel { universe, channel }) => {
                    let value = (value / 100.0 * 255.0).round() as u8;
                    let _ = self.set_channel_from(name, universe, channel, value);
                }
                // The plain position, without shaping (FR-721).
                (RowDrive::ChannelValue, target) if channel_values => {
                    let _ = self.set_channel_value(target, level, now);
                }
                _ => {}
            }
        }
    }

    /// Takes the values of outputs the operator moved on an XY pad or colour
    /// control: a fade of the control ends there (FR-1521).
    // @req FR-1239, FR-1241, FR-1228, FR-1521
    pub fn set_control_outputs(
        &mut self,
        control: &str,
        outputs: &[OutputValue],
    ) -> Result<(), EngineError> {
        self.drive_outputs(control, outputs)?;
        self.end_output_fade(control);
        Ok(())
    }

    /// Keeps the values of outputs and feeds the output rows of the control
    /// with them. A colour mixer also mixes white and amber for fixtures
    /// without such a channel (FR-407, FR-1240).
    // @req FR-1239, FR-1241, FR-1228
    pub(super) fn drive_outputs(
        &mut self,
        control: &str,
        outputs: &[OutputValue],
    ) -> Result<(), EngineError> {
        let rows = self.rows_by_control().remove(control).ok_or_else(|| {
            EngineError(format!("there is no control '{control}' with link rows"))
        })?;
        let kept = self.control_outputs.entry(control.to_string()).or_default();
        for value in outputs {
            kept.insert(value.output, value.level.clamp(0.0, 100.0));
        }
        let fed = rows.iter().filter_map(|r| {
            let RowDrive::Output { output, attribute } = r.drive else {
                return None;
            };
            let value = outputs.iter().find(|o| o.output == output)?;
            Some((r, attribute, value.level.clamp(0.0, 100.0)))
        });
        let mut reached = self.reach(fed);
        let derived = if self.is_mixer(control) {
            self.mix_colours(&mut reached)
        } else {
            Vec::new()
        };
        for (attribute, fixtures) in reached {
            for (fixture, value) in fixtures {
                self.set_from(control, &[fixture], attribute, Percent(value));
            }
        }
        for (fixture, attribute, value) in derived {
            self.set_from(control, &[fixture], attribute, Percent(value));
        }
        Ok(())
    }

    fn is_mixer(&self, name: &str) -> bool {
        self.layouts
            .iter()
            .flat_map(|l| &l.pages)
            .flat_map(|p| &p.controls)
            .any(|c| c.name == name && c.kind == ControlKind::ColourMixer)
    }

    /// Adds the white and amber parts to red, green and blue on fixtures
    /// without a channel for them, and gives the lime, cyan, magenta and
    /// yellow that show the mixed colour (FR-407, FR-710).
    // @req FR-407, FR-710
    fn mix_colours(
        &self,
        reached: &mut [(Attribute, Vec<(FixtureId, f32)>)],
    ) -> Vec<(FixtureId, Attribute, f32)> {
        use Attribute::{Amber, Blue, Cyan, Green, Lime, Magenta, Red, White, Yellow};
        /// How much green amber brings when mixed from red and green.
        const AMBER_GREEN: f32 = 0.75;
        let level = |reached: &[(Attribute, Vec<(FixtureId, f32)>)], a: Attribute, id| {
            reached
                .iter()
                .find(|r| r.0 == a)
                .and_then(|r| r.1.iter().find(|f| f.0 == id))
                .map(|f| f.1)
        };
        let has = |id: FixtureId, a: Attribute| {
            self.fixtures
                .iter()
                .any(|f| f.id == id && f.channels.contains(&a))
        };
        let mut mixed: BTreeMap<FixtureId, Rgb> = BTreeMap::new();
        let mut added: Vec<(Attribute, FixtureId, f32)> = Vec::new();
        for (attribute, fixtures) in reached.iter() {
            for &(id, _) in fixtures {
                if !matches!(*attribute, Red | Green | Blue) || mixed.contains_key(&id) {
                    continue;
                }
                let part = |a| level(reached, a, id).unwrap_or(0.0);
                let (w, a) = (part(White), part(Amber));
                mixed.insert(
                    id,
                    Rgb {
                        red: (part(Red) + a + w).min(100.0),
                        green: (part(Green) + a * AMBER_GREEN + w).min(100.0),
                        blue: (part(Blue) + w).min(100.0),
                    },
                );
                let own_w = if has(id, White) { 0.0 } else { w };
                let own_a = if has(id, Amber) { 0.0 } else { a };
                added.push((Red, id, own_a + own_w));
                added.push((Green, id, own_a * AMBER_GREEN + own_w));
                added.push((Blue, id, own_w));
            }
        }
        for (attribute, id, more) in added {
            if let Some(entry) = reached
                .iter_mut()
                .filter(|r| r.0 == attribute)
                .find_map(|r| r.1.iter_mut().find(|f| f.0 == id))
            {
                entry.1 = (entry.1 + more).min(100.0);
            }
        }
        mixed
            .into_iter()
            .flat_map(|(id, colour)| {
                colour_extras(colour)
                    .into_iter()
                    .filter(|&(a, _)| matches!(a, Lime | Cyan | Magenta | Yellow))
                    .map(move |(a, value)| (id, a, value))
            })
            .collect()
    }

    /// Gives every target of a colour mixer or colour picker rows for the
    /// parts its new colour channels add to `layout` (FR-1240, FR-1245).
    // @req FR-1240, FR-1245
    pub(super) fn add_new_parts(&self, layout: &mut crate::layouts::Layout) {
        let Some(old) = self.layouts.iter().find(|l| l.name == layout.name) else {
            return;
        };
        for control in layout.pages.iter_mut().flat_map(|p| &mut p.controls) {
            if !matches!(
                control.kind,
                ControlKind::ColourMixer | ControlKind::ColourPicker
            ) {
                continue;
            }
            let Some(before) = old
                .pages
                .iter()
                .flat_map(|p| &p.controls)
                .find(|c| c.name == control.name && c.kind == control.kind)
            else {
                continue;
            };
            let had = before.outputs();
            let mut targets: Vec<Link> = if control.kind == ControlKind::ColourPicker {
                control.targets.clone()
            } else {
                control.rows.iter().map(|r| r.target.clone()).collect()
            };
            targets.dedup();
            for target in targets {
                // A colour picker's new target gets a row for every part.
                let new_target =
                    control.kind == ControlKind::ColourPicker && !before.targets.contains(&target);
                for row in control.first_rows(&target) {
                    let added = matches!(row.drive, RowDrive::Output { output, .. } if new_target || !had.contains(&output));
                    if added && !control.rows.iter().any(|r| r.same_drive(&row)) {
                        control.rows.push(row);
                    }
                }
            }
        }
    }

    /// The rows "output → input" a new effect target of an XY pad or colour
    /// mixer gets: each output the next input that is not a Switch input, as
    /// far as there are such inputs (FR-1522).
    // @req FR-1522
    fn feed_rows(&self, control: &Control, instance: &str) -> Vec<LinkRow> {
        if !matches!(
            control.kind,
            ControlKind::PositionPad | ControlKind::ColourMixer
        ) {
            return Vec::new();
        }
        control
            .outputs()
            .into_iter()
            .zip(self.fed_inputs(instance))
            .map(|(output, name)| {
                LinkRow::new(
                    Link::Effect {
                        name: instance.into(),
                    },
                    RowDrive::Feed { output, name },
                )
            })
            .collect()
    }

    /// The inputs of an instance that a row can feed, in their order.
    fn fed_inputs(&self, instance: &str) -> Vec<String> {
        let show = &self.effects.show;
        show.instances
            .iter()
            .find(|i| i.name == instance)
            .and_then(|i| show.definitions.iter().find(|d| d.name == i.definition))
            .into_iter()
            .flat_map(|d| &d.inputs)
            .filter(|i| i.kind != LaneType::Switch && i.builtin.is_none())
            .map(|i| i.name.clone())
            .collect()
    }

    /// Gives the effects picked into the targets of an XY pad or colour mixer
    /// of `layout` their rows; one without inputs stays a target (FR-1522).
    // @req FR-1522
    pub(super) fn add_effect_feeds(&self, layout: &mut crate::layouts::Layout) {
        let old = self.layouts.iter().find(|l| l.name == layout.name);
        for control in layout.pages.iter_mut().flat_map(|p| &mut p.controls) {
            let had: Vec<Link> = old
                .into_iter()
                .flat_map(|l| &l.pages)
                .flat_map(|p| &p.controls)
                .filter(|c| c.name == control.name)
                .flat_map(|c| c.targets.clone())
                .collect();
            for target in control.targets.clone() {
                let Link::Effect { name } = &target else {
                    continue;
                };
                if had.contains(&target) {
                    continue;
                }
                let rows = self.feed_rows(control, name);
                if rows.is_empty() {
                    continue;
                }
                control.targets.retain(|t| t != &target);
                for row in rows {
                    if !control.rows.iter().any(|r| r.same_drive(&row)) {
                        control.rows.push(row);
                    }
                }
            }
        }
    }

    /// The rows of every control, those of all its placements together.
    pub(super) fn rows_by_control(&self) -> RowsByControl {
        let mut found = RowsByControl::new();
        for control in self
            .layouts
            .iter()
            .flat_map(|l| &l.pages)
            .flat_map(|p| &p.controls)
        {
            if control.rows.is_empty() {
                continue;
            }
            let rows = found.entry(control.name.clone()).or_default();
            for row in &control.rows {
                if !rows.contains(row) {
                    rows.push(row.clone());
                }
            }
        }
        found
    }

    fn driven(&self, rows: &[LinkRow]) -> Driven {
        let mut driven = Driven::default();
        for row in rows {
            match (&row.drive, &row.target) {
                (
                    RowDrive::Attribute { attribute } | RowDrive::Output { attribute, .. },
                    target,
                ) => {
                    let colour = matches!(
                        row.drive,
                        RowDrive::Output { output, .. }
                            if !matches!(output, RowOutput::X | RowOutput::Y)
                    );
                    for fixture in self.row_fixtures(target) {
                        driven.channels.insert((fixture, *attribute));
                        // What a mixer derives beside its rows goes with them.
                        if colour {
                            driven.channels.extend(
                                [
                                    Attribute::Lime,
                                    Attribute::Cyan,
                                    Attribute::Magenta,
                                    Attribute::Yellow,
                                ]
                                .map(|a| (fixture, a)),
                            );
                        }
                    }
                }
                (RowDrive::Value, Link::GroupChannel { group, channel }) => {
                    driven.groups.insert((group.clone(), channel.clone()));
                }
                (RowDrive::Value, &Link::Channel { universe, channel }) => {
                    driven.dmx.insert((universe, channel));
                }
                _ => {}
            }
        }
        driven
    }

    /// Ends what the control `name` sends where only its rows `old` reached.
    // @req FR-1226
    fn release_rows(&mut self, name: &str, old: &[LinkRow], new: &[LinkRow]) {
        let old = self.driven(old);
        let new = self.driven(new);
        if let Some(values) = self.controls.get_mut(name) {
            let before = values.len();
            values.retain(|key, _| !old.channels.contains(key) || new.channels.contains(key));
            if values.len() != before {
                self.sent_keys += 1;
            }
        }
        self.retain_sends(|s| {
            let key = (s.group.clone(), s.channel.clone());
            s.fader || s.source != name || !old.groups.contains(&key) || new.groups.contains(&key)
        });
        for &(universe, channel) in old.dmx.difference(&new.dmx) {
            let key = (universe, channel, name.to_string());
            if self.channel_controls.remove(&key).is_some() {
                self.sent_keys += 1;
            }
        }
    }

    /// Releases the shared value when a renamed master's ChannelValue row moves.
    // @req FR-1603, FR-1596
    pub(super) fn release_channel_value_rows(
        &mut self,
        old: &[LinkRow],
        renamed: &str,
        new: &RowsByControl,
    ) -> bool {
        let mut moved = false;
        for row in old {
            if row.drive != RowDrive::ChannelValue
                || new
                    .get(renamed)
                    .into_iter()
                    .flatten()
                    .any(|next| next.drive == RowDrive::ChannelValue && next.target == row.target)
            {
                continue;
            }
            moved = true;
            if new
                .values()
                .flatten()
                .any(|next| next.drive == RowDrive::ChannelValue && next.target == row.target)
            {
                continue;
            }
            if let Some(key) = ValueChannel::of(&row.target) {
                self.channel_values.remove(&key);
            }
            match &row.target {
                Link::GroupChannel { group, channel } => {
                    self.retain_sends(|send| {
                        send.source != CHANNEL_VALUE
                            || send.group != *group
                            || send.channel != *channel
                    });
                }
                &Link::Channel { universe, channel } => {
                    self.sent_keys += u64::from(
                        self.channel_controls
                            .remove(&(universe, channel, CHANNEL_VALUE.into()))
                            .is_some(),
                    );
                }
                _ => {}
            }
        }
        moved
    }

    /// Brings what the rows send in line with the groups after a group
    /// changed or went: a fixture that left the group of a row is released,
    /// one that joined it gets the position of the fader or knob.
    // @req FR-1228, FR-055, FR-056
    pub(super) fn rebind_rows(&mut self) {
        let by_control = self.rows_by_control();
        for (name, rows) in &by_control {
            let driven = self.driven(rows);
            if let Some(values) = self.controls.get_mut(name) {
                let before = values.len();
                values.retain(|key, _| driven.channels.contains(key));
                if values.len() != before {
                    self.sent_keys += 1;
                }
            }
        }
        let controls: Vec<Control> = self
            .layouts
            .iter()
            .flat_map(|l| &l.pages)
            .flat_map(|p| &p.controls)
            .filter(|c| c.is_level() && !c.rows.is_empty())
            .cloned()
            .collect();
        let now = Instant::now();
        for control in controls {
            if let Some(level) = self.control_level(&control.name) {
                self.drive_rows(&control, level, false, now);
            }
        }
    }

    /// The shaping and send amount with which the control `name` feeds the
    /// input `input` of the instance `instance`.
    pub(super) fn input_row(&self, name: &str, instance: &str, input: &str) -> Option<InputRow> {
        self.layouts
            .iter()
            .flat_map(|l| &l.pages)
            .flat_map(|p| &p.controls)
            .filter(|c| c.name == name)
            .find_map(|c| {
                let row = c.rows.iter().find(|r| feeds(r, instance, input))?;
                Some(InputRow {
                    shape: c.shape.clone(),
                    send: row.send,
                    output: match row.drive {
                        RowDrive::Feed { output, .. } => Some(output),
                        _ => None,
                    },
                })
            })
    }

    /// Brings the engine in line with rows that changed from `old`: releases
    /// what no row reaches any more, keeps the inputs of the instances the
    /// same as the input rows and sends the position of a changed control to
    /// its rows.
    // @req FR-1226, FR-1232
    pub(super) fn apply_rows(&mut self, old: &RowsByControl) {
        let new = self.rows_by_control();
        let empty = Vec::new();
        let names: Vec<String> = old
            .keys()
            .chain(new.keys().filter(|k| !old.contains_key(*k)))
            .cloned()
            .collect();
        for name in &names {
            let was = old.get(name).unwrap_or(&empty);
            let is = new.get(name).unwrap_or(&empty);
            if was == is {
                continue;
            }
            self.release_rows(name, was, is);
            for row in was {
                if let Some((instance, input)) = feeding(row)
                    && !is.iter().any(|r| feeds(r, instance, input))
                {
                    self.unfeed_input(name, row, instance, input);
                }
            }
            for row in is {
                if let Some((instance, input)) = feeding(row)
                    && !was.iter().any(|r| feeds(r, instance, input))
                {
                    self.feed_input(name, instance, input);
                }
            }
            if let Some(level) = self.control_level(name) {
                self.drive_effects(name, level);
                let controls: Vec<Control> = self
                    .layouts
                    .iter()
                    .flat_map(|l| &l.pages)
                    .flat_map(|p| &p.controls)
                    .filter(|c| &c.name == name && c.is_level())
                    .cloned()
                    .collect();
                for control in controls {
                    // The shared value of a channel is not the position of
                    // this fader (FR-722).
                    self.drive_rows(&control, level, false, Instant::now());
                }
            }
        }
        self.sync_input_rows();
    }

    /// Connects the input of an instance to the control `name`; an input has
    /// one source, so the rows of other controls for it go.
    fn feed_input(&mut self, name: &str, instance: &str, input: &str) {
        for control in self.controls_mut() {
            if control.name != name {
                control.rows.retain(|r| !feeds(r, instance, input));
            }
        }
        let connection = EffectConnection::Control {
            control: name.into(),
        };
        if let Some(found) = self.instance_mut(instance) {
            found.inputs.insert(input.into(), connection);
        }
    }

    /// Gives an input the last value the removed row sent as its fixed value
    /// (Q-638).
    // @req FR-1232
    fn unfeed_input(&mut self, name: &str, row: &LinkRow, instance: &str, input: &str) {
        let connection = EffectConnection::Control {
            control: name.into(),
        };
        let shape = self
            .layouts
            .iter()
            .flat_map(|l| &l.pages)
            .flat_map(|p| &p.controls)
            .find(|c| c.name == name)
            .and_then(|c| c.shape.clone());
        let sent = match row.drive {
            RowDrive::Feed { output, .. } => self
                .control_outputs
                .get(name)
                .and_then(|o| o.get(&output).copied()),
            _ => self
                .control_level(name)
                .map(|level| shaped_level(shape.as_ref(), level, 0, 1)),
        };
        let value = sent.and_then(|level| {
            let level = level * row.send / 100.0;
            let kind = self.input_type(instance, input)?;
            Some(kind.denormalise(level / 100.0))
        });
        let Some(found) = self.instance_mut(instance) else {
            return;
        };
        if found.inputs.get(input) != Some(&connection) {
            return;
        }
        match value {
            Some(value) => {
                found
                    .inputs
                    .insert(input.into(), EffectConnection::Fixed { value });
            }
            None => {
                found.inputs.remove(input);
            }
        }
    }

    /// Makes the input rows of the faders and knobs those that the inputs of
    /// the instances say (FR-961): the two are one link.
    // @req FR-1232
    pub(super) fn sync_input_rows(&mut self) {
        let mut connected: Vec<(String, String, String)> = Vec::new();
        for instance in &self.effects.show.instances {
            for (input, connection) in &instance.inputs {
                if let EffectConnection::Control { control } = connection
                    && self
                        .input_type(&instance.name, input)
                        .is_some_and(|kind| kind != LaneType::Switch)
                {
                    connected.push((control.clone(), instance.name.clone(), input.clone()));
                }
            }
        }
        for control in self.controls_mut() {
            let name = control.name.clone();
            control.rows.retain(|r| {
                feeding(r).is_none_or(|(instance, input)| {
                    connected
                        .iter()
                        .any(|(c, i, n)| c == &name && i == instance && n == input)
                })
            });
            // Which output of a pad feeds an input only its row says.
            if !control.is_level() {
                continue;
            }
            for (_, instance, input) in connected.iter().filter(|c| c.0 == name) {
                if !control.rows.iter().any(|r| feeds(r, instance, input)) {
                    control.rows.push(LinkRow::new(
                        Link::Effect {
                            name: instance.clone(),
                        },
                        RowDrive::Input {
                            name: input.clone(),
                        },
                    ));
                }
            }
            control.settle_channel_value();
        }
        self.relink();
    }

    fn controls_mut(&mut self) -> impl Iterator<Item = &mut Control> {
        self.layouts
            .iter_mut()
            .flat_map(|l| &mut l.pages)
            .flat_map(|p| &mut p.controls)
    }

    fn instance_mut(&mut self, name: &str) -> Option<&mut crate::effects::EffectInstance> {
        self.effects
            .show
            .instances
            .iter_mut()
            .find(|i| i.name == name)
    }

    fn input_type(&self, instance: &str, input: &str) -> Option<LaneType> {
        let show = &self.effects.show;
        let instance = show.instances.iter().find(|i| i.name == instance)?;
        show.definitions
            .iter()
            .find(|d| d.name == instance.definition)?
            .inputs
            .iter()
            .find(|i| i.name == input)
            .map(|i| i.kind)
    }

    /// The control `name` of the layout `layout`.
    fn row_control(&self, layout: &str, name: &str) -> Result<&Control, EngineError> {
        self.layouts
            .iter()
            .find(|l| l.name == layout)
            .and_then(|l| {
                l.pages
                    .iter()
                    .flat_map(|p| &p.controls)
                    .find(|c| c.name == name)
            })
            .filter(|c| c.has_rows() || c.kind == ControlKind::ColourPicker)
            .ok_or_else(|| {
                EngineError(format!(
                    "the layout '{layout}' has no control '{name}' with link rows"
                ))
            })
    }

    /// Changes the control, and every linked placement of it, and applies the
    /// rows.
    // @req FR-1596
    fn edit_rows(&mut self, layout: &str, control: Control) -> Result<(), EngineError> {
        self.check_control_rows(&control.name, &control)?;
        let old = self.rows_by_control();
        for found in &mut self.layouts {
            let here = found.name == layout;
            for placed in found.pages.iter_mut().flat_map(|p| &mut p.controls) {
                if placed.name == control.name && (here || (control.linked && placed.linked)) {
                    placed.rows.clone_from(&control.rows);
                    placed.targets.clone_from(&control.targets);
                }
            }
        }
        self.apply_rows(&old);
        self.sync_default();
        self.settle_rows();
        Ok(())
    }

    /// Adds `target` to a control with its first rows: what a pick or a drop
    /// does (FR-1221, FR-1230, FR-1231, FR-1240).
    // @req FR-1221, FR-1230, FR-1231, FR-1240, FR-1245
    pub fn add_row(&mut self, layout: &str, name: &str, target: Link) -> Result<(), EngineError> {
        let mut control = self.row_control(layout, name)?.clone();
        self.check_row_target(&target)?;
        let rows = match &target {
            // @req FR-1522
            Link::Effect { name } if !control.is_level() => self.feed_rows(&control, name),
            _ => control.first_rows(&target),
        };
        let picker = control.kind == ControlKind::ColourPicker;
        // An instance without inputs to feed is listed without a row.
        let bare = matches!(target, Link::Effect { .. })
            && matches!(
                control.kind,
                ControlKind::PositionPad | ControlKind::ColourMixer
            )
            && rows.is_empty();
        if bare && !control.targets.contains(&target) {
            control.targets.push(target);
            return self.edit_rows(layout, control);
        }
        if rows.is_empty() && !picker {
            return Err(EngineError(format!(
                "the control '{name}' cannot drive this target"
            )));
        }
        let listed = picker && control.targets.contains(&target);
        let before = control.rows.len();
        for row in rows {
            if !control.rows.iter().any(|r| r.same_drive(&row)) {
                control.rows.push(row);
            }
        }
        if picker && !listed {
            control.targets.push(target);
        } else if control.rows.len() == before {
            return Err(EngineError(format!(
                "the control '{name}' has this target already"
            )));
        }
        control.settle_channel_value();
        self.edit_rows(layout, control)
    }

    /// Replaces the row `index` of a control: another attribute, output,
    /// effect setting, input or send amount.
    // @req FR-1222, FR-1224, FR-1227, FR-1230, FR-1231, FR-1232, FR-1241
    pub fn set_row(
        &mut self,
        layout: &str,
        name: &str,
        index: usize,
        row: LinkRow,
    ) -> Result<(), EngineError> {
        let mut control = self.row_control(layout, name)?.clone();
        if index >= control.rows.len() {
            return Err(EngineError(format!("the control '{name}' has no such row")));
        }
        self.check_row(&control, &row)?;
        if let Some((_, other)) = control
            .rows
            .iter()
            .enumerate()
            .find(|(i, r)| *i != index && r.same_drive(&row))
        {
            return Err(EngineError(format!(
                "the row {} is on the control already",
                other.title()
            )));
        }
        control.rows[index] = row;
        self.edit_rows(layout, control)
    }

    /// Adds a row for the target of the row `index`, with its send amount,
    /// that drives the next thing no row of this target drives.
    // @req FR-1225
    pub fn duplicate_row(
        &mut self,
        layout: &str,
        name: &str,
        index: usize,
    ) -> Result<(), EngineError> {
        let mut control = self.row_control(layout, name)?.clone();
        let row = control
            .rows
            .get(index)
            .cloned()
            .ok_or_else(|| EngineError(format!("the control '{name}' has no such row")))?;
        let choices = self.choices(&row);
        let at = choices.iter().position(|c| *c == row.drive);
        let next = at
            .into_iter()
            .flat_map(|at| choices[at + 1..].iter().chain(&choices[..at]))
            .map(|drive| LinkRow {
                drive: drive.clone(),
                ..row.clone()
            })
            .find(|new| !control.rows.iter().any(|r| r.same_drive(new)))
            .ok_or_else(|| {
                EngineError(format!("nothing is left to duplicate {} to", row.title()))
            })?;
        control.rows.push(next);
        control.settle_channel_value();
        self.edit_rows(layout, control)
    }

    /// Removes the row `index`; a target leaves with its last row, but stays
    /// on a colour picker, whose wheel drives it.
    // @req FR-1226
    pub fn remove_row(
        &mut self,
        layout: &str,
        name: &str,
        index: usize,
    ) -> Result<(), EngineError> {
        let mut control = self.row_control(layout, name)?.clone();
        if index >= control.rows.len() {
            return Err(EngineError(format!("the control '{name}' has no such row")));
        }
        control.rows.remove(index);
        self.edit_rows(layout, control)
    }

    /// What the choice of a row offers, in order.
    // @req FR-1222, FR-1231, FR-1241
    fn choices(&self, row: &LinkRow) -> Vec<RowDrive> {
        if let (Link::Effect { name }, &RowDrive::Feed { output, .. }) = (&row.target, &row.drive) {
            return self
                .fed_inputs(name)
                .into_iter()
                .map(|name| RowDrive::Feed { output, name })
                .collect();
        }
        if let Link::Effect { name } = &row.target {
            let mut choices = vec![RowDrive::Speed, RowDrive::Size];
            let show = &self.effects.show;
            let definition = show
                .instances
                .iter()
                .find(|i| &i.name == name)
                .and_then(|i| show.definitions.iter().find(|d| d.name == i.definition));
            choices.extend(
                definition
                    .iter()
                    .flat_map(|d| &d.inputs)
                    .filter(|i| i.kind != LaneType::Switch && i.builtin.is_none())
                    .map(|i| RowDrive::Input {
                        name: i.name.clone(),
                    }),
            );
            return choices;
        }
        let attributes = self.row_attributes(&row.target);
        match row.drive {
            RowDrive::Output { output, .. } => attributes
                .into_iter()
                .map(|attribute| RowDrive::Output { output, attribute })
                .collect(),
            RowDrive::Attribute { .. } | RowDrive::GroupMaster => {
                let master =
                    matches!(row.target, Link::Group { .. }).then_some(RowDrive::GroupMaster);
                attributes
                    .into_iter()
                    .map(|attribute| RowDrive::Attribute { attribute })
                    .chain(master)
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// Every attribute at least one fixture of the target has, in the order
    /// of the attribute list.
    fn row_attributes(&self, target: &Link) -> Vec<Attribute> {
        let ids = self.row_fixtures(target);
        let has: HashSet<Attribute> = self
            .fixtures
            .iter()
            .filter(|f| ids.contains(&f.id))
            .flat_map(|f| f.channels.iter().copied())
            .collect();
        let mut found: Vec<Attribute> = ALL_ATTRIBUTES
            .iter()
            .copied()
            .filter(|a| has.contains(a))
            .collect();
        let mut raw: Vec<u16> = has
            .iter()
            .filter_map(|a| match a {
                Attribute::Raw(n) => Some(*n),
                _ => None,
            })
            .collect();
        raw.sort_unstable();
        found.extend(raw.into_iter().map(Attribute::Raw));
        found
    }

    fn check_row_target(&self, target: &Link) -> Result<(), EngineError> {
        let known = match target {
            Link::Group { name } => self.groups.iter().any(|g| &g.name == name),
            Link::Fixture { fixture } => self.fixtures.iter().any(|f| f.id == *fixture),
            Link::GroupChannel { group, channel } => self
                .group_channels(group)
                .is_ok_and(|list| list.iter().any(|c| &c.name == channel)),
            &Link::Channel { universe, channel } => universe >= 1 && (1..=512).contains(&channel),
            Link::Effect { name } => self.effects.show.instances.iter().any(|i| &i.name == name),
            _ => false,
        };
        known
            .then_some(())
            .ok_or_else(|| EngineError("a row cannot name this target".into()))
    }

    /// Whether the control can have this row.
    fn check_row(&self, control: &Control, row: &LinkRow) -> Result<(), EngineError> {
        self.check_row_target(&row.target)?;
        if !(0.0..=100.0).contains(&row.send) {
            return Err(EngineError("a send amount is 0 to 100 %".into()));
        }
        let fixtures = matches!(row.target, Link::Group { .. } | Link::Fixture { .. });
        let single_channel = matches!(row.target, Link::GroupChannel { .. } | Link::Channel { .. });
        let effect = matches!(row.target, Link::Effect { .. });
        let level = control.is_level();
        let offered = |attribute| {
            attribute == Attribute::Intensity
                || self.row_attributes(&row.target).contains(&attribute)
        };
        let fits = match &row.drive {
            RowDrive::Attribute { attribute } => level && fixtures && offered(*attribute),
            RowDrive::Output { output, attribute } => {
                let part = control.outputs().contains(output)
                    || (control.kind == ControlKind::ColourMixer
                        && matches!(output, RowOutput::White | RowOutput::Amber | RowOutput::Uv));
                part && fixtures && self.row_attributes(&row.target).contains(attribute)
                    || part && fixtures && *attribute == output.usual()
            }
            RowDrive::GroupMaster => level && matches!(row.target, Link::Group { .. }),
            RowDrive::Value => level && single_channel,
            RowDrive::ChannelValue => {
                control.kind == ControlKind::Fader && single_channel && control.rows.len() == 1
            }
            RowDrive::Speed | RowDrive::Size => level && effect,
            RowDrive::Feed { output, name } => {
                matches!(
                    control.kind,
                    ControlKind::PositionPad | ControlKind::ColourMixer
                ) && control.outputs().contains(output)
                    && matches!(&row.target, Link::Effect { name: instance }
                        if self.fed_inputs(instance).contains(name))
            }
            RowDrive::Input { name } => {
                let Link::Effect { name: instance } = &row.target else {
                    return Err(EngineError("only an effect has inputs".into()));
                };
                level
                    && self
                        .input_type(instance, name)
                        .is_some_and(|kind| kind != LaneType::Switch)
            }
        };
        fits.then_some(()).ok_or_else(|| {
            EngineError(format!(
                "the control '{}' cannot have the row {}",
                control.name,
                row.title()
            ))
        })
    }
}

/// How a row feeds an input of an instance.
#[derive(Clone, Debug)]
pub(super) struct InputRow {
    pub shape: Option<crate::layouts::Shaping>,
    pub send: f32,
    /// The output of an XY pad or colour mixer; none for a fader or knob.
    pub output: Option<RowOutput>,
}

/// The instance and input the row feeds, if it feeds one.
fn feeding(row: &LinkRow) -> Option<(&str, &str)> {
    match (&row.target, &row.drive) {
        (
            Link::Effect { name: instance },
            RowDrive::Input { name } | RowDrive::Feed { name, .. },
        ) => Some((instance, name)),
        _ => None,
    }
}

/// Whether the row feeds the input `input` of the instance `instance`.
fn feeds(row: &LinkRow, instance: &str, input: &str) -> bool {
    feeding(row) == Some((instance, input))
}
