// Groups: save, maintain and operate fixtures as a named group (US-024,
// US-025).

use crate::common;

use std::time::{Duration, Instant};

use common::fixture_type;
use dmx_studio::engine::{self, Attribute, Command, Engine, FixtureId, Group, Percent, State};
use dmx_studio::layouts::{Control, ControlKind, Layout, Link, Page};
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

/// The layout "Tablet" with a fader "Front fader" on the intensity of the
/// group `group` and a button "Warm wash" on a scene.
fn tablet(group: &str) -> Layout {
    let control = |name: &str, kind, x, link| Control {
        link: Some(link),
        ..Control::new(name, kind, x, 1, 1, 1)
    };
    Layout {
        name: "Tablet".into(),
        columns: 8,
        rows: 6,
        pages: vec![Page {
            columns: None,
            rows: None,
            name: "Show".into(),
            left_out: Vec::new(),
            controls: vec![
                control(
                    "Front fader",
                    ControlKind::Fader,
                    1,
                    Link::Attribute {
                        attribute: Attribute::Intensity,
                        group: Some(group.into()),
                    },
                ),
                control(
                    "Warm wash",
                    ControlKind::Button,
                    2,
                    Link::Scene {
                        name: "Warm wash".into(),
                    },
                ),
            ],
        }],
    }
}

/// The groups that the controls of the layouts link to, `None` for a
/// control without a group.
fn linked_groups(layouts: &[Layout]) -> Vec<Option<String>> {
    layouts
        .iter()
        .flat_map(|l| &l.pages)
        .flat_map(|p| &p.controls)
        .flat_map(|c| {
            let rows = c.rows.iter().map(|r| &r.target);
            c.link.iter().chain(&c.targets).chain(rows)
        })
        .filter_map(|link| match link {
            Link::Group { name } => Some(Some(name.clone())),
            Link::Attribute { group, .. } | Link::Palette { group, .. } => Some(group.clone()),
            _ => None,
        })
        .collect()
}

/// Waits until `done` holds for the state every device sees.
fn wait_for(
    state: &tokio::sync::watch::Receiver<std::sync::Arc<State>>,
    done: impl Fn(&State) -> bool,
) -> State {
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        let s = state.borrow().clone();
        if done(&s) {
            return (*s).clone();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    (*state.borrow().clone()).clone()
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

    assert_eq!(seen.groups, vec![Group::new("Front", vec![ids[2], ids[0]])]);
}

// @req FR-051
#[test]
fn groups_are_kept_in_the_project_file_and_loaded_with_the_project() {
    let (engine, ids) = rig();
    let front = Group::new("Front", vec![ids[2], ids[0], ids[1]]);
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
        groups: vec![Group::new("Front", vec![FixtureId(3), FixtureId(1)])],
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

// @req FR-055, FR-054
#[test]
fn renaming_a_group_renames_it_in_every_control_linked_to_it() {
    let (mut engine, ids) = rig();
    engine.save_group("Front", &[ids[0], ids[1]]).unwrap();
    engine.save_group("Back", &[ids[3]]).unwrap();
    let mut layout = tablet("Front");
    layout.pages[0].controls[1].link = Some(Link::Palette {
        palette: "Brand".into(),
        group: Some("Back".into()),
    });
    engine.set_layout(layout).unwrap();

    engine.rename_group("Front", "Front wash").unwrap();

    assert_eq!(
        linked_groups(engine.layouts()),
        vec![Some("Front wash".into()), Some("Back".into())]
    );
}

// @req FR-055
#[test]
fn every_device_sees_a_renamed_group_in_the_controls_after_one_command() {
    let (mut engine, ids) = rig();
    engine.save_group("Front", &[ids[0], ids[1]]).unwrap();
    engine.set_layout(tablet("Front")).unwrap();
    let running = engine::spawn(engine, Output::new().unwrap());
    let state = running.handle().state();

    running.send(Command::RenameGroup {
        from: "Front".into(),
        to: "Front wash".into(),
    });
    let seen = wait_for(&state, |s| {
        linked_groups(&s.layouts) == [Some("Front wash".into())]
    });
    running.stop();

    assert_eq!(
        linked_groups(&seen.layouts),
        vec![Some("Front wash".into())]
    );
    assert_eq!(
        seen.groups
            .iter()
            .map(|g| g.name.as_str())
            .collect::<Vec<_>>(),
        ["Front wash"]
    );
}

// @req US-024, FR-056
#[test]
fn an_unused_group_is_deleted_without_asking() {
    let (mut engine, ids) = rig();
    engine.save_group("Front", &[ids[0]]).unwrap();
    assert!(group(&engine, "Front").is_some(), "group was saved");

    engine.delete_group("Front", false).unwrap();

    assert!(group(&engine, "Front").is_none());
}

// @req US-024, FR-056
#[test]
fn deleting_a_group_in_use_is_refused_naming_its_controls_until_confirmed() {
    let (mut engine, ids) = rig();
    engine.save_group("Front", &[ids[0]]).unwrap();
    engine.set_layout(tablet("Front")).unwrap();

    let refused = engine.delete_group("Front", false);

    let error = refused.expect_err("deleting a group in use needs a confirmation");
    assert!(
        error.0.contains("Front fader"),
        "names the control: {error}"
    );
    assert!(
        !error.0.contains("Warm wash"),
        "names only its users: {error}"
    );
    assert_eq!(members(&engine, "Front"), vec![ids[0]]);

    engine.delete_group("Front", true).unwrap();

    assert!(group(&engine, "Front").is_none());
}

// @req US-024, FR-226
#[test]
fn renaming_a_group_to_the_name_of_another_group_keeps_the_old_name_and_states_why() {
    let (mut engine, ids) = rig();
    engine.save_group("Front", &[ids[0]]).unwrap();
    engine.save_group("Back", &[ids[3]]).unwrap();

    let refused = engine.rename_group("Back", "Front");

    let error = refused.expect_err("a group name is unique");
    assert!(error.0.contains("Front"), "states the reason: {error}");
    assert_eq!(members(&engine, "Back"), vec![ids[3]]);
    assert_eq!(members(&engine, "Front"), vec![ids[0]]);
}

// @req US-024, FR-226
#[test]
fn renaming_a_group_to_an_empty_name_keeps_the_old_name_and_states_why() {
    let (mut engine, ids) = rig();
    engine.save_group("Back", &[ids[3]]).unwrap();

    for empty in ["", "  "] {
        let refused = engine.rename_group("Back", empty);

        let error = refused.expect_err("a group needs a name");
        assert!(!error.0.trim().is_empty(), "states the reason");
        assert_eq!(members(&engine, "Back"), vec![ids[3]]);
    }
}

// @req US-136, FR-313, FR-317, FR-318
#[test]
fn moving_the_last_fixture_to_no_group_keeps_the_group_and_its_fader_link() {
    let (mut engine, ids) = rig();
    engine.save_group("Front", &[ids[0]]).unwrap();
    engine.set_layout(tablet("Front")).unwrap();

    engine.set_group_fixtures("Front", &[]).unwrap();

    assert!(members(&engine, "Front").is_empty());
    assert!(
        engine
            .groups()
            .iter()
            .all(|g| !g.fixtures.contains(&ids[0]))
    );
    assert_eq!(linked_groups(engine.layouts()), [Some("Front".into())]);
    assert!(engine.fixtures().iter().any(|f| f.id == ids[0]));
}

// @req US-024, FR-051
#[test]
fn saving_a_new_group_without_selected_fixtures_is_refused() {
    let (mut engine, _) = rig();

    assert!(engine.save_group("Front", &[]).is_err());
    assert!(engine.groups().is_empty());
}

// @req FR-226
#[test]
fn saving_a_group_with_an_empty_or_existing_name_keeps_the_groups_as_they_were() {
    let (mut engine, ids) = rig();
    engine.save_group("Front", &[ids[0]]).unwrap();

    for name in ["Front", ""] {
        let refused = engine.save_group(name, &[ids[3]]);

        let error = refused.expect_err("a group name is unique and not empty");
        assert!(!error.0.trim().is_empty(), "states the reason");
        assert_eq!(engine.groups().len(), 1);
        assert_eq!(members(&engine, "Front"), vec![ids[0]]);
    }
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
