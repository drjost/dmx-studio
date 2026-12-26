//! The effect definitions and instances of the show, and what running
//! instances give the mix (ADR-0110, ADR-0112): each connected output is one
//! more source of the channels it targets.
//!
//! @req FR-814, FR-815, FR-822

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::Serialize;
use ts_rs::TS;

use super::mixing::Routing;
use super::{
    Attribute, Engine, EngineError, FixtureId, FlashTarget, Group, Palette, Processing, Rgb,
};
use crate::animation::Ramp;
use crate::effects::plan::Moment;
use crate::effects::{
    EffectConnection, EffectDefinition, EffectInstance, EffectTarget, Effects, LaneType,
    MAX_RUNNING, Plan, spelling,
};
use crate::layouts::{Behaviour, ControlKind};

/// A running instance.
#[derive(Debug)]
struct Running {
    name: String,
    /// When it was started, for the latest change wins of the mix.
    order: u64,
    /// Its place among the running instances in the order of their starts.
    started: u64,
    start: Instant,
    /// The share it has faded in, 0 to 1 (FR-818).
    level: Ramp,
    /// It fades out and is then removed.
    stopping: bool,
    /// What the instance is linked to; none while something is missing.
    bound: Option<Bound>,
    memory: Option<Memory>,
}

/// An instance with its names resolved, once per change (ADR-0112).
#[derive(Debug)]
struct Bound {
    /// The place of the instance in the show.
    instance: usize,
    /// The place of its group when it was last looked for.
    group: usize,
    plan: Arc<Plan>,
    inputs: Vec<Input>,
    /// The slot of each connected output, in the order of the instance.
    outputs: Vec<Option<usize>>,
    colours: HashMap<u32, Vec<Rgb>>,
}

#[derive(Debug)]
struct Input {
    kind: LaneType,
    default: f32,
    from: Option<From>,
}

/// Where an input gets its value.
#[derive(Debug)]
enum From {
    Connection(EffectConnection),
    /// The lane `slot` of the running instance at `at`, which runs before.
    Output {
        at: usize,
        slot: usize,
    },
}

/// The phase and the values of a running instance.
#[derive(Debug)]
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
}

#[derive(Debug, Default)]
struct Runtime {
    /// The running instances, each after those that feed it.
    running: Vec<Running>,
    /// The palettes the colours of the running instances were taken from.
    palettes: Vec<Palette>,
    /// How often a step plan was run for a group.
    runs: u64,
}

/// The effects of the engine.
#[derive(Debug, Default)]
pub(super) struct EffectEngine {
    show: Effects,
    /// The compiled plan of each definition, by name.
    plans: HashMap<String, Arc<Plan>>,
    runtime: Mutex<Runtime>,
    /// Counts the starts.
    starts: u64,
    /// The starts (true) and stops that wait for their beat.
    queued: Vec<(String, bool, Instant)>,
    /// The time of the frame that is being sent, so that reports between
    /// two frames do not run the steps again.
    frame_time: Option<Instant>,
}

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

/// One value of one output of a running instance.
pub(super) struct EffectSource<'a> {
    pub(super) fixture: FixtureId,
    pub(super) attribute: Attribute,
    pub(super) name: &'a str,
    /// The value given, and the value on the fixture channel, in percent.
    pub(super) sent: f32,
    pub(super) level: f32,
    pub(super) order: u64,
    /// The share the instance has faded in.
    pub(super) weight: f32,
    /// The group and group channel it passes, with their processing.
    pub(super) via: Option<(&'a str, &'a str, Processing)>,
}

fn no_effect(name: &str) -> EngineError {
    EngineError(format!("there is no effect '{name}'"))
}

fn no_instance(name: &str) -> EngineError {
    EngineError(format!("there is no instance '{name}'"))
}

impl Engine {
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
                    .outputs
                    .retain(|name, _| outputs.iter().any(|o| &o.name == name));
            }
        }
        match index {
            Some(i) => self.effects.show.definitions[i] = definition,
            None => self.effects.show.definitions.push(definition),
        }
        self.relink();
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

    /// Creates the instance, or changes the one of the same name; a running
    /// one keeps running.
    // @req FR-814
    pub fn set_effect_instance(&mut self, mut instance: EffectInstance) -> Result<(), EngineError> {
        instance.name = instance.name.trim().to_string();
        if instance.name.is_empty() {
            return Err(EngineError("an instance needs a name".into()));
        }
        let index = self.definition_index(&instance.definition)?;
        self.group_index(&instance.group)?;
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
        for output in instance.outputs.keys() {
            if !definition.outputs.iter().any(|o| &o.name == output) {
                return Err(EngineError(format!(
                    "'{}' has no output '{output}'",
                    definition.name
                )));
            }
        }
        for connection in instance.inputs.values_mut() {
            if let EffectConnection::Output {
                instance: from,
                output,
            } = connection
            {
                *output = self.check_feed(&instance.name, from, output)?;
            }
        }
        match self.instance_index(&instance.name) {
            Ok(i) => self.effects.show.instances[i] = instance,
            Err(_) => self.effects.show.instances.push(instance),
        }
        self.relink();
        Ok(())
    }

    /// Whether `to` may read `output` of `from`: the output must exist and
    /// no loop may arise.
    /// Gives the name of the output as its definition spells it.
    fn check_feed(&self, to: &str, from: &str, output: &str) -> Result<String, EngineError> {
        let mut spelled = output.to_string();
        if from != to {
            let source = &self.effects.show.instances[self.instance_index(from)?];
            let index = self.definition_index(&source.definition)?;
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
    fn relink(&mut self) {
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
                        let slot = before[at].bound.as_ref()?.plan.output(output)?;
                        Some(From::Output { at, slot })
                    }
                    other => Some(From::Connection(other.clone())),
                });
                Input {
                    kind: input.kind,
                    default: input.default,
                    from,
                }
            })
            .collect();
        Some(Bound {
            instance: index,
            group: self
                .groups
                .iter()
                .position(|g| g.name == instance.group)
                .unwrap_or_default(),
            outputs: instance.outputs.keys().map(|o| plan.output(o)).collect(),
            colours: plan.colours(&self.palettes),
            inputs,
            plan,
        })
    }

    // @req FR-814
    pub fn remove_effect_instance(&mut self, name: &str) -> Result<(), EngineError> {
        let index = self.instance_index(name)?;
        self.effects.show.instances.remove(index);
        self.effects.queued.retain(|q| q.0 != name);
        self.forget_effect_clips(name);
        self.runtime_mut().running.retain(|r| r.name != name);
        self.relink();
        Ok(())
    }

    /// Whether the instance `name` runs and does not fade out.
    fn runs(&self, name: &str) -> bool {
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
        if self.runs(name) {
            return Ok(());
        }
        self.run_effect(name, false, now)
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
                running.level = running.level.towards(1.0, at, fade);
                running.stopping = false;
                running.started = started;
            }
            if restart {
                running.start = at;
                running.memory = None;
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
            stopping: false,
            bound: None,
            memory: None,
        });
        self.relink();
        Ok(())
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
        self.tick(now);
        Ok(())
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
                // Refused only if the limit was reached meanwhile.
                let _ = self.run_effect(&name, false, at);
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
        changed
    }

    /// Takes over the effects of a project; a definition that breaks a limit
    /// is left out (FR-822).
    // @req FR-822
    pub(super) fn load_effects(&mut self, effects: &Effects) {
        self.effects = EffectEngine::default();
        for definition in &effects.definitions {
            if let Err(error) = self.set_effect_definition(definition.clone()) {
                eprintln!("the effect '{}' is left out: {error}", definition.name);
            }
        }
        self.effects.show.instances = effects.instances.clone();
        for instance in &mut self.effects.show.instances {
            let definition = self
                .effects
                .show
                .definitions
                .iter()
                .find(|d| d.name == instance.definition);
            if let Some(definition) = definition {
                spell_connections(instance, definition);
            }
        }
    }

    /// Keeps the instances of a renamed group with it.
    pub(super) fn rename_effect_group(&mut self, from: &str, to: &str) {
        for instance in &mut self.effects.show.instances {
            if instance.group == from {
                instance.group = to.to_string();
            }
            for connection in instance.inputs.values_mut() {
                if let EffectConnection::GroupChannel { group, .. } = connection
                    && group == from
                {
                    *group = to.to_string();
                }
            }
        }
        self.relink();
    }

    pub(super) fn effect_colour_steps(&mut self) -> impl Iterator<Item = &mut super::Step> {
        self.effects
            .show
            .definitions
            .iter_mut()
            .flat_map(|d| &mut d.steps)
            .flat_map(|s| &mut s.colours)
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
    fn connected(&self, connection: &EffectConnection, kind: LaneType) -> Option<f32> {
        match connection {
            EffectConnection::Fixed { value } => Some(*value),
            EffectConnection::Control { control } => {
                if kind == LaneType::Switch
                    && let Some(on) = self.button_on(control)
                {
                    return Some(f32::from(u8::from(on)));
                }
                self.control_levels
                    .get(control)
                    .map(|level| kind.denormalise(level / 100.0))
            }
            EffectConnection::GroupChannel { group, channel } => self
                .sends
                .iter()
                .filter(|s| &s.group == group && &s.channel == channel)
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
        let toggled = button.behaviour != Some(Behaviour::Flash)
            && self.control_levels.get(name).is_some_and(|&l| l > 50.0);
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
    // @req FR-814, FR-815, FR-822
    pub(super) fn effect_sources<'a>(
        &'a self,
        routing: &Routing<'a>,
        now: Instant,
        add: &mut dyn FnMut(EffectSource<'a>),
    ) {
        let mut runtime = self.runtime();
        let Runtime {
            running,
            palettes,
            runs,
        } = &mut *runtime;
        if running.is_empty() {
            return;
        }
        let frame = self.effects.frame_time.unwrap_or(now);
        if *palettes != self.palettes {
            palettes.clone_from(&self.palettes);
            for bound in running.iter_mut().filter_map(|r| r.bound.as_mut()) {
                bound.colours = bound.plan.colours(palettes);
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
            let instance = &self.effects.show.instances[bound.instance];
            if self
                .groups
                .get(bound.group)
                .is_none_or(|g| g.name != instance.group)
            {
                let found = self.groups.iter().position(|g| g.name == instance.group);
                bound.group = found.unwrap_or(usize::MAX);
            }
            let Some(group) = self.groups.get(bound.group) else {
                continue;
            };
            let n = group.fixtures.len();
            let plan = &bound.plan;
            let start = running.start;
            let memory = running
                .memory
                .get_or_insert_with(|| Memory::new(plan, n, start));
            if !Arc::ptr_eq(&memory.plan, plan) || memory.n != n {
                memory.reshape(plan, n);
            }
            let (slots, states, count) = (plan.slots(), plan.states(), plan.inputs());
            for (slot, input) in bound.inputs.iter().enumerate() {
                match &input.from {
                    Some(From::Output { at, slot: from }) => {
                        let source = before[*at].memory.as_ref().filter(|m| m.n > 0);
                        for i in 0..n {
                            memory.inputs[i * count + slot] = source.map_or(input.default, |m| {
                                let value = m.values[(i % m.n) * m.plan.slots() + from];
                                input.kind.denormalise(m.plan.kind(*from).normalise(value))
                            });
                        }
                    }
                    from => {
                        let value = match from {
                            Some(From::Connection(c)) => self.connected(c, input.kind),
                            _ => None,
                        }
                        .unwrap_or(input.default);
                        for i in 0..n {
                            memory.inputs[i * count + slot] = value;
                        }
                    }
                }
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
                for i in 0..n {
                    let values = &mut memory.values[i * slots..(i + 1) * slots];
                    values[..count].copy_from_slice(&memory.given[i * count..(i + 1) * count]);
                    let at = Moment {
                        t: memory.t,
                        dt,
                        beat: memory.beat,
                        dbeat: dt * tempo / 60.0,
                        i,
                        n,
                        speed,
                    };
                    plan.run(
                        values,
                        &mut memory.memory[i * states..(i + 1) * states],
                        &bound.colours,
                        &at,
                    );
                }
                *runs += 1;
            }
            let weight = running.level.at(now);
            if running.stopping && weight <= 0.0 {
                continue;
            }
            self.send_outputs(
                instance,
                group,
                &bound.outputs,
                (running.order, weight),
                memory,
                routing,
                add,
            );
        }
    }

    /// The values of the connected outputs of one instance, through the group
    /// channel where the target has one (FR-360).
    #[allow(clippy::too_many_arguments)]
    fn send_outputs<'a>(
        &'a self,
        instance: &'a EffectInstance,
        group: &'a Group,
        slots: &[Option<usize>],
        (order, weight): (u64, f32),
        memory: &Memory,
        routing: &Routing<'a>,
        add: &mut dyn FnMut(EffectSource<'a>),
    ) {
        let channels = routing.get(group.name.as_str());
        for (target, slot) in instance.outputs.values().zip(slots) {
            let Some(slot) = *slot else {
                continue;
            };
            let channel = channels.and_then(|list| {
                list.iter().find(|c| match target {
                    EffectTarget::Attribute { attribute } => c.attribute == Some(*attribute),
                    EffectTarget::Channel { channel } => &c.name == channel,
                })
            });
            for (i, &fixture) in group.fixtures.iter().enumerate() {
                let value = memory.values[i * memory.plan.slots() + slot];
                let sent = memory.plan.kind(slot).normalise(value) * 100.0;
                let routed = channel.map(|channel| {
                    let route = channel.routes.iter().find(|r| r.fixture == fixture)?;
                    Some((route.attribute?, route.pass(channel.processing.shape(sent))))
                });
                let (attribute, level) = match (routed, target) {
                    (Some(Some(routed)), _) => routed,
                    (None, EffectTarget::Attribute { attribute }) => (*attribute, sent),
                    _ => continue,
                };
                // The group channel is named to the report by the target.
                let via = match (target, channel) {
                    (EffectTarget::Channel { channel: name }, Some(c)) => {
                        Some((group.name.as_str(), name.as_str(), c.processing))
                    }
                    _ => None,
                };
                add(EffectSource {
                    fixture,
                    attribute,
                    name: &instance.name,
                    sent,
                    level,
                    order,
                    weight,
                    via,
                });
            }
        }
    }
}

/// Spells the names of the connections like the definition does (FR-833).
fn spell_connections(instance: &mut EffectInstance, definition: &EffectDefinition) {
    let inputs = definition.inputs.iter().map(|i| &i.name);
    instance.inputs = std::mem::take(&mut instance.inputs)
        .into_iter()
        .map(|(name, c)| (spelling(&name, inputs.clone()).cloned().unwrap_or(name), c))
        .collect();
    let outputs = definition.outputs.iter().map(|o| &o.name);
    instance.outputs = std::mem::take(&mut instance.outputs)
        .into_iter()
        .map(|(name, t)| (spelling(&name, outputs.clone()).cloned().unwrap_or(name), t))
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
        }
    }

    /// Fits the memory to an edited plan or a changed group, keeping the
    /// phases of the steps that stay (FR-019 behaviour, ADR-0112).
    fn reshape(&mut self, plan: &Arc<Plan>, n: usize) {
        let old: HashMap<u32, usize> = self.plan.memories().collect();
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
        self.plan = plan.clone();
        self.n = n;
    }
}
