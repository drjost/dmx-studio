//! What the instances act on: their targets, the order in which they run
//! through the fixtures, and the channels their lanes drive there
//! (ADR-0122).
//!
//! @req FR-960, FR-962, FR-963, FR-964, FR-965, FR-966, FR-996

use std::collections::{HashMap, HashSet};

use super::{Attribute, Engine, EngineError, Fixture, FixtureId, Group, NAMED, Placement};
use crate::effects::{EffectChannel, EffectChoice, EffectDirection, EffectInstance, EffectTarget};

/// The group of the first targeted group that holds `fixture`.
// @req FR-996
pub(super) fn owner<'a>(
    instance: &'a EffectInstance,
    groups: &[Group],
    fixture: FixtureId,
) -> Option<&'a str> {
    instance.targets.iter().find_map(|t| match t {
        EffectTarget::Group { group } => groups
            .iter()
            .any(|g| &g.name == group && g.fixtures.contains(&fixture))
            .then_some(group.as_str()),
        _ => None,
    })
}

/// The number of each fixture of the order, from 0, and the count of its
/// line: the whole order, or with Each target on its own the fixtures of one
/// targeted group or the single fixtures together. An effect that is not
/// `phased` numbers from the first.
// @req FR-968, FR-971, FR-972, FR-974, FR-997
pub(super) fn numbers(
    instance: &EffectInstance,
    groups: &[Group],
    phased: bool,
) -> Vec<(usize, usize)> {
    let direction = if phased {
        instance.direction
    } else {
        EffectDirection::LeftToRight
    };
    let lines: Vec<Option<&str>> = instance
        .order
        .iter()
        .map(|&f| {
            instance
                .each_target
                .then(|| owner(instance, groups, f))
                .flatten()
        })
        .collect();
    let mut counts: HashMap<Option<&str>, usize> = HashMap::new();
    let places: Vec<usize> = lines
        .iter()
        .map(|line| {
            let count = counts.entry(*line).or_default();
            *count += 1;
            *count - 1
        })
        .collect();
    lines
        .iter()
        .zip(places)
        .map(|(line, place)| number(direction, place, counts[line]))
        .collect()
}

/// The number and the count that `direction` gives the fixture at `place` of
/// a line of `n`.
// @req FR-971, FR-997
fn number(direction: EffectDirection, place: usize, n: usize) -> (usize, usize) {
    // The distance from the nearer end, and how many distances there are.
    let from_end = place.min(n - 1 - place);
    let half = n.div_ceil(2);
    match direction {
        EffectDirection::LeftToRight => (place, n),
        EffectDirection::RightToLeft => (n - 1 - place, n),
        EffectDirection::Mirror => (from_end, half),
        EffectDirection::CentreOut => (half - 1 - from_end, half),
        EffectDirection::SameForAll => (0, 1),
    }
}

/// The fixtures of the targeted groups and the single fixtures, each once, in
/// the order of the targets, with the group they come from.
// @req FR-996
fn members<'a>(
    targets: &'a [EffectTarget],
    groups: &[Group],
    fixtures: &[Fixture],
) -> Vec<(FixtureId, Option<&'a str>)> {
    let known: HashSet<FixtureId> = fixtures.iter().map(|f| f.id).collect();
    let mut seen = HashSet::new();
    let mut members = Vec::new();
    for target in targets {
        match target {
            EffectTarget::Group { group } => {
                for found in groups.iter().filter(|g| &g.name == group) {
                    for &f in &found.fixtures {
                        if known.contains(&f) && seen.insert(f) {
                            members.push((f, Some(group.as_str())));
                        }
                    }
                }
            }
            EffectTarget::Fixture { fixture } => {
                if known.contains(fixture) && seen.insert(*fixture) {
                    members.push((*fixture, None));
                }
            }
            EffectTarget::GroupChannel { .. } => {}
        }
    }
    members
}

/// Drops the targets that another one holds and brings the order up to date:
/// the fixtures of a group stay together in the order of the group, single
/// fixtures keep their places, and a new fixture of a group follows the last
/// one of that group.
// Any number of targets and fixtures is accepted.
// @req FR-960, FR-964, FR-966, FR-994
pub(super) fn settle(instance: &mut EffectInstance, groups: &[Group], fixtures: &[Fixture]) {
    let held: HashSet<FixtureId> = instance
        .targets
        .iter()
        .filter_map(|t| match t {
            EffectTarget::Group { group } => groups.iter().find(|g| &g.name == group),
            _ => None,
        })
        .flat_map(|g| g.fixtures.iter().copied())
        .collect();
    let mut targets: Vec<EffectTarget> = Vec::with_capacity(instance.targets.len());
    for target in instance.targets.drain(..) {
        let contained =
            matches!(&target, EffectTarget::Fixture { fixture } if held.contains(fixture));
        if !contained && !targets.contains(&target) {
            targets.push(target);
        }
    }
    instance.targets = targets;
    let members = members(&instance.targets, groups, fixtures);
    let group_of: HashMap<FixtureId, Option<&str>> = members.iter().copied().collect();
    let mut placed = HashSet::new();
    let mut order: Vec<FixtureId> = instance
        .order
        .iter()
        .copied()
        .filter(|f| group_of.contains_key(f) && placed.insert(*f))
        .collect();
    for &(fixture, group) in &members {
        if placed.insert(fixture) {
            let last = group.and_then(|group| {
                order
                    .iter()
                    .rposition(|f| group_of.get(f).copied().flatten() == Some(group))
            });
            match last {
                Some(last) => order.insert(last + 1, fixture),
                None => order.push(fixture),
            }
        }
    }
    // The places of grouped fixtures are filled group by group, in the order
    // in which the groups appear.
    let mut blocks: Vec<&str> = Vec::new();
    for f in &order {
        if let Some(Some(group)) = group_of.get(f)
            && !blocks.contains(group)
        {
            blocks.push(group);
        }
    }
    let mut grouped = blocks
        .iter()
        .flat_map(|&block| members.iter().filter(move |m| m.1 == Some(block)))
        .map(|m| m.0);
    for place in &mut order {
        if group_of.get(place).copied().flatten().is_some()
            && let Some(next) = grouped.next()
        {
            *place = next;
        }
    }
    instance.order = order;
}

/// The attribute that the lane `output` is named after.
// @req FR-962
fn named(output: &str) -> Option<Attribute> {
    NAMED
        .iter()
        .find(|(_, name)| name.eq_ignore_ascii_case(output))
        .map(|(a, _)| *a)
}

/// The attributes that the lane `output` drives on `fixture` of the targeted
/// `group`: those set for the fixture, else for its group, else for all
/// targets, else the one of its name.
// @req FR-962, FR-963
pub(super) fn attributes(
    instance: &EffectInstance,
    output: &str,
    fixture: FixtureId,
    group: Option<&str>,
) -> Vec<Attribute> {
    let single = EffectTarget::Fixture { fixture };
    let group = group.map(|group| EffectTarget::Group {
        group: group.to_string(),
    });
    let choice = instance
        .choice(output, Some(&single))
        .or_else(|| instance.choice(output, Some(group.as_ref()?)))
        .or_else(|| instance.choice(output, None));
    match choice {
        Some(choice) => choice
            .channels
            .iter()
            .filter_map(|c| match c {
                EffectChannel::Attribute { attribute } => Some(*attribute),
                EffectChannel::Channel { .. } => None,
            })
            .collect(),
        None => named(output).into_iter().collect(),
    }
}

/// Whether the lane `output` drives the group channel target `target`, whose
/// channel is `channel`.
// @req FR-960, FR-963
pub(super) fn drives_channel(
    instance: &EffectInstance,
    output: &str,
    target: &EffectTarget,
    channel: &str,
) -> bool {
    let choice = instance
        .choice(output, Some(target))
        .or_else(|| instance.choice(output, None));
    match choice {
        Some(choice) => choice.channels.iter().any(|c| match c {
            EffectChannel::Attribute { attribute } => {
                attribute.to_string().eq_ignore_ascii_case(channel)
            }
            EffectChannel::Channel { channel: name } => name == channel,
        }),
        None => output.eq_ignore_ascii_case(channel),
    }
}

impl Engine {
    /// Refuses a target that the show does not have.
    pub(super) fn check_target(&self, target: &EffectTarget) -> Result<(), EngineError> {
        match target {
            EffectTarget::Group { group } | EffectTarget::GroupChannel { group, .. } => {
                self.group_index(group).map(|_| ())
            }
            EffectTarget::Fixture { fixture } => {
                if self.fixtures.iter().any(|f| f.id == *fixture) {
                    Ok(())
                } else {
                    Err(EngineError(format!("there is no fixture {}", fixture.0)))
                }
            }
        }
    }

    /// Ticks or unticks one target of an instance. A fixture taken out of a
    /// targeted group leaves the others of the group as single fixtures in
    /// the same places, with the channels set for the group.
    // @req FR-960, FR-963
    pub fn set_effect_target(
        &mut self,
        name: &str,
        target: EffectTarget,
        on: bool,
    ) -> Result<(), EngineError> {
        let mut instance = self.instance(name)?.clone();
        if on {
            self.check_target(&target)?;
            instance.targets.push(target);
        } else {
            if let EffectTarget::Fixture { fixture } = target {
                split_groups(&mut instance, &self.groups, fixture);
            }
            instance.targets.retain(|t| t != &target);
            for choices in instance.channels.values_mut() {
                choices.retain(|c| c.target.as_ref() != Some(&target));
            }
            instance.channels.retain(|_, c| !c.is_empty());
        }
        self.replace_instance(instance)
    }

    /// Sets the channels of a lane for `target`, or for all targets; none of
    /// them is Nothing, and without `channels` the choice goes. What was set
    /// for the targets it covers goes with it.
    // @req FR-963
    pub fn set_effect_channels(
        &mut self,
        name: &str,
        output: &str,
        target: Option<EffectTarget>,
        channels: Option<Vec<EffectChannel>>,
    ) -> Result<(), EngineError> {
        let mut instance = self.instance(name)?.clone();
        let output = self.output_of(&instance.definition, output)?;
        let covered: Vec<FixtureId> = match &target {
            Some(EffectTarget::Group { group }) => instance
                .order
                .iter()
                .copied()
                .filter(|&f| owner(&instance, &self.groups, f) == Some(group.as_str()))
                .collect(),
            _ => Vec::new(),
        };
        let choices = instance.channels.entry(output.clone()).or_default();
        choices.retain(|c| match (&target, &c.target) {
            (None, _) => false,
            (Some(_), Some(EffectTarget::Fixture { fixture })) if covered.contains(fixture) => {
                false
            }
            (new, old) => new != old,
        });
        if let Some(channels) = channels {
            choices.push(EffectChoice { target, channels });
        }
        if choices.is_empty() {
            instance.channels.remove(&output);
        }
        self.replace_instance(instance)
    }

    /// Sets how the order of one instance gives its fixtures their numbers.
    // @req FR-971, FR-997
    pub fn set_effect_direction(
        &mut self,
        name: &str,
        direction: EffectDirection,
    ) -> Result<(), EngineError> {
        let mut instance = self.instance(name)?.clone();
        instance.direction = direction;
        self.replace_instance(instance)
    }

    /// Numbers each target of one instance on its own, or all as one line.
    // @req FR-974
    pub fn set_effect_each_target(&mut self, name: &str, on: bool) -> Result<(), EngineError> {
        let mut instance = self.instance(name)?.clone();
        instance.each_target = on;
        self.replace_instance(instance)
    }

    /// Moves a single fixture to the place `to` of the order of one instance.
    // @req FR-965
    pub fn move_effect_fixture(
        &mut self,
        name: &str,
        fixture: FixtureId,
        to: usize,
    ) -> Result<(), EngineError> {
        let mut instance = self.instance(name)?.clone();
        let Some(from) = instance.order.iter().position(|&f| f == fixture) else {
            return Err(EngineError(format!("'{name}' has no such fixture")));
        };
        if let Some(group) = owner(&instance, &self.groups, fixture) {
            return Err(EngineError(format!(
                "the fixture keeps its place in the group '{group}'"
            )));
        }
        instance.order.remove(from);
        instance.order.insert(to.min(instance.order.len()), fixture);
        self.replace_instance(instance)
    }

    /// Moves the block of the targeted `group`, with what stands inside it,
    /// before or after the fixtures of the target `other`.
    // @req FR-965
    pub fn move_effect_group(
        &mut self,
        name: &str,
        group: &str,
        other: &EffectTarget,
        after: bool,
    ) -> Result<(), EngineError> {
        let mut instance = self.instance(name)?.clone();
        let refuse = || EngineError(format!("'{group}' cannot be moved there"));
        let of_group: Vec<FixtureId> = instance
            .order
            .iter()
            .copied()
            .filter(|&f| owner(&instance, &self.groups, f) == Some(group))
            .collect();
        let of_other: Vec<FixtureId> = match other {
            EffectTarget::Group { group } => instance
                .order
                .iter()
                .copied()
                .filter(|&f| owner(&instance, &self.groups, f) == Some(group.as_str()))
                .collect(),
            EffectTarget::Fixture { fixture } => vec![*fixture],
            EffectTarget::GroupChannel { .. } => Vec::new(),
        };
        let span = |order: &[FixtureId], of: &[FixtureId]| {
            let first = order.iter().position(|f| of.contains(f))?;
            let last = order.iter().rposition(|f| of.contains(f))?;
            Some((first, last))
        };
        let (first, last) = span(&instance.order, &of_group).ok_or_else(refuse)?;
        let block: Vec<FixtureId> = instance.order.drain(first..=last).collect();
        if of_other.iter().any(|f| block.contains(f)) {
            return Err(refuse());
        }
        let (start, end) = span(&instance.order, &of_other).ok_or_else(refuse)?;
        let at = if after { end + 1 } else { start };
        instance.order.splice(at..at, block);
        self.replace_instance(instance)
    }

    /// Orders the targets once by the place of their first fixture on the
    /// stage from left to right; nothing follows the stage later (Q-542).
    // @req FR-965
    pub fn sort_effect_by_stage(&mut self, name: &str) -> Result<(), EngineError> {
        let mut instance = self.instance(name)?.clone();
        let x = |target: &EffectTarget| {
            let first = match target {
                EffectTarget::Group { group } => self
                    .groups
                    .iter()
                    .find(|g| &g.name == group)
                    .and_then(|g| g.fixtures.first().copied()),
                EffectTarget::Fixture { fixture } => Some(*fixture),
                EffectTarget::GroupChannel { .. } => None,
            };
            let place = |id| {
                self.placements()
                    .iter()
                    .find(|p: &&Placement| p.fixture == id)
            };
            first.and_then(place).map_or(f32::MAX, |p| p.x)
        };
        instance.targets.sort_by(|a, b| x(a).total_cmp(&x(b)));
        instance.order.clear();
        self.replace_instance(instance)
    }
}

/// Puts single fixtures in the place of every targeted group that holds
/// `fixture`, without that one.
fn split_groups(instance: &mut EffectInstance, groups: &[Group], fixture: FixtureId) {
    let holds = |t: &EffectTarget| match t {
        EffectTarget::Group { group } => groups
            .iter()
            .find(|g| &g.name == group && g.fixtures.contains(&fixture)),
        _ => None,
    };
    while let Some((at, group)) = instance
        .targets
        .iter()
        .enumerate()
        .find_map(|(at, t)| Some((at, holds(t)?)))
    {
        let old = instance.targets.remove(at);
        let others: Vec<FixtureId> = group
            .fixtures
            .iter()
            .copied()
            .filter(|&f| f != fixture)
            .collect();
        let singles = others
            .iter()
            .map(|&fixture| EffectTarget::Fixture { fixture });
        instance.targets.splice(at..at, singles);
        for choices in instance.channels.values_mut() {
            let Some(found) = choices.iter().position(|c| c.target.as_ref() == Some(&old)) else {
                continue;
            };
            let choice = choices.remove(found);
            for &fixture in &others {
                let target = Some(EffectTarget::Fixture { fixture });
                if !choices.iter().any(|c| c.target == target) {
                    choices.push(EffectChoice {
                        target,
                        channels: choice.channels.clone(),
                    });
                }
            }
        }
    }
}
