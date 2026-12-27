// The targets of an instance, the channels of its output lanes, its fixture
// order and shows made with one group per effect (US-625, US-626, US-633).

use crate::common;

use std::time::{Duration, Instant};

use common::effects::*;
use common::fixture_type;
use dmx_studio::effects::{
    EffectConnection, EffectDefinition, EffectInstance, EffectTarget, LaneType, StepKind,
};
use dmx_studio::engine::{Attribute, Cell, Engine, FixtureId, Group, Quantise};
use dmx_studio::projects::{Project, from_file, to_file};

/// Washes "W1" to "W4" (intensity, white) at 1 to 8 in the group "Wash", and
/// the single "PAR" (intensity) at 9 and "Head" (pan) at 10.
struct Rig {
    engine: Engine,
    wash: Vec<FixtureId>,
    par: FixtureId,
    head: FixtureId,
}

fn rig() -> Rig {
    let mut engine = Engine::new();
    let wash_type = fixture_type("Wash", &[Attribute::Intensity, Attribute::White]);
    let par_type = fixture_type("Par", &[Attribute::Intensity]);
    let head_type = fixture_type("Head", &[Attribute::Pan]);
    let wash: Vec<FixtureId> = (0..4)
        .map(|i| {
            engine
                .add_fixture(&format!("W{}", i + 1), &wash_type, "Standard", 1, 1 + 2 * i)
                .unwrap()
        })
        .collect();
    let par = engine
        .add_fixture("PAR", &par_type, "Standard", 1, 9)
        .unwrap();
    let head = engine
        .add_fixture("Head", &head_type, "Standard", 1, 10)
        .unwrap();
    engine.save_group("Wash", &wash).unwrap();
    engine
        .set_effect_definition(definition(
            "Level",
            vec![input("In", LaneType::Dmx8, 200.0)],
            vec![read(
                step(
                    1,
                    StepKind::Math,
                    &[("b", 1.0), ("operation", 2.0)],
                    &[add("Intensity")],
                ),
                "a",
                "In",
            )],
            &["Intensity"],
        ))
        .unwrap();
    engine
        .set_effect_definition(definition(
            "Fan",
            Vec::new(),
            vec![step(1, StepKind::Spread, &[], &[add("Intensity")])],
            &["Intensity"],
        ))
        .unwrap();
    Rig {
        engine,
        wash,
        par,
        head,
    }
}

fn instance(name: &str, definition: &str, targets: Vec<EffectTarget>) -> EffectInstance {
    EffectInstance {
        name: name.into(),
        definition: definition.into(),
        targets,
        ..EffectInstance::default()
    }
}

fn run(engine: &mut Engine, instance: EffectInstance, now: Instant) {
    let name = instance.name.clone();
    engine.set_effect_instance(instance).unwrap();
    engine.start_effect(&name, now).unwrap();
}

fn bytes<const N: usize>(engine: &Engine, now: Instant, channels: [usize; N]) -> [u8; N] {
    let frame = engine.frame_at(now);
    channels.map(|c| frame.universe(1)[c - 1])
}

/// The intensities of W1 to W4 and PAR.
fn lit(engine: &Engine, now: Instant) -> [u8; 5] {
    bytes(engine, now, [1, 3, 5, 7, 9])
}

fn order(engine: &Engine, name: &str) -> Vec<FixtureId> {
    let found = engine.effects().instances.iter().find(|i| i.name == name);
    found.unwrap().order.clone()
}

// @req FR-960, FR-962
#[test]
fn an_instance_drives_groups_and_single_fixtures_on_the_channel_of_the_lane_name() {
    let now = Instant::now();
    let mut r = rig();
    let targets = vec![group("Wash"), single(r.par), single(r.head)];
    run(&mut r.engine, instance("A", "Level", targets), now);
    assert_eq!(lit(&r.engine, now), [200; 5]);
    assert_eq!(bytes(&r.engine, now, [2, 4]), [0, 0], "no other channel");
    // The head has no intensity: the lane drives nothing on it.
    assert_eq!(bytes(&r.engine, now, [10]), [0]);
}

// @req FR-960
#[test]
fn a_single_fixture_of_a_ticked_group_is_contained_in_the_group() {
    let mut r = rig();
    let targets = vec![single(r.wash[1]), group("Wash"), group("Wash")];
    r.engine
        .set_effect_instance(instance("A", "Level", targets))
        .unwrap();
    assert_eq!(r.engine.effects().instances[0].targets, [group("Wash")]);
    r.engine
        .set_effect_target("A", single(r.wash[2]), true)
        .unwrap();
    assert_eq!(r.engine.effects().instances[0].targets, [group("Wash")]);
    assert_eq!(order(&r.engine, "A"), r.wash);
    assert!(
        r.engine
            .set_effect_target("A", group("Nowhere"), true)
            .is_err()
    );
    assert!(
        r.engine
            .set_effect_target("A", single(FixtureId(99)), true)
            .is_err()
    );
}

// @req FR-960, FR-963
#[test]
fn taking_one_fixture_out_of_a_group_leaves_the_others_as_single_fixtures() {
    let now = Instant::now();
    let mut r = rig();
    let targets = vec![single(r.par), group("Wash")];
    run(&mut r.engine, instance("A", "Level", targets), now);
    let white = [attribute(Attribute::White)];
    r.engine
        .set_effect_channels("A", "Intensity", Some(group("Wash")), Some(white.to_vec()))
        .unwrap();
    r.engine
        .set_effect_target("A", single(r.wash[1]), false)
        .unwrap();
    let kept = &r.engine.effects().instances[0];
    let w = &r.wash;
    assert_eq!(
        kept.targets,
        [single(r.par), single(w[0]), single(w[2]), single(w[3])]
    );
    assert_eq!(order(&r.engine, "A"), [r.par, w[0], w[2], w[3]]);
    // What was set for the group holds for the others.
    assert_eq!(bytes(&r.engine, now, [2, 4, 6, 8]), [200, 0, 200, 200]);
    assert_eq!(lit(&r.engine, now), [0, 0, 0, 0, 200]);
    r.engine
        .set_effect_target("A", single(r.par), false)
        .unwrap();
    assert_eq!(order(&r.engine, "A"), [w[0], w[2], w[3]]);
}

// @req FR-962, FR-963
#[test]
fn channels_set_by_hand_count_for_a_fixture_before_its_group_before_all() {
    let now = Instant::now();
    let mut r = rig();
    let targets = vec![group("Wash"), single(r.par)];
    run(&mut r.engine, instance("A", "Level", targets), now);
    let both = vec![attribute(Attribute::Intensity), attribute(Attribute::White)];
    r.engine
        .set_effect_channels("A", "Intensity", Some(group("Wash")), Some(both))
        .unwrap();
    assert_eq!(bytes(&r.engine, now, [2, 4, 6, 8]), [200; 4]);
    assert_eq!(lit(&r.engine, now), [200; 5]);

    // Nothing for one wash.
    r.engine
        .set_effect_channels("A", "intensity", Some(single(r.wash[1])), Some(Vec::new()))
        .unwrap();
    assert_eq!(lit(&r.engine, now), [200, 0, 200, 200, 200]);
    assert_eq!(bytes(&r.engine, now, [4]), [0]);
    // Setting the group again clears the choice of the fixture.
    r.engine
        .set_effect_channels(
            "A",
            "Intensity",
            Some(group("Wash")),
            Some(vec![attribute(Attribute::Intensity)]),
        )
        .unwrap();
    assert_eq!(lit(&r.engine, now), [200; 5]);
    assert_eq!(bytes(&r.engine, now, [2, 4]), [0, 0]);

    // The group counts before all targets.
    r.engine
        .set_effect_channels("A", "Intensity", None, Some(Vec::new()))
        .unwrap();
    assert_eq!(lit(&r.engine, now), [0; 5], "all covers the group's choice");
    r.engine
        .set_effect_channels(
            "A",
            "Intensity",
            Some(group("Wash")),
            Some(vec![attribute(Attribute::White)]),
        )
        .unwrap();
    assert_eq!(bytes(&r.engine, now, [2, 4, 9]), [200, 200, 0]);
    // Back to the channel of the same name.
    r.engine
        .set_effect_channels("A", "Intensity", None, None)
        .unwrap();
    assert!(r.engine.effects().instances[0].channels.is_empty());
    assert_eq!(lit(&r.engine, now), [200; 5]);
    assert!(
        r.engine
            .set_effect_channels("A", "Other", None, None)
            .is_err()
    );
}

// @req FR-961
#[test]
fn an_input_takes_a_fixed_value_or_another_instance_and_refuses_a_loop() {
    let now = Instant::now();
    let mut r = rig();
    let mut first = instance("A", "Level", vec![group("Wash")]);
    first
        .inputs
        .insert("In".into(), EffectConnection::Fixed { value: 51.0 });
    run(&mut r.engine, first.clone(), now);
    let output = |from: &str| EffectConnection::Output {
        instance: from.into(),
        output: "Intensity".into(),
    };
    let mut second = instance("B", "Level", vec![single(r.par)]);
    second.inputs.insert("In".into(), output("A"));
    run(&mut r.engine, second, now);
    assert_eq!(lit(&r.engine, now), [51; 5]);
    first.inputs.insert("In".into(), output("B"));
    let message = r.engine.set_effect_instance(first).unwrap_err().0;
    assert!(message.contains("loop"), "{message}");
}

// @req FR-964
#[test]
fn each_instance_keeps_its_own_order_and_the_project_file_keeps_it() {
    let mut r = rig();
    let w = r.wash.clone();
    let targets = vec![group("Wash"), single(r.par)];
    r.engine
        .set_effect_instance(instance("A", "Fan", targets.clone()))
        .unwrap();
    r.engine
        .set_effect_instance(instance("B", "Fan", targets))
        .unwrap();
    let plain = [w[0], w[1], w[2], w[3], r.par];
    assert_eq!(order(&r.engine, "A"), plain);
    r.engine.move_effect_fixture("A", r.par, 2).unwrap();
    assert_eq!(order(&r.engine, "A"), [w[0], w[1], r.par, w[2], w[3]]);
    assert_eq!(order(&r.engine, "B"), plain);
    let project = Project {
        name: "Show".into(),
        fixtures: r.engine.fixtures().to_vec(),
        fixture_types: r.engine.fixture_types().to_vec(),
        groups: r.engine.groups().to_vec(),
        effects: r.engine.effects().clone(),
        ..Project::default()
    };
    let read = from_file(&to_file(&project).unwrap()).unwrap();
    assert_eq!(read.effects, project.effects);
    let mut other = Engine::new();
    other
        .load_project(&read, Instant::now(), Duration::ZERO)
        .unwrap();
    assert_eq!(other.effects(), r.engine.effects());
}

// @req FR-964
#[test]
fn a_group_keeps_its_own_order_in_every_instance() {
    let mut r = rig();
    let w = r.wash.clone();
    r.engine
        .set_effect_instance(instance("A", "Fan", vec![group("Wash"), single(r.par)]))
        .unwrap();
    r.engine.move_effect_fixture("A", r.par, 2).unwrap();
    r.engine
        .set_group_fixtures("Wash", &[w[3], w[2], w[1], w[0]])
        .unwrap();
    assert_eq!(order(&r.engine, "A"), [w[3], w[2], r.par, w[1], w[0]]);
    r.engine.remove_fixtures(&[w[2]], true).unwrap();
    assert_eq!(order(&r.engine, "A"), [w[3], r.par, w[1], w[0]]);
    r.engine.delete_group("Wash", true).unwrap();
    assert_eq!(order(&r.engine, "A"), [r.par]);
}

// @req FR-965
#[test]
fn a_single_fixture_or_the_block_of_a_group_is_moved() {
    let now = Instant::now();
    let mut r = rig();
    let w = r.wash.clone();
    let targets = vec![group("Wash"), single(r.par)];
    run(&mut r.engine, instance("A", "Fan", targets), now);
    assert_eq!(lit(&r.engine, now), [0, 51, 102, 153, 204]);
    r.engine.move_effect_fixture("A", r.par, 0).unwrap();
    assert_eq!(lit(&r.engine, now), [51, 102, 153, 204, 0]);
    // A fixture of a targeted group cannot be moved on its own.
    assert!(r.engine.move_effect_fixture("A", w[2], 0).is_err());

    r.engine
        .move_effect_group("A", "Wash", &single(r.par), false)
        .unwrap();
    assert_eq!(order(&r.engine, "A"), [w[0], w[1], w[2], w[3], r.par]);
    r.engine
        .move_effect_group("A", "Wash", &single(r.par), true)
        .unwrap();
    assert_eq!(order(&r.engine, "A"), [r.par, w[0], w[1], w[2], w[3]]);
    assert!(
        r.engine
            .move_effect_group("A", "Wash", &group("Wash"), true)
            .is_err()
    );
}

// @req FR-965
#[test]
fn sort_by_stage_position_orders_the_targets_once_from_left_to_right() {
    let mut r = rig();
    let w = r.wash.clone();
    for (fixture, x) in [(w[0], 0.8), (r.par, 0.2), (r.head, 0.5)] {
        let placement = dmx_studio::stageplan::Placement { fixture, x, y: 0.5 };
        r.engine.set_placement(placement).unwrap();
    }
    let targets = vec![group("Wash"), single(r.head), single(r.par)];
    r.engine
        .set_effect_instance(instance("A", "Fan", targets))
        .unwrap();
    r.engine.move_effect_fixture("A", r.par, 2).unwrap();
    r.engine.sort_effect_by_stage("A").unwrap();
    let sorted = [r.par, r.head, w[0], w[1], w[2], w[3]];
    assert_eq!(order(&r.engine, "A"), sorted);
    // Nothing follows the stage later.
    let moved = dmx_studio::stageplan::Placement {
        fixture: r.par,
        x: 0.9,
        y: 0.5,
    };
    r.engine.set_placement(moved).unwrap();
    assert_eq!(order(&r.engine, "A"), sorted);
}

// @req FR-966
#[test]
fn a_fixture_added_to_a_targeted_group_follows_the_last_of_that_group() {
    let now = Instant::now();
    let mut r = rig();
    let w = r.wash.clone();
    let targets = vec![group("Wash"), single(r.head)];
    run(&mut r.engine, instance("A", "Level", targets), now);
    assert_eq!(lit(&r.engine, now), [200, 200, 200, 200, 0]);
    let mut members = w.clone();
    members.push(r.par);
    r.engine.set_group_fixtures("Wash", &members).unwrap();
    assert_eq!(
        order(&r.engine, "A"),
        [w[0], w[1], w[2], w[3], r.par, r.head]
    );
    assert_eq!(lit(&r.engine, now), [200; 5]);
}

// @req FR-996
#[test]
fn a_fixture_in_two_targeted_groups_is_in_the_order_once_at_the_first() {
    let now = Instant::now();
    let r = rig();
    let w = r.wash.clone();
    // Only a file can hold two groups with the same fixture (FR-313).
    let groups = vec![
        Group {
            fixtures: vec![w[0], r.par],
            ..r.engine.groups()[0].clone()
        },
        Group {
            name: "Pars".into(),
            fixtures: vec![r.par, w[1]],
            ..r.engine.groups()[0].clone()
        },
    ];
    let mut a = instance("A", "Level", vec![group("Wash"), group("Pars")]);
    a.channels
        .insert("Intensity".into(), vec![choice(Some(group("Pars")), &[])]);
    let mut effects = r.engine.effects().clone();
    effects.instances = vec![a];
    let project = Project {
        name: "Show".into(),
        fixtures: r.engine.fixtures().to_vec(),
        fixture_types: r.engine.fixture_types().to_vec(),
        groups,
        effects,
        ..Project::default()
    };
    let mut engine = Engine::new();
    engine.load_project(&project, now, Duration::ZERO).unwrap();
    engine.start_effect("A", now).unwrap();
    assert_eq!(order(&engine, "A"), [w[0], r.par, w[1]]);
    // The choice for the second group does not count for the shared PAR.
    assert_eq!(bytes(&engine, now, [1, 3, 9]), [200, 0, 200]);
}

// @req FR-994
#[test]
fn an_instance_takes_any_number_of_fixtures() {
    let now = Instant::now();
    let mut r = rig();
    let par = fixture_type("Many", &[Attribute::Intensity]);
    let many: Vec<FixtureId> = (0..400)
        .map(|i| {
            r.engine
                .add_fixture(&format!("M{i}"), &par, "Standard", 2, 1 + i)
                .unwrap()
        })
        .collect();
    let targets = many.iter().map(|&f| single(f)).collect();
    run(&mut r.engine, instance("A", "Level", targets), now);
    assert_eq!(order(&r.engine, "A").len(), 400);
    assert_eq!(r.engine.frame_at(now).universe(2)[399], 200);
}

// ---- shows made with one group per effect --------------------------------

/// The file of a show with `old` as its instances, in the form of before.
fn old_file(engine: &Engine, old: serde_json::Value) -> Vec<u8> {
    let project = Project {
        name: "Show".into(),
        fixtures: engine.fixtures().to_vec(),
        fixture_types: engine.fixture_types().to_vec(),
        groups: engine.groups().to_vec(),
        effects: engine.effects().clone(),
        ..Project::default()
    };
    let mut file: serde_json::Value = serde_json::from_slice(&to_file(&project).unwrap()).unwrap();
    file["effects"]["instances"] = old;
    serde_json::to_vec(&file).unwrap()
}

fn two_lanes() -> EffectDefinition {
    definition(
        "Two",
        vec![
            input("Pan", LaneType::Dmx8, 100.0),
            input("Intensity", LaneType::Dmx8, 200.0),
        ],
        Vec::new(),
        &["Pan", "Intensity"],
    )
}

// @req FR-967
#[test]
fn an_old_instance_opens_on_its_group_with_the_same_frame() {
    let now = Instant::now();
    let mut r = rig();
    r.engine.save_group("Movers", &[r.head]).unwrap();
    r.engine.set_effect_definition(two_lanes()).unwrap();
    let bytes_of_file = old_file(
        &r.engine,
        serde_json::json!([{
            "name": "A", "definition": "Two", "group": "Movers",
            "outputs": {"Pan": {"to": "Attribute", "attribute": "Pan"}},
            "fade_ms": 0
        }]),
    );
    let read = from_file(&bytes_of_file).unwrap();
    let a = &read.effects.instances[0];
    assert_eq!(a.targets, [group("Movers")]);
    // The unconnected lane drives nothing.
    assert_eq!(a.channels["Intensity"], [choice(None, &[])]);
    assert!(!a.channels.contains_key("Pan"));
    let mut engine = Engine::new();
    engine.load_project(&read, now, Duration::ZERO).unwrap();
    engine.start_effect("A", now).unwrap();
    assert_eq!(bytes(&engine, now, [10]), [100]);
}

// @req FR-967
#[test]
fn an_old_output_on_a_group_channel_becomes_a_further_target_of_that_lane_alone() {
    let now = Instant::now();
    let mut r = rig();
    r.engine.set_effect_definition(two_lanes()).unwrap();
    let bytes_of_file = old_file(
        &r.engine,
        serde_json::json!([{
            "name": "A", "definition": "Two", "group": "Wash",
            "outputs": {
                "Intensity": {"to": "Channel", "channel": "Intensity"},
                "Pan": {"to": "Attribute", "attribute": "White"}
            }
        }]),
    );
    let read = from_file(&bytes_of_file).unwrap();
    let a = &read.effects.instances[0];
    assert_eq!(
        a.targets,
        [group("Wash"), group_channel("Wash", "Intensity")]
    );
    let mut engine = Engine::new();
    engine.load_project(&read, now, Duration::ZERO).unwrap();
    engine.start_effect("A", now).unwrap();
    assert_eq!(bytes(&engine, now, [1, 3, 5, 7]), [200; 4]);
    assert_eq!(bytes(&engine, now, [2, 4, 6, 8]), [100; 4]);
}

// @req FR-967, FR-977
#[test]
fn the_order_choice_of_an_old_spread_step_is_dropped() {
    let r = rig();
    let project = Project {
        name: "Show".into(),
        effects: r.engine.effects().clone(),
        ..Project::default()
    };
    let mut file: serde_json::Value = serde_json::from_slice(&to_file(&project).unwrap()).unwrap();
    let definitions = file["effects"]["definitions"].as_array_mut().unwrap();
    let fan = definitions.iter_mut().find(|d| d["name"] == "Fan").unwrap();
    fan["steps"][0]["settings"] = serde_json::json!({
        "order": {"value": 1.0}, "along": {"value": 1.0}, "wings": {"value": 2.0}
    });
    let read = from_file(&serde_json::to_vec(&file).unwrap()).unwrap();
    let mut engine = Engine::new();
    engine
        .load_project(&read, Instant::now(), Duration::ZERO)
        .unwrap();
    assert!(engine.refused_effects().is_empty());
    let fan = engine
        .effects()
        .definitions
        .iter()
        .find(|d| d.name == "Fan");
    let settings: Vec<_> = fan.unwrap().steps[0].settings.keys().collect();
    assert_eq!(settings, ["wings"]);
}

// @req FR-988
#[test]
fn a_renamed_instance_keeps_running_and_what_points_at_it_follows() {
    let start = Instant::now();
    let mut r = rig();
    r.engine.set_quantise(Quantise::None);
    let wash = EffectTarget::Group {
        group: "Wash".into(),
    };
    run(
        &mut r.engine,
        instance("Old", "Level", vec![wash.clone()]),
        start,
    );
    let mut reader = instance("Reader", "Level", vec![wash]);
    reader.inputs.insert(
        "In".into(),
        EffectConnection::Output {
            instance: "Old".into(),
            output: "Intensity".into(),
        },
    );
    r.engine.set_effect_instance(reader).unwrap();
    r.engine
        .set_layout(
            serde_json::from_value(serde_json::json!({
                "name": "Live", "columns": 8, "rows": 6, "pages": [{"name": "A", "controls": [
                    {"name": "Go", "kind": "Button", "x": 1, "y": 1, "w": 1, "h": 1,
                     "targets": [{"type": "Effect", "name": "Old"}]}]}]
            }))
            .unwrap(),
        )
        .unwrap();
    r.engine.add_column("FX").unwrap();
    r.engine.save_scene("One", &r.wash, Duration::ZERO).unwrap();
    r.engine
        .set_clip(
            "One",
            "FX",
            Some(Cell::Effect {
                instance: "Old".into(),
            }),
        )
        .unwrap();

    assert!(r.engine.rename_effect_instance("Old", "Reader").is_err());
    assert!(r.engine.rename_effect_instance("Old", "  ").is_err());
    r.engine.rename_effect_instance("Old", "New").unwrap();

    let names: Vec<&str> = r
        .engine
        .effects()
        .instances
        .iter()
        .map(|i| i.name.as_str())
        .collect();
    assert_eq!(names, ["New", "Reader"], "it keeps its place");
    assert_eq!(r.engine.running_effects(), ["New"]);
    assert_eq!(
        r.engine.effects().instances[1].inputs["In"],
        EffectConnection::Output {
            instance: "New".into(),
            output: "Intensity".into(),
        }
    );
    assert_eq!(
        serde_json::to_value(r.engine.layouts()).unwrap()[0]["pages"][0]["controls"][0]["targets"]
            [0]["name"],
        "New"
    );
    assert_eq!(
        r.engine.scenes()[0].clips["FX"],
        Cell::Effect {
            instance: "New".into()
        }
    );
    assert_eq!(lit(&r.engine, start)[0], 200);
}

// @req FR-998, FR-056
#[test]
fn a_deleted_group_leaves_every_instance_and_does_not_come_back() {
    let now = Instant::now();
    let mut r = rig();
    let targets = vec![
        group("Wash"),
        group_channel("Wash", "Intensity"),
        single(r.par),
    ];
    let mut on = instance("A", "Level", targets);
    on.inputs.insert(
        "In".into(),
        EffectConnection::GroupChannel {
            group: "Wash".into(),
            channel: "Intensity".into(),
        },
    );
    run(&mut r.engine, on, now);
    let white = vec![attribute(Attribute::White)];
    for target in [group("Wash"), group_channel("Wash", "Intensity")] {
        r.engine
            .set_effect_channels("A", "Intensity", Some(target), Some(white.clone()))
            .unwrap();
    }

    let refused = r.engine.delete_group("Wash", false).unwrap_err();
    assert!(refused.0.contains("used by A"), "{refused}");
    r.engine.delete_group("Wash", true).unwrap();
    r.engine.save_group("Wash", &r.wash).unwrap();

    let kept = &r.engine.effects().instances[0];
    assert_eq!(kept.targets, [single(r.par)]);
    assert!(kept.channels.is_empty(), "{:?}", kept.channels);
    assert!(kept.inputs.is_empty(), "{:?}", kept.inputs);
    assert_eq!(order(&r.engine, "A"), [r.par]);
    assert_eq!(lit(&r.engine, now), [0, 0, 0, 0, 200]);
}

// @req FR-998
#[test]
fn a_deleted_group_channel_leaves_the_targets_of_every_instance() {
    let mut r = rig();
    r.engine.create_group_channel("Wash", "Extra").unwrap();
    let extra = group_channel("Wash", "Extra");
    let targets = vec![extra.clone(), single(r.par)];
    r.engine
        .set_effect_instance(instance("A", "Level", targets))
        .unwrap();
    r.engine
        .set_effect_channels("A", "Intensity", Some(extra), Some(Vec::new()))
        .unwrap();

    r.engine.delete_group_channel("Wash", "Extra").unwrap();

    let kept = &r.engine.effects().instances[0];
    assert_eq!(kept.targets, [single(r.par)]);
    assert!(kept.channels.is_empty(), "{:?}", kept.channels);
}

// @req FR-998
#[test]
fn a_show_opens_without_the_targets_of_a_group_it_no_longer_has() {
    let mut r = rig();
    let targets = vec![group("Wash"), single(r.par)];
    r.engine
        .set_effect_instance(instance("A", "Level", targets))
        .unwrap();
    let project = Project {
        name: "Show".into(),
        fixtures: r.engine.fixtures().to_vec(),
        fixture_types: r.engine.fixture_types().to_vec(),
        effects: r.engine.effects().clone(),
        ..Project::default()
    };

    let mut engine = Engine::new();
    engine
        .load_project(&project, Instant::now(), Duration::ZERO)
        .unwrap();

    assert_eq!(engine.effects().instances[0].targets, [single(r.par)]);
}
