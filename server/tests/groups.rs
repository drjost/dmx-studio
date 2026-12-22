// Groups: save, maintain and operate fixtures as a named group (US-024,
// US-025).

mod common;

use std::time::{Duration, Instant};

use common::fixture_type;
use dmx_studio::engine::{self, Attribute, Command, Engine, FixtureId, Group, Percent, State};
use dmx_studio::output::Output;
use dmx_studio::projects::{self, Project};

/// Five fixtures with intensity at addresses 1 to 5.
fn rig() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let dimmer = fixture_type("Dimmer", &[Attribute::Intensity]);
    let ids = (0..5u16)
        .map(|i| {
            engine
                .add_fixture(&format!("Dimmer {}", i + 1), &dimmer, "Standard", 1, 1 + i)
                .unwrap()
        })
        .collect();
    (engine, ids)
}

fn group<'a>(engine: &'a Engine, name: &str) -> Option<&'a Group> {
    engine.groups().iter().find(|g| g.name == name)
}

fn members(engine: &Engine, name: &str) -> Vec<FixtureId> {
    group(engine, name)
        .unwrap_or_else(|| panic!("group {name} exists"))
        .fixtures
        .clone()
}

/// Output value of channel `channel` (1 to 512) of universe 1.
fn output(engine: &Engine, channel: usize) -> u8 {
    engine.frame_at(Instant::now()).universe(1)[channel - 1]
}

// @req US-024, FR-051
#[test]
fn a_saved_group_keeps_its_fixtures_in_the_order_of_selection() {
    let (mut engine, ids) = rig();

    engine
        .save_group("Front", &[ids[2], ids[0], ids[1]])
        .unwrap();

    assert_eq!(members(&engine, "Front"), vec![ids[2], ids[0], ids[1]]);
}

// @req FR-051
#[test]
fn every_device_sees_a_saved_group_in_the_state() {
    let (engine, ids) = rig();
    let running = engine::spawn(engine, Output::new().unwrap());
    let state = running.handle().state();

    running.send(Command::SaveGroup {
        name: "Front".into(),
        fixtures: vec![ids[2], ids[0]],
    });
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut seen: State = State::default();
    while Instant::now() < deadline {
        seen = state.borrow().as_ref().clone();
        if !seen.groups.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    running.stop();

    assert_eq!(
        seen.groups,
        vec![Group {
            name: "Front".into(),
            fixtures: vec![ids[2], ids[0]],
        }]
    );
}

// @req FR-051
#[test]
fn groups_are_kept_in_the_project_file_and_loaded_with_the_project() {
    let (engine, ids) = rig();
    let front = Group {
        name: "Front".into(),
        fixtures: vec![ids[2], ids[0], ids[1]],
    };
    let project = Project {
        name: "Gala".into(),
        fixture_types: vec![fixture_type("Dimmer", &[Attribute::Intensity])],
        fixtures: engine.fixtures().to_vec(),
        groups: vec![front.clone()],
        ..Project::default()
    };

    let read = projects::from_file(&projects::to_file(&project).unwrap()).unwrap();
    assert_eq!(read.groups, vec![front.clone()]);

    let mut loaded = Engine::new();
    loaded
        .load_project(&read, Instant::now(), Duration::ZERO)
        .unwrap();
    assert_eq!(loaded.groups(), &[front]);
}

// @req FR-051
#[test]
fn a_project_keeps_the_groups_of_the_state() {
    let state = State {
        groups: vec![Group {
            name: "Front".into(),
            fixtures: vec![FixtureId(3), FixtureId(1)],
        }],
        ..State::default()
    };

    let project = Project::from_state("Gala", &state);

    assert_eq!(project.groups, state.groups);
}

// @req US-024, FR-055
#[test]
fn a_fixture_added_to_a_group_is_part_of_it_after_the_others() {
    let (mut engine, ids) = rig();
    engine
        .save_group("Front", &[ids[2], ids[0], ids[1]])
        .unwrap();

    engine
        .set_group_fixtures("Front", &[ids[2], ids[0], ids[1], ids[3]])
        .unwrap();

    assert_eq!(
        members(&engine, "Front"),
        vec![ids[2], ids[0], ids[1], ids[3]]
    );
}

// @req FR-055
#[test]
fn fixtures_of_a_group_can_be_removed_and_reordered() {
    let (mut engine, ids) = rig();
    engine
        .save_group("Front", &[ids[0], ids[1], ids[2]])
        .unwrap();

    engine
        .set_group_fixtures("Front", &[ids[2], ids[0]])
        .unwrap();

    assert_eq!(members(&engine, "Front"), vec![ids[2], ids[0]]);
}

// @req US-024, FR-055
#[test]
fn a_renamed_group_appears_under_the_new_name_with_its_fixtures() {
    let (mut engine, ids) = rig();
    engine.save_group("Front", &[ids[1], ids[0]]).unwrap();

    engine.rename_group("Front", "Front wash").unwrap();

    assert_eq!(members(&engine, "Front wash"), vec![ids[1], ids[0]]);
    assert!(group(&engine, "Front").is_none());
}

// @req FR-055, FR-054
#[test]
fn a_control_on_a_renamed_group_reaches_the_group_under_its_new_name() {
    let (mut engine, ids) = rig();
    engine.save_group("Front", &[ids[0], ids[1]]).unwrap();
    engine.rename_group("Front", "Front wash").unwrap();

    engine
        .set_group("Front wash", Attribute::Intensity, Percent(100.0))
        .unwrap();

    assert_eq!(output(&engine, 1), 255);
    assert_eq!(output(&engine, 2), 255);
}

// @req US-024, FR-056
#[test]
fn a_deleted_group_is_gone() {
    let (mut engine, ids) = rig();
    engine.save_group("Front", &[ids[0]]).unwrap();
    assert!(group(&engine, "Front").is_some(), "group was saved");

    engine.delete_group("Front").unwrap();

    assert!(group(&engine, "Front").is_none());
}

// @req US-025, FR-054
#[test]
fn a_fader_on_a_group_sets_every_fixture_of_the_group() {
    let (mut engine, ids) = rig();
    engine
        .save_group("Front", &[ids[2], ids[0], ids[1]])
        .unwrap();

    engine
        .set_group("Front", Attribute::Intensity, Percent(50.0))
        .unwrap();

    for &id in &ids[..3] {
        assert_eq!(engine.level(id, Attribute::Intensity), Some(Percent(50.0)));
    }
    assert_eq!(engine.level(ids[3], Attribute::Intensity), None);
    assert_eq!(output(&engine, 1), 128);
}

// @req US-024, US-025, FR-054, FR-055
#[test]
fn a_control_on_a_group_reaches_a_fixture_added_later() {
    let (mut engine, ids) = rig();
    engine.save_group("Front", &[ids[0], ids[1]]).unwrap();
    engine
        .set_group_fixtures("Front", &[ids[0], ids[1], ids[3]])
        .unwrap();

    engine
        .set_group("Front", Attribute::Intensity, Percent(100.0))
        .unwrap();

    assert_eq!(output(&engine, 4), 255);
    assert_eq!(output(&engine, 3), 0);
}
