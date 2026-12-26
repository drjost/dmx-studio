// Duplicating fixtures in Setup on the server: the copies get the type, mode,
// settings and groups of their originals at the addresses and names the
// client found (FR-306, FR-311), all of them or none (FR-309), and scenes and
// palettes stay as they are (FR-712).

use crate::common;

use std::time::{Duration, Instant};

use common::fixture_type;
use dmx_studio::engine::{
    self, Attribute, Command, Engine, FixtureCopy, FixtureEdit, FixtureId, FixtureType, Percent,
};
use dmx_studio::output::Output;
use dmx_studio::web::ClientMessage;

fn head() -> FixtureType {
    fixture_type(
        "Spot",
        &[Attribute::Pan, Attribute::Tilt, Attribute::Intensity],
    )
}

fn copy(of: FixtureId, name: &str, universe: u16, address: u16) -> FixtureCopy {
    FixtureCopy {
        of,
        name: name.into(),
        universe,
        address,
    }
}

fn groups_of(engine: &Engine, id: FixtureId) -> Vec<String> {
    engine
        .groups()
        .iter()
        .filter(|g| g.fixtures.contains(&id))
        .map(|g| g.name.clone())
        .collect()
}

// @req FR-712
#[test]
fn a_copy_gets_type_mode_settings_and_groups_of_its_original() {
    let mut engine = Engine::new();
    let spot = engine
        .add_fixture("Spot 1", &head(), "Standard", 1, 1)
        .unwrap();
    engine
        .edit_fixtures(
            &[spot],
            &FixtureEdit {
                invert_pan: Some(true),
                swap: Some(true),
                ..FixtureEdit::default()
            },
            &[head()],
            false,
        )
        .unwrap();
    engine.save_group("Front", &[spot]).unwrap();

    let ids = engine
        .duplicate_fixtures(&[copy(spot, "Spot 2", 1, 4)])
        .expect("duplicated");

    assert_eq!(ids.len(), 1);
    let original = engine
        .fixtures()
        .iter()
        .find(|f| f.id == spot)
        .unwrap()
        .clone();
    let made = engine
        .fixtures()
        .iter()
        .find(|f| f.id == ids[0])
        .unwrap()
        .clone();
    assert_eq!(made.name, "Spot 2");
    assert_eq!((made.universe, made.address), (1, 4));
    assert_eq!(made.type_name, original.type_name);
    assert_eq!(made.mode, original.mode);
    assert_eq!(made.channels, original.channels);
    assert!(made.invert_pan && !made.invert_tilt && made.swap);
    assert_eq!(groups_of(&engine, ids[0]), vec!["Front"]);
    let front = engine.groups().iter().find(|g| g.name == "Front").unwrap();
    assert_eq!(front.fixtures, vec![spot, ids[0]], "after its fixtures");
}

// @req FR-712
#[test]
fn several_copies_are_added_in_one_step_and_scenes_stay_as_they_are() {
    let mut engine = Engine::new();
    let a = engine
        .add_fixture("Spot 1", &head(), "Standard", 1, 1)
        .unwrap();
    let b = engine
        .add_fixture("Spot 2", &head(), "Standard", 1, 10)
        .unwrap();
    engine.set(&[a, b], Attribute::Intensity, Percent(80.0));
    engine.save_scene("Look", &[a, b], Duration::ZERO).unwrap();
    let scene_before = format!("{:?}", engine.scenes());
    let palettes_before = format!("{:?}", engine.palettes());

    let ids = engine
        .duplicate_fixtures(&[copy(a, "Spot 3", 1, 4), copy(b, "Spot 4", 1, 13)])
        .expect("duplicated");

    assert_eq!(ids.len(), 2);
    assert_eq!(engine.fixtures().len(), 4);
    assert_eq!(format!("{:?}", engine.scenes()), scene_before);
    assert_eq!(format!("{:?}", engine.palettes()), palettes_before);
    assert!(
        groups_of(&engine, ids[0]).is_empty(),
        "no group, as the original"
    );
}

// @req FR-712, FR-309
#[test]
fn copies_that_do_not_fit_add_none_and_name_the_one_that_does_not_fit() {
    let mut engine = Engine::new();
    let a = engine
        .add_fixture("Spot 1", &head(), "Standard", 1, 1)
        .unwrap();
    engine
        .add_fixture("Spot 2", &head(), "Standard", 1, 10)
        .unwrap();

    let overlap = engine.duplicate_fixtures(&[copy(a, "Spot 3", 1, 4), copy(a, "Spot 4", 1, 9)]);
    let beyond = engine.duplicate_fixtures(&[copy(a, "Spot 5", 1, 511)]);
    let unknown = engine.duplicate_fixtures(&[copy(FixtureId(99), "Ghost", 1, 100)]);

    assert!(overlap.expect_err("refused").0.contains("Spot 4"));
    assert!(beyond.expect_err("refused").0.contains("Spot 5"));
    assert!(unknown.is_err());
    assert_eq!(engine.fixtures().len(), 2, "none added");
}

// @req FR-712
#[test]
fn every_device_sees_the_copies_of_one_duplicate_message() {
    let mut start = Engine::new();
    let spot = start
        .add_fixture("Spot 1", &head(), "Standard", 1, 1)
        .unwrap();
    start.save_group("Front", &[spot]).unwrap();
    let running = engine::spawn(start, Output::new().unwrap());
    let state = running.handle().state();
    let message: ClientMessage = serde_json::from_str(&format!(
        r#"{{"type":"DuplicateFixtures","fixtures":[
            {{"of":{},"name":"Spot 2","universe":1,"address":4}}]}}"#,
        spot.0
    ))
    .expect("message parses");

    running.send(Command::try_from(message).expect("engine command"));
    let begun = Instant::now();
    let seen = loop {
        let s = state.borrow().clone();
        if s.fixtures.len() == 2 || begun.elapsed() > Duration::from_secs(2) {
            break s;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    running.stop();

    assert_eq!(seen.fixtures.len(), 2, "copy added");
    let made = &seen.fixtures[1].fixture;
    assert_eq!((made.name.as_str(), made.address), ("Spot 2", 4));
    let front = seen.groups.iter().find(|g| g.name == "Front").unwrap();
    assert_eq!(front.fixtures, vec![spot, made.id]);
}
