// Gobos, colour wheels and prisms chosen by name (US-010).

use std::time::Instant;

use dmx_studio::engine::Attribute::{ColorWheel, Gobo, Prism};
use dmx_studio::engine::{
    Attribute, ChannelDetail, Engine, FixtureType, Mode, Percent, ValueRange,
};

/// A channel whose description names the DMX values `low` to `high` of
/// each `(name, low, high)`.
fn named(ranges: &[(&str, u16, u16)]) -> ChannelDetail {
    ChannelDetail {
        ranges: ranges
            .iter()
            .map(|&(name, low, high)| ValueRange {
                name: name.to_string(),
                low,
                high,
            })
            .collect(),
        ..ChannelDetail::default()
    }
}

/// A type with one mode whose channels are `channels`, described by
/// `details`.
fn spot(name: &str, channels: &[Attribute], details: Vec<ChannelDetail>) -> FixtureType {
    FixtureType {
        name: name.to_string(),
        modes: vec![Mode {
            name: "Standard".to_string(),
            channels: channels.to_vec(),
            details,
        }],
        ..Default::default()
    }
}

/// The output value of a channel (1 to 512) of universe 1 now.
fn output(engine: &Engine, channel: usize) -> u8 {
    engine.frame_at(Instant::now()).universe(1)[channel - 1]
}

// @req US-010, FR-038
#[test]
fn choosing_a_gobo_by_name_outputs_a_value_of_its_range() {
    let mut engine = Engine::new();
    let with_stars = spot(
        "Spot A",
        &[Gobo],
        vec![named(&[("Dots", 20, 29), ("Stars", 10, 19)])],
    );
    let without_stars = spot("Spot B", &[Gobo], vec![named(&[("Dots", 10, 19)])]);
    let a = engine
        .add_fixture("A", &with_stars, "Standard", 1, 1)
        .unwrap();
    let b = engine
        .add_fixture("B", &without_stars, "Standard", 1, 11)
        .unwrap();
    engine.set(&[b], Gobo, Percent(50.0));

    engine.choose_slot(&[a, b], Gobo, "Stars");

    let value = output(&engine, 1);
    assert!((10..=19).contains(&value), "gobo of A is {value}");
    assert_eq!(
        output(&engine, 11),
        128,
        "B has no 'Stars' and keeps its gobo"
    );
}

// @req US-010, FR-038
#[test]
fn each_fixture_type_outputs_its_own_range_for_the_same_name() {
    let mut engine = Engine::new();
    let first = spot("Spot A", &[Gobo], vec![named(&[("Stars", 10, 19)])]);
    let second = spot("Spot B", &[Gobo], vec![named(&[("Stars", 100, 109)])]);
    let a = engine.add_fixture("A", &first, "Standard", 1, 1).unwrap();
    let b = engine.add_fixture("B", &second, "Standard", 1, 11).unwrap();

    engine.choose_slot(&[a, b], Gobo, "Stars");

    let (value_a, value_b) = (output(&engine, 1), output(&engine, 11));
    assert!((10..=19).contains(&value_a), "gobo of A is {value_a}");
    assert!((100..=109).contains(&value_b), "gobo of B is {value_b}");
}

// @req US-010, FR-038
#[test]
fn colour_wheel_and_prism_positions_are_chosen_by_name() {
    let mut engine = Engine::new();
    let spot = spot(
        "Spot",
        &[Gobo, ColorWheel, Prism],
        vec![
            named(&[("Red", 40, 49)]),
            named(&[("Red", 30, 39)]),
            named(&[("Prism 3", 128, 191)]),
        ],
    );
    let a = engine.add_fixture("A", &spot, "Standard", 1, 1).unwrap();

    engine.choose_slot(&[a], ColorWheel, "Red");
    engine.choose_slot(&[a], Prism, "Prism 3");

    let (gobo, colour, prism) = (output(&engine, 1), output(&engine, 2), output(&engine, 3));
    assert_eq!(gobo, 0, "the gobo of the same name is not chosen");
    assert!((30..=39).contains(&colour), "colour wheel is {colour}");
    assert!((128..=191).contains(&prism), "prism is {prism}");
}
