// The stage plan: placements kept with the project (US-020).

use crate::common;

use std::time::{Duration, Instant};

use common::{fixture_type, temp_path};
use dmx_studio::engine::{self, Attribute, Command, Engine, Fixture, FixtureId, State};
use dmx_studio::output::Output;
use dmx_studio::projects::{self, Outputs, Project};
use dmx_studio::stageplan::Placement;
use dmx_studio::store::ProjectStore;

fn dimmer(id: u32) -> Fixture {
    Fixture {
        id: FixtureId(id),
        name: format!("Dimmer {id}"),
        type_name: "Dimmer".into(),
        mode: "Standard".into(),
        universe: 1,
        address: id as u16,
        channels: vec![Attribute::Intensity],
        invert_pan: false,
        invert_tilt: false,
        swap: false,
    }
}

fn dimmer_type() -> dmx_studio::engine::FixtureType {
    fixture_type("Dimmer", &[Attribute::Intensity])
}

fn place(fixture: u32, x: f32, y: f32) -> Placement {
    Placement {
        fixture: FixtureId(fixture),
        x,
        y,
    }
}

/// A project "Gala" with two dimmers, the first placed front left.
fn gala() -> Project {
    Project {
        name: "Gala".into(),
        fixture_types: vec![dimmer_type()],
        fixtures: vec![dimmer(1), dimmer(2)],
        placements: vec![place(1, 0.25, 0.75)],
        ..Project::default()
    }
}

fn loaded(project: &Project) -> Engine {
    let mut engine = Engine::new();
    engine
        .load_project(project, Instant::now(), Duration::ZERO)
        .unwrap();
    engine
}

// @req US-020, FR-034
#[test]
fn placements_are_kept_in_the_project_file() {
    let state = State {
        placements: vec![place(1, 0.25, 0.75)],
        ..State::default()
    };

    let project = Project::from_state("Gala", &state);
    let bytes = projects::to_file(&project).unwrap();
    let read = projects::from_file(&bytes).unwrap();

    assert_eq!(read.placements, vec![place(1, 0.25, 0.75)]);
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains("\"placements\""), "{text}");
}

// @req US-020, FR-034
#[test]
fn a_project_file_without_placements_stays_valid_and_writes_none() {
    let project = Project {
        placements: Vec::new(),
        ..gala()
    };

    let bytes = projects::to_file(&project).unwrap();

    assert!(!String::from_utf8_lossy(&bytes).contains("placements"));
    assert!(projects::from_file(&bytes).unwrap().placements.is_empty());
}

// @req US-020, FR-034
#[test]
fn placements_survive_saving_and_reopening_the_show_file() {
    let path = temp_path("stageplan").with_extension("db");
    {
        let mut store = ProjectStore::open(&path).unwrap();
        let name = store.import(gala(), Outputs::FromFile, None).unwrap();
        store.set_active(&name).unwrap();
    }

    let store = ProjectStore::open(&path).unwrap();
    let project = store.load(&store.active().unwrap()).unwrap();

    assert_eq!(project.placements, vec![place(1, 0.25, 0.75)]);
    assert_eq!(loaded(&project).placements(), &[place(1, 0.25, 0.75)]);
}

// @req US-020, FR-034
#[test]
fn a_fixture_is_placed_moved_and_taken_off_the_plan() {
    let mut engine = loaded(&gala());

    engine.set_placement(place(2, 0.5, 0.5)).unwrap();
    engine.set_placement(place(1, 0.1, 0.2)).unwrap();
    assert_eq!(
        engine.placements(),
        &[place(1, 0.1, 0.2), place(2, 0.5, 0.5)]
    );

    engine.remove_placement(FixtureId(1)).unwrap();
    assert_eq!(engine.placements(), &[place(2, 0.5, 0.5)]);
    assert!(engine.remove_placement(FixtureId(1)).is_err());
}

// @req US-020, FR-034
#[test]
fn a_place_outside_the_plan_is_kept_on_its_edge_and_unknown_fixtures_are_refused() {
    let mut engine = loaded(&gala());

    engine.set_placement(place(2, 1.5, -0.2)).unwrap();
    assert_eq!(engine.placements()[1], place(2, 1.0, 0.0));
    assert!(engine.set_placement(place(9, 0.5, 0.5)).is_err());
    assert!(engine.set_placement(place(2, f32::NAN, 0.5)).is_err());
}

// @req US-020, FR-034
#[test]
fn a_placement_is_in_the_state_of_every_device() {
    let running = engine::spawn(loaded(&gala()), Output::new().unwrap());
    let state = running.handle().state();

    running.send(Command::SetPlacement {
        placement: place(2, 0.5, 0.25),
    });

    let deadline = Instant::now() + Duration::from_secs(2);
    let mut seen = Vec::new();
    while Instant::now() < deadline {
        seen = state.borrow().placements.clone();
        if seen.len() == 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    running.stop();
    assert_eq!(seen, vec![place(1, 0.25, 0.75), place(2, 0.5, 0.25)]);
}
