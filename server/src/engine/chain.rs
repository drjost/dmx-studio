//! The device chain of each Session column (ADR-0061): animations,
//! movements and effects in chain order on top of today's animation engine,
//! with modulation of parameters, macros and saved chains as presets.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::mixing::{ChannelMix, ChannelRoute, Processing, ResponseCurve, Routing};
use super::{Attribute, Engine, EngineError, Fixture, FixtureId, Layer, Shape, Spread};
use crate::animation::{self as anim, Ramp};
use crate::expression::{self, Formula, Vars};
use crate::movement::{self, Movement, Shape as MoveShape};

/// At most this many devices in one column (FR-554, Q-264).
pub const MAX_DEVICES: usize = 16;
/// At most this many modulations from one device (FR-554).
pub const MAX_MAPPINGS: usize = 4;
/// At most this many macros in one column (FR-554).
pub const MAX_MACROS: usize = 8;

/// Flicker decides this many times per beat whether to dip.
const FLICKER_SLOTS: f64 = 8.0;
/// Share of the flicker moments that dip.
const FLICKER_CHANCE: f32 = 0.3;

/// What processes the value in an effect device (FR-479 to FR-482).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Effect {
    Strobe,
    Flicker,
    Noise,
    Smooth,
    Limit,
    Curve,
}

/// The kind of a device and what makes it one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type")]
#[ts(export)]
pub enum DeviceKind {
    /// A shape over its cycle; `steps` above 1 turns it into that many
    /// levels (the "Steps" device is a saw with 4 steps).
    Animation {
        shape: Shape,
        #[serde(default)]
        steps: u8,
    },
    /// A path of pan and tilt (FR-550).
    Movement { figure: MoveShape },
    /// Processes the value that arrives from its left.
    Effect { effect: Effect },
    /// A formula of `t`, `beat`, `i`, `n` and `value` that gives the value
    /// of each fixture (FR-490, ADR-0062).
    Expression {
        /// The text the operator typed; it may be refused (FR-551).
        formula: String,
        /// The last text that was valid; it runs while `formula` is refused
        /// (FR-495).
        #[serde(default)]
        last_valid: String,
    },
}

/// The formula of a new expression device (the prototype's "Rainbow wave").
pub const STARTING_FORMULA: &str = "0.5 + 0.5*sin(beat/4*TAU + i/n*TAU)";

/// The time of one cycle: in beats of the show tempo or in seconds (FR-472).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Speed {
    Beats(f32),
    Seconds(f32),
}

impl Speed {
    fn value(self) -> f32 {
        match self {
            Speed::Beats(v) | Speed::Seconds(v) => v,
        }
    }

    fn with(self, value: f32) -> Speed {
        match self {
            Speed::Beats(_) => Speed::Beats(value),
            Speed::Seconds(_) => Speed::Seconds(value),
        }
    }

    fn range(self) -> (f32, f32) {
        match self {
            Speed::Beats(_) => (0.125, 64.0),
            Speed::Seconds(_) => (0.05, 600.0),
        }
    }
}

/// What a device acts on (FR-474, FR-550).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type")]
#[ts(export)]
pub enum ChainTarget {
    /// A group channel of the column's group, by name.
    GroupChannel { channel: String },
    /// One channel of one fixture.
    Channel {
        fixture: FixtureId,
        attribute: Attribute,
    },
    /// The pan and tilt of one fixture (movements only).
    Fixture { fixture: FixtureId },
    /// The pan and tilt of the column's group (movements only).
    Group,
}

/// A parameter of a device that modulation and macros can set (FR-483,
/// FR-485).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Param {
    Speed,
    Depth,
    Spread,
    Amount,
    Rate,
    OnTime,
    Glide,
    Limit,
    Strength,
}

/// An animation device moving a parameter of another device (FR-483).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Modulation {
    /// The id of the modulated device.
    pub target: u32,
    pub param: Param,
    /// From -100 to +100 %.
    pub amount: f32,
}

/// A parameter a macro sets, within `low` and `high` (FR-485).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MacroMapping {
    pub device: u32,
    pub param: Param,
    pub low: f32,
    pub high: f32,
}

/// A macro of a column: one value from 0 to 100 that sets its parameters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Macro {
    pub name: String,
    pub value: f32,
    #[serde(default)]
    pub mappings: Vec<MacroMapping>,
}

/// A device of a chain (ADR-0061). Parameters that a kind does not use keep
/// their value, so that pasting between kinds loses nothing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Device {
    /// Unique within its column; given by the engine.
    #[serde(default)]
    pub id: u32,
    pub name: String,
    pub on: bool,
    pub kind: DeviceKind,
    #[serde(default)]
    pub acts_on: Vec<ChainTarget>,
    /// Relative adds, absolute replaces (FR-478).
    pub layer: Layer,
    pub speed: Speed,
    /// Depth of an animation or size of a movement, in percent.
    pub depth: f32,
    /// Spread over the fixtures in percent of a cycle.
    pub spread: f32,
    pub order: Spread,
    /// Amount of flicker and noise, in percent.
    pub amount: f32,
    /// Flashes per beat of a strobe, changes per beat of noise.
    pub rate: f32,
    /// On time of a strobe flash, in percent.
    pub on_time: f32,
    pub glide_ms: u32,
    /// Highest value of a limit, in percent.
    pub limit: f32,
    pub curve: ResponseCurve,
    /// Strength of a curve, in percent.
    pub strength: f32,
    pub fade_in_ms: u32,
    pub fade_out_ms: u32,
    #[serde(default)]
    pub modulations: Vec<Modulation>,
}

impl Device {
    /// A device with the starting settings of FR-463 and no target.
    pub fn new(name: &str, kind: DeviceKind) -> Device {
        Device {
            id: 0,
            name: name.to_string(),
            on: true,
            kind,
            acts_on: Vec::new(),
            layer: Layer::Relative,
            speed: Speed::Beats(2.0),
            depth: 50.0,
            spread: 0.0,
            order: Spread::Forward,
            amount: 50.0,
            rate: 4.0,
            on_time: 50.0,
            glide_ms: 500,
            limit: 100.0,
            curve: ResponseCurve::SCurve,
            strength: 100.0,
            fade_in_ms: 0,
            fade_out_ms: 0,
            modulations: Vec::new(),
        }
    }

    fn is_effect(&self) -> bool {
        matches!(self.kind, DeviceKind::Effect { .. })
    }

    fn is_movement(&self) -> bool {
        matches!(self.kind, DeviceKind::Movement { .. })
    }

    /// The parameters of this kind of device (FR-473).
    pub fn params(&self) -> &'static [Param] {
        match self.kind {
            DeviceKind::Animation { .. } | DeviceKind::Movement { .. } => {
                &[Param::Speed, Param::Depth, Param::Spread]
            }
            DeviceKind::Expression { .. } => &[],
            DeviceKind::Effect { effect } => match effect {
                Effect::Strobe => &[Param::Rate, Param::OnTime],
                Effect::Flicker => &[Param::Amount],
                Effect::Noise => &[Param::Amount, Param::Rate],
                Effect::Smooth => &[Param::Glide],
                Effect::Limit => &[Param::Limit],
                Effect::Curve => &[Param::Strength],
            },
        }
    }

    /// The value of `param`; the glide time in seconds.
    pub fn get(&self, param: Param) -> f32 {
        match param {
            Param::Speed => self.speed.value(),
            Param::Depth => self.depth,
            Param::Spread => self.spread,
            Param::Amount => self.amount,
            Param::Rate => self.rate,
            Param::OnTime => self.on_time,
            Param::Glide => self.glide_ms as f32 / 1000.0,
            Param::Limit => self.limit,
            Param::Strength => self.strength,
        }
    }

    fn set(&mut self, param: Param, value: f32) {
        match param {
            Param::Speed => self.speed = self.speed.with(value),
            Param::Depth => self.depth = value,
            Param::Spread => self.spread = value,
            Param::Amount => self.amount = value,
            Param::Rate => self.rate = value,
            Param::OnTime => self.on_time = value,
            Param::Glide => self.glide_ms = (value * 1000.0).round().max(0.0) as u32,
            Param::Limit => self.limit = value,
            Param::Strength => self.strength = value,
        }
    }

    /// The lowest and highest value of `param` on this device.
    pub fn range(&self, param: Param) -> (f32, f32) {
        match param {
            Param::Speed => self.speed.range(),
            Param::Rate => match self.kind {
                DeviceKind::Effect {
                    effect: Effect::Strobe,
                } => (1.0, 8.0),
                _ => (1.0, 16.0),
            },
            Param::Glide => (0.0, 10.0),
            _ => (0.0, 100.0),
        }
    }
}

/// The devices and macros of one column.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Chain {
    pub devices: Vec<Device>,
    #[serde(default)]
    pub macros: Vec<Macro>,
}

/// A chain saved under a name: a preset of the device browser (FR-546).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SavedChain {
    pub name: String,
    pub chain: Chain,
}

/// Where a device stands in its cycle, so that devices draw the live
/// preview without a message per frame (FR-469).
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct DevicePhase {
    pub column: String,
    pub id: u32,
    /// Cycles since the device started, at `at_ms` of the session state.
    pub phase: f64,
    /// Cycles per second.
    pub rate: f64,
}

/// What runs of a device: its cycle and its switch on or off.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct DeviceRun {
    phase: f64,
    anchor: Instant,
    rate: f64,
    /// Share of the effect reached by switching on or off (FR-464).
    level: Ramp,
    on: bool,
}

impl DeviceRun {
    fn phase_at(&self, now: Instant) -> f64 {
        let seconds = if now >= self.anchor {
            (now - self.anchor).as_secs_f64()
        } else {
            -(self.anchor - now).as_secs_f64()
        };
        self.phase + seconds * self.rate
    }

    fn set_rate(&mut self, rate: f64, now: Instant) {
        self.phase = self.phase_at(now);
        self.anchor = now;
        self.rate = rate;
    }
}

/// A glide of the smooth effect on one channel (FR-481).
#[derive(Clone, Copy, Debug)]
pub(super) struct Glide {
    from: f32,
    to: f32,
    start: Instant,
}

impl Glide {
    fn at(&self, now: Instant, time: Duration) -> f32 {
        if now <= self.start {
            return self.from;
        }
        let elapsed = now - self.start;
        if time.is_zero() || elapsed >= time {
            return self.to;
        }
        self.from + (self.to - self.from) * (elapsed.as_secs_f32() / time.as_secs_f32())
    }
}

/// The smooth state of one channel: column, device, fixture, attribute.
pub(super) type GlideKey = (String, u32, FixtureId, Attribute);

/// A device as one frame computes it.
pub(super) struct DevicePlan<'a> {
    device: Cow<'a, Device>,
    /// The formula that runs, compiled once per text (FR-495).
    program: Option<Arc<Formula>>,
    /// Seconds since the launch of the clip (FR-491).
    since: f64,
    /// Switch on or off, times the clip for animations and movements.
    weight: f32,
    phase: f64,
    /// The position of each fixture in the spread, sorted by fixture.
    position: Vec<(FixtureId, usize)>,
    /// The lag of each position at a spread of one cycle per fixture.
    steps: Vec<f32>,
    count: usize,
    seed: u64,
    /// The modulations that reach this device: source index, parameter,
    /// amount.
    incoming: Vec<(usize, Param, f32)>,
    /// The fixture channels it reaches, with the route of a group channel,
    /// sorted by fixture.
    targets: Vec<Target>,
}

/// A fixture channel a device reaches, with the route of a group channel.
type Target = (FixtureId, Attribute, Option<ChannelRoute>);

impl DevicePlan<'_> {
    /// The channels of `fixture` the device reaches.
    fn targets_of(&self, fixture: FixtureId) -> &[Target] {
        let from = self.targets.partition_point(|t| t.0 < fixture);
        let to = from + self.targets[from..].partition_point(|t| t.0 == fixture);
        &self.targets[from..to]
    }

    /// The position of `fixture` in the spread.
    fn position_of(&self, fixture: FixtureId) -> Option<usize> {
        self.position
            .binary_search_by_key(&fixture, |p| p.0)
            .ok()
            .map(|at| self.position[at].1)
    }
}

/// A column chain as one frame computes it.
pub(super) struct ColumnPlan<'a> {
    column: &'a str,
    beat: f64,
    devices: Vec<DevicePlan<'a>>,
}

/// @req NFR-053: caching keeps a frame with full chains within its period.
/// The parameter values and shape values one fixture (or the device as a
/// whole) needs in one frame, each computed once.
pub(super) struct Memo {
    params: Vec<[f32; 9]>,
    waves: Vec<f32>,
    phases: Vec<f64>,
}

impl Memo {
    pub(super) fn new(devices: usize) -> Self {
        Memo {
            params: vec![[f32::NAN; 9]; devices],
            waves: vec![f32::NAN; devices],
            phases: vec![f64::NAN; devices],
        }
    }

    /// Forgets every value, for `devices` devices.
    fn reset(&mut self, devices: usize) {
        self.params.clear();
        self.params.resize(devices, [f32::NAN; 9]);
        self.waves.clear();
        self.waves.resize(devices, f32::NAN);
        self.phases.clear();
        self.phases.resize(devices, f64::NAN);
    }
}

fn param_index(param: Param) -> usize {
    match param {
        Param::Speed => 0,
        Param::Depth => 1,
        Param::Spread => 2,
        Param::Amount => 3,
        Param::Rate => 4,
        Param::OnTime => 5,
        Param::Glide => 6,
        Param::Limit => 7,
        Param::Strength => 8,
    }
}

impl ColumnPlan<'_> {
    /// The cycle point of device `i` for `fixture`, after its spread.
    fn phase_of(&self, memo: &mut Memo, i: usize, fixture: Option<FixtureId>) -> f64 {
        if !memo.phases[i].is_nan() {
            return memo.phases[i];
        }
        let plan = &self.devices[i];
        let lag = match fixture.and_then(|f| plan.position_of(f)) {
            Some(p) => {
                let spread = self.param(memo, i, Param::Spread, fixture) / 100.0;
                plan.steps[p] * spread / plan.count.max(1) as f32
            }
            None => 0.0,
        };
        let phase = plan.phase - f64::from(lag);
        memo.phases[i] = phase;
        phase
    }

    /// The shape value (0 to 1) of animation device `i` for `fixture`.
    fn wave(&self, memo: &mut Memo, i: usize, fixture: Option<FixtureId>) -> f32 {
        if !memo.waves[i].is_nan() {
            return memo.waves[i];
        }
        let plan = &self.devices[i];
        let value = match plan.device.kind {
            DeviceKind::Animation { shape, steps } => {
                let phase = self.phase_of(memo, i, fixture);
                wave_value(shape, steps, phase, plan.seed)
            }
            _ => 0.5,
        };
        memo.waves[i] = value;
        value
    }

    /// The value of `param` of device `i` for `fixture`: its setting plus
    /// its modulations, within its range (FR-483). Speed is modulated once
    /// per device and swings by a factor of up to 2 either way, so that a
    /// device keeps one phase. Loops are refused, so the recursion ends.
    fn param(&self, memo: &mut Memo, i: usize, param: Param, fixture: Option<FixtureId>) -> f32 {
        let slot = param_index(param);
        if !memo.params[i][slot].is_nan() {
            return memo.params[i][slot];
        }
        let plan = &self.devices[i];
        let device = &*plan.device;
        let base = device.get(param);
        let mut swing = 0.0;
        for &(source, p, amount) in &plan.incoming {
            if p != param {
                continue;
            }
            let from = &self.devices[source];
            if from.weight <= 0.0 {
                continue;
            }
            let depth = self.param(memo, source, Param::Depth, fixture);
            let centred = (self.wave(memo, source, fixture) - 0.5) * 2.0;
            swing += centred * depth / 100.0 * amount / 100.0 * from.weight;
        }
        let (low, high) = device.range(param);
        let value = if swing == 0.0 {
            base
        } else if param == Param::Speed {
            (base * 2f32.powf(swing)).clamp(low, high)
        } else {
            (base + swing * (high - low)).clamp(low, high)
        };
        memo.params[i][slot] = value;
        value
    }
}

/// A random number from 0 to 1 that depends only on its inputs.
fn hash01(seed: u64, a: i64, b: u64) -> f32 {
    let mut x = seed
        ^ (a as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ b.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    x ^= x >> 33;
    x = x.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    x ^= x >> 33;
    x = x.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    x ^= x >> 33;
    (x >> 40) as f32 / (1u64 << 24) as f32
}

/// The value (0 to 1) of an animation device at `phase` cycles: random takes
/// a new value each cycle (Q-258), steps above 1 quantise the shape.
// @req FR-462, FR-473
fn wave_value(shape: Shape, steps: u8, phase: f64, seed: u64) -> f32 {
    let value = match shape {
        Shape::Random => hash01(seed, phase.floor() as i64, 0),
        other => anim::shape_value(other, phase.rem_euclid(1.0) as f32),
    };
    if steps >= 2 {
        let n = f32::from(steps);
        (value * n).floor().min(n - 1.0) / (n - 1.0)
    } else {
        value
    }
}

/// A seed for the random values of a device that stays while it exists.
fn seed_of(column: &str, id: u32) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in column.bytes().chain(id.to_le_bytes()) {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// The device names along a modulation path from `source` back to itself
/// through `target`, if the new mapping `source → target` closes a loop.
// @req FR-549
fn loop_path(chain: &Chain, source: u32, target: u32) -> Option<Vec<u32>> {
    if source == target {
        return Some(vec![source, source]);
    }
    // Depth-first from target along existing modulations to source.
    let mut stack = vec![(target, vec![source, target])];
    let mut seen = vec![target];
    while let Some((at, path)) = stack.pop() {
        let Some(device) = chain.devices.iter().find(|d| d.id == at) else {
            continue;
        };
        for m in &device.modulations {
            if m.target == source {
                let mut found = path.clone();
                found.push(source);
                return Some(found);
            }
            if !seen.contains(&m.target) {
                seen.push(m.target);
                let mut next = path.clone();
                next.push(m.target);
                stack.push((m.target, next));
            }
        }
    }
    None
}

fn name_of(chain: &Chain, id: u32) -> &str {
    chain
        .devices
        .iter()
        .find(|d| d.id == id)
        .map_or("?", |d| d.name.as_str())
}

/// The chain of a column without devices.
static NO_CHAIN: Chain = Chain {
    devices: Vec::new(),
    macros: Vec::new(),
};

/// The formula to keep as the last valid one: `formula` if it compiles,
/// else `old` (the last valid formula the device had) or `sent`; the
/// refusal is the second result, if any (FR-495, FR-551). An error if no
/// valid formula remains.
// @req FR-495, FR-551
pub(super) fn settle_formula(
    formula: &str,
    sent: &str,
    old: Option<&str>,
) -> Result<(String, Option<expression::ExprError>), EngineError> {
    let refused = match expression::compile(formula) {
        Ok(_) => return Ok((formula.to_string(), None)),
        Err(error) => error,
    };
    let candidate = old.unwrap_or(sent);
    if expression::compile(candidate).is_ok() {
        Ok((candidate.to_string(), Some(refused)))
    } else {
        Err(EngineError(format!("the formula is refused: {refused}")))
    }
}

/// Checks the settings of `device` (FR-473, FR-550).
// @req FR-473, FR-550
fn check_device(device: &Device) -> Result<(), EngineError> {
    if device.name.trim().is_empty() {
        return Err(EngineError("a device needs a name".into()));
    }
    for &param in device.params() {
        let value = device.get(param);
        let (low, high) = device.range(param);
        if !value.is_finite() || value < low || value > high {
            return Err(EngineError(format!(
                "{:?} of '{}' must be between {low} and {high}",
                param, device.name
            )));
        }
    }
    let percent = |v: f32| v.is_finite() && (0.0..=100.0).contains(&v);
    if !percent(device.depth) || !percent(device.spread) {
        return Err(EngineError(
            "depth and spread must be between 0 and 100 %".into(),
        ));
    }
    if device.fade_in_ms > 600_000 || device.fade_out_ms > 600_000 {
        return Err(EngineError("fade times are at most 10 minutes".into()));
    }
    for target in &device.acts_on {
        let pair = matches!(target, ChainTarget::Group | ChainTarget::Fixture { .. });
        if device.is_movement() && !pair {
            return Err(EngineError(
                "a movement acts on the pan and tilt of fixtures and groups, not on single channels"
                    .into(),
            ));
        }
        if !device.is_movement() && pair {
            return Err(EngineError(format!(
                "'{}' acts on channels, not on fixtures",
                device.name
            )));
        }
    }
    Ok(())
}

/// Checks a whole chain: devices, references, limits and loops (FR-549,
/// FR-554).
// @req FR-549, FR-554
fn check_chain(chain: &Chain) -> Result<(), EngineError> {
    if chain.devices.len() > MAX_DEVICES {
        return Err(EngineError(format!(
            "a column holds at most {MAX_DEVICES} devices"
        )));
    }
    if chain.macros.len() > MAX_MACROS {
        return Err(EngineError(format!(
            "a column holds at most {MAX_MACROS} macros"
        )));
    }
    for (i, device) in chain.devices.iter().enumerate() {
        check_device(device)?;
        if chain.devices[..i].iter().any(|d| d.id == device.id) {
            return Err(EngineError(format!(
                "two devices have the id {}",
                device.id
            )));
        }
        if device.modulations.len() > MAX_MAPPINGS {
            return Err(EngineError(format!(
                "a device has at most {MAX_MAPPINGS} mappings"
            )));
        }
        for m in &device.modulations {
            if !matches!(device.kind, DeviceKind::Animation { .. }) {
                return Err(EngineError(format!(
                    "only an animation modulates; '{}' is not one",
                    device.name
                )));
            }
            let Some(target) = chain.devices.iter().find(|d| d.id == m.target) else {
                return Err(EngineError(format!("there is no device {}", m.target)));
            };
            if !target.params().contains(&m.param) {
                return Err(EngineError(format!(
                    "'{}' has no parameter {:?}",
                    target.name, m.param
                )));
            }
            if !m.amount.is_finite() || !(-100.0..=100.0).contains(&m.amount) {
                return Err(EngineError(
                    "a modulation amount is from -100 to +100 %".into(),
                ));
            }
        }
    }
    // A loop exists if any device reaches itself.
    for device in &chain.devices {
        for m in &device.modulations {
            let mut rest = chain.clone();
            if let Some(d) = rest.devices.iter_mut().find(|d| d.id == device.id) {
                d.modulations.retain(|x| x != m);
            }
            if let Some(path) = loop_path(&rest, device.id, m.target) {
                return Err(loop_error(chain, &path));
            }
        }
    }
    for (i, m) in chain.macros.iter().enumerate() {
        if m.name.trim().is_empty() || chain.macros[..i].iter().any(|o| o.name == m.name) {
            return Err(EngineError(format!(
                "macro names must be unique: '{}'",
                m.name
            )));
        }
        if !m.value.is_finite() || !(0.0..=100.0).contains(&m.value) {
            return Err(EngineError("a macro is from 0 to 100".into()));
        }
        for mapping in &m.mappings {
            let Some(device) = chain.devices.iter().find(|d| d.id == mapping.device) else {
                return Err(EngineError(format!(
                    "there is no device {}",
                    mapping.device
                )));
            };
            if !device.params().contains(&mapping.param) {
                return Err(EngineError(format!(
                    "'{}' has no parameter {:?}",
                    device.name, mapping.param
                )));
            }
            let (low, high) = device.range(mapping.param);
            let inside = |v: f32| v.is_finite() && v >= low && v <= high;
            if !inside(mapping.low) || !inside(mapping.high) {
                return Err(EngineError(format!(
                    "a mapping of {:?} lies between {low} and {high}",
                    mapping.param
                )));
            }
        }
    }
    Ok(())
}

fn loop_error(chain: &Chain, path: &[u32]) -> EngineError {
    let names: Vec<&str> = path.iter().map(|&id| name_of(chain, id)).collect();
    EngineError(format!(
        "this mapping would make a loop: {}",
        names.join(" → ")
    ))
}

impl Engine {
    /// The chain of `column`, if it has one.
    pub fn chain(&self, column: &str) -> Option<&Chain> {
        self.session.chains.get(column)
    }

    /// The saved chains of the device browser (FR-546).
    pub fn presets(&self) -> &[SavedChain] {
        &self.session.presets
    }

    fn column_exists(&self, column: &str) -> Result<(), EngineError> {
        if self.session_columns().iter().any(|(c, _)| c == column) {
            Ok(())
        } else {
            Err(EngineError(format!("there is no column '{column}'")))
        }
    }

    /// Changes the chain of `column` as `change` says, all of it or nothing;
    /// the runs of devices that remain keep their phase.
    fn change_chain<T>(
        &mut self,
        column: &str,
        now: Instant,
        change: impl FnOnce(&mut Chain, &Engine) -> Result<T, EngineError>,
    ) -> Result<T, EngineError> {
        self.column_exists(column)?;
        let mut chain = self.session.chains.get(column).cloned().unwrap_or_default();
        let result = change(&mut chain, self)?;
        let before = self.session.chains.get(column).cloned().unwrap_or_default();
        for device in &mut chain.devices {
            let old = before.devices.iter().find(|d| d.id == device.id);
            if let DeviceKind::Expression {
                formula,
                last_valid,
            } = &mut device.kind
            {
                let old_valid = old.and_then(|d| match &d.kind {
                    DeviceKind::Expression { last_valid, .. } => Some(last_valid.as_str()),
                    _ => None,
                });
                let (valid, _) = settle_formula(formula, last_valid, old_valid)?;
                *last_valid = valid;
            }
        }
        check_chain(&chain)?;
        self.session.chains.insert(column.to_string(), chain);
        self.follow_switches(column, &before, now);
        self.sync_chains(now);
        Ok(result)
    }

    /// Fades devices switched on or off since `before` (FR-464) and forgets
    /// the runs of removed devices.
    fn follow_switches(&mut self, column: &str, before: &Chain, now: Instant) {
        let Some(chain) = self.session.chains.get(column) else {
            return;
        };
        let ids: Vec<u32> = chain.devices.iter().map(|d| d.id).collect();
        for device in &chain.devices {
            let was = before.devices.iter().find(|d| d.id == device.id);
            if let Some(run) = self.chain_runs.get_mut(&(column.to_string(), device.id))
                && was.is_some()
                && run.on != device.on
            {
                let fade = if device.on {
                    device.fade_in_ms
                } else {
                    device.fade_out_ms
                };
                run.level = run.level.towards(
                    if device.on { 1.0 } else { 0.0 },
                    now,
                    Duration::from_millis(u64::from(fade)),
                );
                run.on = device.on;
            }
        }
        self.chain_runs
            .retain(|(c, id), _| c != column || ids.contains(id));
    }

    /// The group channels of `column` cover these fixture channels; they are
    /// not stored as separate targets (FR-475).
    // @req FR-475
    fn normalise_targets(&self, column: &str, device: &mut Device) {
        let Some(group) = self.groups.iter().find(|g| g.name == column) else {
            return;
        };
        let channels = self.channels_of(group);
        let covered: Vec<(FixtureId, Attribute)> = device
            .acts_on
            .iter()
            .filter_map(|t| match t {
                ChainTarget::GroupChannel { channel } => {
                    channels.iter().find(|c| &c.name == channel)
                }
                _ => None,
            })
            .flat_map(|c| {
                c.routes
                    .iter()
                    .filter_map(|r| r.attribute.map(|a| (r.fixture, a)))
            })
            .collect();
        let mut kept: Vec<ChainTarget> = Vec::new();
        for target in device.acts_on.drain(..) {
            let skip = match &target {
                ChainTarget::Channel { fixture, attribute } => {
                    covered.contains(&(*fixture, *attribute))
                }
                ChainTarget::Fixture { fixture } => {
                    kept.contains(&ChainTarget::Group) && group.fixtures.contains(fixture)
                }
                _ => false,
            };
            if !skip && !kept.contains(&target) {
                kept.push(target);
            }
        }
        device.acts_on = kept;
    }

    /// Adds `device` to the chain of `column`, at the end or at place `at`;
    /// returns its id (FR-462, FR-548, FR-554).
    // @req FR-460, FR-462, FR-548, FR-554
    pub fn add_device(
        &mut self,
        column: &str,
        mut device: Device,
        at: Option<usize>,
        now: Instant,
    ) -> Result<u32, EngineError> {
        self.normalise_targets(column, &mut device);
        self.change_chain(column, now, |chain, _| {
            if chain.devices.len() >= MAX_DEVICES {
                return Err(EngineError(format!(
                    "a column holds at most {MAX_DEVICES} devices"
                )));
            }
            let id = chain.devices.iter().map(|d| d.id).max().unwrap_or(0) + 1;
            device.id = id;
            device.modulations.clear();
            let at = at.unwrap_or(chain.devices.len()).min(chain.devices.len());
            chain.devices.insert(at, device);
            Ok(id)
        })
    }

    /// Gives the device of the same id the settings of `device`, keeping its
    /// phase; a macro with only this parameter follows it (FR-464, FR-486).
    // @req FR-464, FR-473, FR-486
    pub fn update_device(
        &mut self,
        column: &str,
        mut device: Device,
        now: Instant,
    ) -> Result<(), EngineError> {
        self.normalise_targets(column, &mut device);
        self.change_chain(column, now, |chain, _| {
            let index = chain
                .devices
                .iter()
                .position(|d| d.id == device.id)
                .ok_or_else(|| EngineError(format!("there is no device {}", device.id)))?;
            let old = chain.devices[index].clone();
            for m in &mut chain.macros {
                if let [mapping] = m.mappings.as_slice()
                    && mapping.device == device.id
                    && old.get(mapping.param) != device.get(mapping.param)
                    && mapping.high != mapping.low
                {
                    let share =
                        (device.get(mapping.param) - mapping.low) / (mapping.high - mapping.low);
                    m.value = (share * 100.0).clamp(0.0, 100.0);
                }
            }
            chain.devices[index] = device;
            Ok(())
        })
    }

    /// Moves the device `id` to place `to` (FR-465).
    // @req FR-465
    pub fn move_device(
        &mut self,
        column: &str,
        id: u32,
        to: usize,
        now: Instant,
    ) -> Result<(), EngineError> {
        self.change_chain(column, now, |chain, _| {
            let from = chain
                .devices
                .iter()
                .position(|d| d.id == id)
                .ok_or_else(|| EngineError(format!("there is no device {id}")))?;
            if to >= chain.devices.len() {
                return Err(EngineError(format!("there is no place {}", to + 1)));
            }
            let device = chain.devices.remove(from);
            chain.devices.insert(to, device);
            Ok(())
        })
    }

    /// Removes the device `id` with every modulation from or to it and every
    /// macro mapping to its parameters (FR-466).
    // @req FR-466
    pub fn remove_device(
        &mut self,
        column: &str,
        id: u32,
        now: Instant,
    ) -> Result<(), EngineError> {
        self.change_chain(column, now, |chain, _| {
            let before = chain.devices.len();
            chain.devices.retain(|d| d.id != id);
            if chain.devices.len() == before {
                return Err(EngineError(format!("there is no device {id}")));
            }
            for device in &mut chain.devices {
                device.modulations.retain(|m| m.target != id);
            }
            for m in &mut chain.macros {
                m.mappings.retain(|mapping| mapping.device != id);
            }
            Ok(())
        })
    }

    /// Replaces the chain of `column`, for undo and paste (FR-547, FR-548);
    /// devices with the same id keep their phase.
    // @req FR-547, FR-548
    pub fn set_chain(
        &mut self,
        column: &str,
        chain: Chain,
        now: Instant,
    ) -> Result<(), EngineError> {
        self.change_chain(column, now, |current, _| {
            *current = chain;
            Ok(())
        })
    }

    /// Maps the animation `source` to `param` of `target` with `amount`, or
    /// removes that mapping with `None` (FR-483, FR-549, FR-554).
    // @req FR-483, FR-549, FR-554
    pub fn set_modulation(
        &mut self,
        column: &str,
        source: u32,
        target: u32,
        param: Param,
        amount: Option<f32>,
    ) -> Result<(), EngineError> {
        let now = Instant::now();
        self.change_chain(column, now, |chain, _| {
            if !chain.devices.iter().any(|d| d.id == target) {
                return Err(EngineError(format!("there is no device {target}")));
            }
            if amount.is_some()
                && let Some(path) = loop_path(chain, source, target)
            {
                return Err(loop_error(chain, &path));
            }
            let device = chain
                .devices
                .iter_mut()
                .find(|d| d.id == source)
                .ok_or_else(|| EngineError(format!("there is no device {source}")))?;
            let existing = device
                .modulations
                .iter()
                .position(|m| m.target == target && m.param == param);
            match (amount, existing) {
                (Some(amount), Some(i)) => device.modulations[i].amount = amount,
                (Some(amount), None) => {
                    if device.modulations.len() >= MAX_MAPPINGS {
                        return Err(EngineError(format!(
                            "a device has at most {MAX_MAPPINGS} mappings"
                        )));
                    }
                    device.modulations.push(Modulation {
                        target,
                        param,
                        amount,
                    });
                }
                (None, Some(i)) => {
                    device.modulations.remove(i);
                }
                (None, None) => {}
            }
            Ok(())
        })
    }

    /// Adds a macro to `column`; returns its name (FR-485, FR-554).
    // @req FR-485, FR-554
    pub fn add_macro(&mut self, column: &str, name: &str) -> Result<String, EngineError> {
        let now = Instant::now();
        self.change_chain(column, now, |chain, _| {
            if chain.macros.len() >= MAX_MACROS {
                return Err(EngineError(format!(
                    "a column holds at most {MAX_MACROS} macros"
                )));
            }
            let name = name.trim();
            if name.is_empty() || chain.macros.iter().any(|m| m.name == name) {
                return Err(EngineError(format!(
                    "a macro named '{name}' already exists"
                )));
            }
            chain.macros.push(Macro {
                name: name.to_string(),
                value: 0.0,
                mappings: Vec::new(),
            });
            Ok(name.to_string())
        })
    }

    /// Removes the macro `name` of `column`.
    pub fn remove_macro(&mut self, column: &str, name: &str) -> Result<(), EngineError> {
        let now = Instant::now();
        self.change_chain(column, now, |chain, _| {
            let before = chain.macros.len();
            chain.macros.retain(|m| m.name != name);
            if chain.macros.len() == before {
                return Err(EngineError(format!("there is no macro '{name}'")));
            }
            Ok(())
        })
    }

    /// Maps the macro `name` to a parameter, or removes that mapping (FR-485).
    // @req FR-485
    pub fn map_macro(
        &mut self,
        column: &str,
        name: &str,
        mapping: MacroMapping,
        remove: bool,
    ) -> Result<(), EngineError> {
        let now = Instant::now();
        self.change_chain(column, now, |chain, _| {
            let m = chain
                .macros
                .iter_mut()
                .find(|m| m.name == name)
                .ok_or_else(|| EngineError(format!("there is no macro '{name}'")))?;
            m.mappings
                .retain(|x| x.device != mapping.device || x.param != mapping.param);
            if !remove {
                m.mappings.push(mapping);
            }
            Ok(())
        })
    }

    /// Moves the macro `name` to `value` and sets every parameter it maps
    /// within its lowest and highest value (FR-485, FR-458).
    // @req FR-485, FR-458
    pub fn set_macro(
        &mut self,
        column: &str,
        name: &str,
        value: f32,
        now: Instant,
    ) -> Result<(), EngineError> {
        if !value.is_finite() || !(0.0..=100.0).contains(&value) {
            return Err(EngineError("a macro is from 0 to 100".into()));
        }
        self.change_chain(column, now, |chain, _| {
            let m = chain
                .macros
                .iter_mut()
                .find(|m| m.name == name)
                .ok_or_else(|| EngineError(format!("there is no macro '{name}'")))?;
            m.value = value;
            let mappings = m.mappings.clone();
            for mapping in mappings {
                if let Some(device) = chain.devices.iter_mut().find(|d| d.id == mapping.device) {
                    let v = mapping.low + (mapping.high - mapping.low) * value / 100.0;
                    device.set(mapping.param, v);
                }
            }
            Ok(())
        })
    }

    /// Saves the chain of `column` as the preset `name`, replacing one of
    /// that name (FR-546).
    // @req FR-546
    pub fn save_preset(&mut self, column: &str, name: &str) -> Result<(), EngineError> {
        self.column_exists(column)?;
        let name = name.trim();
        if name.is_empty() {
            return Err(EngineError("a preset needs a name".into()));
        }
        let chain = self.session.chains.get(column).cloned().unwrap_or_default();
        let saved = SavedChain {
            name: name.to_string(),
            chain,
        };
        match self.session.presets.iter_mut().find(|p| p.name == name) {
            Some(existing) => *existing = saved,
            None => self.session.presets.push(saved),
        }
        Ok(())
    }

    /// Adds the devices and macros of the preset `name` at the end of the
    /// chain of `column`, with new ids (FR-546, FR-462).
    // @req FR-546, FR-462
    pub fn add_preset(
        &mut self,
        column: &str,
        name: &str,
        now: Instant,
    ) -> Result<(), EngineError> {
        let preset = self
            .session
            .presets
            .iter()
            .find(|p| p.name == name)
            .cloned()
            .ok_or_else(|| EngineError(format!("there is no preset '{name}'")))?;
        self.change_chain(column, now, |chain, _| {
            let mut next = chain.devices.iter().map(|d| d.id).max().unwrap_or(0);
            let mut ids = HashMap::new();
            for device in &preset.chain.devices {
                next += 1;
                ids.insert(device.id, next);
            }
            for device in &preset.chain.devices {
                let mut copy = device.clone();
                copy.id = ids[&device.id];
                for m in &mut copy.modulations {
                    m.target = ids.get(&m.target).copied().unwrap_or(0);
                }
                copy.modulations.retain(|m| m.target != 0);
                chain.devices.push(copy);
            }
            for m in &preset.chain.macros {
                let mut copy = m.clone();
                let mut k = 1;
                while chain.macros.iter().any(|o| o.name == copy.name) {
                    k += 1;
                    copy.name = format!("{} {k}", m.name);
                }
                for mapping in &mut copy.mappings {
                    mapping.device = ids.get(&mapping.device).copied().unwrap_or(0);
                }
                copy.mappings.retain(|mapping| mapping.device != 0);
                chain.macros.push(copy);
            }
            Ok(())
        })
    }

    /// The cycle point of the device `id` at `now`, counted in cycles.
    pub fn device_phase(&self, column: &str, id: u32, now: Instant) -> Option<f64> {
        self.chain_runs
            .get(&(column.to_string(), id))
            .map(|r| r.phase_at(now))
    }

    /// The phases of every device for the live preview (FR-469).
    // @req FR-469
    pub(super) fn device_phases(&self, now: Instant) -> Vec<DevicePhase> {
        let mut phases: Vec<DevicePhase> = self
            .chain_runs
            .iter()
            .map(|((column, id), run)| DevicePhase {
                column: column.clone(),
                id: *id,
                phase: run.phase_at(now),
                rate: run.rate,
            })
            .collect();
        phases.sort_by(|a, b| a.column.cmp(&b.column).then(a.id.cmp(&b.id)));
        phases
    }

    /// The beat at `now` for effects: the beat of the Session page, or one
    /// counted from the first chain while no beat was set (FR-479).
    fn chain_beat(&self, now: Instant) -> f64 {
        if self.beat_one().is_some() || self.session_counting() {
            return self.beat_at(now);
        }
        let from = self.chain_epoch.unwrap_or(now);
        let seconds = if now >= from {
            (now - from).as_secs_f64()
        } else {
            -(from - now).as_secs_f64()
        };
        seconds * f64::from(self.show_tempo()) / 60.0
    }

    /// Cycles per second of a device with `speed`.
    fn rate_of(&self, speed: Speed) -> f64 {
        let master = f64::from(self.speed_master()) / 100.0;
        match speed {
            Speed::Beats(beats) if beats > 0.0 => {
                f64::from(self.show_tempo()) / 60.0 / f64::from(beats) * master
            }
            Speed::Seconds(seconds) if seconds > 0.0 => master / f64::from(seconds),
            _ => 0.0,
        }
    }

    /// Starts runs for new devices and follows the speed of every device:
    /// tempo, speed master and modulation change the rate, never the phase
    /// (FR-472, FR-483).
    // @req FR-472, FR-483
    pub(super) fn sync_chains(&mut self, now: Instant) {
        if self.session.chains.values().all(|c| c.devices.is_empty()) {
            return;
        }
        if self.chain_epoch.is_none() {
            self.chain_epoch = Some(now);
        }
        let mut rates: Vec<(String, u32, f64, bool, u32)> = Vec::new();
        let modulated = self.session.chains.values().any(|c| {
            c.devices
                .iter()
                .any(|d| d.modulations.iter().any(|m| m.param == Param::Speed))
        });
        if !modulated {
            for (column, chain) in &self.session.chains {
                for device in &chain.devices {
                    rates.push((
                        column.clone(),
                        device.id,
                        self.rate_of(device.speed),
                        device.on,
                        device.fade_in_ms,
                    ));
                }
            }
        }
        let plans = if modulated {
            self.chain_plans(now, None)
        } else {
            Vec::new()
        };
        for plan in plans {
            let mut memo = Memo::new(plan.devices.len());
            for (i, device) in plan.devices.iter().enumerate() {
                let speed = device
                    .device
                    .speed
                    .with(plan.param(&mut memo, i, Param::Speed, None));
                rates.push((
                    plan.column.to_string(),
                    device.device.id,
                    self.rate_of(speed),
                    device.device.on,
                    device.device.fade_in_ms,
                ));
            }
        }
        for (column, id, rate, on, fade_in) in rates {
            let run = self
                .chain_runs
                .entry((column, id))
                .or_insert_with(|| DeviceRun {
                    phase: 0.0,
                    anchor: now,
                    rate,
                    level: if on {
                        Ramp {
                            from: 0.0,
                            to: 1.0,
                            start: now,
                            duration: Duration::from_millis(u64::from(fade_in)),
                        }
                    } else {
                        Ramp::fixed(0.0, now)
                    },
                    on,
                });
            if (run.rate - rate).abs() > 1e-9 {
                run.set_rate(rate, now);
            }
        }
    }

    /// The share (0 to 1) of an animation device that the clip of its
    /// column lets through: it fades in from the launch and out after the
    /// stop over the device's fade times (FR-524, FR-113).
    fn clip_share(&self, column: &str, device: &Device, now: Instant) -> f32 {
        let (start, ended) = self.column_times(column);
        if let Some(start) = start {
            if now < start {
                return 0.0;
            }
            let fade = Duration::from_millis(u64::from(device.fade_in_ms));
            return Ramp {
                from: 0.0,
                to: 1.0,
                start,
                duration: fade,
            }
            .at(now);
        }
        match ended {
            Some(end) if now >= end => Ramp {
                from: 1.0,
                to: 0.0,
                start: end,
                duration: Duration::from_millis(u64::from(device.fade_out_ms)),
            }
            .at(now),
            _ => 0.0,
        }
    }

    /// The fixtures a device spreads over: the group of its column for
    /// group targets or no target, then the fixtures it names.
    fn device_fixtures(group: &[FixtureId], device: &Device) -> Vec<FixtureId> {
        let whole = device.acts_on.is_empty()
            || device
                .acts_on
                .iter()
                .any(|t| matches!(t, ChainTarget::GroupChannel { .. } | ChainTarget::Group));
        let mut list: Vec<FixtureId> = if whole { group.to_vec() } else { Vec::new() };
        for target in &device.acts_on {
            if let ChainTarget::Channel { fixture, .. } | ChainTarget::Fixture { fixture } = target
                && !list.contains(fixture)
            {
                list.push(*fixture);
            }
        }
        list
    }

    /// The chains of every column as the frame at `now` computes them.
    pub(super) fn chain_plans<'a>(
        &'a self,
        now: Instant,
        routing: Option<&Routing<'_>>,
    ) -> Vec<ColumnPlan<'a>> {
        if self.session.chains.is_empty() && self.columns.values().all(|r| r.playing().is_none()) {
            return Vec::new();
        }
        let beat = self.chain_beat(now);
        let mut plans = Vec::new();
        for (column, _) in self.session_columns() {
            let (name, chain) = match self.session.chains.get_key_value(&column) {
                Some((name, chain)) => (name.as_str(), chain),
                None => match self.column_name(&column) {
                    Some(name) => (name, &NO_CHAIN),
                    None => continue,
                },
            };
            let group = self.groups.iter().find(|g| g.name == name);
            let group_fixtures = group.map_or(&[][..], |g| g.fixtures.as_slice());
            // The script of the clip that plays runs first, as the base
            // of the chain (FR-442).
            let script = routing.and_then(|_| self.script_device(name, group_fixtures));
            if chain.devices.is_empty() && script.is_none() {
                continue;
            }
            let first = usize::from(script.is_some());
            let since = self
                .column_times(name)
                .0
                .map_or(0.0, |start| super::session::seconds(start, now));
            let make = |device: Cow<'a, Device>| {
                let run = self.chain_runs.get(&(name.to_string(), device.id));
                let switched = run.map_or(if device.on { 1.0 } else { 0.0 }, |r| r.level.at(now));
                let clip = if device.is_effect() {
                    1.0
                } else {
                    self.clip_share(name, &device, now)
                };
                let fixtures = Self::device_fixtures(group_fixtures, &device);
                let seed = seed_of(name, device.id);
                let program = match &device.kind {
                    DeviceKind::Expression {
                        formula,
                        last_valid,
                    } => self.formula_for(formula, last_valid),
                    _ => None,
                };
                DevicePlan {
                    program,
                    since,
                    weight: (switched * clip).clamp(0.0, 1.0),
                    phase: run.map_or(0.0, |r| r.phase_at(now)),
                    position: {
                        let mut position: Vec<(FixtureId, usize)> =
                            fixtures.iter().enumerate().map(|(i, &f)| (f, i)).collect();
                        // The first place of a fixture counts.
                        position.sort_by_key(|p| p.0);
                        position.dedup_by_key(|p| p.0);
                        position
                    },
                    steps: anim::lags(device.order, fixtures.len(), 1.0, seed),
                    count: fixtures.len(),
                    seed,
                    incoming: Vec::new(),
                    targets: routing
                        .map_or_else(Vec::new, |r| Self::chain_targets(group, &device, r)),
                    device,
                }
            };
            let devices: Vec<DevicePlan<'a>> = script
                .into_iter()
                .map(|d| make(Cow::Owned(d)))
                .chain(chain.devices.iter().map(|d| make(Cow::Borrowed(d))))
                .collect();
            let mut plan = ColumnPlan {
                column: name,
                beat,
                devices,
            };
            for (source, device) in chain.devices.iter().enumerate() {
                for m in &device.modulations {
                    if let Some(target) = chain.devices.iter().position(|d| d.id == m.target) {
                        plan.devices[target + first].incoming.push((
                            source + first,
                            m.param,
                            m.amount,
                        ));
                    }
                }
            }
            plans.push(plan);
        }
        plans
    }

    /// The name of `column` as the engine holds it.
    fn column_name(&self, column: &str) -> Option<&str> {
        self.groups
            .iter()
            .map(|g| g.name.as_str())
            .chain(self.session.free_columns.iter().map(String::as_str))
            .find(|name| *name == column)
    }

    /// The expression device that stands for the script of the clip that
    /// plays in `column`, acting on the attribute of the script for the
    /// fixtures of the column (FR-442, Q-310).
    // @req FR-442
    fn script_device(&self, column: &str, fixtures: &[FixtureId]) -> Option<Device> {
        let playing = self.columns.get(column)?.playing()?;
        let scene = self.scenes.iter().find(|s| s.name == playing)?;
        let Some(super::Cell::Clip {
            script: Some(script),
            ..
        }) = scene.clips.get(column)
        else {
            return None;
        };
        let mut device = Device::new(
            "Script",
            DeviceKind::Expression {
                formula: script.formula.clone(),
                last_valid: script.last_valid.clone(),
            },
        );
        device.layer = script.layer;
        device.acts_on = fixtures
            .iter()
            .map(|&fixture| ChainTarget::Channel {
                fixture,
                attribute: script.attribute,
            })
            .collect();
        Some(device)
    }

    /// The formula that runs for a device: its text, or the last valid one
    /// while the text is refused (FR-495). Each text is compiled once; the
    /// result stays in a small cache, so a frame only looks it up.
    // @req FR-495
    pub(super) fn formula_for(&self, formula: &str, last_valid: &str) -> Option<Arc<Formula>> {
        let Ok(mut cache) = self.formulas.lock() else {
            return None;
        };
        if cache.len() > 512 {
            cache.clear();
        }
        for text in [formula, last_valid] {
            let found = match cache.get(text) {
                Some(found) => found.clone(),
                None => {
                    let found = expression::compile(text).ok().map(Arc::new);
                    cache.insert(text.to_string(), found.clone());
                    found
                }
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }

    /// The fixture channels `device` reaches, by fixture, with the route of
    /// a group channel of the column's `group`.
    fn chain_targets(
        group: Option<&super::Group>,
        device: &Device,
        routing: &Routing<'_>,
    ) -> Vec<Target> {
        let mut out: Vec<Target> = Vec::new();
        let mut add = |fixture: FixtureId, attribute: Attribute, route: Option<ChannelRoute>| {
            out.push((fixture, attribute, route));
        };
        for target in &device.acts_on {
            match target {
                ChainTarget::GroupChannel { channel } => {
                    let Some(group) = group else { continue };
                    let Some(state) = routing
                        .get(group.name.as_str())
                        .and_then(|cs| cs.iter().find(|c| &c.name == channel))
                    else {
                        continue;
                    };
                    for route in &state.routes {
                        if let Some(attribute) = route.attribute {
                            add(route.fixture, attribute, Some(*route));
                        }
                    }
                }
                ChainTarget::Channel { fixture, attribute } => add(*fixture, *attribute, None),
                ChainTarget::Group => {
                    for &fixture in group.map_or(&[][..], |g| g.fixtures.as_slice()) {
                        add(fixture, Attribute::Pan, None);
                        add(fixture, Attribute::Tilt, None);
                    }
                }
                ChainTarget::Fixture { fixture } => {
                    add(*fixture, Attribute::Pan, None);
                    add(*fixture, Attribute::Tilt, None);
                }
            }
        }
        // Stable: the first target of a fixture channel counts.
        out.sort_by_key(|t| t.0);
        let mut kept: Vec<Target> = Vec::with_capacity(out.len());
        for t in out {
            let first = kept.partition_point(|k| k.0 < t.0);
            if !kept[first..].iter().any(|k| k.1 == t.1) {
                kept.push(t);
            }
        }
        kept
    }

    /// Applies the chains of every column to the mixed channels of
    /// `fixture`, device by device in chain order (ADR-0061, FR-461,
    /// FR-477): animations add or replace, movements drive pan and tilt,
    /// effects process the value that arrives.
    // @req FR-461, FR-464, FR-476, FR-477, FR-478, FR-479, FR-480, FR-481, FR-482, FR-524, FR-550
    pub(super) fn apply_chains<'a>(
        &'a self,
        fixture: &Fixture,
        channels: &mut [ChannelMix<'a>],
        plans: &[ColumnPlan<'a>],
        now: Instant,
    ) {
        let mut memo = Memo::new(0);
        for plan in plans {
            let mut fresh = false;
            for (i, dp) in plan.devices.iter().enumerate() {
                let device = &*dp.device;
                if dp.weight <= 0.0 {
                    continue;
                }
                let targets = dp.targets_of(fixture.id);
                if targets.is_empty() {
                    continue;
                }
                if !fresh {
                    memo.reset(plan.devices.len());
                    fresh = true;
                }
                let weight = dp.weight;
                // The name outlives the frame only for a device of the chain;
                // the script of a clip is shown as "Script".
                let name: &'a str = match &dp.device {
                    Cow::Borrowed(d) => {
                        let d: &'a Device = d;
                        d.name.as_str()
                    }
                    Cow::Owned(_) => "Script",
                };
                let at = Some(fixture.id);
                match device.kind {
                    DeviceKind::Animation { .. } => {
                        let value = plan.wave(&mut memo, i, at);
                        let depth = plan.param(&mut memo, i, Param::Depth, at) / 100.0;
                        for &(_, attribute, route) in targets {
                            let Some(channel) =
                                channels.iter_mut().find(|c| c.attribute == attribute)
                            else {
                                continue;
                            };
                            if device.layer == Layer::Absolute {
                                let mut target = depth * 100.0 * value;
                                if let Some(route) = route {
                                    target = route.pass(target);
                                }
                                channel.chain(name, |level| {
                                    let from = level.unwrap_or(0.0);
                                    Some(from + weight * (target - from))
                                });
                            } else {
                                let intensity = attribute == Attribute::Intensity;
                                channel.chain(name, |level| {
                                    let base = level?;
                                    Some(if intensity {
                                        base * (1.0 - weight * depth * value)
                                    } else {
                                        (base + weight * depth * 100.0 * (value - 0.5))
                                            .clamp(0.0, 100.0)
                                    })
                                });
                            }
                        }
                    }
                    DeviceKind::Movement { figure } => {
                        let size = plan.param(&mut memo, i, Param::Depth, at) * weight;
                        let phase = plan.phase_of(&mut memo, i, at).rem_euclid(1.0);
                        let level = |a: Attribute| {
                            channels
                                .iter()
                                .find(|c| c.attribute == a)
                                .and_then(|c| c.level)
                                .map(|l| l.0)
                        };
                        let centre = if device.layer == Layer::Absolute {
                            (50.0, 50.0)
                        } else {
                            (
                                level(Attribute::Pan).unwrap_or(50.0),
                                level(Attribute::Tilt).unwrap_or(50.0),
                            )
                        };
                        let movement = Movement {
                            shape: figure,
                            size,
                            cycle: Duration::from_secs(1),
                        };
                        let (pan, tilt) =
                            movement::position(&movement, centre, Duration::from_secs_f64(phase));
                        for &(_, attribute, _) in targets {
                            let to = if attribute == Attribute::Pan {
                                pan
                            } else {
                                tilt
                            };
                            if let Some(channel) =
                                channels.iter_mut().find(|c| c.attribute == attribute)
                            {
                                channel.chain(name, |_| Some(to));
                            }
                        }
                    }
                    // @req FR-490, FR-491, FR-496, FR-498, FR-499
                    DeviceKind::Expression { .. } => {
                        // A formula that does not run leaves the value as
                        // it arrives (FR-499).
                        let Some(program) = dp.program.as_deref() else {
                            continue;
                        };
                        let place = dp.position_of(fixture.id).unwrap_or(0) as f64;
                        let count = dp.count.max(1) as f64;
                        let beat = dp.since * f64::from(self.show_tempo()) / 60.0;
                        let absolute = device.layer == Layer::Absolute;
                        for &(_, attribute, route) in targets {
                            let Some(channel) =
                                channels.iter_mut().find(|c| c.attribute == attribute)
                            else {
                                continue;
                            };
                            channel.chain(name, |level| {
                                let input = level.unwrap_or(0.0);
                                let vars = Vars {
                                    t: dp.since,
                                    beat,
                                    i: place,
                                    n: count,
                                    value: f64::from(input) / 100.0,
                                };
                                let Some(result) = program.level(&vars) else {
                                    return level;
                                };
                                if absolute {
                                    let mut target = result as f32 * 100.0;
                                    if let Some(route) = route {
                                        target = route.pass(target);
                                    }
                                    Some(input + weight * (target - input))
                                } else {
                                    let base = level?;
                                    Some(
                                        (base + weight * (result as f32 - 0.5) * 100.0)
                                            .clamp(0.0, 100.0),
                                    )
                                }
                            });
                        }
                    }
                    DeviceKind::Effect { effect } => {
                        for &(_, attribute, _) in targets {
                            let Some(channel) =
                                channels.iter_mut().find(|c| c.attribute == attribute)
                            else {
                                continue;
                            };
                            let memo = &mut memo;
                            let mut processed = |input: f32| -> f32 {
                                self.process(
                                    plan, memo, i, effect, fixture.id, attribute, input, now,
                                )
                            };
                            channel.chain(name, |level| {
                                let input = level?;
                                let out = processed(input);
                                Some(input + weight * (out - input))
                            });
                        }
                    }
                }
            }
        }
    }

    /// `input` after the effect of device `i` of `plan` (FR-479 to FR-482).
    #[allow(clippy::too_many_arguments)]
    fn process(
        &self,
        plan: &ColumnPlan<'_>,
        memo: &mut Memo,
        i: usize,
        effect: Effect,
        fixture: FixtureId,
        attribute: Attribute,
        input: f32,
        now: Instant,
    ) -> f32 {
        let dp = &plan.devices[i];
        let device = &*dp.device;
        let at = Some(fixture);
        let mut param = |p: Param| plan.param(memo, i, p, at);
        let beat = plan.beat;
        match effect {
            // @req FR-479
            Effect::Strobe => {
                let flashes = f64::from(param(Param::Rate).round().clamp(1.0, 8.0));
                let within = (beat * flashes).rem_euclid(1.0) as f32;
                if within < param(Param::OnTime) / 100.0 {
                    input
                } else {
                    0.0
                }
            }
            // @req FR-480
            Effect::Flicker => {
                let slot = (beat * FLICKER_SLOTS).floor() as i64;
                let id = u64::from(fixture.0);
                if hash01(dp.seed, slot, id) < FLICKER_CHANCE {
                    let dip =
                        hash01(dp.seed ^ 0x5bd1_e995, slot, id) * param(Param::Amount) / 100.0;
                    input * (1.0 - dip)
                } else {
                    input
                }
            }
            // @req FR-480
            Effect::Noise => {
                let position = beat * f64::from(param(Param::Rate));
                let slot = position.floor() as i64;
                let t = position.rem_euclid(1.0) as f32;
                let id = u64::from(fixture.0);
                let a = hash01(dp.seed, slot, id) * 2.0 - 1.0;
                let b = hash01(dp.seed, slot + 1, id) * 2.0 - 1.0;
                let smooth = t * t * (3.0 - 2.0 * t);
                let n = a + (b - a) * smooth;
                (input + n * param(Param::Amount)).clamp(0.0, 100.0)
            }
            // @req FR-481
            Effect::Smooth => {
                let time = Duration::from_secs_f32(param(Param::Glide).max(0.0));
                let key: GlideKey = (plan.column.to_string(), device.id, fixture, attribute);
                let Ok(mut glides) = self.glides.lock() else {
                    return input;
                };
                let glide = glides.entry(key).or_insert(Glide {
                    from: input,
                    to: input,
                    start: now,
                });
                if (input - glide.to).abs() > 0.05 && now >= glide.start {
                    let from = glide.at(now, time);
                    *glide = Glide {
                        from,
                        to: input,
                        start: now,
                    };
                }
                glide.at(now, time)
            }
            // @req FR-482
            Effect::Limit => input.min(param(Param::Limit)),
            // @req FR-482
            Effect::Curve => Processing {
                limit: 100.0,
                curve: device.curve,
                strength: param(Param::Strength),
                smooth_ms: 0,
            }
            .shape(input),
        }
    }

    /// Re-anchors every device at `now`, after the tempo or the speed
    /// master changed (FR-472).
    pub(super) fn retime_chains(&mut self, now: Instant) {
        self.sync_chains(now);
    }

    /// Moves the chain of a renamed column.
    pub(super) fn rename_chain(&mut self, from: &str, to: &str) {
        if let Some(chain) = self.session.chains.remove(from) {
            self.session.chains.insert(to.to_string(), chain);
        }
        let runs: Vec<((String, u32), DeviceRun)> = self
            .chain_runs
            .iter()
            .filter(|((c, _), _)| c == from)
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        for ((_, id), run) in runs {
            self.chain_runs.remove(&(from.to_string(), id));
            self.chain_runs.insert((to.to_string(), id), run);
        }
    }

    /// Forgets the chain of a deleted column.
    pub(super) fn forget_chain(&mut self, column: &str) {
        self.session.chains.remove(column);
        self.chain_runs.retain(|(c, _), _| c != column);
    }
}
