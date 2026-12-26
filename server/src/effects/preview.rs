//! The test run of the definition editor: a definition on six fixtures with
//! the values of the test sliders. It reads the show and writes nothing, so
//! no value reaches a light.
//!
//! @req FR-812

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::flash::FlashWatch;
use super::plan::Moment;
use super::{EffectDefinition, EffectError, Plan};
use crate::engine::PaletteColour;

/// The fixtures of a test run, in stage order.
pub const PREVIEW_FIXTURES: usize = 6;
/// The longest time one run of the test lets pass, in seconds: the time of a
/// frame, so that the test sees the changes that the lights would.
const STEP: f64 = 0.025;
/// Outputs of these names move or shape the beam; every other one is an
/// intensity or a colour.
const NOT_LIGHT: [&str; 11] = [
    "pan",
    "tilt",
    "zoom",
    "focus",
    "iris",
    "gobo",
    "prism",
    "shutter",
    "frost",
    "goborotation",
    "prismrotation",
];

/// What a device watches: a definition and the values of its test sliders.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EffectPreviewQuery {
    pub definition: String,
    /// By input name, in lane units; an input without one has its default.
    #[serde(default)]
    pub inputs: BTreeMap<String, f32>,
}

/// The value a step wrote for the first fixture.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct EffectPreviewWrite {
    pub step: u32,
    pub lane: String,
    pub value: f32,
}

/// One frame of a test run.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct EffectPreviewReport {
    pub definition: String,
    pub lanes: Vec<String>,
    /// Per fixture a value per lane, in lane units, after the last step.
    pub values: Vec<Vec<f32>>,
    /// What each step wrote for the first fixture, in the order of the steps.
    pub writes: Vec<EffectPreviewWrite>,
    /// An intensity or colour output flashes more than 3 times per second.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub flashing: bool,
}

/// Where the definition of a test run is now.
#[derive(Debug, PartialEq)]
pub enum Followed<'a> {
    Here(&'a EffectDefinition),
    /// Renamed to the definition of this name, or deleted.
    Moved(Option<&'a str>),
    /// It was never there.
    Unknown,
}

/// Follows the watched definition over a rename: it is the definition under a
/// new name that equals the one seen last.
#[derive(Debug, Default)]
pub struct Follow {
    last: Option<(EffectDefinition, Vec<String>)>,
}

impl Follow {
    pub fn find<'a>(&mut self, definitions: &'a [EffectDefinition], name: &str) -> Followed<'a> {
        let names = || definitions.iter().map(|d| d.name.clone()).collect();
        if let Some(definition) = definitions.iter().find(|d| d.name == name) {
            self.last = Some((definition.clone(), names()));
            return Followed::Here(definition);
        }
        let Some((old, known)) = self.last.take() else {
            return Followed::Unknown;
        };
        let renamed = definitions.iter().find(|d| {
            !known.contains(&d.name)
                && d.inputs == old.inputs
                && d.steps == old.steps
                && d.outputs == old.outputs
        });
        if let Some(definition) = renamed {
            self.last = Some((definition.clone(), names()));
        }
        Followed::Moved(renamed.map(|d| d.name.as_str()))
    }
}

/// The memory of a running test, kept while the definition is edited.
#[derive(Debug, Default)]
pub struct Preview {
    compiled: Option<(EffectDefinition, Arc<Plan>)>,
    memory: Vec<f64>,
    t: f64,
    beat: f64,
    /// Per fixture and output.
    flashes: Vec<FlashWatch>,
}

impl Preview {
    /// Lets `dt` seconds pass at `tempo` beats per minute and runs the
    /// definition; an edit of it keeps the time.
    pub fn report(
        &mut self,
        definition: &EffectDefinition,
        shown: &[PaletteColour],
        tempo: f32,
        inputs: &BTreeMap<String, f32>,
        dt: f64,
    ) -> Result<EffectPreviewReport, EffectError> {
        let plan = match &self.compiled {
            // Neither the name nor how the editor shows it changes the run.
            Some((compiled, plan))
                if compiled.inputs == definition.inputs
                    && compiled.steps == definition.steps
                    && compiled.outputs == definition.outputs =>
            {
                plan.clone()
            }
            _ => {
                let plan = Arc::new(Plan::compile(definition)?);
                // Steps and lanes may have moved, so the memories start anew.
                self.memory = vec![f64::NAN; PREVIEW_FIXTURES * plan.states()];
                self.compiled = Some((definition.clone(), plan.clone()));
                self.flashes.clear();
                plan
            }
        };
        let colours = plan.colours(shown);
        let lanes: Vec<String> = definition
            .lanes_at(definition.steps.len())
            .into_iter()
            .map(|l| l.0)
            .collect();
        // @req FR-838
        let light: Vec<usize> = definition
            .outputs
            .iter()
            .filter(|o| !NOT_LIGHT.contains(&o.name.to_ascii_lowercase().as_str()))
            .filter_map(|o| plan.output(&o.name))
            .collect();
        self.flashes
            .resize(PREVIEW_FIXTURES * light.len(), FlashWatch::default());
        let states = plan.states();
        let mut writes = Vec::new();
        let mut all = Vec::new();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let parts = (dt / STEP).ceil().max(1.0) as u32;
        let dt = dt / f64::from(parts);
        let dbeat = dt * f64::from(tempo) / 60.0;
        for _ in 0..parts {
            self.t += dt;
            self.beat += dbeat;
            writes.clear();
            all.clear();
            for i in 0..PREVIEW_FIXTURES {
                let mut values = vec![0.0; plan.slots()];
                for (value, input) in values.iter_mut().zip(&definition.inputs) {
                    *value = inputs.get(&input.name).copied().unwrap_or(input.default);
                }
                let at = Moment {
                    t: self.t,
                    dt,
                    beat: self.beat,
                    dbeat,
                    i,
                    n: PREVIEW_FIXTURES,
                    ..Moment::default()
                };
                let memory = &mut self.memory[i * states..(i + 1) * states];
                plan.run_traced(&mut values, memory, &colours, &at, |step, slot, value| {
                    if i == 0 {
                        writes.push(EffectPreviewWrite {
                            step,
                            lane: lanes[slot].clone(),
                            value,
                        });
                    }
                });
                for (j, &slot) in light.iter().enumerate() {
                    let value = plan.kind(slot).normalise(values[slot]) * 100.0;
                    self.flashes[i * light.len() + j].see(self.t, value);
                }
                all.push(values);
            }
        }
        let flashing = self.flashes.iter().any(|f| f.flashing(self.t));
        Ok(EffectPreviewReport {
            definition: definition.name.clone(),
            lanes,
            values: all,
            writes,
            flashing,
        })
    }
}
