// Control pages: layouts shared by every device (US-014).

mod common;

use std::time::{Duration, Instant};

use common::fixture_type;
use dmx_studio::engine::{self, Attribute, Command, Engine, FixtureId, Percent, State};
use dmx_studio::layouts::{Control, ControlKind, Layout, Link, Page, ROWS};
use dmx_studio::output::Output;
use dmx_studio::projects::{self, Project};

fn control(name: &str, kind: ControlKind, x: u8, y: u8, w: u8, h: u8) -> Control {
    Control {
        name: name.into(),
        kind,
        x,
        y,
        w,
        h,
        link: None,
    }
}

/// The layout "Phone" with one page: a button at 1,1 linked to "Warm wash"
/// and a fader at 2,1 that is 1 × 4.
fn phone() -> Layout {
    let mut button = control("Warm wash", ControlKind::Button, 1, 1, 1, 1);
    button.link = Some(Link::Scene {
        name: "Warm wash".into(),
    });
    Layout {
        name: "Phone".into(),
        columns: 4,
        pages: vec![Page {
            name: "Show".into(),
            controls: vec![button, control("Front", ControlKind::Fader, 2, 1, 1, 4)],
        }],
    }
}

fn with_controls(controls: Vec<Control>) -> Layout {
    let mut layout = phone();
    layout.pages[0].controls = controls;
    layout
}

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

// @req US-014, FR-039
#[test]
fn a_saved_layout_is_in_the_state_of_every_device() {
    let running = engine::spawn(Engine::new(), Output::new().unwrap());
    let state = running.handle().state();

    running.send(Command::SetLayout { layout: phone() });

    let s = wait_for(&state, |s| !s.layouts.is_empty());
    assert_eq!(s.layouts, vec![phone()]);
    running.stop();
}

// @req US-014, FR-039
#[test]
fn a_moved_and_resized_control_replaces_the_layout_of_the_same_name() {
    let mut engine = Engine::new();
    engine.set_layout(phone()).unwrap();

    let mut changed = phone();
    changed.pages[0].controls[1] = control("Front", ControlKind::Fader, 3, 2, 2, 5);
    engine.set_layout(changed.clone()).unwrap();

    assert_eq!(engine.layouts(), &[changed]);
}

// @req US-014, FR-039
#[test]
fn a_control_beyond_the_columns_or_rows_of_the_page_is_refused() {
    let mut engine = Engine::new();
    engine.set_layout(phone()).unwrap();

    let wide = with_controls(vec![control("Wide", ControlKind::Fader, 4, 1, 2, 1)]);
    let tall = with_controls(vec![control("Tall", ControlKind::Fader, 1, ROWS, 1, 2)]);
    let zero = with_controls(vec![control("Zero", ControlKind::Button, 0, 1, 1, 1)]);

    for layout in [wide, tall, zero] {
        let error = engine.set_layout(layout).unwrap_err();
        assert!(!error.0.is_empty(), "the refusal names the reason");
    }
    assert_eq!(engine.layouts(), &[phone()], "the layout stays as it was");
}

// @req US-014, FR-039
#[test]
fn overlapping_controls_are_refused_and_named() {
    let mut engine = Engine::new();

    let error = engine
        .set_layout(with_controls(vec![
            control("Pad", ControlKind::PositionPad, 1, 1, 2, 2),
            control("Go", ControlKind::Button, 2, 2, 1, 1),
        ]))
        .unwrap_err();

    assert!(
        error.0.contains("Pad") && error.0.contains("Go"),
        "{}",
        error.0
    );
    assert!(engine.layouts().is_empty());
}

// @req US-014, FR-039, FR-131
#[test]
fn a_layout_has_4_8_or_12_columns_and_a_name() {
    let mut engine = Engine::new();

    let five = Layout {
        columns: 5,
        ..phone()
    };
    let unnamed = Layout {
        name: " ".into(),
        ..phone()
    };

    assert!(engine.set_layout(five).is_err());
    assert!(engine.set_layout(unnamed).is_err());
    assert!(engine.layouts().is_empty());
}

// @req US-014, FR-039
#[test]
fn a_removed_layout_is_gone_and_an_unknown_one_is_named() {
    let mut engine = Engine::new();
    engine.set_layout(phone()).unwrap();

    engine.delete_layout("Phone").unwrap();
    let error = engine.delete_layout("Phone").unwrap_err();

    assert!(engine.layouts().is_empty());
    assert!(error.0.contains("Phone"), "{}", error.0);
}

// @req US-014, FR-039
#[test]
fn layouts_are_kept_with_the_project_and_its_file() {
    let state = State {
        layouts: vec![phone()],
        ..State::default()
    };

    let project = Project::from_state("Gala", &state);
    let imported = projects::from_file(&projects::to_file(&project).unwrap()).unwrap();

    assert_eq!(project.layouts, vec![phone()]);
    assert_eq!(imported.layouts, vec![phone()]);
}

// @req US-014, FR-039
#[test]
fn switching_projects_brings_the_layouts_of_the_other_project() {
    let mut engine = Engine::new();
    engine.set_layout(phone()).unwrap();
    let laptop = Layout {
        name: "Laptop".into(),
        columns: 12,
        ..phone()
    };
    let project = Project {
        name: "Other".into(),
        layouts: vec![laptop.clone()],
        ..Project::default()
    };

    engine
        .load_project(&project, Instant::now(), Duration::ZERO)
        .unwrap();

    assert_eq!(engine.layouts(), &[laptop]);
}

// @req US-014, FR-040, FR-130
#[test]
fn a_fader_linked_to_a_scene_fades_it_from_any_device() {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity]);
    let id: FixtureId = engine.add_fixture("Front", &par, "Standard", 1, 1).unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(80.0));
    engine
        .save_scene("Warm wash", &[id], Duration::ZERO)
        .unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(0.0));
    let running = engine::spawn(engine, Output::new().unwrap());
    let state = running.handle().state();

    running.send(Command::SetSceneFader {
        name: "Warm wash".into(),
        level: Percent(50.0),
    });

    let expected = Percent(40.0).to_dmx();
    let s = wait_for(&state, |s| {
        s.universes
            .iter()
            .any(|u| u.universe == 1 && u.values[0] == expected)
    });
    let universe = s.universes.iter().find(|u| u.universe == 1).unwrap();
    assert_eq!(universe.values[0], expected);
    running.stop();
}
