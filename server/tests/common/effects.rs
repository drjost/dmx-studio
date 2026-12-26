// Builders for effect definitions in tests.

use std::collections::BTreeMap;

use dmx_studio::effects::{
    EffectDefinition, EffectFormula, EffectInput, EffectOutput, EffectSetting, EffectStep,
    EffectWrite, LaneType, StepKind,
};

pub fn input(name: &str, kind: LaneType, default: f32) -> EffectInput {
    EffectInput {
        name: name.into(),
        kind,
        default,
        builtin: None,
    }
}

/// A step with fixed settings; `settings` are (name, value).
pub fn step(
    id: u32,
    kind: StepKind,
    settings: &[(&str, f32)],
    writes: &[EffectWrite],
) -> EffectStep {
    EffectStep {
        id,
        kind,
        settings: settings
            .iter()
            .map(|&(name, value)| (name.to_string(), EffectSetting::fixed(value)))
            .collect::<BTreeMap<_, _>>(),
        writes: writes.to_vec(),
        bypass: false,
        values: Vec::new(),
        colours: Vec::new(),
        points: Vec::new(),
    }
}

/// Lets `setting` of `step` read `lane`.
pub fn read(mut step: EffectStep, setting: &str, lane: &str) -> EffectStep {
    step.settings.entry(setting.into()).or_default().lane = Some(lane.into());
    step
}

/// A new lane.
pub fn add(lane: &str) -> EffectWrite {
    EffectWrite {
        lane: Some(lane.into()),
        new: true,
        ..EffectWrite::default()
    }
}

/// A change of an existing lane.
pub fn change(lane: &str) -> EffectWrite {
    EffectWrite {
        lane: Some(lane.into()),
        ..EffectWrite::default()
    }
}

pub fn formula(write: EffectWrite, text: &str) -> EffectWrite {
    EffectWrite {
        formula: Some(EffectFormula {
            text: text.into(),
            ..EffectFormula::default()
        }),
        ..write
    }
}

pub fn publish(lane: &str) -> EffectOutput {
    EffectOutput {
        name: lane.into(),
        lane: Some(lane.into()),
    }
}

pub fn definition(
    name: &str,
    inputs: Vec<EffectInput>,
    steps: Vec<EffectStep>,
    outputs: &[&str],
) -> EffectDefinition {
    EffectDefinition {
        name: name.into(),
        inputs,
        steps,
        outputs: outputs.iter().map(|l| publish(l)).collect(),
        collapsed: false,
    }
}
