// Changing the patch settings of several fixtures in one step (US-094, US-095).

use crate::common;

use std::time::{Duration, Instant};

use common::fixture_type;
use dmx_studio::engine::{
    self, AddressRun, Attribute, Command, EditRefusal, Engine, Fixture, FixtureEdit, FixtureId,
    FixtureType, Mode,
};
use dmx_studio::output::Output;
use dmx_studio::web::ClientMessage;

/// A moving head with an 8-channel and a 16-channel mode.
fn spot() -> FixtureType {
    FixtureType {
        name: "Spot".into(),
        modes: [8, 16]
            .into_iter()
            .map(|n| Mode {
                name: format!("{n}ch"),
                channels: vec![Attribute::Intensity; n],
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn dimmer() -> FixtureType {
    fixture_type("Dimmer", &[Attribute::Intensity])
}

fn types() -> Vec<FixtureType> {
    vec![spot(), dimmer()]
}

/// Adds spots in `mode` at the given universes and addresses, named S1, S2, ...
fn spots(engine: &mut Engine, mode: &str, at: &[(u16, u16)]) -> Vec<FixtureId> {
    at.iter()
        .enumerate()
        .map(|(i, &(universe, address))| {
            engine
                .add_fixture(&format!("S{}", i + 1), &spot(), mode, universe, address)
                .unwrap()
        })
        .collect()
}

/// Four 16-channel spots A, B, C, D in universe 1. They are added to the show
/// in the order D, C, B, A, so that the order of selection, A, B, C, D, is not
/// the order of the show.
fn row(engine: &mut Engine) -> Vec<FixtureId> {
    let mut ids: Vec<FixtureId> = [("D", 400), ("C", 300), ("B", 200), ("A", 100)]
        .into_iter()
        .map(|(name, address)| {
            engine
                .add_fixture(name, &spot(), "16ch", 1, address)
                .unwrap()
        })
        .collect();
    ids.reverse();
    ids
}

fn fixture(engine: &Engine, id: FixtureId) -> Fixture {
    engine
        .fixtures()
        .iter()
        .find(|f| f.id == id)
        .cloned()
        .expect("fixture in the show")
}

fn addresses(engine: &Engine, ids: &[FixtureId]) -> Vec<u16> {
    ids.iter().map(|&id| fixture(engine, id).address).collect()
}

fn addresses_from(start: u16, gap: u16) -> FixtureEdit {
    FixtureEdit {
        addresses: Some(AddressRun { start, gap }),
        ..FixtureEdit::default()
    }
}

// @req US-094, FR-220
#[test]
fn a_changed_universe_is_set_on_every_selected_fixture_and_nothing_else_changes() {
    let mut engine = Engine::new();
    let ids = spots(
        &mut engine,
        "16ch",
        &[(1, 1), (1, 17), (1, 33), (2, 49), (2, 65), (2, 81)],
    );
    let before = engine.fixtures().to_vec();
    let edit = FixtureEdit {
        universe: Some(2),
        ..FixtureEdit::default()
    };

    engine
        .edit_fixtures(&ids, &edit, &types(), false)
        .expect("change applied");

    for (old, new) in before.iter().zip(engine.fixtures()) {
        assert_eq!(new.universe, 2, "universe of {}", old.name);
        assert_eq!(
            (&new.name, &new.mode, new.address, &new.channels),
            (&old.name, &old.mode, old.address, &old.channels),
            "other settings of {}",
            old.name
        );
    }
}

// @req US-094, FR-220
#[test]
fn a_changed_mode_gives_every_selected_fixture_the_channels_of_that_mode() {
    let mut engine = Engine::new();
    let ids = spots(&mut engine, "8ch", &[(1, 1), (1, 17), (1, 33)]);
    let edit = FixtureEdit {
        mode: Some("16ch".into()),
        ..FixtureEdit::default()
    };

    engine
        .edit_fixtures(&ids, &edit, &types(), false)
        .expect("change applied");

    for f in engine.fixtures() {
        assert_eq!(f.mode, "16ch", "mode of {}", f.name);
        assert_eq!(f.channels.len(), 16, "channels of {}", f.name);
    }
    assert_eq!(addresses(&engine, &ids), vec![1, 17, 33]);
}

// @req US-094, FR-220
#[test]
fn a_new_name_for_one_selected_fixture_renames_only_that_fixture() {
    let mut engine = Engine::new();
    let ids = spots(&mut engine, "16ch", &[(1, 1), (1, 17), (1, 33)]);
    let edit = FixtureEdit {
        name: Some("Centre".into()),
        ..FixtureEdit::default()
    };

    engine
        .edit_fixtures(&ids[1..2], &edit, &types(), false)
        .expect("change applied");

    let names: Vec<_> = engine.fixtures().iter().map(|f| f.name.clone()).collect();
    assert_eq!(names, vec!["S1", "Centre", "S3"]);
}

// @req US-094, FR-221
#[test]
fn the_mode_of_fixtures_of_different_types_is_not_changed() {
    let mut engine = Engine::new();
    let head = engine.add_fixture("Head", &spot(), "8ch", 1, 1).unwrap();
    let dim = engine
        .add_fixture("Dim", &dimmer(), "Standard", 1, 20)
        .unwrap();
    let before = engine.fixtures().to_vec();
    let edit = FixtureEdit {
        mode: Some("16ch".into()),
        ..FixtureEdit::default()
    };

    let result = engine.edit_fixtures(&[head, dim], &edit, &types(), false);

    assert_eq!(result, Err(EditRefusal::DifferentTypes));
    assert_eq!(engine.fixtures(), &before[..], "no fixture changed");
}

// @req US-094, FR-222
#[test]
fn a_mode_that_does_not_fit_one_fixture_changes_none_and_names_that_fixture() {
    let mut engine = Engine::new();
    let ids = spots(
        &mut engine,
        "8ch",
        &[(1, 1), (1, 17), (1, 33), (1, 49), (1, 65), (1, 500)],
    );
    let before = engine.fixtures().to_vec();
    let edit = FixtureEdit {
        mode: Some("16ch".into()),
        ..FixtureEdit::default()
    };

    let result = engine.edit_fixtures(&ids, &edit, &types(), false);

    assert_eq!(result, Err(EditRefusal::BeyondLastChannel(vec![ids[5]])));
    assert_eq!(engine.fixtures(), &before[..], "no fixture changed");
}

// @req US-095, FR-529
#[test]
fn start_address_1_with_gap_0_patches_the_row_back_to_back_in_the_order_of_selection() {
    let mut engine = Engine::new();
    let ids = row(&mut engine);

    engine
        .edit_fixtures(&ids, &addresses_from(1, 0), &types(), false)
        .expect("change applied");

    assert_eq!(addresses(&engine, &ids), vec![1, 17, 33, 49]);
}

// @req US-095, FR-529
#[test]
fn start_address_101_with_gap_4_leaves_4_channels_between_the_fixtures() {
    let mut engine = Engine::new();
    let ids = row(&mut engine);

    engine
        .edit_fixtures(&ids, &addresses_from(101, 4), &types(), false)
        .expect("change applied");

    assert_eq!(addresses(&engine, &ids), vec![101, 121, 141, 161]);
}

// @req US-095, FR-222
#[test]
fn a_row_that_would_extend_beyond_channel_512_changes_none_and_names_the_fixtures() {
    let mut engine = Engine::new();
    let ids = row(&mut engine);

    let result = engine.edit_fixtures(&ids, &addresses_from(470, 0), &types(), false);

    // 470, 486, 502 and 518: C and D would end beyond channel 512.
    assert_eq!(
        result,
        Err(EditRefusal::BeyondLastChannel(vec![ids[2], ids[3]]))
    );
    assert_eq!(addresses(&engine, &ids), vec![100, 200, 300, 400]);
}

// @req US-095, FR-530
#[test]
fn a_name_ending_with_a_number_is_counted_up_in_the_order_of_selection() {
    let mut engine = Engine::new();
    let ids = row(&mut engine);
    let edit = FixtureEdit {
        name: Some("Spot 1".into()),
        ..FixtureEdit::default()
    };

    engine
        .edit_fixtures(&ids, &edit, &types(), false)
        .expect("change applied");

    let names: Vec<_> = ids.iter().map(|&id| fixture(&engine, id).name).collect();
    assert_eq!(names, vec!["Spot 1", "Spot 2", "Spot 3", "Spot 4"]);
}

// @req FR-530
#[test]
fn numbering_counts_on_from_the_number_the_name_ends_with() {
    let mut engine = Engine::new();
    let ids = spots(&mut engine, "16ch", &[(1, 1), (1, 17), (1, 33)]);
    let edit = FixtureEdit {
        name: Some("Wash 9".into()),
        ..FixtureEdit::default()
    };

    engine
        .edit_fixtures(&ids, &edit, &types(), false)
        .expect("change applied");

    let names: Vec<_> = engine.fixtures().iter().map(|f| f.name.clone()).collect();
    assert_eq!(names, vec!["Wash 9", "Wash 10", "Wash 11"]);
}

// @req US-141, FR-530
#[test]
fn a_name_without_a_number_is_numbered_from_1_on_a_selection() {
    let mut engine = Engine::new();
    let ids = spots(&mut engine, "16ch", &[(1, 1), (1, 17)]);
    let edit = FixtureEdit {
        name: Some("Wash".into()),
        ..FixtureEdit::default()
    };

    engine
        .edit_fixtures(&ids, &edit, &types(), false)
        .expect("change applied");

    let names: Vec<_> = engine.fixtures().iter().map(|f| f.name.clone()).collect();
    assert_eq!(names, vec!["Wash 1", "Wash 2"]);
}

// @req US-095, FR-002
#[test]
fn a_row_that_overlaps_another_fixture_names_both_and_changes_nothing_unconfirmed() {
    let mut engine = Engine::new();
    let ids = row(&mut engine);
    let other = engine
        .add_fixture("Dim", &dimmer(), "Standard", 1, 20)
        .unwrap();

    let result = engine.edit_fixtures(&ids, &addresses_from(1, 0), &types(), false);

    // B gets 17 to 32, which contains the dimmer at 20.
    let Err(EditRefusal::Overlaps(mut named)) = result else {
        panic!("expected an overlap, got {result:?}");
    };
    named.sort();
    let mut expected = vec![ids[1], other];
    expected.sort();
    assert_eq!(named, expected);
    assert_eq!(addresses(&engine, &ids), vec![100, 200, 300, 400]);
}

// @req US-095, FR-002
#[test]
fn a_confirmed_row_that_overlaps_another_fixture_is_applied() {
    let mut engine = Engine::new();
    let ids = row(&mut engine);
    engine
        .add_fixture("Dim", &dimmer(), "Standard", 1, 20)
        .unwrap();

    engine
        .edit_fixtures(&ids, &addresses_from(1, 0), &types(), true)
        .expect("change applied after confirmation");

    assert_eq!(addresses(&engine, &ids), vec![1, 17, 33, 49]);
}

// @req FR-002, FR-529
#[test]
fn the_old_addresses_of_the_selected_fixtures_do_not_count_as_an_overlap() {
    let mut engine = Engine::new();
    let ids = spots(&mut engine, "16ch", &[(1, 1), (1, 17), (1, 33), (1, 49)]);

    engine
        .edit_fixtures(&ids, &addresses_from(17, 0), &types(), false)
        .expect("change applied without confirmation");

    assert_eq!(addresses(&engine, &ids), vec![17, 33, 49, 65]);
}

// @req FR-002
#[test]
fn a_universe_change_onto_another_fixture_needs_confirmation() {
    let mut engine = Engine::new();
    let ids = spots(&mut engine, "16ch", &[(1, 1)]);
    let other = engine
        .add_fixture("Dim", &dimmer(), "Standard", 2, 5)
        .unwrap();
    let edit = FixtureEdit {
        universe: Some(2),
        ..FixtureEdit::default()
    };

    let result = engine.edit_fixtures(&ids, &edit, &types(), false);

    let Err(EditRefusal::Overlaps(mut named)) = result else {
        panic!("expected an overlap, got {result:?}");
    };
    named.sort();
    assert_eq!(named, vec![ids[0], other]);
    assert_eq!(fixture(&engine, ids[0]).universe, 1, "nothing changed");
}

// @req US-095, FR-529, FR-530
#[test]
fn every_device_sees_a_row_patched_by_a_device() {
    let mut engine = Engine::new();
    let ids = row(&mut engine);
    let running = engine::spawn(engine, Output::new().unwrap());
    let state = running.handle().state();
    let json = format!(
        r#"{{"type":"EditFixtures","fixtures":[{}],
            "edit":{{"name":"Spot 1","mode":null,"universe":null,
                     "addresses":{{"start":1,"gap":0}}}},
            "confirmed":false}}"#,
        ids.iter()
            .map(|id| id.0.to_string())
            .collect::<Vec<_>>()
            .join(",")
    );
    let message: ClientMessage = serde_json::from_str(&json).expect("message parses");

    running.send(Command::try_from(message).expect("engine command"));
    let patched = |ids: &[FixtureId]| {
        let s = state.borrow().clone();
        ids.iter()
            .map(|id| {
                let f = s.fixtures.iter().find(|f| f.fixture.id == *id).unwrap();
                (f.fixture.name.clone(), f.fixture.address)
            })
            .collect::<Vec<_>>()
    };
    let expected: Vec<(String, u16)> = vec![
        ("Spot 1".into(), 1),
        ("Spot 2".into(), 17),
        ("Spot 3".into(), 33),
        ("Spot 4".into(), 49),
    ];
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline && patched(&ids) != expected {
        std::thread::sleep(Duration::from_millis(10));
    }

    assert_eq!(patched(&ids), expected);
    running.stop();
}
