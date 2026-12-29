//! Effect definitions (ADR-0110): named lanes, an ordered list of steps and
//! published outputs, the checks of a definition and the removal of a lane.
//! [`plan`] compiles and runs a definition (ADR-0112).
//!
//! @req FR-800, FR-801, FR-802, FR-803, FR-804, FR-805, FR-806, FR-808
//! @req FR-809, FR-810, FR-822

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::engine::{Attribute, FixtureId, Step};
use crate::expression;

pub(crate) mod flash;
pub mod plan;
pub mod preview;
pub mod steps;
mod timed;

pub use plan::{Plan, Runner};
pub use steps::{SettingRange, SettingSpec};

/// The most steps of a definition (FR-822).
pub const MAX_STEPS: usize = 16;
/// The most lanes of a definition (FR-822).
pub const MAX_LANES: usize = 24;
/// The most lanes a Random step writes (FR-918).
pub const MAX_RANDOM_WRITES: usize = 8;
/// The most instances that run at once (FR-822).
pub const MAX_RUNNING: usize = 32;
/// The full range of a Time lane in seconds or beats, where it is scaled
/// onto a setting that is not a time (FR-806).
pub const TIME_FULL: f32 = 64.0;

/// Why a definition or an instance was refused, in plain words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectError(pub String);

impl std::fmt::Display for EffectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for EffectError {}

fn refuse<T>(message: impl Into<String>) -> Result<T, EffectError> {
    Err(EffectError(message.into()))
}

/// The unit of a time lane.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum TimeUnit {
    #[default]
    Seconds,
    Beats,
}

/// What a lane holds (FR-801). Values are in the lane's own units.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type")]
#[ts(export)]
pub enum LaneType {
    Dmx8,
    Dmx16,
    Number { low: f32, high: f32 },
    Time { unit: TimeUnit },
    Switch,
}

impl LaneType {
    /// A number from 0 to 1.
    pub const UNIT: LaneType = LaneType::Number {
        low: 0.0,
        high: 1.0,
    };

    /// The lowest and the highest value of the lane's full range.
    pub fn range(self) -> (f32, f32) {
        match self {
            LaneType::Dmx8 => (0.0, 255.0),
            LaneType::Dmx16 => (0.0, 65535.0),
            LaneType::Number { low, high } => (low, high),
            LaneType::Time { .. } => (0.0, TIME_FULL),
            LaneType::Switch => (0.0, 1.0),
        }
    }

    /// Where `value` lies in the full range, 0 to 1.
    pub fn normalise(self, value: f32) -> f32 {
        let (low, high) = self.range();
        if high == low {
            0.0
        } else {
            ((value - low) / (high - low)).clamp(0.0, 1.0)
        }
    }

    /// The value at `share` (0 to 1) of the full range.
    pub fn denormalise(self, share: f32) -> f32 {
        let (low, high) = self.range();
        low + share.clamp(0.0, 1.0) * (high - low)
    }
}

/// Scales a value of a lane onto the range of a setting (FR-806): linearly
/// over the lane's full range, a Switch as lowest or highest, and above the
/// middle as on for a Switch setting. A time goes to a time as it is.
// @req FR-806
pub fn convert(value: f32, lane: LaneType, to: SettingRange) -> f32 {
    let share = lane.normalise(value);
    match to {
        SettingRange::Switch => f32::from(u8::from(share > 0.5)),
        SettingRange::Number(low, high) => low + share * (high - low),
        SettingRange::Time(low, high) => match lane {
            LaneType::Time { .. } => value.clamp(low, high),
            _ => low + share * (high - low),
        },
        SettingRange::Choice(names) => (share * (names.len().saturating_sub(1)) as f32).round(),
    }
}

/// An input that the show fills for every fixture, not a connection (FR-979).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum BuiltIn {
    /// The show tempo in beats per minute.
    Tempo,
    /// The place of the fixture among those of the group, from 0.
    Fixture,
    /// The number of fixtures of the group.
    Count,
    /// The mixed value of the channel the instance acts on (FR-816).
    Before,
    /// The place of the fixture along the order, 0 at the first to 1 at the
    /// last (FR-970).
    Position,
}

/// How the fixtures of a phased instance are numbered along its order
/// (FR-971).
// @req FR-971, FR-997
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum EffectDirection {
    #[default]
    LeftToRight,
    RightToLeft,
    /// From both ends towards the centre.
    Mirror,
    /// From the centre towards both ends.
    CentreOut,
    /// Every fixture is number 1 of 1.
    SameForAll,
}

/// An input of a definition (FR-801).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EffectInput {
    pub name: String,
    pub kind: LaneType,
    /// The value while nothing is connected, in lane units.
    #[serde(default)]
    pub default: f32,
    /// Filled from the show (FR-979).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub builtin: Option<BuiltIn>,
}

/// The steps of the first set (FR-826, FR-828, FR-832).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum StepKind {
    Clock,
    Wave,
    Steps,
    Random,
    ColourList,
    Hue,
    Shape,
    Value,
    Map,
    Range,
    Curve,
    Math,
    Smooth,
    Blend,
    Limit,
    Snap,
    Script,
    Pattern,
    Spread,
    Hold,
    Delay,
    Trigger,
    Envelope,
}

/// A setting of a step: its fixed value, or the lane it reads (FR-805).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EffectSetting {
    /// The fixed value in the units of the setting; kept while a lane is read.
    pub value: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub lane: Option<String>,
    /// The lane was removed: the fixed value counts until a source is
    /// picked (FR-808).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub unset: bool,
}

impl EffectSetting {
    pub fn fixed(value: f32) -> Self {
        EffectSetting {
            value,
            ..Self::default()
        }
    }

    pub fn lane(value: f32, lane: &str) -> Self {
        EffectSetting {
            value,
            lane: Some(lane.to_string()),
            unset: false,
        }
    }
}

/// The formula of a Script step (FR-832).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EffectFormula {
    /// The text as typed; it may be refused.
    pub text: String,
    /// The last valid text; it runs while `text` is refused.
    #[serde(default)]
    pub last_valid: String,
    /// Why `text` is refused; set by the server.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub error: Option<String>,
}

/// A lane a step writes (FR-803, FR-804).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EffectWrite {
    /// The lane; none after it was removed (FR-808).
    pub lane: Option<String>,
    /// The step adds this lane (marked + in the editor).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub new: bool,
    /// The type of an added lane, where the step lets the operator choose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kind: Option<LaneType>,
    /// The formula of this lane, for a Script step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub formula: Option<EffectFormula>,
}

/// One step of a definition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EffectStep {
    /// Distinct within the definition; keeps the phase over an edit.
    pub id: u32,
    pub kind: StepKind,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[ts(optional, as = "Option<BTreeMap<String, EffectSetting>>")]
    pub settings: BTreeMap<String, EffectSetting>,
    pub writes: Vec<EffectWrite>,
    /// Passes every lane unchanged (FR-810).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub bypass: bool,
    /// The values of a Steps step, 0 to 1.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<f32>>")]
    pub values: Vec<f32>,
    /// The colours of a Colour list step.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<Step>>")]
    pub colours: Vec<Step>,
    /// The points of a Map step, input and output from 0 to 1 (FR-827).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<[f32; 2]>>")]
    pub points: Vec<[f32; 2]>,
}

/// A published output (FR-809).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EffectOutput {
    pub name: String,
    /// The lane published; none after it was removed (FR-808).
    pub lane: Option<String>,
}

/// An effect definition (FR-800).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EffectDefinition {
    pub name: String,
    pub inputs: Vec<EffectInput>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<EffectStep>>")]
    pub steps: Vec<EffectStep>,
    pub outputs: Vec<EffectOutput>,
    /// The editor shows the lanes area collapsed (FR-811).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub collapsed: bool,
}

/// One place that reads or writes a lane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaneUse {
    /// A setting of the step at this place (from 0).
    Setting {
        step: usize,
        setting: String,
    },
    /// A later step writes the lane.
    Write {
        step: usize,
    },
    /// A formula of a Script step reads the lane.
    Formula {
        step: usize,
    },
    Output {
        name: String,
    },
}

impl std::fmt::Display for LaneUse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LaneUse::Setting { step, setting } => {
                write!(f, "setting {setting} of step {}", step + 1)
            }
            LaneUse::Write { step } => write!(f, "step {}", step + 1),
            LaneUse::Formula { step } => write!(f, "a formula of step {}", step + 1),
            LaneUse::Output { name } => write!(f, "output {name}"),
        }
    }
}

/// Whether two names of lanes, inputs or outputs are the same (FR-833).
pub(crate) fn same_name(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// The name among `names` that `name` means: the same one, else the one that
/// differs only in case.
pub(crate) fn spelling<'a>(
    name: &str,
    mut names: impl Iterator<Item = &'a String> + Clone,
) -> Option<&'a String> {
    names
        .clone()
        .find(|n| *n == name)
        .or_else(|| names.find(|n| same_name(n, name)))
}

fn respell<'a>(lane: &mut Option<String>, names: impl Iterator<Item = &'a String> + Clone) {
    if let Some(name) = lane
        && let Some(spelled) = spelling(name, names)
    {
        name.clone_from(spelled);
    }
}

/// Whether the word of a formula names the lane `lane`; a word of the
/// language names no lane of another case.
fn word_names(word: &str, lane: &str) -> bool {
    word == lane || (!RESERVED.contains(&word) && same_name(word, lane))
}

/// The names a lane may not have, because formulas know them (ADR-0111).
const RESERVED: [&str; 17] = [
    "t", "beat", "i", "n", "value", "pi", "PI", "TAU", "sin", "cos", "abs", "min", "max", "floor",
    "sqrt", "pow", "clamp",
];

fn check_lane_name(name: &str) -> Result<(), EffectError> {
    if name.trim().is_empty() {
        return refuse("a lane needs a name");
    }
    if RESERVED.contains(&name) || name == "noise" || name == "if" {
        return refuse(format!(
            "'{name}' is a word of the formulas; choose another lane name"
        ));
    }
    Ok(())
}

impl EffectDefinition {
    /// A new definition: one DMX 8 input published unchanged (FR-802).
    // @req FR-802
    pub fn new(name: &str) -> Self {
        EffectDefinition {
            name: name.to_string(),
            inputs: vec![EffectInput {
                name: "Value".into(),
                kind: LaneType::Dmx8,
                default: 0.0,
                builtin: None,
            }],
            steps: Vec::new(),
            outputs: vec![EffectOutput {
                name: "Value".into(),
                lane: Some("Value".into()),
            }],
            collapsed: false,
        }
    }

    /// The lanes and their types that exist before the step at `place`, in
    /// their order; `place` of the number of steps gives all lanes.
    // @req FR-803, FR-804
    pub fn lanes_at(&self, place: usize) -> Vec<(String, LaneType)> {
        let mut lanes: Vec<(String, LaneType)> = self
            .inputs
            .iter()
            .map(|i| (i.name.clone(), i.kind))
            .collect();
        for step in self.steps.iter().take(place) {
            let before = lanes.clone();
            for (index, write) in step.writes.iter().enumerate() {
                let Some(name) = write.lane.as_ref().filter(|_| write.new) else {
                    continue;
                };
                let kind = write
                    .kind
                    .unwrap_or_else(|| steps::added_type(step, index, &before));
                lanes.push((name.clone(), kind));
            }
        }
        lanes
    }

    /// The definition with every reference to a lane spelled like the lane:
    /// lane names match without regard to case (FR-833).
    // @req FR-833
    pub fn spelled(&self) -> EffectDefinition {
        let mut definition = self.clone();
        for place in 0..definition.steps.len() {
            let lanes = self.lanes_at(place);
            let step = &mut definition.steps[place];
            for setting in step.settings.values_mut() {
                respell(&mut setting.lane, lanes.iter().map(|l| &l.0));
            }
            for write in step.writes.iter_mut().filter(|w| !w.new) {
                respell(&mut write.lane, lanes.iter().map(|l| &l.0));
            }
        }
        let lanes = self.lanes_at(self.steps.len());
        for output in &mut definition.outputs {
            respell(&mut output.lane, lanes.iter().map(|l| &l.0));
        }
        definition
    }

    /// Whether it reads the value before it, and so acts after the mix.
    // @req FR-816
    pub fn reads_before(&self) -> bool {
        self.inputs
            .iter()
            .any(|i| i.builtin == Some(BuiltIn::Before))
    }

    /// Whether a removed lane left something without a source (FR-808).
    pub fn has_unset(&self) -> bool {
        self.outputs.iter().any(|o| o.lane.is_none())
            || self.steps.iter().any(|s| {
                s.settings.values().any(|v| v.unset) || s.writes.iter().any(|w| w.lane.is_none())
            })
    }

    /// Every place that uses the lane `name` (FR-808).
    // @req FR-808
    pub fn uses_of(&self, name: &str) -> Vec<LaneUse> {
        let mut uses = Vec::new();
        for (step, s) in self.steps.iter().enumerate() {
            for (setting, value) in &s.settings {
                if value.lane.as_deref() == Some(name) {
                    uses.push(LaneUse::Setting {
                        step,
                        setting: setting.clone(),
                    });
                }
            }
            if s.writes
                .iter()
                .any(|w| !w.new && w.lane.as_deref() == Some(name))
            {
                uses.push(LaneUse::Write { step });
            }
            if s.writes.iter().any(|w| {
                w.formula.as_ref().is_some_and(|f| {
                    expression::words(&f.last_valid)
                        .iter()
                        .any(|word| word_names(word, name))
                })
            }) {
                uses.push(LaneUse::Formula { step });
            }
        }
        for output in &self.outputs {
            if output.lane.as_deref() == Some(name) {
                uses.push(LaneUse::Output {
                    name: output.name.clone(),
                });
            }
        }
        uses
    }

    /// Removes the lane `name`, an input or a lane a step adds, and marks
    /// every use as unset (FR-808).
    // @req FR-808
    pub fn remove_lane(&mut self, name: &str) -> Result<(), EffectError> {
        if !self.lanes_at(self.steps.len()).iter().any(|l| l.0 == name) {
            return refuse(format!("there is no lane '{name}'"));
        }
        *self = self.spelled();
        self.inputs.retain(|i| i.name != name);
        for step in &mut self.steps {
            for setting in step.settings.values_mut() {
                if setting.lane.as_deref() == Some(name) {
                    setting.lane = None;
                    setting.unset = true;
                }
            }
            for write in &mut step.writes {
                if write.lane.as_deref() == Some(name) {
                    write.lane = None;
                    write.new = false;
                }
            }
        }
        for output in &mut self.outputs {
            if output.lane.as_deref() == Some(name) {
                output.lane = None;
            }
        }
        Ok(())
    }

    /// Checks the definition: names, limits, settings and lane references.
    // @req FR-801, FR-803, FR-804, FR-809, FR-822
    pub fn check(&self) -> Result<(), EffectError> {
        // First, so that a damaged definition is refused before work that
        // grows with the square of its size.
        // @req NFR-072
        self.check_size()?;
        self.spelled().check_spelled()
    }

    // @req FR-822
    fn check_size(&self) -> Result<(), EffectError> {
        if self.steps.len() > MAX_STEPS {
            return refuse(format!("an effect has at most {MAX_STEPS} steps"));
        }
        let added = self
            .steps
            .iter()
            .flat_map(|s| &s.writes)
            .filter(|w| w.new && w.lane.is_some())
            .count();
        if self.inputs.len() + added > MAX_LANES {
            return refuse(format!("an effect has at most {MAX_LANES} lanes"));
        }
        Ok(())
    }

    fn check_spelled(&self) -> Result<(), EffectError> {
        if self.name.trim().is_empty() {
            return refuse("an effect needs a name");
        }
        let mut names = BTreeSet::new();
        for input in &self.inputs {
            check_lane_name(&input.name)?;
            if !names.insert(input.name.to_lowercase()) {
                return refuse(format!("two lanes have the name '{}'", input.name));
            }
            if let LaneType::Number { low, high } = input.kind
                && !(low.is_finite() && high.is_finite() && low < high)
            {
                return refuse(format!(
                    "the input '{}' needs a lowest value below the highest",
                    input.name
                ));
            }
        }
        let mut ids = BTreeSet::new();
        for (place, step) in self.steps.iter().enumerate() {
            let number = place + 1;
            if !ids.insert(step.id) {
                return refuse(format!("two steps have the id {}", step.id));
            }
            let lanes = self.lanes_at(place);
            let exists = |name: &str| lanes.iter().any(|l| l.0 == name);
            let taken = |name: &str| lanes.iter().any(|l| same_name(&l.0, name));
            let specs = steps::settings(step.kind);
            for (name, setting) in &step.settings {
                if !specs.iter().any(|s| s.name == name) {
                    return refuse(format!("step {number} has no setting '{name}'"));
                }
                if !setting.value.is_finite() {
                    return refuse(format!("the setting '{name}' needs a number"));
                }
                if let Some(lane) = &setting.lane
                    && !exists(lane)
                {
                    return refuse(format!(
                        "step {number} reads '{lane}', which does not exist there"
                    ));
                }
            }
            // @req FR-827
            if !step.points.is_empty() && !steps::points_hold(&step.points) {
                return refuse(format!(
                    "step {number} needs 2 to 32 points from input 0 to 1, in order"
                ));
            }
            let count = steps::writes(step.kind);
            if count.is_some_and(|c| c != step.writes.len()) {
                return refuse(format!(
                    "step {number} writes {} lanes",
                    count.unwrap_or_default()
                ));
            }
            if step.writes.is_empty() {
                return refuse(format!("step {number} writes no lane"));
            }
            // @req FR-918
            if step.kind == StepKind::Random && step.writes.len() > MAX_RANDOM_WRITES {
                return refuse(format!(
                    "step {number} writes at most {MAX_RANDOM_WRITES} lanes"
                ));
            }
            let mut written = BTreeSet::new();
            for write in &step.writes {
                if write.formula.is_some() != (step.kind == StepKind::Script) {
                    return refuse(format!(
                        "step {number} needs formulas only in a Script step"
                    ));
                }
                let Some(lane) = &write.lane else {
                    continue;
                };
                check_lane_name(lane)?;
                if !written.insert(lane.to_lowercase()) {
                    return refuse(format!("step {number} writes '{lane}' twice"));
                }
                if write.new && taken(lane) {
                    return refuse(format!("there is already a lane '{lane}'"));
                }
                if !write.new && !exists(lane) {
                    return refuse(format!(
                        "step {number} writes '{lane}', which does not exist there"
                    ));
                }
            }
        }
        let lanes = self.lanes_at(self.steps.len());
        // By name, since a damaged file may hold very many outputs.
        let mut published: BTreeMap<String, &EffectOutput> = BTreeMap::new();
        for output in &self.outputs {
            if output.name.trim().is_empty() {
                return refuse("an output needs a name");
            }
            if let Some(other) = published.insert(output.name.to_ascii_lowercase(), output) {
                return refuse(format!(
                    "the output name '{}' is already used by the output of lane '{}'",
                    output.name,
                    other.lane.as_deref().unwrap_or("<unset>")
                ));
            }
            if let Some(lane) = &output.lane
                && !lanes.iter().any(|l| &l.0 == lane)
            {
                return refuse(format!(
                    "the output '{}' publishes '{lane}', which does not exist",
                    output.name
                ));
            }
        }
        Ok(())
    }

    /// Sets the last valid text and the refusal of every formula, taking the
    /// last valid text from `old` where the new text is refused (FR-832).
    // @req FR-832
    pub fn settle_formulas(&mut self, old: Option<&EffectDefinition>) {
        for place in 0..self.steps.len() {
            let names: Vec<String> = self.lanes_at(place).into_iter().map(|l| l.0).collect();
            let id = self.steps[place].id;
            for write in &mut self.steps[place].writes {
                let lane = write.lane.clone();
                let Some(formula) = &mut write.formula else {
                    continue;
                };
                match expression::compile_script(&formula.text, &names) {
                    Ok(_) => {
                        formula.last_valid = formula.text.clone();
                        formula.error = None;
                    }
                    Err(error) => {
                        formula.error = Some(error.0);
                        let kept = old
                            .and_then(|d| d.steps.iter().find(|s| s.id == id))
                            .and_then(|s| s.writes.iter().find(|w| w.lane == lane))
                            .and_then(|w| w.formula.as_ref())
                            .map(|f| f.last_valid.clone());
                        if let Some(kept) = kept {
                            formula.last_valid = kept;
                        }
                        if expression::compile_script(&formula.last_valid, &names).is_err() {
                            formula.last_valid.clear();
                        }
                    }
                }
            }
        }
    }
}

/// Where an input of an instance gets its value (FR-961).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "from")]
#[ts(export)]
pub enum EffectConnection {
    /// A fixed value in the units of the input.
    Fixed { value: f32 },
    /// The position of a fader or knob of a Live page.
    Control { control: String },
    /// The value sent to a group channel.
    GroupChannel { group: String, channel: String },
    /// An output of another instance, of the same frame.
    Output { instance: String, output: String },
}

/// A target of an instance: a whole group, one fixture or one group channel
/// (FR-960).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type")]
#[ts(export)]
pub enum EffectTarget {
    Group { group: String },
    Fixture { fixture: FixtureId },
    GroupChannel { group: String, channel: String },
}

/// A channel that an output lane drives: of a fixture by its attribute, of a
/// group channel target by the name of the group channel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "to")]
#[ts(export)]
pub enum EffectChannel {
    Attribute { attribute: Attribute },
    Channel { channel: String },
}

/// The channels an output lane drives on one target, set by hand; none of
/// them means Nothing (FR-963).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EffectChoice {
    /// The fixture, group or group channel it is for; without one it is for
    /// all targets.
    #[serde(rename = "for", default, skip_serializing_if = "Option::is_none")]
    #[ts(rename = "for", optional)]
    pub target: Option<EffectTarget>,
    pub channels: Vec<EffectChannel>,
}

/// An instance of a definition acting across its targets (FR-960).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EffectInstance {
    pub name: String,
    pub definition: String,
    /// In the order they were chosen; a fixture of two targeted groups counts
    /// for the first (FR-996).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<EffectTarget>>")]
    pub targets: Vec<EffectTarget>,
    /// The fixtures of the targets in the order the effect runs through them
    /// (FR-964); the engine completes it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<FixtureId>>")]
    pub order: Vec<FixtureId>,
    /// How the order gives the fixtures their numbers (FR-971).
    #[serde(default, skip_serializing_if = "is_default")]
    #[ts(optional, as = "Option<EffectDirection>")]
    pub direction: EffectDirection,
    /// Each targeted group and the single fixtures together are numbered on
    /// their own (FR-974).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub each_target: bool,
    /// By input name; an input without one keeps its default.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[ts(optional, as = "Option<BTreeMap<String, EffectConnection>>")]
    pub inputs: BTreeMap<String, EffectConnection>,
    /// By output name, the channels set by hand; without a choice a lane
    /// drives the channel of its name (FR-962).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[ts(optional, as = "Option<BTreeMap<String, Vec<EffectChoice>>>")]
    pub channels: BTreeMap<String, Vec<EffectChoice>>,
    /// The time over which it fades in when it starts and out when it stops,
    /// in milliseconds (FR-818).
    #[serde(default, skip_serializing_if = "is_zero")]
    #[ts(optional, as = "Option<u32>")]
    pub fade_ms: u32,
    /// Whether it is left out of the mix while it goes on running (FR-1278,
    /// FR-1285).
    // @req FR-1285
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub muted: bool,
}

impl EffectInstance {
    /// The choice of the lane `output` for exactly `target`.
    pub fn choice(&self, output: &str, target: Option<&EffectTarget>) -> Option<&EffectChoice> {
        let choices = self.channels.get(output)?;
        choices.iter().find(|c| c.target.as_ref() == target)
    }
}

fn is_default(direction: &EffectDirection) -> bool {
    *direction == EffectDirection::default()
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

/// The effects of a show, as the project file keeps them (ADR-0113).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Effects {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<EffectDefinition>>")]
    pub definitions: Vec<EffectDefinition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<EffectInstance>>")]
    pub instances: Vec<EffectInstance>,
}

impl Effects {
    pub fn is_empty(&self) -> bool {
        self.definitions.is_empty() && self.instances.is_empty()
    }
}
