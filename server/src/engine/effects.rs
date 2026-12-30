//! The effect definitions and instances of the show, and what running
//! instances give the mix (ADR-0110, ADR-0112): each connected output is one
//! more source of the channels it targets.
//!
//! @req FR-815, FR-816, FR-817, FR-822, FR-991, FR-960, FR-961, FR-968, FR-975
//! @req FR-977

use crate::shared::Shared;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::effect_targets::{attributes, drives_channel, numbers, owner, settle};
use super::link_rows::InputRow;
use super::mixing::{ChannelMix, Routing};
use super::shaped_level;
use super::{
    Attribute, Engine, EngineError, Fixture, FixtureId, FlashTarget, PaletteColour, Processing,
    Rgb, RowKey, RowKind,
};
use crate::effects::flash::FlashWatch;
use crate::effects::plan::Moment;
use crate::effects::{
    BuiltIn, EffectChannel, EffectConnection, EffectDefinition, EffectDirection, EffectInstance,
    EffectTarget, Effects, LaneType, MAX_RUNNING, Plan, StepKind, spelling,
};
use crate::fade::Ramp;
use crate::layouts::{ControlKind, Link, RowDrive};

/// A running instance.
#[derive(Clone, Debug)]
struct Running {
    name: String,
    /// When it was started, for the latest change wins of the mix.
    order: u64,
    /// Its place among the running instances in the order of their starts.
    started: u64,
    start: Instant,
    /// The share it has faded in, 0 to 1 (FR-818).
    level: Ramp,
    /// What a Speed fader multiplies its Clock steps and Tempo by, 0 to 2,
    /// and the share a Size fader lets its outputs count with, 0 to 1; both
    /// for as long as it runs (FR-916).
    speed: f32,
    size: f32,
    /// It fades out and is then removed.
    stopping: bool,
    /// A button started it, so a column release leaves it running (FR-837).
    held: bool,
    /// What the instance is linked to; none while something is missing.
    bound: Option<Bound>,
    memory: Option<Memory>,
    /// For an instance that acts after the mix, memories per output of its
    /// definition, one for each channel it drives on a fixture: each runs
    /// with the value before its own channel (FR-816).
    after: Vec<Vec<Option<Memory>>>,
}

/// An instance with its names resolved, once per change (ADR-0112).
#[derive(Clone, Debug)]
struct Bound {
    /// The place of the instance in the show.
    instance: usize,
    plan: Arc<Plan>,
    inputs: Vec<Input>,
    /// The fixtures it runs for: those of its order, then those that only a
    /// group channel target reaches.
    entries: Vec<Entry>,
    /// The entry of each fixture.
    places: HashMap<FixtureId, usize>,
    /// How many of the entries are numbered as one line, which an instance
    /// that reads this one runs through.
    ordered: usize,
    /// The channels it drives, output by output.
    drives: Vec<Drive>,
    /// The drives of each entry.
    by_entry: Vec<Vec<usize>>,
    colours: HashMap<u32, Vec<Rgb>>,
    /// The slot of each output of the definition, for an instance that acts
    /// after the mix; else none.
    after: Option<Vec<Option<usize>>>,
}

/// A fixture an instance runs for, with its number and their count.
#[derive(Clone, Copy, Debug)]
struct Entry {
    fixture: FixtureId,
    /// Its place in the order, by which it reads the output of another
    /// instance.
    place: usize,
    i: usize,
    n: usize,
}

/// One channel that one output drives on one fixture.
#[derive(Clone, Copy, Debug)]
struct Drive {
    /// The place of the output in the definition.
    output: usize,
    /// The lane it publishes.
    slot: usize,
    entry: usize,
    to: DriveTo,
}

#[derive(Clone, Copy, Debug)]
enum DriveTo {
    /// An attribute of the fixture, through the group channel of that
    /// attribute if its group, at `group` of the show, has one (FR-360).
    Fixture {
        attribute: Attribute,
        group: Option<usize>,
    },
    /// The group channel of the target at this place of the instance.
    Channel { target: usize },
}

#[derive(Clone, Debug)]
struct Input {
    kind: LaneType,
    default: f32,
    /// Filled with the value before (FR-816).
    before: bool,
    from: Option<From>,
    /// The shaping and send amount of the link row that feeds it (FR-1232).
    row: Option<InputRow>,
}

/// Where an input gets its value.
#[derive(Clone, Debug)]
enum From {
    Connection(EffectConnection),
    /// The lane `slot` of the running instance at `at`, which runs before.
    /// `output` is its place among the outputs of the definition.
    Output {
        at: usize,
        slot: usize,
        output: usize,
    },
}

/// The phase and the values of a running instance.
#[derive(Clone, Debug)]
struct Memory {
    plan: Arc<Plan>,
    last: Instant,
    /// The frame it was run for and the inputs it was run with.
    ran: Option<Instant>,
    given: Vec<f32>,
    inputs: Vec<f32>,
    t: f64,
    beat: f64,
    n: usize,
    values: Vec<f32>,
    memory: Vec<f64>,
    /// The time the current frame lets pass.
    dt: f64,
    /// The fixtures that were run for the current frame, one after another
    /// (FR-816).
    done: Vec<bool>,
    /// The intensity and colour values it sends, watched for flashes.
    flashes: Vec<FlashWatch>,
    flashing: bool,
}

#[derive(Clone, Debug, Default)]
struct Runtime {
    /// The running instances, each after those that feed it.
    running: Vec<Running>,
    /// The colour of each name that the running instances were given.
    colours: Vec<PaletteColour>,
    /// How often a step plan was run for a group.
    runs: u64,
}

/// The effects of the engine.
#[derive(Debug, Default)]
pub(super) struct EffectEngine {
    pub(super) show: Shared<Effects>,
    /// The compiled plan of each definition, by name.
    plans: HashMap<String, Arc<Plan>>,
    runtime: Mutex<Runtime>,
    /// The messages about definitions left out of the loaded project.
    refused: Vec<String>,
    /// The flashing instances as the devices were told last.
    flashing_told: Vec<String>,
    /// Counts the starts.
    starts: u64,
    /// The starts (true) and stops that wait for their beat.
    queued: Vec<(String, bool, Instant)>,
    /// Those of the waiting starts that run the instance from its first step
    /// (FR-1057).
    restarts: BTreeSet<String>,
    /// Speed and size for instances that wait to start (FR-1058).
    waiting_rates: Vec<(String, EffectRate, f32)>,
    /// The time of the frame that is being sent, so that reports between
    /// two frames do not run the steps again.
    frame_time: Option<Instant>,
}

impl Clone for EffectEngine {
    fn clone(&self) -> Self {
        let runtime = self.runtime.lock().unwrap_or_else(PoisonError::into_inner);
        EffectEngine {
            show: self.show.clone(),
            plans: self.plans.clone(),
            runtime: Mutex::new(runtime.clone()),
            refused: self.refused.clone(),
            flashing_told: self.flashing_told.clone(),
            starts: self.starts,
            queued: self.queued.clone(),
            restarts: self.restarts.clone(),
            waiting_rates: self.waiting_rates.clone(),
            frame_time: self.frame_time,
        }
    }
}

/// A lane of an instance that drives nothing on a group channel because its
/// value differs between fixtures: a cell of the output matrix in error.
// @req FR-975
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct EffectCellError {
    pub instance: String,
    pub output: String,
    pub group: String,
    pub channel: String,
    /// What is shown under the name of the instance.
    pub message: String,
}

const PHASED_ON_CHANNEL: &str = "Phased lane on a group channel";

/// A start or stop of an instance that waits for its beat.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct QueuedEffect {
    pub name: String,
    /// Whether it waits to start; else it waits to stop.
    pub start: bool,
    /// The beat at which it happens.
    pub beat: f64,
}

/// The group and group channel a value passes, with their processing.
type Via<'a> = Option<(&'a str, &'a str, Processing)>;

/// One value of one output of a running instance.
pub(super) struct EffectSource<'a> {
    pub(super) fixture: FixtureId,
    pub(super) attribute: Attribute,
    pub(super) name: &'a str,
    /// The value given, and the value on the fixture channel, in percent.
    pub(super) sent: f32,
    pub(super) level: f32,
    pub(super) order: u64,
    /// The share of its fade in or out (FR-818).
    pub(super) fade: f32,
    /// The share that the Size fader of the instance leaves (FR-916).
    pub(super) size: f32,
    /// The group and group channel it passes, with their processing.
    pub(super) via: Via<'a>,
    /// The instance is muted (FR-1278).
    pub(super) muted: bool,
}

fn no_effect(name: &str) -> EngineError {
    EngineError(format!("there is no effect '{name}'"))
}

fn no_instance(name: &str) -> EngineError {
    EngineError(format!("there is no instance '{name}'"))
}

/// The most refused definitions that are named one by one.
const MAX_NAMED: usize = 100;

fn is_light(attribute: Attribute) -> bool {
    matches!(
        super::attribute_type(attribute),
        super::AttributeType::Intensity | super::AttributeType::Colour
    )
}

/// What `set_effect_rate` sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum EffectRate {
    Speed,
    Size,
}

impl Engine {
    /// Resolve effect output names to the plan slots once per graph change.
    // @req FR-1597, FR-1602
    pub(super) fn resolve_master_effect_slots(&self) -> Vec<Vec<(usize, usize)>> {
        let mut slots = vec![Vec::new(); self.effects.show.instances.len()];
        for &master_index in &self.master_unique {
            let super::MasterInput::Output { instance, output } = &self.masters[master_index].input
            else {
                continue;
            };
            let Some((instance_index, found)) = self
                .effects
                .show
                .instances
                .iter()
                .enumerate()
                .find(|(_, i)| i.name == *instance)
            else {
                continue;
            };
            let Some(plan) = self.effects.plans.get(&found.definition) else {
                continue;
            };
            if let Some(slot) = plan.output(output) {
                slots[instance_index].push((master_index, slot));
            }
        }
        slots
    }

    /// The running instances that switch an intensity or a colour more than
    /// 3 times per second between low and high.
    // @req FR-838
    pub fn flashing_effects(&self) -> Vec<String> {
        self.runtime()
            .running
            .iter()
            .filter(|r| {
                r.memory
                    .iter()
                    .chain(r.after.iter().flatten().flatten())
                    .any(|m| m.flashing)
            })
            .map(|r| r.name.clone())
            .collect()
    }

    /// What was refused of the effects of the loaded project, by name.
    // @req NFR-072
    pub fn refused_effects(&self) -> &[String] {
        &self.effects.refused
    }

    /// The definitions and instances of the show.
    pub fn effects(&self) -> &Effects {
        &self.effects.show
    }

    /// The names of the running instances, in the order they started,
    /// without those that fade out.
    pub fn running_effects(&self) -> Vec<String> {
        let runtime = self.runtime();
        let mut running: Vec<&Running> = runtime.running.iter().filter(|r| !r.stopping).collect();
        running.sort_by_key(|r| r.started);
        running.iter().map(|r| r.name.clone()).collect()
    }

    fn runtime(&self) -> MutexGuard<'_, Runtime> {
        self.effects
            .runtime
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn runtime_mut(&mut self) -> &mut Runtime {
        self.effects
            .runtime
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// How often the steps of an instance were run; once per frame for each
    /// running instance.
    pub fn effect_runs(&self) -> u64 {
        self.runtime().runs
    }

    /// The time of the frame being sent; reports made with it in place do
    /// not run the steps again.
    pub(super) fn set_frame_time(&mut self, now: Instant) {
        self.effects.frame_time = Some(now);
    }

    fn definition_index(&self, name: &str) -> Result<usize, EngineError> {
        self.effects
            .show
            .definitions
            .iter()
            .position(|d| d.name == name)
            .ok_or_else(|| no_effect(name))
    }

    fn free_definition_name(&self, name: &str) -> Result<String, EngineError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(EngineError("an effect needs a name".into()));
        }
        if self.definition_index(name).is_ok() {
            return Err(EngineError(format!("there is already an effect '{name}'")));
        }
        Ok(name.to_string())
    }

    /// Creates a definition that passes its one input through (FR-802).
    // @req FR-800, FR-802
    pub fn create_effect_definition(&mut self, name: &str) -> Result<(), EngineError> {
        let name = self.free_definition_name(name)?;
        self.set_effect_definition(EffectDefinition::new(&name))
    }

    /// Creates the definition, or replaces the one of the same name; running
    /// instances go on with their phases.
    // @req FR-800, FR-822, FR-832
    pub fn set_effect_definition(
        &mut self,
        mut definition: EffectDefinition,
    ) -> Result<(), EngineError> {
        // @req FR-932
        for colour in definition.steps.iter_mut().flat_map(|s| &mut s.colours) {
            if let super::Step::Palette(reference) = colour {
                *colour = super::Step::Name(std::mem::take(&mut reference.colour));
            }
        }
        // Spread steps of before chose an order of their own, which the
        // order of the instance took over.
        // @req FR-967
        for step in &mut definition.steps {
            if step.kind == StepKind::Spread {
                step.settings.remove("order");
                step.settings.remove("along");
            }
        }
        let index = self.definition_index(&definition.name).ok();
        definition.check().map_err(|e| EngineError(e.0))?;
        definition = definition.spelled();
        definition.settle_formulas(index.map(|i| &self.effects.show.definitions[i]));
        let plan = Plan::compile(&definition).map_err(|e| EngineError(e.0))?;
        self.effects
            .plans
            .insert(definition.name.clone(), Arc::new(plan));
        // Instances lose the connections of inputs and outputs that are gone.
        for instance in &mut self.effects.show.instances {
            if instance.definition == definition.name {
                let inputs = &definition.inputs;
                instance
                    .inputs
                    .retain(|name, _| inputs.iter().any(|i| &i.name == name));
                let outputs = &definition.outputs;
                instance
                    .channels
                    .retain(|name, _| outputs.iter().any(|o| &o.name == name));
            }
        }
        match index {
            Some(i) => self.effects.show.definitions[i] = definition,
            None => self.effects.show.definitions.push(definition),
        }
        self.relink();
        self.reconcile_masters();
        Ok(())
    }

    /// Copies the definition `from` under the name `to`.
    // @req FR-800
    pub fn copy_effect_definition(&mut self, from: &str, to: &str) -> Result<(), EngineError> {
        let index = self.definition_index(from)?;
        let name = self.free_definition_name(to)?;
        let definition = EffectDefinition {
            name,
            ..self.effects.show.definitions[index].clone()
        };
        self.set_effect_definition(definition)
    }

    // @req FR-800
    pub fn rename_effect_definition(&mut self, from: &str, to: &str) -> Result<(), EngineError> {
        let index = self.definition_index(from)?;
        if from == to.trim() {
            return Ok(());
        }
        let to = self.free_definition_name(to)?;
        self.effects.show.definitions[index].name.clone_from(&to);
        if let Some(plan) = self.effects.plans.remove(from) {
            self.effects.plans.insert(to.clone(), plan);
        }
        for instance in &mut self.effects.show.instances {
            if instance.definition == from {
                instance.definition.clone_from(&to);
            }
        }
        self.relink();
        Ok(())
    }

    /// Deletes a definition; one with instances only when `confirmed`, and
    /// its instances with it.
    // @req FR-800
    pub fn delete_effect_definition(
        &mut self,
        name: &str,
        confirmed: bool,
    ) -> Result<(), EngineError> {
        let index = self.definition_index(name)?;
        let used: Vec<String> = self
            .effects
            .show
            .instances
            .iter()
            .filter(|i| i.definition == name)
            .map(|i| i.name.clone())
            .collect();
        if !used.is_empty() && !confirmed {
            return Err(EngineError(format!(
                "'{name}' is used by {}; confirm to delete it with them",
                used.join(", ")
            )));
        }
        for instance in used {
            self.remove_effect_instance(&instance)?;
        }
        self.effects.show.definitions.remove(index);
        self.effects.plans.remove(name);
        self.relink();
        Ok(())
    }

    /// Removes a lane of a definition; one that is used only when
    /// `confirmed`, and every use is then unset (FR-808).
    // @req FR-808
    pub fn remove_effect_lane(
        &mut self,
        definition: &str,
        lane: &str,
        confirmed: bool,
    ) -> Result<(), EngineError> {
        let index = self.definition_index(definition)?;
        let mut changed = self.effects.show.definitions[index].clone();
        let uses = changed.uses_of(lane);
        if !uses.is_empty() && !confirmed {
            let list: Vec<String> = uses.iter().map(ToString::to_string).collect();
            return Err(EngineError(format!(
                "'{lane}' is used by {}; confirm to remove it",
                list.join(", ")
            )));
        }
        changed.remove_lane(lane).map_err(|e| EngineError(e.0))?;
        self.set_effect_definition(changed)
    }

    pub(super) fn instance_index(&self, name: &str) -> Result<usize, EngineError> {
        self.effects
            .show
            .instances
            .iter()
            .position(|i| i.name == name)
            .ok_or_else(|| no_instance(name))
    }

    pub(super) fn instance(&self, name: &str) -> Result<&EffectInstance, EngineError> {
        Ok(&self.effects.show.instances[self.instance_index(name)?])
    }

    /// The output `name` of the definition, as it spells it (FR-833).
    pub(super) fn output_of(&self, definition: &str, name: &str) -> Result<String, EngineError> {
        let found = &self.effects.show.definitions[self.definition_index(definition)?];
        spelling(name, found.outputs.iter().map(|o| &o.name))
            .cloned()
            .ok_or_else(|| EngineError(format!("'{definition}' has no output '{name}'")))
    }

    /// Gives an instance another name. It keeps its place and goes on
    /// running, and the controls, displays, MIDI links, Session clips and
    /// inputs that name it follow.
    // @req FR-988
    pub fn rename_effect_instance(&mut self, from: &str, to: &str) -> Result<(), EngineError> {
        let index = self.instance_index(from)?;
        let to = to.trim().to_string();
        if to.is_empty() {
            return Err(EngineError("an instance needs a name".into()));
        }
        if to == from {
            return Ok(());
        }
        if self.instance_index(&to).is_ok() {
            return Err(EngineError(format!("there is already an instance '{to}'")));
        }
        self.effects.show.instances[index].name.clone_from(&to);
        for instance in &mut self.effects.show.instances {
            for connection in instance.inputs.values_mut() {
                if let EffectConnection::Output { instance, .. } = connection
                    && instance == from
                {
                    instance.clone_from(&to);
                }
            }
        }
        for queued in &mut self.effects.queued {
            if queued.0 == from {
                queued.0.clone_from(&to);
            }
        }
        for running in &mut self.runtime_mut().running {
            if running.name == from {
                running.name.clone_from(&to);
            }
        }
        self.rename_effect_uses(from, &to);
        self.rename_effect_parts(from, &to);
        self.rename_rows(|row| {
            if row.kind == RowKind::Effect && row.name == from {
                row.name.clone_from(&to);
            }
        });
        self.relink();
        for master in &mut self.masters {
            if let super::MasterInput::Output { instance, .. } = &mut master.input
                && instance == from
            {
                instance.clone_from(&to);
            }
        }
        self.resolve_masters();
        Ok(())
    }

    /// Creates the instance, or changes the one of the same name; a running
    /// one keeps running.
    // @req FR-960, FR-961
    pub fn set_effect_instance(&mut self, mut instance: EffectInstance) -> Result<(), EngineError> {
        instance.name = instance.name.trim().to_string();
        if instance.name.is_empty() {
            return Err(EngineError("an instance needs a name".into()));
        }
        let index = self.definition_index(&instance.definition)?;
        for target in &instance.targets {
            self.check_target(target)?;
        }
        // The mute changes by its own command only.
        // @req FR-1283, FR-1285
        if let Ok(old) = self.instance(&instance.name) {
            instance.muted = old.muted;
        }
        let definition = &self.effects.show.definitions[index];
        spell_connections(&mut instance, definition);
        for input in instance.inputs.keys() {
            if !definition.inputs.iter().any(|i| &i.name == input) {
                return Err(EngineError(format!(
                    "'{}' has no input '{input}'",
                    definition.name
                )));
            }
        }
        for output in instance.channels.keys() {
            self.output_of(&instance.definition, output)?;
        }
        for connection in instance.inputs.values_mut() {
            if let EffectConnection::Output {
                instance: from,
                output,
            } = connection
            {
                let after = definition.reads_before();
                *output = self.check_feed(&instance.name, from, output, after)?;
            }
        }
        if !self.masters.is_empty() {
            let before = self.effects.show.clone();
            let mut candidate = instance.clone();
            settle(&mut candidate, &self.groups, &self.fixtures);
            match self.instance_index(&candidate.name) {
                Ok(index) => self.effects.show.instances[index] = candidate,
                Err(_) => self.effects.show.instances.push(candidate),
            }
            let conflict = self.master_source_conflict();
            self.effects.show = before;
            if conflict {
                return Err(EngineError(
                    "an input cannot source a channel it masters".into(),
                ));
            }
        }
        self.replace_instance(instance)?;
        // @req FR-1232
        self.sync_input_rows();
        Ok(())
    }

    /// Stores a checked instance with its order brought up to date.
    pub(super) fn replace_instance(
        &mut self,
        mut instance: EffectInstance,
    ) -> Result<(), EngineError> {
        settle(&mut instance, &self.groups, &self.fixtures);
        match self.instance_index(&instance.name) {
            Ok(i) => self.effects.show.instances[i] = instance,
            Err(_) => self.effects.show.instances.push(instance),
        }
        self.relink();
        // @req FR-1126
        self.sync_default();
        // @req FR-1034
        self.settle_rows();
        Ok(())
    }

    /// Brings every instance up to date with the groups and fixtures of the
    /// show: fixtures that left drop out, new ones of a targeted group join
    /// (FR-966).
    // @req FR-966
    pub(super) fn settle_effects(&mut self) {
        for instance in &mut self.effects.show.instances {
            settle(instance, &self.groups, &self.fixtures);
        }
        self.relink();
        // @req FR-1034
        self.settle_rows();
    }

    /// Takes removed fixtures out of the targets and channel choices.
    pub(super) fn forget_effect_fixtures(&mut self, gone: &[FixtureId]) {
        let gone = |t: &EffectTarget| matches!(t, EffectTarget::Fixture { fixture } if gone.contains(fixture));
        for instance in &mut self.effects.show.instances {
            instance.targets.retain(|t| !gone(t));
            for choices in instance.channels.values_mut() {
                choices.retain(|c| !c.target.as_ref().is_some_and(gone));
            }
            instance.channels.retain(|_, c| !c.is_empty());
        }
        self.settle_effects();
    }

    /// The names of the instances that target the group `group` or one of
    /// its group channels, or read one.
    // @req FR-056, FR-998
    pub(super) fn effect_users_of_group<'a>(
        &'a self,
        group: &'a str,
    ) -> impl Iterator<Item = &'a str> {
        self.effects
            .show
            .instances
            .iter()
            .filter(move |i| {
                i.targets.iter().any(|t| {
                    matches!(t, EffectTarget::Group { group: g }
                        | EffectTarget::GroupChannel { group: g, .. } if g == group)
                }) || i.inputs.values().any(
                    |c| matches!(c, EffectConnection::GroupChannel { group: g, .. } if g == group),
                )
            })
            .map(|i| i.name.as_str())
    }

    /// Takes a deleted group, or with `channel` one of its group channels,
    /// out of the targets, channel choices and inputs of the instances; the
    /// caller brings their order up to date.
    // @req FR-998
    pub(super) fn forget_effect_group(&mut self, group: &str, channel: Option<&str>) {
        let gone = |t: &EffectTarget| match t {
            EffectTarget::Group { group: g } => channel.is_none() && g == group,
            EffectTarget::GroupChannel {
                group: g,
                channel: c,
            } => g == group && channel.is_none_or(|x| x == c),
            EffectTarget::Fixture { .. } => false,
        };
        for instance in &mut self.effects.show.instances {
            instance.targets.retain(|t| !gone(t));
            for choices in instance.channels.values_mut() {
                choices.retain(|c| !c.target.as_ref().is_some_and(gone));
            }
            instance.channels.retain(|_, c| !c.is_empty());
            instance.inputs.retain(|_, connection| {
                !matches!(connection, EffectConnection::GroupChannel { group: g, channel: c }
                    if g == group && channel.is_none_or(|x| x == c))
            });
        }
    }

    /// Whether `to` may read `output` of `from`: the output must exist and
    /// no loop may arise.
    /// Gives the name of the output as its definition spells it.
    /// `after` is whether `to` acts after the mix (FR-816).
    // @req FR-817
    fn check_feed(
        &self,
        to: &str,
        from: &str,
        output: &str,
        after: bool,
    ) -> Result<String, EngineError> {
        let mut spelled = output.to_string();
        if from != to {
            let source = &self.effects.show.instances[self.instance_index(from)?];
            let index = self.definition_index(&source.definition)?;
            if self.effects.show.definitions[index].reads_before() && !after {
                return Err(EngineError(format!(
                    "'{from}' reads the value before it and acts after the mix, so '{to}' cannot read it"
                )));
            }
            let outputs = &self.effects.show.definitions[index].outputs;
            spelled = spelling(output, outputs.iter().map(|o| &o.name))
                .ok_or_else(|| EngineError(format!("'{from}' has no output '{output}'")))?
                .clone();
        }
        // The way back from `from` to `to` through what already feeds it.
        let mut ways = vec![vec![from.to_string()]];
        let mut seen = std::collections::BTreeSet::new();
        while let Some(way) = ways.pop() {
            let last = way.last().map_or("", String::as_str);
            if last == to {
                return Err(EngineError(format!(
                    "this would make a loop of {}",
                    way.join(", ")
                )));
            }
            if !seen.insert(last.to_string()) {
                continue;
            }
            for feeder in self.feeders(last) {
                let mut longer = way.clone();
                longer.push(feeder);
                ways.push(longer);
            }
        }
        Ok(spelled)
    }

    /// The instances whose outputs feed the instance `name`.
    fn feeders(&self, name: &str) -> Vec<String> {
        self.effects
            .show
            .instances
            .iter()
            .filter(|i| i.name == name)
            .flat_map(|i| i.inputs.values())
            .filter_map(|c| match c {
                EffectConnection::Output { instance, .. } => Some(instance.clone()),
                _ => None,
            })
            .collect()
    }

    /// Orders the running instances so that each comes after its feeders and
    /// resolves their names, so that a frame needs no lookup by name.
    // @req FR-815
    pub(super) fn relink(&mut self) {
        let mut waiting = std::mem::take(&mut self.runtime_mut().running);
        let mut running: Vec<Running> = Vec::with_capacity(waiting.len());
        while !waiting.is_empty() {
            let ready = waiting
                .iter()
                .position(|r| {
                    let feeders = self.feeders(&r.name);
                    feeders
                        .iter()
                        .all(|f| !waiting.iter().any(|w| &w.name == f))
                })
                // Instances of a damaged file may form a loop.
                .unwrap_or(0);
            running.push(waiting.remove(ready));
        }
        for k in 0..running.len() {
            let bound = self.bind(&running[k].name, &running[..k]);
            // New numbers count at once, not only from the next frame on.
            let numbers = |b: &Option<Bound>| -> Vec<(usize, usize)> {
                b.iter()
                    .flat_map(|b| &b.entries)
                    .map(|e| (e.i, e.n))
                    .collect()
            };
            if numbers(&running[k].bound) != numbers(&bound) {
                let Running { memory, after, .. } = &mut running[k];
                for memory in memory
                    .iter_mut()
                    .chain(after.iter_mut().flatten().flatten())
                {
                    memory.ran = None;
                }
            }
            running[k].bound = bound;
        }
        self.runtime_mut().running = running;
    }

    /// The instance `name` with its names resolved; `before` are the running
    /// instances that run before it.
    fn bind(&self, name: &str, before: &[Running]) -> Option<Bound> {
        let show = &self.effects.show;
        let index = show.instances.iter().position(|i| i.name == name)?;
        let instance = &show.instances[index];
        let definition = show
            .definitions
            .iter()
            .find(|d| d.name == instance.definition)?;
        let plan = self.effects.plans.get(&instance.definition)?.clone();
        let inputs = definition
            .inputs
            .iter()
            .map(|input| {
                let from = instance.inputs.get(&input.name).and_then(|c| match c {
                    EffectConnection::Output { instance, output } => {
                        let at = before.iter().position(|r| &r.name == instance)?;
                        let source = before[at].bound.as_ref()?;
                        // What acts after the mix is not there before it.
                        if source.after.is_some() && !definition.reads_before() {
                            return None;
                        }
                        let slot = source.plan.output(output)?;
                        let definition = show.instances.get(source.instance)?.definition.as_str();
                        let output = show
                            .definitions
                            .iter()
                            .find(|d| d.name == definition)?
                            .outputs
                            .iter()
                            .position(|o| &o.name == output)?;
                        Some(From::Output { at, slot, output })
                    }
                    other => Some(From::Connection(other.clone())),
                });
                // @req FR-1232
                let row = match instance.inputs.get(&input.name) {
                    Some(EffectConnection::Control { control }) => {
                        self.input_row(control, &instance.name, &input.name)
                    }
                    _ => None,
                };
                Input {
                    row,
                    kind: input.kind,
                    default: input.default,
                    before: input.builtin == Some(BuiltIn::Before),
                    from,
                }
            })
            .collect();
        let (entries, ordered) = self.entries(instance, !plan.per_fixture_outputs().is_empty());
        let places: HashMap<FixtureId, usize> = entries
            .iter()
            .enumerate()
            .map(|(k, e)| (e.fixture, k))
            .collect();
        let drives = self.drives(instance, definition, &plan, &entries, &places);
        let mut by_entry = vec![Vec::new(); entries.len()];
        for (d, drive) in drives.iter().enumerate() {
            by_entry[drive.entry].push(d);
        }
        Some(Bound {
            instance: index,
            colours: plan.colours(&self.table(None)),
            after: definition.reads_before().then(|| {
                definition
                    .outputs
                    .iter()
                    .map(|o| plan.output(&o.name))
                    .collect()
            }),
            inputs,
            entries,
            places,
            ordered,
            drives,
            by_entry,
            plan,
        })
    }

    /// The fixtures the instance runs for and how many of them are in its
    /// order: those of its order, numbered by it, then those that only a
    /// group channel target reaches, numbered in their group.
    // @req FR-964, FR-968, FR-977, FR-997
    fn entries(&self, instance: &EffectInstance, phased: bool) -> (Vec<Entry>, usize) {
        let n = instance.order.len();
        let mut entries: Vec<Entry> = instance
            .order
            .iter()
            .zip(numbers(instance, &self.groups, phased))
            .enumerate()
            .map(|(place, (&fixture, (i, n)))| Entry {
                fixture,
                place,
                i,
                n,
            })
            .collect();
        let same = instance.direction == EffectDirection::SameForAll;
        let mut seen: BTreeSet<u32> = instance.order.iter().map(|f| f.0).collect();
        for target in &instance.targets {
            let EffectTarget::GroupChannel { group, .. } = target else {
                continue;
            };
            if let Some(group) = self.groups.iter().find(|g| &g.name == group) {
                let n = group.fixtures.len();
                for (i, &fixture) in group.fixtures.iter().enumerate() {
                    if seen.insert(fixture.0) {
                        let place = i;
                        let (i, n) = if same { (0, 1) } else { (i, n) };
                        entries.push(Entry {
                            fixture,
                            place,
                            i,
                            n,
                        });
                    }
                }
            }
        }
        let ordered = if n == 0 { entries.len() } else { n };
        (entries, ordered)
    }

    /// The channels that the outputs of `instance` drive on its `entries`.
    // @req FR-815, FR-962, FR-963
    fn drives(
        &self,
        instance: &EffectInstance,
        definition: &EffectDefinition,
        plan: &Plan,
        entries: &[Entry],
        places: &HashMap<FixtureId, usize>,
    ) -> Vec<Drive> {
        // The targeted group that names the choices, and the group of the
        // show whose channels the level passes.
        let groups: Vec<(Option<&str>, Option<usize>)> = instance
            .order
            .iter()
            .map(|&f| {
                let targeted = owner(instance, &self.groups, f);
                let home = self.groups.iter().position(|g| match targeted {
                    Some(name) => g.name == name,
                    None => g.fixtures.contains(&f),
                });
                (targeted, home)
            })
            .collect();
        let mut drives = Vec::new();
        for (output, published) in definition.outputs.iter().enumerate() {
            let Some(slot) = plan.output(&published.name) else {
                continue;
            };
            let drive = |entry, to| Drive {
                output,
                slot,
                entry,
                to,
            };
            for (k, (&(targeted, home), entry)) in groups.iter().zip(entries).enumerate() {
                for attribute in attributes(instance, &published.name, entry.fixture, targeted) {
                    let to = DriveTo::Fixture {
                        attribute,
                        group: home,
                    };
                    drives.push(drive(k, to));
                }
            }
            // @req FR-969, FR-975
            let differs = differs(instance, plan, &published.name);
            for (target, t) in instance.targets.iter().enumerate() {
                let EffectTarget::GroupChannel { group, channel } = t else {
                    continue;
                };
                if differs || !drives_channel(instance, &published.name, t, channel) {
                    continue;
                }
                let found = self.groups.iter().find(|g| &g.name == group);
                for fixture in found.iter().flat_map(|g| &g.fixtures) {
                    if let Some(&k) = places.get(fixture) {
                        drives.push(drive(k, DriveTo::Channel { target }));
                    }
                }
            }
        }
        drives
    }

    /// By definition name, the outputs whose value can differ between
    /// fixtures. A definition that is listed is phased, and only its
    /// instances have a Direction.
    // @req FR-972, FR-973
    pub fn per_fixture_outputs(&self) -> BTreeMap<String, Vec<String>> {
        self.effects
            .plans
            .iter()
            .filter(|(_, plan)| !plan.per_fixture_outputs().is_empty())
            .map(|(name, plan)| (name.clone(), plan.per_fixture_outputs().to_vec()))
            .collect()
    }

    /// The group channels that a lane would drive with a value per fixture.
    // @req FR-975, FR-997
    pub fn effect_errors(&self) -> Vec<EffectCellError> {
        let mut errors = Vec::new();
        for instance in &self.effects.show.instances {
            let Some(plan) = self.effects.plans.get(&instance.definition) else {
                continue;
            };
            for output in plan.per_fixture_outputs() {
                if !differs(instance, plan, output) {
                    continue;
                }
                for target in &instance.targets {
                    let EffectTarget::GroupChannel { group, channel } = target else {
                        continue;
                    };
                    if drives_channel(instance, output, target, channel) {
                        errors.push(EffectCellError {
                            instance: instance.name.clone(),
                            output: output.clone(),
                            group: group.clone(),
                            channel: channel.clone(),
                            message: PHASED_ON_CHANNEL.into(),
                        });
                    }
                }
            }
        }
        errors
    }

    // @req FR-960
    pub fn remove_effect_instance(&mut self, name: &str) -> Result<(), EngineError> {
        let index = self.instance_index(name)?;
        self.effects.show.instances.remove(index);
        self.forget_rows(|row| row.kind == RowKind::Effect && row.name == name);
        self.effects.queued.retain(|q| q.0 != name);
        self.forget_effect_clips(name);
        self.runtime_mut().running.retain(|r| r.name != name);
        self.relink();
        self.sync_default();
        self.reconcile_masters();
        Ok(())
    }

    /// The setting of the instance as a scene keeps it: whether it runs or
    /// waits to start, with its speed and size.
    // @req FR-1120
    pub(super) fn scene_effect(&self, name: &str) -> super::SceneEffect {
        let queued = self
            .effects
            .queued
            .iter()
            .rev()
            .find(|q| q.0 == name)
            .map(|q| q.1);
        let running = queued.unwrap_or_else(|| self.runs(name));
        let waiting = |rate: EffectRate| {
            self.effects
                .waiting_rates
                .iter()
                .find(|(n, r, _)| n == name && *r == rate)
                .map(|w| w.2)
        };
        let (speed, size) = self
            .runtime()
            .running
            .iter()
            .find(|r| r.name == name)
            .map_or((100.0, 100.0), |r| (r.speed * 100.0, r.size * 100.0));
        super::SceneEffect {
            running,
            speed: waiting(EffectRate::Speed).unwrap_or(speed),
            size: waiting(EffectRate::Size).unwrap_or(size),
        }
    }

    /// Whether the instance `name` runs and does not fade out.
    pub(super) fn runs(&self, name: &str) -> bool {
        self.runtime()
            .running
            .iter()
            .any(|r| r.name == name && !r.stopping)
    }

    /// Refuses one more running instance than the limit (FR-822).
    fn check_room(&self) -> Result<(), EngineError> {
        let running = self.running_effects();
        let waiting = self
            .effects
            .queued
            .iter()
            .filter(|q| q.1 && !running.contains(&q.0))
            .count();
        if running.len() + waiting >= MAX_RUNNING {
            return Err(EngineError(format!(
                "at most {MAX_RUNNING} effect instances run at once"
            )));
        }
        Ok(())
    }

    /// Starts an instance at once; a running one goes on.
    // @req FR-815, FR-822
    pub fn start_effect(&mut self, name: &str, now: Instant) -> Result<(), EngineError> {
        self.instance_index(name)?;
        if !self.runs(name) {
            self.run_effect(name, false, now)?;
        }
        self.hold_by_button(name);
        Ok(())
    }

    /// Lets the instance run from `at`: a new one fades in, one that fades
    /// out comes back, a running one goes on, or starts over with `restart`.
    /// It counts as changed now.
    // @req FR-818
    pub(super) fn run_effect(
        &mut self,
        name: &str,
        restart: bool,
        at: Instant,
    ) -> Result<(), EngineError> {
        let index = self.instance_index(name)?;
        let fade = self.fade_of(index);
        if !self.runs(name) {
            self.check_room()?;
        }
        self.order += 1;
        let order = self.order;
        self.end_fallback();
        self.effects.starts += 1;
        let started = self.effects.starts;
        let running = &mut self.runtime_mut().running;
        if let Some(running) = running.iter_mut().find(|r| r.name == name) {
            running.order = order;
            if running.stopping {
                running.held = false;
                running.level = running.level.towards(1.0, at, fade);
                running.stopping = false;
                running.started = started;
            }
            if restart {
                running.start = at;
                running.memory = None;
                running.after.clear();
            }
            return Ok(());
        }
        let level = if fade.is_zero() {
            Ramp::fixed(1.0, at)
        } else {
            Ramp::fixed(0.0, at).towards(1.0, at, fade)
        };
        running.push(Running {
            name: name.to_string(),
            order,
            started,
            start: at,
            level,
            speed: 1.0,
            size: 1.0,
            stopping: false,
            held: false,
            bound: None,
            memory: None,
            after: Vec::new(),
        });
        self.relink();
        Ok(())
    }

    /// Marks the running instance as started by a button.
    // @req FR-837
    fn hold_by_button(&mut self, name: &str) {
        let running = &mut self.runtime_mut().running;
        if let Some(running) = running.iter_mut().find(|r| r.name == name) {
            running.held = true;
        }
    }

    /// Ends what a column or a scene started: an instance that a button
    /// started goes on until its button releases it.
    // @req FR-991, FR-837
    pub(super) fn drop_effect(&mut self, name: &str, at: Instant) {
        if !self
            .runtime()
            .running
            .iter()
            .any(|r| r.name == name && r.held)
        {
            self.fade_out_effect(name, at);
        }
    }

    fn fade_of(&self, instance: usize) -> Duration {
        Duration::from_millis(u64::from(self.effects.show.instances[instance].fade_ms))
    }

    /// Fades the instance out from `at`; without a fade time it is gone at
    /// once.
    // @req FR-818
    pub(super) fn fade_out_effect(&mut self, name: &str, at: Instant) {
        let Ok(index) = self.instance_index(name) else {
            return;
        };
        let fade = self.fade_of(index);
        let running = &mut self.runtime_mut().running;
        let Some(place) = running.iter().position(|r| r.name == name) else {
            return;
        };
        if fade.is_zero() {
            running.remove(place);
            self.relink();
        } else if !running[place].stopping {
            running[place].level = running[place].level.towards(0.0, at, fade);
            running[place].stopping = true;
        }
    }

    /// Stops an instance at once, over its fade time.
    pub fn stop_effect(&mut self, name: &str) -> Result<(), EngineError> {
        self.instance_index(name)?;
        self.effects.queued.retain(|q| q.0 != name);
        self.fade_out_effect(name, Instant::now());
        Ok(())
    }

    /// Stops every running instance, over its fade time, and drops the
    /// starts that wait, however they were started.
    // @req FR-991
    pub fn stop_all_effects(&mut self) {
        self.effects.queued.clear();
        self.fade_out_all_effects(Instant::now());
    }

    /// Fades out every running instance from `at`.
    pub(super) fn fade_out_all_effects(&mut self, at: Instant) {
        for name in self.running_effects() {
            self.fade_out_effect(&name, at);
        }
    }

    /// Gives the position of a fader or knob with Speed or Size rows to the
    /// running instances of these rows; they go on from where they are. A
    /// Speed row maps the travel to 0 to 200 % (FR-1231).
    // @req FR-916, FR-1231
    pub(super) fn drive_effects(&mut self, control: &str, level: f32) {
        let mut faders: Vec<(bool, String, f32)> = Vec::new();
        for c in self
            .layouts
            .iter()
            .flat_map(|l| &l.pages)
            .flat_map(|p| &p.controls)
            .filter(|c| c.name == control && c.is_level())
        {
            let value = shaped_level(c.shape.as_ref(), level, 0, 1);
            for row in &c.rows {
                let Link::Effect { name } = &row.target else {
                    continue;
                };
                let speed = match row.drive {
                    RowDrive::Speed => true,
                    RowDrive::Size => false,
                    _ => continue,
                };
                faders.push((speed, name.clone(), value * row.send / 100.0));
            }
        }
        for running in &mut self.runtime_mut().running {
            for (speed, _, value) in faders.iter().filter(|f| f.1 == running.name) {
                if *speed {
                    running.speed = value * 2.0 / 100.0;
                } else {
                    running.size = value / 100.0;
                }
            }
        }
    }

    /// Starts an instance like a clip: at the next moment the launch
    /// quantisation allows (FR-445).
    // @req FR-818
    pub fn launch_effect(&mut self, name: &str, now: Instant) -> Result<(), EngineError> {
        self.instance_index(name)?;
        if !self.runs(name) {
            self.check_room()?;
        }
        let at = self.boundary(now);
        self.effects.queued.retain(|q| q.0 != name);
        self.effects.queued.push((name.to_string(), true, at));
        self.effects.restarts.remove(name);
        self.tick(now);
        Ok(())
    }

    /// Runs an instance from its first step, with every Clock and phase at
    /// its start, starting it if it is stopped, at the next moment the launch
    /// quantisation allows.
    // @req FR-1057
    pub fn restart_effect(&mut self, name: &str, now: Instant) -> Result<(), EngineError> {
        self.instance_index(name)?;
        if !self.runs(name) {
            self.check_room()?;
        }
        let at = self.boundary(now);
        self.effects.queued.retain(|q| q.0 != name);
        self.effects.queued.push((name.to_string(), true, at));
        self.effects.restarts.insert(name.to_string());
        self.tick(now);
        Ok(())
    }

    /// Whether the instance neither runs nor waits to start.
    pub(super) fn effect_is_off(&self, name: &str) -> bool {
        self.instance_index(name).is_ok()
            && !self.runs(name)
            && !self.effects.queued.iter().any(|q| q.0 == name && q.1)
    }

    /// Sets the speed (0 to 200 %) or size (0 to 100 %) of an instance as a
    /// fader at that position does, and moves its Speed or Size faders there.
    // @req FR-1058, FR-916
    pub fn set_effect_rate(
        &mut self,
        name: &str,
        rate: EffectRate,
        level: f32,
    ) -> Result<(), EngineError> {
        self.instance_index(name)?;
        let (drive, max) = match rate {
            EffectRate::Speed => (RowDrive::Speed, 200.0),
            EffectRate::Size => (RowDrive::Size, 100.0),
        };
        let level = level.clamp(0.0, max);
        // @req FR-1231
        let faders: Vec<(String, f32)> = self
            .layouts
            .iter()
            .flat_map(|l| &l.pages)
            .flat_map(|p| &p.controls)
            .filter(|c| c.is_level())
            .filter_map(|c| {
                let row = c.rows.iter().find(|r| {
                    r.drive == drive && matches!(&r.target, Link::Effect { name: n } if n == name)
                })?;
                let position = level * 100.0 / max * 100.0 / row.send.max(1.0);
                Some((c.name.clone(), position.clamp(0.0, 100.0)))
            })
            .collect();
        for (fader, position) in faders {
            self.control_levels.insert(fader, position);
        }
        self.effects
            .waiting_rates
            .retain(|(n, r, _)| n != name || *r != rate);
        if self.effects.queued.iter().any(|q| q.0 == name && q.1) {
            self.effects
                .waiting_rates
                .push((name.to_string(), rate, level));
        }
        self.apply_rate(name, rate, level);
        Ok(())
    }

    fn apply_rate(&mut self, name: &str, rate: EffectRate, level: f32) {
        if let Some(running) = self
            .runtime_mut()
            .running
            .iter_mut()
            .find(|r| r.name == name)
        {
            match rate {
                EffectRate::Speed => running.speed = level / 100.0,
                EffectRate::Size => running.size = level / 100.0,
            }
        }
    }

    /// Stops an instance like a clip: at the next moment the launch
    /// quantisation allows; a start that still waits is dropped.
    // @req FR-818
    pub fn release_effect(&mut self, name: &str, now: Instant) -> Result<(), EngineError> {
        self.instance_index(name)?;
        let waiting = self.effects.queued.iter().any(|q| q.0 == name && q.1);
        if !self.runs(name) {
            if !waiting {
                return Err(EngineError(format!("'{name}' does not run")));
            }
            self.effects.queued.retain(|q| q.0 != name);
            return Ok(());
        }
        let at = self.boundary(now);
        self.effects.queued.retain(|q| q.0 != name);
        self.effects.queued.push((name.to_string(), false, at));
        self.tick(now);
        Ok(())
    }

    /// The starts and stops of instances that wait for their beat.
    pub fn queued_effects(&self) -> Vec<QueuedEffect> {
        self.effects
            .queued
            .iter()
            .map(|(name, start, at)| QueuedEffect {
                name: name.clone(),
                start: *start,
                beat: self.beat_at(*at),
            })
            .collect()
    }

    pub(super) fn drop_queued_effects(&mut self) {
        self.effects.queued.clear();
    }

    /// Carries out the starts and stops that are due at `now`, each at its
    /// own moment, and removes the instances that have faded out; whether
    /// anything happened.
    // @req FR-818
    pub(super) fn tick_effects(&mut self, now: Instant) -> bool {
        let mut changed = false;
        while let Some(place) = self.effects.queued.iter().position(|q| q.2 <= now) {
            let (name, start, at) = self.effects.queued.remove(place);
            if start {
                let restart = self.effects.restarts.remove(&name);
                // Refused only if the limit was reached meanwhile.
                if self.run_effect(&name, restart, at).is_ok() {
                    self.hold_by_button(&name);
                    for (n, rate, level) in std::mem::take(&mut self.effects.waiting_rates) {
                        if n == name {
                            self.apply_rate(&n, rate, level);
                        } else {
                            self.effects.waiting_rates.push((n, rate, level));
                        }
                    }
                }
            } else {
                self.fade_out_effect(&name, at);
            }
            changed = true;
        }
        let running = &mut self.runtime_mut().running;
        let before = running.len();
        running.retain(|r| !(r.stopping && r.level.done(now)));
        if running.len() != before {
            self.relink();
            changed = true;
        }
        // @req FR-838
        let flashing = self.flashing_effects();
        if flashing != self.effects.flashing_told {
            self.effects.flashing_told = flashing;
            changed = true;
        }
        changed
    }

    /// Takes over the effects of a project; a definition that breaks a limit
    /// or reads a lane in a loop is left out and named (FR-822).
    // @req FR-822, NFR-072
    pub(super) fn load_effects(&mut self, effects: &Effects) {
        self.effects = EffectEngine::default();
        for definition in &effects.definitions {
            if let Err(error) = self.set_effect_definition(definition.clone()) {
                eprintln!("the effect '{}' is refused: {error}", definition.name);
                self.effects.refused.push(format!(
                    "the effect '{}' is refused: {error}",
                    definition.name
                ));
            }
        }
        // A file of only damage must not swell every state that is published.
        let more = self.effects.refused.len().saturating_sub(MAX_NAMED);
        if more > 0 {
            self.effects.refused.truncate(MAX_NAMED);
            self.effects.refused.push(format!("and {more} more"));
        }
        self.effects.show.instances = effects.instances.clone();
        let show = &mut *self.effects.show;
        for instance in &mut show.instances {
            let definition = show
                .definitions
                .iter()
                .find(|d| d.name == instance.definition);
            if let Some(definition) = definition {
                spell_connections(instance, definition);
            }
        }
        // @req FR-998
        let gone: Vec<String> = self
            .effects
            .show
            .instances
            .iter()
            .flat_map(|i| &i.targets)
            .filter_map(|t| match t {
                EffectTarget::Group { group } | EffectTarget::GroupChannel { group, .. } => {
                    self.group_index(group).is_err().then(|| group.clone())
                }
                EffectTarget::Fixture { .. } => None,
            })
            .collect();
        for group in gone {
            self.forget_effect_group(&group, None);
        }
        self.settle_effects();
    }

    /// Keeps the instances of a renamed group with it; the caller links them
    /// again once the group has its new name.
    pub(super) fn rename_effect_group(&mut self, from: &str, to: &str) {
        let rename = |target: &mut EffectTarget| {
            if let EffectTarget::Group { group } | EffectTarget::GroupChannel { group, .. } = target
                && group == from
            {
                *group = to.to_string();
            }
        };
        for instance in &mut self.effects.show.instances {
            instance.targets.iter_mut().for_each(rename);
            for choice in instance.channels.values_mut().flatten() {
                choice.target.iter_mut().for_each(rename);
            }
            for connection in instance.inputs.values_mut() {
                if let EffectConnection::GroupChannel { group, .. } = connection
                    && group == from
                {
                    *group = to.to_string();
                }
            }
        }
    }

    /// Keeps the targets, choices and inputs of the instances with a renamed
    /// group channel; running instances go on.
    // @req FR-354, FR-815, FR-960, FR-961
    pub(super) fn rename_effect_channel(&mut self, group: &str, from: &str, to: &str) {
        let renamed = |name: &str| EffectTarget::GroupChannel {
            group: group.to_string(),
            channel: name.to_string(),
        };
        let (old, new) = (renamed(from), renamed(to));
        for instance in &mut self.effects.show.instances {
            if instance.targets.contains(&old) {
                for target in instance.targets.iter_mut().filter(|t| **t == old) {
                    target.clone_from(&new);
                }
                for choice in instance.channels.values_mut().flatten() {
                    if choice.target.as_ref().is_some_and(|t| t != &old) {
                        continue;
                    }
                    if choice.target.is_some() {
                        choice.target = Some(new.clone());
                    }
                    for channel in &mut choice.channels {
                        if let EffectChannel::Channel { channel } = channel
                            && channel == from
                        {
                            *channel = to.to_string();
                        }
                    }
                }
            }
            for connection in instance.inputs.values_mut() {
                if let EffectConnection::GroupChannel { group: g, channel } = connection
                    && g == group
                    && channel == from
                {
                    *channel = to.to_string();
                }
            }
        }
        self.relink();
    }

    pub(super) fn effect_colour_steps(&mut self) -> impl Iterator<Item = &mut super::Step> {
        self.effect_colour_lists().flatten()
    }

    /// The colour lists of the steps of every definition.
    pub(super) fn effect_colour_lists(&mut self) -> impl Iterator<Item = &mut Vec<super::Step>> {
        self.effects
            .show
            .definitions
            .iter_mut()
            .flat_map(|d| &mut d.steps)
            .map(|s| &mut s.colours)
    }

    /// Compiles the definitions again after their colours were renamed.
    pub(super) fn recompile_effects(&mut self) {
        for definition in &self.effects.show.definitions {
            if let Ok(plan) = Plan::compile(definition) {
                self.effects
                    .plans
                    .insert(definition.name.clone(), Arc::new(plan));
            }
        }
        self.relink();
    }

    /// The value that the connection gives an input of the type `kind`, or
    /// none to keep the default.
    fn connected(
        &self,
        connection: &EffectConnection,
        kind: LaneType,
        row: Option<&InputRow>,
    ) -> Option<f32> {
        match connection {
            EffectConnection::Fixed { value } => Some(*value),
            // @req FR-1278
            EffectConnection::Control { control } if self.source_mute().control(control) => None,
            EffectConnection::Control { control } => {
                if kind == LaneType::Switch
                    && let Some(on) = self.button_on(control)
                {
                    return Some(f32::from(u8::from(on)));
                }
                // @req FR-1522
                if let Some((output, send)) = row.and_then(|r| Some((r.output?, r.send))) {
                    let level = *self.control_outputs.get(control)?.get(&output)?;
                    return Some(kind.denormalise(level * send / 10_000.0));
                }
                self.control_levels.get(control).map(|&level| {
                    let level = row.map_or(level, |r| {
                        shaped_level(r.shape.as_ref(), level, 0, 1) * r.send / 100.0
                    });
                    kind.denormalise(level / 100.0)
                })
            }
            EffectConnection::GroupChannel { group, channel } => self
                .sends
                .iter()
                .filter(|s| &s.group == group && &s.channel == channel)
                .filter(|s| s.fader || !self.source_mute().send(&s.source, group, channel))
                .max_by_key(|s| s.order)
                .map(|s| kind.denormalise(s.level / 100.0)),
            EffectConnection::Output { .. } => None,
        }
    }

    /// Whether the button `name` is on for a Switch input: held on a device,
    /// or, unless it is a Flash button, toggled on. None without a button of
    /// this name.
    // @req FR-846
    fn button_on(&self, name: &str) -> Option<bool> {
        let button = self
            .layouts
            .iter()
            .flat_map(|l| &l.pages)
            .flat_map(|p| &p.controls)
            .find(|c| c.name == name && c.kind == ControlKind::Button)?;
        let held = self
            .flashes
            .iter()
            .any(|f| matches!(&f.target, FlashTarget::Control { control } if control == name));
        let toggled =
            !button.is_flash_button() && self.control_levels.get(name).is_some_and(|&l| l > 50.0);
        Some(held || toggled)
    }

    /// The buttons whose Switch input of an instance is on, each once, by name.
    // @req FR-846
    pub fn switched_on(&self) -> Vec<String> {
        let mut on = BTreeSet::new();
        for instance in &self.effects.show.instances {
            let Some(definition) = self
                .effects
                .show
                .definitions
                .iter()
                .find(|d| d.name == instance.definition)
            else {
                continue;
            };
            for input in definition
                .inputs
                .iter()
                .filter(|i| i.kind == LaneType::Switch)
            {
                if let Some(EffectConnection::Control { control }) =
                    instance.inputs.get(&input.name)
                    && self.button_on(control) == Some(true)
                {
                    on.insert(control.clone());
                }
            }
        }
        on.into_iter().collect()
    }

    /// Runs every running instance up to the frame at `now`, once per frame,
    /// and gives `add` what its connected outputs send to each fixture
    /// channel.
    // @req FR-815, FR-822, FR-960
    pub(super) fn effect_sources<'a>(
        &'a self,
        routing: &Routing,
        now: Instant,
        add: &mut dyn FnMut(EffectSource<'a>),
    ) {
        let mut runtime = self.runtime();
        let Runtime {
            running,
            colours,
            runs,
        } = &mut *runtime;
        if running.is_empty() {
            return;
        }
        let frame = self.effects.frame_time.unwrap_or(now);
        // A switch or a change of a palette reaches the running instances
        // without restarting them.
        // @req FR-933, FR-934
        let shown = self.table(Some(frame));
        if *colours != shown {
            *colours = shown;
            for bound in running.iter_mut().filter_map(|r| r.bound.as_mut()) {
                bound.colours = bound.plan.colours(colours);
            }
        }
        let tempo = f64::from(self.show_tempo());
        // @req FR-820
        let speed = f64::from(self.speed_master()) / 100.0;
        for k in 0..running.len() {
            let (before, rest) = running.split_at_mut(k);
            let running = &mut rest[0];
            let Some(bound) = &mut running.bound else {
                continue;
            };
            // It runs after the mix, fixture by fixture.
            if bound.after.is_some() {
                continue;
            }
            let instance = &self.effects.show.instances[bound.instance];
            let n = bound.entries.len();
            if n == 0 {
                continue;
            }
            let plan = &bound.plan;
            let start = running.start;
            let memory = running
                .memory
                .get_or_insert_with(|| Memory::new(plan, n, start));
            if !Arc::ptr_eq(&memory.plan, plan) || memory.n != n {
                memory.reshape(plan, n);
            }
            let (slots, states, count) = (plan.slots(), plan.states(), plan.inputs());
            for (k, entry) in bound.entries.iter().enumerate() {
                self.gather(&bound.inputs, before, memory, (k, entry.place));
            }
            // Reading the same frame again runs nothing; a value that changed
            // in between runs it without time passing.
            if memory.ran != Some(frame) || memory.inputs != memory.given {
                let dt = frame.saturating_duration_since(memory.last).as_secs_f64();
                memory.last = memory.last.max(frame);
                memory.ran = Some(frame);
                memory.given.copy_from_slice(&memory.inputs);
                memory.t += dt;
                memory.beat += dt * tempo / 60.0;
                let grid = self.show_grid(frame);
                for (k, entry) in bound.entries.iter().enumerate() {
                    let values = &mut memory.values[k * slots..(k + 1) * slots];
                    values[..count].copy_from_slice(&memory.given[k * count..(k + 1) * count]);
                    let at = Moment {
                        t: memory.t,
                        dt,
                        beat: memory.beat,
                        dbeat: dt * tempo / 60.0,
                        i: entry.i,
                        n: entry.n,
                        // @req FR-916
                        speed: speed * f64::from(running.speed),
                        grid,
                    };
                    plan.run(
                        values,
                        &mut memory.memory[k * states..(k + 1) * states],
                        &bound.colours,
                        &at,
                    );
                }
                *runs += 1;
            }
            // The input value is read from the just-evaluated memory while
            // this method already owns the runtime. No frame lookup or lock
            // is added to the master pass.
            if !instance.muted && !running.stopping {
                for &(_, slot) in &self.master_effect_slots[bound.instance] {
                    let level = (0..memory.n)
                        .map(|entry| {
                            let value = memory.values[entry * memory.plan.slots() + slot];
                            memory.plan.kind(slot).normalise(value)
                        })
                        .fold(0.0, f32::max);
                    self.record_master_effect_output(bound.instance, slot, level);
                }
            }
            // @req FR-916
            let (fade, size) = (running.level.at(now), running.size);
            if running.stopping && fade * size <= 0.0 {
                continue;
            }
            memory
                .flashes
                .resize(bound.drives.len(), FlashWatch::default());
            let (flashes, t) = (&mut memory.flashes, memory.t);
            for (place, drive) in bound.drives.iter().enumerate() {
                let value = memory.values[drive.entry * slots + drive.slot];
                let sent = plan.kind(drive.slot).normalise(value) * 100.0;
                let fixture = bound.entries[drive.entry].fixture;
                let Some((attribute, level, via)) =
                    self.passed(instance, fixture, drive.to, sent, routing)
                else {
                    continue;
                };
                // @req FR-838
                if is_light(attribute) && !instance.muted {
                    flashes[place].see(t, level);
                }
                add(EffectSource {
                    fixture,
                    attribute,
                    name: &instance.name,
                    sent,
                    level,
                    order: running.order,
                    fade,
                    size,
                    via,
                    muted: instance.muted,
                });
            }
            memory.flashing = flashes.iter().any(|f| f.flashing(t));
        }
    }

    /// The rows that the instances add to the order of the channels they
    /// drive; one that acts after the mix is no row (FR-1042).
    // @req FR-1033, FR-1042
    pub(super) fn effect_rows(&self, add: &mut dyn FnMut((FixtureId, Attribute), RowKey)) {
        let show = &self.effects.show;
        if show.instances.is_empty() {
            return;
        }
        let routing = self.routing();
        for instance in &show.instances {
            let found = show
                .definitions
                .iter()
                .find(|d| d.name == instance.definition && !d.reads_before());
            let (Some(definition), Some(plan)) =
                (found, self.effects.plans.get(&instance.definition))
            else {
                continue;
            };
            let (entries, _) = self.entries(instance, !plan.per_fixture_outputs().is_empty());
            let places: HashMap<FixtureId, usize> = entries
                .iter()
                .enumerate()
                .map(|(k, e)| (e.fixture, k))
                .collect();
            for drive in self.drives(instance, definition, plan, &entries, &places) {
                let fixture = entries[drive.entry].fixture;
                if let Some((attribute, _, via)) =
                    self.passed(instance, fixture, drive.to, 0.0, &routing)
                {
                    let via = via.map(|(group, channel, _)| (group, channel));
                    add(
                        (fixture, attribute),
                        RowKey::new(RowKind::Effect, &instance.name, via),
                    );
                }
            }
        }
    }

    /// Whether this particular output, rather than merely its instance,
    /// sources the fixture channel through its current targets and routes.
    // @req FR-1596
    pub(super) fn effect_output_sources(
        &self,
        name: &str,
        output: &str,
        fixture: FixtureId,
        attribute: Attribute,
    ) -> bool {
        let Some(instance) = self.effects.show.instances.iter().find(|i| i.name == name) else {
            return false;
        };
        let Some(definition) = self
            .effects
            .show
            .definitions
            .iter()
            .find(|d| d.name == instance.definition && !d.reads_before())
        else {
            return false;
        };
        let Some(output_index) = definition.outputs.iter().position(|o| o.name == output) else {
            return false;
        };
        let Some(plan) = self.effects.plans.get(&instance.definition) else {
            return false;
        };
        let (entries, _) = self.entries(instance, !plan.per_fixture_outputs().is_empty());
        let places: HashMap<FixtureId, usize> = entries
            .iter()
            .enumerate()
            .map(|(index, entry)| (entry.fixture, index))
            .collect();
        let routing = self.routing();
        self.drives(instance, definition, plan, &entries, &places)
            .into_iter()
            .filter(|drive| drive.output == output_index && entries[drive.entry].fixture == fixture)
            .any(|drive| {
                self.passed(instance, fixture, drive.to, 0.0, &routing)
                    .is_some_and(|(passed, _, _)| passed == attribute)
            })
    }

    /// Where a drive puts `sent` on `fixture`: the attribute of the fixture,
    /// the value there and the group channel it passes; none while the
    /// channel does not reach the fixture.
    // @req FR-360, FR-815, FR-976
    fn passed<'a>(
        &'a self,
        instance: &'a EffectInstance,
        fixture: FixtureId,
        to: DriveTo,
        sent: f32,
        routing: &Routing,
    ) -> Option<(Attribute, f32, Via<'a>)> {
        match to {
            DriveTo::Fixture { attribute, group } => {
                let channel = group
                    .and_then(|g| self.groups.get(g))
                    .and_then(|g| routing.get(g.name.as_str()))
                    .and_then(|list| list.iter().find(|c| c.attribute == Some(attribute)));
                let Some(channel) = channel else {
                    return Some((attribute, sent, None));
                };
                let route = channel.routes.iter().find(|r| r.fixture == fixture)?;
                let level = route.pass(channel.processing.shape(sent));
                Some((route.attribute?, level, None))
            }
            DriveTo::Channel { target } => {
                let EffectTarget::GroupChannel { group, channel } = &instance.targets[target]
                else {
                    return None;
                };
                let found = routing
                    .get(group.as_str())?
                    .iter()
                    .find(|c| &c.name == channel)?;
                let route = found.routes.iter().find(|r| r.fixture == fixture)?;
                let level = route.pass(found.processing.shape(sent));
                // The group channel is named to the report by the target.
                let via = Some((group.as_str(), channel.as_str(), found.processing));
                Some((route.attribute?, level, via))
            }
        }
    }

    /// Writes the inputs of the entry `k`, which stands at `place`, into
    /// `memory`.
    // @req FR-817, FR-961
    fn gather(
        &self,
        inputs: &[Input],
        before: &[Running],
        memory: &mut Memory,
        (k, place): (usize, usize),
    ) {
        let count = inputs.len();
        for (slot, input) in inputs.iter().enumerate() {
            let value = match &input.from {
                Some(From::Output {
                    at,
                    slot: from,
                    output,
                }) => {
                    let source = &before[*at];
                    // @req FR-1278: a muted instance feeds no input.
                    let block = source
                        .memory
                        .as_ref()
                        .or_else(|| source.after.get(*output)?.first()?.as_ref())
                        .filter(|m| m.n > 0 && !self.effect_muted(&source.name));
                    block.map_or(input.default, |m| {
                        let line = source.bound.as_ref().map_or(m.n, |b| b.ordered);
                        let value = m.values[(place % line.clamp(1, m.n)) * m.plan.slots() + from];
                        input.kind.denormalise(m.plan.kind(*from).normalise(value))
                    })
                }
                Some(From::Connection(c)) => self
                    .connected(c, input.kind, input.row.as_ref())
                    .unwrap_or(input.default),
                None => input.default,
            };
            memory.inputs[k * count + slot] = value;
        }
    }

    /// The beat of the show at `now`, once it has a beat.
    fn show_grid(&self, now: Instant) -> Option<f64> {
        self.has_beat().then(|| self.beat_at(now))
    }

    /// Lets the instances that read the value before them act on the mixed
    /// channels of `fixture`, in the order in which they run.
    // @req FR-816
    pub(super) fn effect_modify<'a>(
        &'a self,
        fixture: &Fixture,
        channels: &mut [ChannelMix<'a>],
        routing: &Routing,
        now: Instant,
    ) {
        let mut runtime = self.runtime();
        let Runtime { running, runs, .. } = &mut *runtime;
        let frame = self.effects.frame_time.unwrap_or(now);
        let tempo = f64::from(self.show_tempo());
        let speed = f64::from(self.speed_master()) / 100.0;
        for k in 0..running.len() {
            let (before, rest) = running.split_at_mut(k);
            let running = &mut rest[0];
            let Some(bound) = &running.bound else {
                continue;
            };
            let Some(after) = &bound.after else {
                continue;
            };
            let instance = &self.effects.show.instances[bound.instance];
            let Some(&k) = bound.places.get(&fixture.id) else {
                continue;
            };
            // @req FR-916
            let weight = running.level.at(now) * running.size;
            if running.stopping && weight <= 0.0 {
                continue;
            }
            let entry = bound.entries[k];
            let n = bound.entries.len();
            let plan = &bound.plan;
            let (slots, states, count) = (plan.slots(), plan.states(), plan.inputs());
            running.after.resize_with(after.len(), Vec::new);
            for (output, (memories, slot)) in running.after.iter_mut().zip(after).enumerate() {
                let Some(slot) = *slot else {
                    continue;
                };
                // The channels of this fixture that the output acts on; it
                // runs once even without any, for those that read it.
                let mut acts: Vec<Option<Attribute>> = bound.by_entry[k]
                    .iter()
                    .map(|&d| bound.drives[d])
                    .filter(|d| d.output == output)
                    .filter_map(|d| self.passed(instance, fixture.id, d.to, 0.0, routing))
                    .map(|passed| Some(passed.0))
                    .collect();
                if acts.is_empty() {
                    acts.push(None);
                }
                if memories.len() < acts.len() {
                    memories.resize_with(acts.len(), || None);
                }
                for (memory, attribute) in memories.iter_mut().zip(acts) {
                    let start = running.start;
                    let memory = memory.get_or_insert_with(|| Memory::new(plan, n, start));
                    if !Arc::ptr_eq(&memory.plan, plan) || memory.n != n {
                        memory.reshape(plan, n);
                    }
                    if memory.ran != Some(frame) {
                        memory.dt = frame.saturating_duration_since(memory.last).as_secs_f64();
                        memory.last = memory.last.max(frame);
                        memory.ran = Some(frame);
                        memory.t += memory.dt;
                        memory.beat += memory.dt * tempo / 60.0;
                        memory.done.fill(false);
                        *runs += 1;
                    }
                    let mut mix =
                        attribute.and_then(|a| channels.iter_mut().find(|c| c.attribute == a));
                    let under = mix.as_ref().map_or(0.0, |m| m.value());
                    self.gather(&bound.inputs, before, memory, (k, entry.place));
                    let inputs = &mut memory.inputs[k * count..(k + 1) * count];
                    for (value, input) in inputs.iter_mut().zip(&bound.inputs) {
                        if input.before {
                            *value = input.kind.denormalise(under / 100.0);
                        }
                    }
                    let same =
                        memory.done[k] && *inputs == memory.given[k * count..(k + 1) * count];
                    if !same {
                        // Run again in the same frame, no time passes.
                        let dt = if memory.done[k] { 0.0 } else { memory.dt };
                        memory.given[k * count..(k + 1) * count].copy_from_slice(inputs);
                        let values = &mut memory.values[k * slots..(k + 1) * slots];
                        values[..count].copy_from_slice(inputs);
                        let at = Moment {
                            t: memory.t,
                            dt,
                            beat: memory.beat,
                            dbeat: dt * tempo / 60.0,
                            i: entry.i,
                            n: entry.n,
                            // @req FR-916
                            speed: speed * f64::from(running.speed),
                            grid: self.show_grid(frame),
                        };
                        plan.run(
                            values,
                            &mut memory.memory[k * states..(k + 1) * states],
                            &bound.colours,
                            &at,
                        );
                        memory.done[k] = true;
                    }
                    if !instance.muted && !running.stopping {
                        let value = memory.values[k * slots + slot];
                        self.record_master_effect_output(
                            bound.instance,
                            slot,
                            plan.kind(slot).normalise(value),
                        );
                    }
                    if let Some(mix) = &mut mix {
                        let value = memory.values[k * slots + slot];
                        let value = plan.kind(slot).normalise(value) * 100.0;
                        // @req FR-1278, FR-1279
                        if instance.muted {
                            mix.hold_muted(&instance.name, running.order, value);
                        } else {
                            mix.replace(&instance.name, running.order, value, weight);
                        }
                        // @req FR-838
                        if attribute.is_some_and(is_light) && !instance.muted {
                            memory.flashes.resize(n, FlashWatch::default());
                            memory.flashes[k].see(memory.t, value);
                            memory.flashing = memory.flashes.iter().any(|f| f.flashing(memory.t));
                        }
                    }
                }
            }
        }
    }
}

/// Whether the lane `output` of `instance` has a value per fixture.
// @req FR-975, FR-997
fn differs(instance: &EffectInstance, plan: &Plan, output: &str) -> bool {
    instance.direction != EffectDirection::SameForAll
        && plan.per_fixture_outputs().iter().any(|o| o == output)
}

/// Spells the names of the connections like the definition does (FR-833).
fn spell_connections(instance: &mut EffectInstance, definition: &EffectDefinition) {
    let inputs = definition.inputs.iter().map(|i| &i.name);
    instance.inputs = std::mem::take(&mut instance.inputs)
        .into_iter()
        .map(|(name, c)| (spelling(&name, inputs.clone()).cloned().unwrap_or(name), c))
        .collect();
    let outputs = definition.outputs.iter().map(|o| &o.name);
    instance.channels = std::mem::take(&mut instance.channels)
        .into_iter()
        .map(|(name, c)| (spelling(&name, outputs.clone()).cloned().unwrap_or(name), c))
        .collect();
}

impl Memory {
    fn new(plan: &Arc<Plan>, n: usize, start: Instant) -> Self {
        Memory {
            plan: plan.clone(),
            last: start,
            ran: None,
            given: vec![0.0; n * plan.inputs()],
            inputs: vec![0.0; n * plan.inputs()],
            t: 0.0,
            beat: 0.0,
            n,
            values: vec![0.0; n * plan.slots()],
            memory: vec![f64::NAN; n * plan.states()],
            dt: 0.0,
            done: vec![false; n],
            flashes: Vec::new(),
            flashing: false,
        }
    }

    /// Fits the memory to an edited plan or a changed group, keeping the
    /// phases of the steps that stay (FR-019 behaviour, ADR-0112).
    fn reshape(&mut self, plan: &Arc<Plan>, n: usize) {
        let old: HashMap<(u32, usize), usize> = self.plan.memories().collect();
        let mut memory = vec![f64::NAN; n * plan.states()];
        for (id, at) in plan.memories() {
            let Some(&from) = old.get(&id) else {
                continue;
            };
            for i in 0..n.min(self.n) {
                memory[i * plan.states() + at] = self.memory[i * self.plan.states() + from];
            }
        }
        self.memory = memory;
        self.values = vec![0.0; n * plan.slots()];
        self.given = vec![0.0; n * plan.inputs()];
        self.inputs = self.given.clone();
        self.ran = None;
        self.done = vec![false; n];
        self.flashes.clear();
        self.flashing = false;
        self.plan = plan.clone();
        self.n = n;
    }
}

impl Engine {
    /// The level output `output` of the instance `name` publishes, in
    /// percent, the highest over its group; 0 while it does not run, `None`
    /// if there is no such instance or output. Reads the values of the frame
    /// that the caller mixed last.
    // @req FR-904
    pub(super) fn output_level(&self, name: &str, output: &str) -> Option<f32> {
        let instance = self
            .effects
            .show
            .instances
            .iter()
            .find(|i| i.name == name)?;
        let definition = self
            .effects
            .show
            .definitions
            .iter()
            .find(|d| d.name == instance.definition)?;
        if !definition.outputs.iter().any(|o| o.name == output) {
            return None;
        }
        let runtime = self.runtime();
        let level = runtime
            .running
            .iter()
            .find(|r| r.name == name)
            .and_then(|r| r.memory.as_ref())
            .and_then(|m| {
                let slot = m.plan.output(output)?;
                (0..m.n)
                    .map(|i| {
                        let value = m.values[i * m.plan.slots() + slot];
                        m.plan.kind(slot).normalise(value) * 100.0
                    })
                    .reduce(f32::max)
            });
        Some(level.unwrap_or(0.0))
    }
}
