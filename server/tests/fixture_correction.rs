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

// @req US-084, FR-181
#[test]
fn a_correction_that_ends_a_fixture_beyond_channel_512_names_it_and_waits_for_confirmation() {
    let mut engine = engine_with(&project("Gala", &spot(&[Red, Green, Blue]), &[510]));
    let longer = spot(&[Intensity, Red, Green, Blue]);

    let outcome = engine.correct_fixture_type(longer.clone(), false);

    assert_eq!(
        outcome,
        Ok(Correction::Confirm {
            fixtures: vec!["Spot 1".into()]
        })
    );
    assert_eq!(
        engine.fixture_types()[0].modes[0].channels,
        vec![Red, Green, Blue]
    );

    let confirmed = engine.correct_fixture_type(longer, true);

    assert_eq!(confirmed, Ok(Correction::Applied));
    assert_eq!(
        engine.fixture_types()[0].modes[0].channels,
        vec![Intensity, Red, Green, Blue]
    );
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

fn club_bar() -> FixtureType {
    FixtureType {
        manufacturer: "Own".into(),
        name: "Club Bar".into(),
        modes: vec![mode("4ch", &[Intensity, Red, Green, Blue])],
        source: Source::Created,
        ..Default::default()
    }
}

// @req US-085, FR-183
#[test]
fn a_deleted_own_type_leaves_the_library_but_not_the_projects_that_use_it() {
    let mut store = store();
    store
        .import(project("Club", &club_bar(), &[1]), Outputs::FromFile, None)
        .unwrap();
    store.save_fixture_type(&club_bar()).unwrap();
    assert!(
        store.library().contains(&club_bar()),
        "Club Bar was not saved"
    );

    store
        .delete_fixture_type("Own", "Club Bar", None)
        .expect("deleted");

    assert!(!store.library().iter().any(|t| t.name == "Club Bar"));
    let club = store.load("Club").unwrap();
    assert_eq!(club.fixture_types, vec![club_bar()]);
    assert_eq!(club.fixtures[0].channels, vec![Intensity, Red, Green, Blue]);
}

// @req US-085, FR-183
#[test]
fn a_built_in_type_cannot_be_deleted() {
    let mut store = store();
    let builtin = library::builtin().remove(0);

    let result = store.delete_fixture_type(
        &builtin.manufacturer,
        &builtin.name,
        builtin.version.as_deref(),
    );

    assert!(result.is_err(), "a built-in type was deleted");
    assert!(store.library().contains(&builtin));
}
