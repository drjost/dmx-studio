// Correcting and deleting fixture types (US-084, US-085; Q-122).

mod common;

use std::time::{Duration, Instant};

use common::temp_path;
use dmx_studio::engine::Attribute::{Blue, Green, Intensity, Red};
use dmx_studio::engine::{
    Attribute, Correction, Engine, Fixture, FixtureId, FixtureType, Mode, Percent, Source,
};
use dmx_studio::library;
use dmx_studio::projects::{Outputs, Project};
use dmx_studio::store::ProjectStore;

fn mode(name: &str, channels: &[Attribute]) -> Mode {
    Mode {
        name: name.into(),
        channels: channels.to_vec(),
        ..Default::default()
    }
}

/// "Lumo Spot 60" with the one mode "RGB" of the given channels.
fn spot(channels: &[Attribute]) -> FixtureType {
    FixtureType {
        manufacturer: "Lumo".into(),
        name: "Spot 60".into(),
        modes: vec![mode("RGB", channels)],
        ..Default::default()
    }
}

/// A project named `name` with a fixture of `fixture_type` at each address
/// of universe 1.
fn project(name: &str, fixture_type: &FixtureType, addresses: &[u16]) -> Project {
    let channels = fixture_type.modes[0].channels.clone();
    Project {
        name: name.into(),
        fixture_types: vec![fixture_type.clone()],
        fixtures: addresses
            .iter()
            .zip(1..)
            .map(|(&address, id)| Fixture {
                id: FixtureId(id),
                name: format!("Spot {id}"),
                type_name: fixture_type.name.clone(),
                mode: fixture_type.modes[0].name.clone(),
                universe: 1,
                address,
                channels: channels.clone(),
            })
            .collect(),
        ..Project::default()
    }
}

fn engine_with(project: &Project) -> Engine {
    let mut engine = Engine::new();
    engine
        .load_project(project, Instant::now(), Duration::ZERO)
        .unwrap();
    engine
}

fn ids(engine: &Engine) -> Vec<FixtureId> {
    engine.fixtures().iter().map(|f| f.id).collect()
}

fn channel_counts(engine: &Engine) -> Vec<usize> {
    engine.fixtures().iter().map(|f| f.channels.len()).collect()
}

// @req US-084, FR-180
#[test]
fn a_correction_applies_to_every_fixture_of_the_type_and_marks_it_changed() {
    let mut engine = engine_with(&project("Gala", &spot(&[Red, Green, Blue]), &[1, 4, 7, 10]));

    let outcome = engine.correct_fixture_type(spot(&[Green, Red, Blue]), false);

    assert_eq!(outcome, Ok(Correction::Applied));
    let all = ids(&engine);
    engine.set(&all, Red, Percent(100.0));
    let values = engine.frame().universe(1);
    for address in [1usize, 4, 7, 10] {
        assert_eq!(values[address - 1], 0, "green at {address}");
        assert_eq!(values[address], 255, "red at {}", address + 1);
    }
    let corrected = &engine.fixture_types()[0];
    assert_eq!(corrected.modes[0].channels, vec![Green, Red, Blue]);
    assert!(corrected.changed, "the type is not marked as changed");
}

// @req US-084, FR-180, FR-181
#[test]
fn a_longer_mode_that_overlaps_no_other_fixture_is_applied_at_once() {
    let eight = [Intensity, Red, Green, Blue, Intensity, Red, Green, Blue];
    let mut engine = engine_with(&project("Gala", &spot(&eight), &[1, 20]));
    let mut ten = eight.to_vec();
    ten.extend([Red, Green]);

    let outcome = engine.correct_fixture_type(spot(&ten), false);

    assert_eq!(outcome, Ok(Correction::Applied));
    assert_eq!(channel_counts(&engine), vec![10, 10]);
}

// @req US-084, FR-181
#[test]
fn a_correction_that_makes_fixtures_overlap_names_them_and_waits_for_confirmation() {
    let eight = [Intensity, Red, Green, Blue, Intensity, Red, Green, Blue];
    let mut engine = engine_with(&project("Gala", &spot(&eight), &[1, 9]));
    let mut ten = eight.to_vec();
    ten.extend([Red, Green]);

    let outcome = engine.correct_fixture_type(spot(&ten), false);

    let Ok(Correction::Confirm { mut fixtures }) = outcome else {
        panic!("no confirmation asked: {outcome:?}");
    };
    fixtures.sort();
    assert_eq!(fixtures, vec!["Spot 1", "Spot 2"]);
    assert_eq!(
        channel_counts(&engine),
        vec![8, 8],
        "applied before confirmation"
    );

    let confirmed = engine.correct_fixture_type(spot(&ten), true);

    assert_eq!(confirmed, Ok(Correction::Applied));
    assert_eq!(channel_counts(&engine), vec![10, 10]);
}

// Verifies FR-227; its marker follows once FR-227 is on main.
// @req US-084
#[test]
fn a_correction_that_ends_a_fixture_beyond_channel_512_is_refused_naming_it() {
    let mut engine = engine_with(&project("Gala", &spot(&[Red, Green, Blue]), &[510]));
    let longer = spot(&[Intensity, Red, Green, Blue]);

    let outcome = engine.correct_fixture_type(longer, false);

    let Err(error) = outcome else {
        panic!("not refused: {outcome:?}");
    };
    assert!(
        error.0.contains("Spot 1"),
        "the fixture is not named: {error}"
    );
    assert_eq!(
        engine.fixture_types()[0].modes[0].channels,
        vec![Red, Green, Blue],
        "the type changed"
    );
    assert!(
        !engine.fixture_types()[0].changed,
        "the type is marked as changed"
    );
    assert_eq!(channel_counts(&engine), vec![3]);
}

// Verifies FR-227; its marker follows once FR-227 is on main.
// @req US-084
#[test]
fn a_confirmation_does_not_apply_a_correction_beyond_channel_512() {
    let mut engine = engine_with(&project("Gala", &spot(&[Red, Green, Blue]), &[510]));

    let outcome = engine.correct_fixture_type(spot(&[Intensity, Red, Green, Blue]), true);

    assert!(outcome.is_err(), "applied: {outcome:?}");
    assert_eq!(
        engine.fixture_types()[0].modes[0].channels,
        vec![Red, Green, Blue]
    );
}

// Verifies FR-227 too; its marker follows once FR-227 is on main.
// @req US-084, FR-181
#[test]
fn a_correction_that_makes_fixtures_overlap_and_one_end_beyond_512_is_refused_naming_that_one() {
    let eight = [Intensity, Red, Green, Blue, Intensity, Red, Green, Blue];
    let mut engine = engine_with(&project("Gala", &spot(&eight), &[1, 9, 503]));
    let mut ten = eight.to_vec();
    ten.extend([Red, Green]);

    let outcome = engine.correct_fixture_type(spot(&ten), false);

    let Err(error) = outcome else {
        panic!("not refused: {outcome:?}");
    };
    assert!(
        error.0.contains("Spot 3"),
        "the fixture is not named: {error}"
    );
    assert_eq!(channel_counts(&engine), vec![8, 8, 8]);
}

fn store() -> ProjectStore {
    ProjectStore::open(&temp_path("fixture-correction").with_extension("db")).unwrap()
}

// @req US-084, FR-184
#[test]
fn a_correction_saved_to_the_library_is_an_own_version_beside_the_unchanged_original() {
    let mut store = store();
    store.create("Concert").unwrap();
    let original = library::builtin()
        .into_iter()
        .find(|t| t.modes.iter().any(|m| m.channels.len() >= 2))
        .expect("a built-in type with two channels");
    let mut corrected = original.clone();
    corrected.modes[0].channels.swap(0, 1);
    corrected.changed = true;

    store.save_own_version(&corrected).expect("saved");

    let library = store.library();
    assert!(library.contains(&original), "the original changed");
    assert!(library.contains(&corrected), "the own version is missing");
    assert!(store.load("Concert").unwrap().fixture_types.is_empty());
}

// @req US-084, FR-184
#[test]
fn a_second_own_version_of_a_type_replaces_the_first() {
    let mut store = store();
    let original = library::builtin()
        .into_iter()
        .find(|t| t.modes.iter().any(|m| m.channels.len() >= 2))
        .expect("a built-in type with two channels");
    let mut first = original.clone();
    first.modes[0].channels.swap(0, 1);
    first.changed = true;
    let mut second = first.clone();
    second.modes[0].channels.reverse();
    store.save_own_version(&first).expect("first saved");

    store.save_own_version(&second).expect("second saved");

    let library = store.library();
    let own: Vec<&FixtureType> = library.iter().filter(|t| t.key() == second.key()).collect();
    assert_eq!(own, vec![&second], "not exactly the second own version");
    assert!(library.contains(&original), "the original changed");
}

fn club_bar() -> FixtureType {
    FixtureType {
        manufacturer: "Own".into(),
        name: "Club Bar".into(),
        modes: vec![mode("4ch", &[Intensity, Red, Green, Blue])],
        source: Source::Created,
        ..Default::default()
    }
}

/// A store with "Club" using Club Bar, Club Bar in the library and the
/// empty project "Other" active.
fn store_with_club_bar() -> ProjectStore {
    let mut store = store();
    store
        .import(project("Club", &club_bar(), &[1]), Outputs::FromFile, None)
        .unwrap();
    store.create("Other").unwrap();
    store.set_active("Other").unwrap();
    store.save_fixture_type(&club_bar()).unwrap();
    assert!(
        store.library().contains(&club_bar()),
        "Club Bar was not saved"
    );
    store
}

// @req US-085, FR-183
#[test]
fn a_deleted_own_type_leaves_the_library_but_not_the_projects_that_use_it() {
    let mut store = store_with_club_bar();

    store
        .delete_fixture_type(&club_bar().key())
        .expect("deleted");

    assert!(!store.library().iter().any(|t| t.name == "Club Bar"));
    let club = store.load("Club").unwrap();
    assert_eq!(club.fixture_types, vec![club_bar()]);
    assert_eq!(club.fixtures[0].channels, vec![Intensity, Red, Green, Blue]);
}

// @req US-085, FR-183
#[test]
fn an_own_type_that_a_fixture_of_the_active_project_uses_is_not_deleted() {
    let mut store = store_with_club_bar();
    store.set_active("Club").unwrap();

    let result = store.delete_fixture_type(&club_bar().key());

    assert!(result.is_err(), "deleted while the active project uses it");
    assert!(store.library().contains(&club_bar()));
}

// @req US-085, FR-183
#[test]
fn deleting_an_own_version_keeps_its_original() {
    let mut store = store();
    let original = library::builtin()
        .into_iter()
        .find(|t| t.modes.iter().any(|m| m.channels.len() >= 2))
        .expect("a built-in type with two channels");
    let mut own = original.clone();
    own.modes[0].channels.swap(0, 1);
    own.changed = true;
    store.save_own_version(&own).unwrap();
    assert!(
        store.library().contains(&own),
        "the own version was not saved"
    );

    store.delete_fixture_type(&own.key()).expect("deleted");

    let library = store.library();
    assert!(!library.contains(&own), "the own version is still there");
    assert!(library.contains(&original), "the original is gone");
}

// @req US-085, FR-183
#[test]
fn a_built_in_type_cannot_be_deleted() {
    let mut store = store();
    let builtin = library::builtin().remove(0);

    let result = store.delete_fixture_type(&builtin.key());

    assert!(result.is_err(), "a built-in type was deleted");
    assert!(store.library().contains(&builtin));
}
