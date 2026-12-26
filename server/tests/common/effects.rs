// Builders for effect definitions in tests.

use std::collections::BTreeMap;

use dmx_studio::effects::{
    EffectChannel, EffectChoice, EffectDefinition, EffectFormula, EffectInput, EffectInstance,
    EffectOutput, EffectSetting, EffectStep, EffectTarget, EffectWrite, LaneType, StepKind,
};
use dmx_studio::engine::{Attribute, FixtureId};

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

/// A ramp from 0 to full that repeats every `cycle` seconds.
pub fn sawtooth(name: &str, cycle: f32) -> EffectDefinition {
    definition(
        name,
        Vec::new(),
        vec![step(
            7,
            StepKind::Clock,
            &[("cycle", cycle), ("clock", 1.0)],
            &[add("Level")],
        )],
        &["Level"],
    )
}

/// The value `level` (DMX) on its output.
pub fn steady(name: &str, level: f32) -> EffectDefinition {
    definition(
        name,
        vec![input("Level", LaneType::Dmx8, level)],
        Vec::new(),
        &["Level"],
    )
}

pub fn group(name: &str) -> EffectTarget {
    EffectTarget::Group { group: name.into() }
}

pub fn single(fixture: FixtureId) -> EffectTarget {
    EffectTarget::Fixture { fixture }
}

pub fn group_channel(group: &str, channel: &str) -> EffectTarget {
    EffectTarget::GroupChannel {
        group: group.into(),
        channel: channel.into(),
    }
}

pub fn attribute(attribute: Attribute) -> EffectChannel {
    EffectChannel::Attribute { attribute }
}

pub fn channel(name: &str) -> EffectChannel {
    EffectChannel::Channel {
        channel: name.into(),
    }
}

/// A choice of channels for `target`, or for all targets.
pub fn choice(target: Option<EffectTarget>, channels: &[EffectChannel]) -> EffectChoice {
    EffectChoice {
        target,
        channels: channels.to_vec(),
    }
}

/// The lanes `outputs`, each set for all targets to one attribute.
pub fn drives(outputs: &[(&str, Attribute)]) -> BTreeMap<String, Vec<EffectChoice>> {
    outputs
        .iter()
        .map(|&(output, a)| (output.to_string(), vec![choice(None, &[attribute(a)])]))
        .collect()
}

/// Lets the lane `output` drive the group channel `name` of `group` and no
/// channel of the fixtures.
pub fn through(instance: &mut EffectInstance, output: &str, group: &str, name: &str) {
    let target = group_channel(group, name);
    if !instance.targets.contains(&target) {
        instance.targets.push(target.clone());
    }
    instance.channels.insert(
        output.into(),
        vec![choice(None, &[]), choice(Some(target), &[channel(name)])],
    );
}

/// An instance of `definition` that sends its output "Level" to `attribute`
/// of the group `group`.
pub fn on_group(name: &str, definition: &str, on: &str, to: Attribute) -> EffectInstance {
    EffectInstance {
        name: name.into(),
        definition: definition.into(),
        targets: vec![group(on)],
        channels: drives(&[("Level", to)]),
        ..EffectInstance::default()
    }
}
