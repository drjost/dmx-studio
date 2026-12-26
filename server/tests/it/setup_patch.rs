// The Setup screen of UI concept 2 on the server: adding queued fixtures in
// one step, one group per fixture, removing fixtures, consecutive addresses
// and numbered names in address order, and the library search (US-130 to
// US-141).

use crate::common;

use std::time::{Duration, Instant};

use common::fixture_type;
use dmx_studio::engine::{
    self, AddressRun, Animation, Attribute, Command, Engine, FixtureEdit, FixtureId, FixtureKey,
    FixtureType, Layer, NewFixture, Pattern, Percent, Shape, Spread, Target,
};
use dmx_studio::library::Library;
use dmx_studio::output::Output;
use dmx_studio::web::ClientMessage;

fn par() -> FixtureType {
    FixtureType {
        manufacturer: "Astera".into(),
        ..fixture_type(
            "AX1",
            &[
                Attribute::Intensity,
                Attribute::Red,
                Attribute::Green,
                Attribute::Blue,
            ],
        )
    }
}

fn dimmer() -> FixtureType {
    fixture_type("Dimmer", &[Attribute::Intensity])
}

fn types() -> Vec<FixtureType> {
    vec![par(), dimmer()]
}

fn new(name: &str, type_name: &str, universe: u16, address: u16) -> NewFixture {
    NewFixture {
        name: name.into(),
        type_name: type_name.into(),
        mode: "Standard".into(),
        universe,
        address,
        key: None,
    }
}

fn names(engine: &Engine) -> Vec<String> {
    engine.fixtures().iter().map(|f| f.name.clone()).collect()
}

fn members(engine: &Engine, group: &str) -> Vec<FixtureId> {
    engine
        .groups()
        .iter()
        .find(|g| g.name == group)
        .unwrap_or_else(|| panic!("group {group} exists"))
        .fixtures
        .clone()
}

fn groups_of(engine: &Engine, id: FixtureId) -> Vec<String> {
    engine
        .groups()
        .iter()
        .filter(|g| g.fixtures.contains(&id))
        .map(|g| g.name.clone())
        .collect()
}

// @req US-132, FR-305
#[test]
fn queued_fixtures_are_added_in_one_step_in_click_order() {
    let mut engine = Engine::new();

    let ids = engine
        .add_fixtures(
            &[
                new("AX1 1", "AX1", 1, 1),
                new("Dimmer 1", "Dimmer", 1, 5),
                new("AX1 2", "AX1", 1, 6),
            ],
            &types(),
            None,
        )
        .expect("added");

    assert_eq!(ids.len(), 3);
    assert_eq!(names(&engine), vec!["AX1 1", "Dimmer 1", "AX1 2"]);
    let addresses: Vec<u16> = engine.fixtures().iter().map(|f| f.address).collect();
    assert_eq!(addresses, vec![1, 5, 6]);
}

// @req US-132, FR-308, FR-309
#[test]
fn a_batch_that_overlaps_a_fixture_adds_none_and_names_the_one_that_does_not_fit() {
    let mut engine = Engine::new();
    engine
        .add_fixture("Old", &dimmer(), "Standard", 1, 10)
        .unwrap();

    let result = engine.add_fixtures(
        &[new("AX1 1", "AX1", 1, 1), new("AX1 2", "AX1", 1, 8)],
        &types(),
        None,
    );

    let error = result.expect_err("refused").0;
    assert!(error.contains("AX1 2"), "names the fixture: {error}");
    assert_eq!(names(&engine), vec!["Old"], "none added");
}

// @req US-132, FR-308, FR-309
#[test]
fn a_batch_whose_fixtures_overlap_each_other_or_end_after_512_adds_none() {
    let mut engine = Engine::new();

    let overlap = engine.add_fixtures(
        &[new("A", "AX1", 1, 1), new("B", "AX1", 1, 3)],
        &types(),
        None,
    );
    let beyond = engine.add_fixtures(&[new("C", "AX1", 1, 510)], &types(), None);

    assert!(overlap.expect_err("refused").0.contains('B'));
    assert!(beyond.expect_err("refused").0.contains('C'));
    assert!(engine.fixtures().is_empty());
}

// @req US-133, FR-310, FR-312
#[test]
fn added_fixtures_go_into_an_existing_group_after_its_fixtures() {
    let mut engine = Engine::new();
    let old = engine
        .add_fixture("Old", &dimmer(), "Standard", 1, 1)
        .unwrap();
    engine.save_group("Front", &[old]).unwrap();

    let ids = engine
        .add_fixtures(&[new("AX1 1", "AX1", 1, 2)], &types(), Some("Front"))
        .expect("added");

    assert_eq!(members(&engine, "Front"), vec![old, ids[0]]);
}

// @req US-133, US-136, FR-312, FR-319
#[test]
fn added_fixtures_for_a_group_that_does_not_exist_go_into_a_new_group_of_that_name() {
    let mut engine = Engine::new();

    let ids = engine
        .add_fixtures(
            &[new("AX1 1", "AX1", 1, 1), new("AX1 2", "AX1", 1, 5)],
            &types(),
            Some("Group 1"),
        )
        .expect("added");

    assert_eq!(members(&engine, "Group 1"), ids);
}

// @req US-132, FR-305
#[test]
fn every_device_sees_fixtures_added_by_one_message_with_their_group() {
    let running = engine::spawn(Engine::new(), Output::new().unwrap());
    let state = running.handle().state();
    let message: ClientMessage = serde_json::from_str(
        r#"{"type":"AddFixtures","group":"Front","fixtures":[
            {"name":"Dimmer 1","type_name":"Generic dimmer","mode":"1 channel","universe":1,"address":1},
            {"name":"Dimmer 2","type_name":"Generic dimmer","mode":"1 channel","universe":1,"address":2}]}"#,
    )
    .expect("message parses");

    running.send(Command::try_from(message).expect("engine command"));
    let start = Instant::now();
    let seen = loop {
        let s = state.borrow().clone();
        if s.fixtures.len() == 2 || start.elapsed() > Duration::from_secs(2) {
            break s;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    running.stop();

    let ids: Vec<FixtureId> = seen.fixtures.iter().map(|f| f.fixture.id).collect();
    assert_eq!(ids.len(), 2, "both added");
    let front = seen
        .groups
        .iter()
        .find(|g| g.name == "Front")
        .expect("group");
    assert_eq!(front.fixtures, ids);
}

// @req US-136, FR-313
#[test]
fn saving_a_group_takes_its_fixtures_out_of_every_other_group() {
    let mut engine = Engine::new();
    let ids = engine
        .add_fixtures(
            &[new("A", "Dimmer", 1, 1), new("B", "Dimmer", 1, 2)],
            &types(),
            None,
        )
        .unwrap();
    engine.save_group("Front", &ids).unwrap();

    engine.save_group("Back", &[ids[1]]).unwrap();

    assert_eq!(members(&engine, "Front"), vec![ids[0]]);
    assert_eq!(groups_of(&engine, ids[1]), vec!["Back"]);
}

// @req US-136, FR-313, FR-317
#[test]
fn putting_a_fixture_into_a_group_removes_it_from_the_group_it_was_in() {
    let mut engine = Engine::new();
    let ids = engine
        .add_fixtures(
            &[new("A", "Dimmer", 1, 1), new("B", "Dimmer", 1, 2)],
            &types(),
            None,
        )
        .unwrap();
    engine.save_group("Front", &ids).unwrap();
    engine.save_group("Back", &[ids[0]]).unwrap();

    engine
        .set_group_fixtures("Back", &[ids[0], ids[1]])
        .unwrap();

    assert_eq!(members(&engine, "Front"), Vec::<FixtureId>::new());
    assert_eq!(members(&engine, "Back"), ids);
}

// @req US-138, FR-321
#[test]
fn removed_fixtures_leave_the_patch_their_groups_and_the_stage_plan() {
    let mut engine = Engine::new();
    let ids = engine
        .add_fixtures(
            &[new("A", "Dimmer", 1, 1), new("B", "Dimmer", 1, 2)],
            &types(),
            None,
        )
        .unwrap();
    engine.save_group("Front", &ids).unwrap();
    engine
        .set_placement(dmx_studio::stageplan::Placement {
            fixture: ids[0],
            x: 0.5,
            y: 0.5,
        })
        .unwrap();

    engine.remove_fixtures(&[ids[0]], false).expect("removed");

    assert_eq!(names(&engine), vec!["B"]);
    assert_eq!(members(&engine, "Front"), vec![ids[1]]);
    assert!(engine.placements().is_empty());
}

fn chase(name: &str, fixtures: &[FixtureId]) -> Animation {
    Animation {
        name: name.into(),
        target: Target::Fixtures(fixtures.to_vec()),
        pattern: Pattern::Shape {
            shape: Shape::Sine,
            attribute: Attribute::Intensity,
        },
        size: 100.0,
        cycle: Duration::from_secs(4),
        offset: 0.0,
        spread: Spread::Forward,
        layer: Layer::Absolute,
        fade_in: Duration::ZERO,
        fade_out: Duration::ZERO,
    }
}

// @req US-138, FR-534
#[test]
fn removing_fixtures_in_use_names_the_scenes_and_animations_and_waits_for_confirmation() {
    let mut engine = Engine::new();
    let ids = engine
        .add_fixtures(
            &[new("A", "Dimmer", 1, 1), new("B", "Dimmer", 1, 2)],
            &types(),
            None,
        )
        .unwrap();
    engine.set(&ids, Attribute::Intensity, Percent(50.0));
    engine.save_scene("Warm", &ids, Duration::ZERO).unwrap();
    engine
        .start_animation(chase("Wave", &ids), Instant::now())
        .unwrap();

    let refused = engine.remove_fixtures(&[ids[0]], false);

    let error = refused.expect_err("needs confirmation").0;
    assert!(error.contains("Warm"), "names the scene: {error}");
    assert!(error.contains("Wave"), "names the animation: {error}");
    assert_eq!(engine.fixtures().len(), 2, "nothing removed");

    engine.remove_fixtures(&[ids[0]], true).expect("confirmed");

    assert_eq!(names(&engine), vec!["B"]);
    let scene = &engine.scenes()[0];
    assert!(scene.values.iter().all(|v| v.fixture != ids[0]));
    let animation = engine.animations()[0];
    assert_eq!(animation.target, Target::Fixtures(vec![ids[1]]));
}

/// Four spots selected in the order D, C, B, A whose addresses are 400, 300,
/// 200 and 100: the address order is A, B, C, D.
fn row(engine: &mut Engine) -> Vec<FixtureId> {
    let spot = fixture_type("Spot", &[Attribute::Intensity; 16]);
    [("A", 100), ("B", 200), ("C", 300), ("D", 400)]
        .into_iter()
        .rev()
        .map(|(name, address)| {
            engine
                .add_fixture(name, &spot, "Standard", 1, address)
                .unwrap()
        })
        .collect()
}

fn by_name(engine: &Engine, name: &str) -> (String, u16) {
    let f = engine
        .fixtures()
        .iter()
        .find(|f| f.name == name)
        .expect("fixture");
    (f.name.clone(), f.address)
}

// @req US-141, FR-529
#[test]
fn consecutive_addresses_follow_the_address_order_not_the_order_of_selection() {
    let mut engine = Engine::new();
    let selection = row(&mut engine);
    let edit = FixtureEdit {
        addresses: Some(AddressRun { start: 1, gap: 2 }),
        ..FixtureEdit::default()
    };

    engine
        .edit_fixtures(&selection, &edit, &[], false)
        .expect("applied");

    let addresses: Vec<u16> = ["A", "B", "C", "D"]
        .iter()
        .map(|n| by_name(&engine, n).1)
        .collect();
    assert_eq!(addresses, vec![1, 19, 37, 55]);
}

// @req US-141, FR-530
#[test]
fn numbered_names_follow_the_address_order_and_start_at_1_without_a_number() {
    let mut engine = Engine::new();
    let selection = row(&mut engine);
    let edit = FixtureEdit {
        name: Some("Spot".into()),
        ..FixtureEdit::default()
    };

    engine
        .edit_fixtures(&selection, &edit, &[], false)
        .expect("applied");

    let mut named: Vec<(String, u16)> = engine
        .fixtures()
        .iter()
        .map(|f| (f.name.clone(), f.address))
        .collect();
    named.sort_by_key(|(_, address)| *address);
    let names: Vec<&str> = named.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, vec!["Spot 1", "Spot 2", "Spot 3", "Spot 4"]);
}

// @req US-141, FR-530
#[test]
fn numbered_names_count_on_from_the_number_the_name_ends_with_in_address_order() {
    let mut engine = Engine::new();
    let selection = row(&mut engine);
    let edit = FixtureEdit {
        name: Some("Wash 9".into()),
        ..FixtureEdit::default()
    };

    engine
        .edit_fixtures(&selection, &edit, &[], false)
        .expect("applied");

    assert_eq!(by_name(&engine, "Wash 9").1, 100);
    assert_eq!(by_name(&engine, "Wash 12").1, 400);
}

// @req US-130, FR-301
#[test]
fn the_library_search_matches_manufacturer_and_name_together() {
    let library = Library::new(vec![par(), dimmer()]);

    let found = library.search("astera ax");

    let keys: Vec<FixtureKey> = found.types.iter().map(|t| t.key.clone()).collect();
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].name, "AX1");
}
