//! The effect definitions and instances of the show, and what running
//! instances give the mix (ADR-0110, ADR-0112): each connected output is one
//! more source of the channels it targets.
//!
//! @req FR-814, FR-815, FR-822

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use super::mixing::Routing;
use super::{Attribute, Engine, EngineError, FixtureId, Processing, Rgb, Target};
use crate::effects::plan::Moment;
use crate::effects::{
    EffectConnection, EffectDefinition, EffectInstance, EffectTarget, Effects, LaneType,
    MAX_RUNNING, Plan,
};

/// A running instance.
#[derive(Debug)]
struct Running {
    name: String,
    /// When it was started, for the latest change wins of the mix.
    order: u64,
    start: Instant,
}

/// The phase and the values of a running instance.
#[derive(Debug)]
struct Memory {
    plan: Arc<Plan>,
    last: Instant,
    t: f64,
    beat: f64,
    n: usize,
    values: Vec<f32>,
    memory: Vec<f64>,
}

/// The effects of the engine.
#[derive(Debug, Default)]
pub(super) struct EffectEngine {
    show: Effects,
    /// The compiled plan of each definition, by name.
    plans: HashMap<String, Arc<Plan>>,
    running: Vec<Running>,
    /// The running instances, each after those that feed it.
    order: Vec<String>,
    memory: Mutex<HashMap<String, Memory>>,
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

    /// The names of the running instances, in the order they started.
    pub fn running_effects(&self) -> Vec<String> {
        self.effects
            .running
            .iter()
            .map(|r| r.name.clone())
            .collect()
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

    fn instance_index(&self, name: &str) -> Result<usize, EngineError> {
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
        for connection in instance.inputs.values() {
            if let EffectConnection::Output {
                instance: from,
                output,
            } = connection
            {
                self.check_feed(&instance.name, from, output)?;
            }
        }
        match self.instance_index(&instance.name) {
            Ok(i) => self.effects.show.instances[i] = instance,
            Err(_) => self.effects.show.instances.push(instance),
        }
        self.sort_effects();
        Ok(())
    }

    /// Whether `to` may read `output` of `from`: the output must exist and
    /// no loop may arise.
    fn check_feed(&self, to: &str, from: &str, output: &str) -> Result<(), EngineError> {
        if from != to {
            let source = &self.effects.show.instances[self.instance_index(from)?];
            let index = self.definition_index(&source.definition)?;
            if !self.effects.show.definitions[index]
                .outputs
                .iter()
                .any(|o| o.name == output)
            {
                return Err(EngineError(format!("'{from}' has no output '{output}'")));
            }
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
        Ok(())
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

    /// Orders the running instances so that each comes after its feeders.
    fn sort_effects(&mut self) {
        let mut order: Vec<String> = Vec::new();
        let mut waiting: Vec<String> = self.running_effects();
        while !waiting.is_empty() {
            let ready = waiting
                .iter()
                .position(|name| self.feeders(name).iter().all(|f| !waiting.contains(f)))
                // Instances of a damaged file may form a loop.
                .unwrap_or(0);
            order.push(waiting.remove(ready));
        }
        self.effects.order = order;
    }

    // @req FR-814
    pub fn remove_effect_instance(&mut self, name: &str) -> Result<(), EngineError> {
        let index = self.instance_index(name)?;
        self.effects.show.instances.remove(index);
        self.stop_running(name);
        Ok(())
    }

    fn stop_running(&mut self, name: &str) {
        self.effects.running.retain(|r| r.name != name);
        self.effects
            .memory
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(name);
        self.sort_effects();
    }

    /// Starts an instance; a running one goes on.
    // @req FR-815, FR-822
    pub fn start_effect(&mut self, name: &str, now: Instant) -> Result<(), EngineError> {
        self.instance_index(name)?;
        if self.effects.running.iter().any(|r| r.name == name) {
            return Ok(());
        }
        if self.effects.running.len() >= MAX_RUNNING {
            return Err(EngineError(format!(
                "at most {MAX_RUNNING} effect instances run at once"
            )));
        }
        self.order += 1;
        self.end_fallback();
        self.effects.running.push(Running {
            name: name.to_string(),
            order: self.order,
            start: now,
        });
        self.sort_effects();
        Ok(())
    }

    pub fn stop_effect(&mut self, name: &str) -> Result<(), EngineError> {
        self.instance_index(name)?;
        self.stop_running(name);
        Ok(())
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
    }

    /// The value that the connection gives an input of the type `kind` of
    /// fixture `i`, or none to keep the default.
    fn connected(
        &self,
        connection: &EffectConnection,
        kind: LaneType,
        i: usize,
        memory: &HashMap<String, Memory>,
    ) -> Option<f32> {
        match connection {
            EffectConnection::Fixed { value } => Some(*value),
            EffectConnection::Control { control } => self
                .control_levels
                .get(control)
                .map(|level| kind.denormalise(level / 100.0)),
            EffectConnection::GroupChannel { group, channel } => self
                .sends
                .iter()
                .filter(|s| &s.group == group && &s.channel == channel)
                .max_by_key(|s| s.order)
                .map(|s| kind.denormalise(s.level / 100.0)),
            EffectConnection::Output { instance, output } => {
                let source = memory.get(instance)?;
                let slot = source.plan.output(output)?;
                if source.n == 0 {
                    return None;
                }
                let value = source.values[(i % source.n) * source.plan.slots() + slot];
                Some(kind.denormalise(source.plan.kind(slot).normalise(value)))
            }
        }
    }

    /// Runs every running instance up to `now` and gives what its connected
    /// outputs send to each fixture channel.
    // @req FR-814, FR-815
    pub(super) fn effect_sources<'a>(
        &'a self,
        routing: &Routing<'a>,
        now: Instant,
    ) -> Vec<EffectSource<'a>> {
        let mut sources = Vec::new();
        if self.effects.running.is_empty() {
            return sources;
        }
        let mut memories = self
            .effects
            .memory
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let tempo = f64::from(self.show_tempo());
        let mut colours: HashMap<&str, HashMap<u32, Vec<Rgb>>> = HashMap::new();
        for name in &self.effects.order {
            let Some(running) = self.effects.running.iter().find(|r| &r.name == name) else {
                continue;
            };
            let Some(instance) = self.effects.show.instances.iter().find(|i| &i.name == name)
            else {
                continue;
            };
            let Some(plan) = self.effects.plans.get(&instance.definition) else {
                continue;
            };
            let Some(definition) = self
                .effects
                .show
                .definitions
                .iter()
                .find(|d| d.name == instance.definition)
            else {
                continue;
            };
            let Some(group) = self.groups.iter().find(|g| g.name == instance.group) else {
                continue;
            };
            let n = group.fixtures.len();
            let mut memory = memories.remove(name).unwrap_or_else(|| Memory {
                plan: plan.clone(),
                last: running.start,
                t: 0.0,
                beat: 0.0,
                n,
                values: vec![0.0; n * plan.slots()],
                memory: vec![f64::NAN; n * plan.states()],
            });
            if !Arc::ptr_eq(&memory.plan, plan) || memory.n != n {
                memory.reshape(plan, n);
            }
            let dt = now.saturating_duration_since(memory.last).as_secs_f64();
            memory.last = memory.last.max(now);
            memory.t += dt;
            memory.beat += dt * tempo / 60.0;
            let colours = colours
                .entry(instance.definition.as_str())
                .or_insert_with(|| plan.colours(&self.palettes));
            let (slots, states) = (plan.slots(), plan.states());
            for i in 0..n {
                let values = &mut memory.values[i * slots..(i + 1) * slots];
                for (slot, input) in definition.inputs.iter().enumerate() {
                    values[slot] = instance
                        .inputs
                        .get(&input.name)
                        .and_then(|c| self.connected(c, input.kind, i, &memories))
                        .unwrap_or(input.default);
                }
                let at = Moment {
                    t: memory.t,
                    dt,
                    beat: memory.beat,
                    dbeat: dt * tempo / 60.0,
                    i,
                    n,
                };
                plan.run(
                    values,
                    &mut memory.memory[i * states..(i + 1) * states],
                    colours,
                    &at,
                );
            }
            self.send_outputs(instance, running.order, &memory, routing, &mut sources);
            memories.insert(name.clone(), memory);
        }
        sources
    }

    /// The values of the connected outputs of one instance, through the group
    /// channel where the target has one (FR-360).
    fn send_outputs<'a>(
        &'a self,
        instance: &'a EffectInstance,
        order: u64,
        memory: &Memory,
        routing: &Routing<'a>,
        sources: &mut Vec<EffectSource<'a>>,
    ) {
        let Some(group) = self.groups.iter().find(|g| g.name == instance.group) else {
            return;
        };
        let channels = routing.get(group.name.as_str());
        for (output, target) in &instance.outputs {
            let Some(slot) = memory.plan.output(output) else {
                continue;
            };
            let channel = channels.and_then(|list| {
                list.iter().find(|c| match target {
                    EffectTarget::Attribute { attribute } => c.attribute == Some(*attribute),
                    EffectTarget::Channel { channel } => &c.name == channel,
                })
            });
            // The group channel is named to the report by the group's own
            // stored channel or by the target.
            let via_name: Option<&'a str> = match target {
                EffectTarget::Channel { channel } => Some(channel.as_str()),
                EffectTarget::Attribute { .. } => None,
            };
            for (i, &fixture) in group.fixtures.iter().enumerate() {
                let value = memory.values[i * memory.plan.slots() + slot];
                let sent = memory.plan.kind(slot).normalise(value) * 100.0;
                let (attribute, level) = match target {
                    EffectTarget::Attribute { attribute } => {
                        let target = Target::Group(group.name.clone());
                        match Self::route_animation(routing, &target, fixture, *attribute, sent) {
                            Some(routed) => routed,
                            None => continue,
                        }
                    }
                    EffectTarget::Channel { .. } => {
                        let Some(channel) = channel else {
                            continue;
                        };
                        let Some(route) = channel.routes.iter().find(|r| r.fixture == fixture)
                        else {
                            continue;
                        };
                        let Some(attribute) = route.attribute else {
                            continue;
                        };
                        (attribute, route.pass(channel.processing.shape(sent)))
                    }
                };
                sources.push(EffectSource {
                    fixture,
                    attribute,
                    name: &instance.name,
                    sent,
                    level,
                    order,
                    via: via_name.and_then(|name| {
                        channel.map(|c| (group.name.as_str(), name, c.processing))
                    }),
                });
            }
        }
    }
}

impl Memory {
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
        self.plan = plan.clone();
        self.n = n;
    }
}
