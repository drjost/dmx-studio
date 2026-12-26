// Address mistakes: overlapping fixtures and addresses beyond the universe (US-002).

use crate::common;

use common::fixture_type;
use dmx_studio::engine::{self, Attribute, Command, Engine};
use dmx_studio::output::Output;

fn eight_channel() -> dmx_studio::engine::FixtureType {
    fixture_type(
        "Bar 8",
        &[
            Attribute::Intensity,
            Attribute::Red,
            Attribute::Green,
            Attribute::Blue,
            Attribute::White,
            Attribute::Zoom,
            Attribute::Focus,
            Attribute::Iris,
        ],
    )
}

/// "Front left" on universe 1, addresses 1 to 8.
fn show() -> Engine {
    let mut engine = Engine::new();
    engine
        .add_fixture("Front left", &eight_channel(), "Standard", 1, 1)
        .unwrap();
    engine
}

// @req US-002, FR-002
#[test]
fn the_fixtures_a_new_range_overlaps_are_named() {
    let engine = show();

    assert_eq!(engine.overlapping(1, 5, 8), vec!["Front left".to_string()]);
    assert_eq!(engine.overlapping(1, 8, 1), vec!["Front left".to_string()]);
    assert!(
        engine.overlapping(1, 9, 8).is_empty(),
        "the next free address"
    );
    assert!(engine.overlapping(2, 1, 8).is_empty(), "another universe");
}

/// The number of fixtures in the published state once it reaches `expected`,
/// or after 2 seconds.
fn fixtures_in_state(handle: &engine::EngineHandle, expected: usize) -> usize {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        let count = handle.state().borrow().fixtures.len();
        if count == expected || std::time::Instant::now() > deadline {
            return count;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

fn add(address: u16, confirmed: bool) -> Command {
    Command::AddFixture {
        name: "Front right".into(),
        type_name: "Generic dimmer".into(),
        mode: "1 channel".into(),
        universe: 1,
        address,
        confirmed,
    }
}

// @req US-002, FR-002
#[tokio::test(flavor = "multi_thread")]
async fn an_overlapping_fixture_is_added_only_after_the_operator_confirms() {
    let running = engine::spawn(show(), Output::new().unwrap());
    let handle = running.handle();

    handle.execute(add(9, false)).await.unwrap();
    let after_free = fixtures_in_state(&handle, 2);
    let refused = handle.execute(add(5, false)).await.unwrap_err();
    let after_refusal = handle.state().borrow().fixtures.len();
    handle.execute(add(5, true)).await.unwrap();
    let after_confirm = fixtures_in_state(&handle, 3);

    assert_eq!(after_free, 2, "free addresses need no confirmation");
    assert!(refused.0.contains("Front left"), "{}", refused.0);
    assert_eq!(after_refusal, 2, "nothing is added before the confirmation");
    assert_eq!(after_confirm, 3);
    running.stop();
}

// @req US-002, FR-003
#[test]
fn a_range_beyond_channel_512_is_refused_with_the_highest_valid_start_address() {
    let mut engine = Engine::new();
    let sixteen = fixture_type("Wide", &[Attribute::Intensity; 16]);

    let error = engine
        .add_fixture("Wide", &sixteen, "Standard", 1, 500)
        .unwrap_err();

    assert!(error.0.contains("497"), "{}", error.0);
    assert!(engine.fixtures().is_empty());
    assert!(
        engine
            .add_fixture("Wide", &sixteen, "Standard", 1, 497)
            .is_ok()
    );
}
