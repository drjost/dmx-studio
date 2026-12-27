//! A definition compiled to a step plan (ADR-0112): lane names are resolved
//! once to slots of one flat buffer per fixture, in lane units, and a frame
//! runs the steps over it without allocating or looking up a name.
//!
//! @req FR-803, FR-805, FR-810, FR-826, FR-828, FR-832, FR-833

use std::collections::{HashMap, HashSet};

use super::steps::{self, SettingRange};
use super::timed;
use super::{
    BuiltIn, EffectDefinition, EffectError, EffectStep, LaneType, MAX_RANDOM_WRITES, StepKind,
    convert,
};
use crate::engine::{DEFAULT_TEMPO, PaletteColour, Rgb, Step};
use crate::expression::{self, Formula, Vars};

/// The most settings of one step.
const MAX_SETTINGS: usize = 8;

/// Where a setting takes its value from.
#[derive(Clone, Copy, Debug)]
enum Source {
    Fixed(f32),
    Lane(usize, SettingRange),
}

#[derive(Debug)]
struct Op {
    id: u32,
    kind: StepKind,
    settings: Vec<Source>,
    writes: Vec<Option<usize>>,
    formulas: Vec<Option<Formula>>,
    /// The number of lanes that exist before this step.
    lanes: usize,
    values: Vec<f32>,
    colours: Vec<Step>,
    points: Vec<[f32; 2]>,
    /// Where the memory of this step lies, if it keeps one.
    state: Option<usize>,
}

/// The moment and the fixture a plan runs for.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    /// Seconds since the start and since the last run.
    pub t: f64,
    pub dt: f64,
    /// Beats since the start and since the last run.
    pub beat: f64,
    pub dbeat: f64,
    /// Index of the fixture among those of the group, and their number.
    pub i: usize,
    pub n: usize,
    /// The speed of the Clock steps, 1 at a speed master of 100 % (FR-820).
    pub speed: f64,
    /// The beat of the show, on which beats and bars fall; without it they
    /// count from the start (FR-831).
    pub grid: Option<f64>,
}

impl Default for Moment {
    fn default() -> Self {
        Moment {
            t: 0.0,
            dt: 0.0,
            beat: 0.0,
            dbeat: 0.0,
            i: 0,
            n: 0,
            speed: 1.0,
            grid: None,
        }
    }
}

/// A compiled definition.
#[derive(Debug)]
pub struct Plan {
    /// The lanes: inputs first, then those the steps add, in order.
    lanes: Vec<(String, LaneType)>,
    inputs: usize,
    /// The input slots that the show fills (FR-979).
    builtins: Vec<(usize, BuiltIn)>,
    /// The bypassed steps are left out (FR-810).
    ops: Vec<Op>,
    outputs: Vec<(String, Option<usize>)>,
    /// The outputs whose value can differ between fixtures (FR-973).
    per_fixture: Vec<String>,
    states: usize,
}

impl Plan {
    /// Compiles `definition`, which is checked first.
    pub fn compile(definition: &EffectDefinition) -> Result<Plan, EffectError> {
        definition.check()?;
        let definition = &definition.spelled();
        let lanes = definition.lanes_at(definition.steps.len());
        let slot = |name: &str| lanes.iter().position(|l| l.0 == name);
        let mut ops = Vec::new();
        let mut states = 0;
        for (place, step) in definition.steps.iter().enumerate() {
            // @req FR-810
            if step.bypass {
                continue;
            }
            let count = definition.lanes_at(place).len();
            let settings = steps::settings(step.kind)
                .iter()
                .map(|spec| {
                    let setting = step.settings.get(spec.name);
                    // @req FR-805
                    match setting.and_then(|s| s.lane.as_deref()).and_then(slot) {
                        Some(from) => Source::Lane(from, spec.range),
                        // @req FR-808
                        None => Source::Fixed(setting.map_or(spec.default, |s| s.value)),
                    }
                })
                .collect();
            let names: Vec<String> = lanes[..count].iter().map(|l| l.0.clone()).collect();
            let size = timed::memories(step.kind);
            let state = (size > 0).then(|| {
                states += size;
                states - size
            });
            ops.push(Op {
                id: step.id,
                kind: step.kind,
                settings,
                writes: step
                    .writes
                    .iter()
                    .map(|w| w.lane.as_deref().and_then(slot))
                    .collect(),
                formulas: step
                    .writes
                    .iter()
                    .filter_map(|w| w.formula.as_ref())
                    .map(|f| {
                        expression::compile_script(&f.text, &names)
                            .or_else(|_| expression::compile_script(&f.last_valid, &names))
                            .ok()
                    })
                    .collect(),
                lanes: count,
                values: step.values.clone(),
                colours: step.colours.clone(),
                points: step.points.clone(),
                state,
            });
        }
        Ok(Plan {
            per_fixture: per_fixture_outputs(definition),
            inputs: definition.inputs.len(),
            builtins: definition
                .inputs
                .iter()
                .enumerate()
                .filter_map(|(slot, input)| Some((slot, input.builtin?)))
                .collect(),
            outputs: definition
                .outputs
                .iter()
                .map(|o| (o.name.clone(), o.lane.as_deref().and_then(slot)))
                .collect(),
            lanes,
            ops,
            states,
        })
    }

    /// The outputs whose value can differ between fixtures; with one the
    /// definition is phased.
    // @req FR-972, FR-973
    pub fn per_fixture_outputs(&self) -> &[String] {
        &self.per_fixture
    }

    /// The number of values of one fixture.
    pub fn slots(&self) -> usize {
        self.lanes.len()
    }

    /// The number of memory values of one fixture.
    pub fn states(&self) -> usize {
        self.states
    }

    /// The number of inputs, which are the first slots.
    pub fn inputs(&self) -> usize {
        self.inputs
    }

    /// The type of the lane in `slot`.
    pub fn kind(&self, slot: usize) -> LaneType {
        self.lanes[slot].1
    }

    pub fn slot(&self, lane: &str) -> Option<usize> {
        self.lanes.iter().position(|l| l.0 == lane)
    }

    /// The slot that the output `name` publishes.
    pub fn output(&self, name: &str) -> Option<usize> {
        self.outputs.iter().find(|o| o.0 == name)?.1
    }

    /// Every memory value, as its step id and part, with its place.
    pub fn memories(&self) -> impl Iterator<Item = ((u32, usize), usize)> + '_ {
        self.ops.iter().flat_map(|op| {
            let at = op.state.unwrap_or_default();
            (0..timed::memories(op.kind)).map(move |part| ((op.id, part), at + part))
        })
    }

    /// The current colours of the Colour list steps, by step id, so that a
    /// colour name follows the master palette (FR-933). `shown` holds the
    /// colour of each name.
    pub fn colours(&self, shown: &[PaletteColour]) -> HashMap<u32, Vec<Rgb>> {
        let named = |name: &str| shown.iter().find(|c| c.name == name).map(|c| c.colour);
        self.ops
            .iter()
            .filter(|op| op.kind == StepKind::ColourList)
            .map(|op| {
                let colours = op
                    .colours
                    .iter()
                    .filter_map(|step| match step {
                        Step::Colour(colour) => Some(*colour),
                        Step::Name(name) => named(name),
                        Step::Palette(reference) => named(&reference.colour),
                    })
                    .collect();
                (op.id, colours)
            })
            .collect()
    }

    /// Runs the steps for one fixture. `values` has a value per slot, with
    /// the inputs already set; the other slots are set to their starting
    /// value. `memory` has a value per state, not a number before the first
    /// run.
    // @req FR-803, FR-810
    pub fn run(
        &self,
        values: &mut [f32],
        memory: &mut [f64],
        colours: &HashMap<u32, Vec<Rgb>>,
        at: &Moment,
    ) {
        self.run_traced(values, memory, colours, at, |_, _, _| {});
    }

    /// As [`Plan::run`], and tells `wrote` the step id, the slot and the
    /// value after each write, for the live values of the editor (FR-999).
    pub fn run_traced(
        &self,
        values: &mut [f32],
        memory: &mut [f64],
        colours: &HashMap<u32, Vec<Rgb>>,
        at: &Moment,
        mut wrote: impl FnMut(u32, usize, f32),
    ) {
        // @req FR-979
        for &(slot, source) in &self.builtins {
            values[slot] = match source {
                // Before any time has passed the value of the input stays.
                // The speed master scales it too (FR-820).
                BuiltIn::Tempo if at.dt > 0.0 => (at.dbeat / at.dt * 60.0 * at.speed) as f32,
                BuiltIn::Tempo => values[slot],
                BuiltIn::Fixture => at.i as f32,
                BuiltIn::Count => at.n as f32,
                // @req FR-970
                BuiltIn::Position => at.i as f32 / at.n.saturating_sub(1).max(1) as f32,
                // The caller sets it from the mix (FR-816).
                BuiltIn::Before => values[slot],
            };
        }
        for (value, lane) in values.iter_mut().zip(&self.lanes).skip(self.inputs) {
            *value = lane.1.range().0;
        }
        // The index of the fixture counts over the fixtures, so that a
        // setting reading it is index / count (FR-979).
        let index = self
            .builtins
            .iter()
            .find(|b| b.1 == BuiltIn::Fixture)
            .map(|b| b.0);
        let over = LaneType::Number {
            low: 0.0,
            high: at.n.max(1) as f32,
        };
        let mut lanes = [0.0f64; super::MAX_LANES];
        for op in &self.ops {
            let mut set = [0.0f32; MAX_SETTINGS];
            for (value, source) in set.iter_mut().zip(&op.settings) {
                *value = match *source {
                    Source::Fixed(fixed) => fixed,
                    Source::Lane(slot, range) => {
                        let lane = if index == Some(slot) {
                            over
                        } else {
                            self.lanes[slot].1
                        };
                        convert(values[slot], lane, range)
                    }
                };
            }
            if op.kind == StepKind::Script {
                for (slot, lane) in lanes.iter_mut().enumerate().take(op.lanes) {
                    *lane = self.read(slot, values[slot]);
                }
                self.script(op, &lanes[..op.lanes], values, at);
                for slot in op.writes.iter().flatten() {
                    wrote(op.id, *slot, values[*slot]);
                }
                continue;
            }
            let memory = match op.state {
                Some(i) => &mut memory[i..i + timed::memories(op.kind)],
                None => &mut [],
            };
            let results = compute(op, &set, memory, colours, at);
            for (write, result) in op.writes.iter().zip(results) {
                if let Some(slot) = *write {
                    let kind = self.lanes[slot].1;
                    let share = if kind == LaneType::Switch {
                        f32::from(u8::from(result > 0.5))
                    } else {
                        result
                    };
                    values[slot] = kind.denormalise(share);
                    wrote(op.id, slot, values[slot]);
                }
            }
        }
    }

    /// The value of a lane as a formula reads it: DMX lanes 0 to 1, the
    /// others as they are.
    fn read(&self, slot: usize, value: f32) -> f64 {
        match self.lanes[slot].1 {
            kind @ (LaneType::Dmx8 | LaneType::Dmx16) => f64::from(kind.normalise(value)),
            _ => f64::from(value),
        }
    }

    // @req FR-832, FR-833
    fn script(&self, op: &Op, lanes: &[f64], values: &mut [f32], at: &Moment) {
        for (write, formula) in op.writes.iter().zip(&op.formulas) {
            let (Some(slot), Some(formula)) = (*write, formula) else {
                continue;
            };
            let vars = Vars {
                t: at.t,
                beat: at.beat,
                i: at.i as f64,
                n: at.n as f64,
                value: self.read(slot, values[slot]),
            };
            let result = formula.eval_with(&vars, lanes) as f32;
            if !result.is_finite() {
                continue;
            }
            let kind = self.lanes[slot].1;
            values[slot] = match kind {
                LaneType::Dmx8 | LaneType::Dmx16 => kind.denormalise(result),
                LaneType::Switch => f32::from(u8::from(result > 0.5)),
                LaneType::Number { .. } | LaneType::Time { .. } => result,
            };
        }
    }
}

/// Whether the step computes a value of its own for each fixture, whatever
/// it reads.
fn counts_fixtures(step: &EffectStep) -> bool {
    match step.kind {
        StepKind::Spread | StepKind::Pattern => true,
        // A setting that reads a lane may switch it on.
        StepKind::Random => step
            .settings
            .get("per_fixture")
            .is_none_or(|s| s.lane.is_some() || s.value > 0.5),
        _ => false,
    }
}

/// The outputs of a spelled `definition` whose value can differ between
/// fixtures, found by following the lanes through the steps.
// @req FR-973
fn per_fixture_outputs(definition: &EffectDefinition) -> Vec<String> {
    let mut differ: HashSet<&str> = definition
        .inputs
        .iter()
        .filter(|i| {
            matches!(
                i.builtin,
                Some(BuiltIn::Fixture | BuiltIn::Count | BuiltIn::Position)
            )
        })
        .map(|i| i.name.as_str())
        .collect();
    for step in definition.steps.iter().filter(|s| !s.bypass) {
        let reads = counts_fixtures(step)
            || step
                .settings
                .values()
                .any(|s| s.lane.as_deref().is_some_and(|l| differ.contains(l)));
        let writes: Vec<(&str, bool)> = step
            .writes
            .iter()
            .filter_map(|write| {
                let lane = write.lane.as_deref()?;
                let formula = write
                    .formula
                    .as_ref()
                    .filter(|_| step.kind == StepKind::Script);
                let formula = formula.is_some_and(|f| {
                    // The text that runs: the last valid one while the typed
                    // one is refused.
                    let text = if f.error.is_some() {
                        &f.last_valid
                    } else {
                        &f.text
                    };
                    expression::words(text).iter().any(|&word| {
                        matches!(word, "i" | "n")
                            || (word == "value" && differ.contains(lane))
                            || differ.iter().any(|d| d.eq_ignore_ascii_case(word))
                    })
                });
                Some((lane, reads || formula))
            })
            .collect();
        // A write replaces what the lane held.
        for (lane, differs) in writes {
            if differs {
                differ.insert(lane);
            } else {
                differ.remove(lane);
            }
        }
    }
    definition
        .outputs
        .iter()
        .filter(|o| o.lane.as_deref().is_some_and(|l| differ.contains(l)))
        .map(|o| o.name.clone())
        .collect()
}

/// The values of the lanes a step writes, in the order of its writes.
type Results = [f32; MAX_RANDOM_WRITES];

/// `values` as the first results.
fn results<const N: usize>(values: [f32; N]) -> Results {
    let mut results = [0.0; MAX_RANDOM_WRITES];
    results[..N].copy_from_slice(&values);
    results
}

/// What the step computes, 0 to 1 of the range of each lane it writes.
// @req FR-826, FR-828, FR-978, FR-831, FR-977, FR-918
fn compute(
    op: &Op,
    set: &[f32; MAX_SETTINGS],
    memory: &mut [f64],
    colours: &HashMap<u32, Vec<Rgb>>,
    at: &Moment,
) -> Results {
    let one = |value: f32| results([value]);
    // What the memory has counted after this run, at `rate` per second or beat.
    let count = |memory: Option<&mut f64>, beats: bool, rate: f64| {
        let Some(memory) = memory else {
            return 0.0;
        };
        let (since_start, since_last) = if beats {
            (at.beat, at.dbeat)
        } else {
            (at.t, at.dt)
        };
        *memory = if memory.is_nan() {
            since_start * rate
        } else {
            *memory + since_last * rate
        };
        *memory
    };
    let [a, b, c, d, e, f, ..] = *set;
    match op.kind {
        // cycle, clock, direction, offset
        StepKind::Clock => {
            // @req FR-820
            let rounds = count(
                memory.first_mut(),
                b < 0.5,
                at.speed / f64::from(a.max(0.001)),
            );
            // A little ahead, so that whole cycles do not fall short by the
            // error of adding up.
            let rounds = rounds + 1e-9;
            let offset = f64::from(d);
            let phase = match c as u8 {
                1 => (offset - rounds).rem_euclid(1.0),
                2 => {
                    let x = (rounds + offset).rem_euclid(2.0);
                    if x > 1.0 { 2.0 - x } else { x }
                }
                _ => (rounds + offset).rem_euclid(1.0),
            };
            one(phase as f32)
        }
        // phase, shape, duty
        StepKind::Wave => one(steps::wave(b as u8, a, c)),
        // phase, glide
        StepKind::Steps => one(steps::step_value(&op.values, a, b)),
        // rate, clock, smooth, per_fixture
        StepKind::Random => {
            let rounds = count(memory.first_mut(), b < 0.5, f64::from(a)) + 1e-9;
            let fixture = if d > 0.5 { at.i as u64 } else { 0 };
            let seed = (u64::from(op.id) << 32) | fixture;
            let k = rounds.floor();
            let share = steps::blend_share((rounds - k) as f32, c);
            // @req FR-918
            std::array::from_fn(|write| {
                // Each write has its own sequence over the same time; that of
                // the first is the one of a step with a single lane.
                let seed = seed ^ ((write as u64) << 24);
                let here = steps::random(seed, k as u64);
                let next = steps::random(seed, k as u64 + 1);
                here + (next - here) * share
            })
        }
        // phase, blend, mix
        StepKind::ColourList => {
            let list = colours.get(&op.id).map_or(&[][..], Vec::as_slice);
            if list.is_empty() {
                return results([]);
            }
            let at = a.rem_euclid(1.0) * list.len() as f32;
            let index = (at as usize).min(list.len() - 1);
            let (from, to) = (list[index], list[(index + 1) % list.len()]);
            let share = if b > 0.5 {
                steps::blend_share(at - index as f32, c)
            } else {
                0.0
            };
            let mix = |from: f32, to: f32| (from + (to - from) * share) / 100.0;
            results([
                mix(from.red, to.red),
                mix(from.green, to.green),
                mix(from.blue, to.blue),
            ])
        }
        // hue, saturation, brightness
        StepKind::Hue => results(steps::hsv(a, b, c)),
        // phase, figure, size, centre_pan, centre_tilt, rotation
        StepKind::Shape => {
            let (x, y) = steps::figure(b as u8, a);
            let (sin, cos) = (f * std::f32::consts::TAU).sin_cos();
            let (x, y) = (x * cos - y * sin, x * sin + y * cos);
            results([d + c / 2.0 * x, e + c / 2.0 * y])
        }
        StepKind::Value => one(a),
        // in, mode
        StepKind::Map => one(steps::map(&op.points, b as u8, a)),
        // in, low, high
        StepKind::Range => one(b + a * (c - b)),
        // in, curve, strength
        StepKind::Curve => one(steps::curve(b as u8, a, c)),
        // a, b, operation
        StepKind::Math => one(match c as u8 {
            0 => a + b,
            1 => a - b,
            2 => a * b,
            3 => a.min(b),
            4 => a.max(b),
            _ => (a + b) / 2.0,
        }),
        // in, up, down: at most the full range per up or down time
        StepKind::Smooth => {
            let Some(memory) = memory.first_mut() else {
                return one(a);
            };
            let target = f64::from(a);
            *memory = if memory.is_nan() {
                target
            } else {
                let time = f64::from(if target > *memory { b } else { c });
                if time <= 0.0 {
                    target
                } else {
                    let step = at.dt / time + 1e-9;
                    *memory + (target - *memory).clamp(-step, step)
                }
            };
            one(*memory as f32)
        }
        // a, b, amount
        StepKind::Blend => one(a + (b - a) * c),
        // in, lowest, highest
        StepKind::Limit => one(a.max(b.min(c)).min(b.max(c))),
        // in, levels
        StepKind::Snap => {
            let parts = (b.round() - 1.0).max(1.0);
            one((a * parts).round() / parts)
        }
        StepKind::Script => results([]),
        StepKind::Pattern => one(timed::pattern(a as u8, b, c > 0.5, at)),
        StepKind::Spread => one(timed::spread(a, b, c, at)),
        StepKind::Hold => one(timed::hold(memory, a, b as u8, c > 0.5, at)),
        StepKind::Delay => one(timed::delay(memory, a, f64::from(b), c < 0.5, at)),
        StepKind::Trigger => one(timed::trigger(memory, a, b as u8, c, at)),
        StepKind::Envelope => one(timed::envelope(memory, a > 0.5, [b, c, d], at)),
    }
}

/// A definition running on its own, on `n` fixtures: the preview of a
/// definition and the tests use it.
#[derive(Debug)]
pub struct Runner {
    plan: Plan,
    n: usize,
    values: Vec<f32>,
    memory: Vec<f64>,
    inputs: Vec<f32>,
    colours: HashMap<u32, Vec<Rgb>>,
    tempo: f32,
    at: Moment,
}

impl Runner {
    pub fn new(
        definition: &EffectDefinition,
        n: usize,
        shown: &[PaletteColour],
    ) -> Result<Self, EffectError> {
        let plan = Plan::compile(definition)?;
        Ok(Runner {
            colours: plan.colours(shown),
            values: vec![0.0; n * plan.slots()],
            memory: vec![f64::NAN; n * plan.states()],
            inputs: definition.inputs.iter().map(|i| i.default).collect(),
            tempo: DEFAULT_TEMPO,
            at: Moment {
                n,
                ..Moment::default()
            },
            n,
            plan,
        })
    }

    /// Sets the show tempo in beats per minute.
    pub fn tempo(&mut self, bpm: f32) {
        self.tempo = bpm;
    }

    /// Gives the input `name` a value in its units.
    pub fn input(&mut self, name: &str, value: f32) {
        if let Some(slot) = self.plan.slot(name).filter(|&s| s < self.inputs.len()) {
            self.inputs[slot] = value;
        }
    }

    /// Lets `seconds` pass and runs the steps.
    pub fn step(&mut self, seconds: f64) {
        self.at.dt = seconds;
        self.at.dbeat = seconds * f64::from(self.tempo) / 60.0;
        self.at.t += self.at.dt;
        self.at.beat += self.at.dbeat;
        let (slots, states) = (self.plan.slots(), self.plan.states());
        for i in 0..self.n {
            let values = &mut self.values[i * slots..(i + 1) * slots];
            values[..self.inputs.len()].copy_from_slice(&self.inputs);
            let memory = &mut self.memory[i * states..(i + 1) * states];
            let at = Moment { i, ..self.at };
            self.plan.run(values, memory, &self.colours, &at);
        }
    }

    /// The value of a lane of fixture `i`, in its units, after the last step.
    pub fn lane(&self, i: usize, name: &str) -> Option<f32> {
        let slot = self.plan.slot(name)?;
        self.values.get(i * self.plan.slots() + slot).copied()
    }

    /// The value of the output `name` of fixture `i`; none if it publishes
    /// nothing.
    pub fn output(&self, i: usize, name: &str) -> Option<f32> {
        let slot = self.plan.output(name)?;
        self.values.get(i * self.plan.slots() + slot).copied()
    }
}
