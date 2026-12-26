// Finding the physical light of a fixture (US-093).

use crate::common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::fixture_type;
use dmx_studio::engine::{self, Attribute, Command, Engine, FixtureId, Percent, State};
use dmx_studio::output::Output;
use dmx_studio::projects::Project;

/// A spot with intensity, red, green, blue, white, gobo and zoom at address 1,
/// an LED bar with red, green and blue but no intensity at address 11, and a
/// par with intensity and red at address 21, all in universe 1.
fn rig() -> (Engine, FixtureId, FixtureId, FixtureId) {
    let mut engine = Engine::new();
    let spot = fixture_type(
        "Spot",
        &[
            Attribute::Intensity,
            Attribute::Red,
            Attribute::Green,
            Attribute::Blue,
            Attribute::White,
            Attribute::Gobo,
            Attribute::Zoom,
        ],
    );
    let bar = fixture_type(
        "LED bar",
        &[Attribute::Red, Attribute::Green, Attribute::Blue],
    );
    let par = fixture_type("Par", &[Attribute::Intensity, Attribute::Red]);
    let spot = engine
        .add_fixture("Spot 3", &spot, "Standard", 1, 1)
        .unwrap();
    let bar = engine.add_fixture("Bar", &bar, "Standard", 1, 11).unwrap();
    let par = engine.add_fixture("Par", &par, "Standard", 1, 21).unwrap();
    (engine, spot, bar, par)
}

fn channel(engine: &Engine, universe: u16, channel: u16) -> u8 {
    engine.frame_at(Instant::now()).universe(universe)[usize::from(channel) - 1]
}

/// Four dimmers patched out of order: "Spot 3" at 1.31, "B" at 2.1, "C" at
/// 1.41 and "D" at 1.1, each with its own intensity.
fn dimmers() -> (Engine, [FixtureId; 4]) {
    let mut engine = Engine::new();
    let dimmer = fixture_type("Dimmer", &[Attribute::Intensity]);
    let a = engine
        .add_fixture("Spot 3", &dimmer, "Standard", 1, 31)
        .unwrap();
    let b = engine.add_fixture("B", &dimmer, "Standard", 2, 1).unwrap();
    let c = engine.add_fixture("C", &dimmer, "Standard", 1, 41).unwrap();
    let d = engine.add_fixture("D", &dimmer, "Standard", 1, 1).unwrap();
    for (id, level) in [(a, 10.0), (b, 20.0), (c, 30.0), (d, 40.0)] {
        engine.set(&[id], Attribute::Intensity, Percent(level));
    }
    (engine, [a, b, c, d])
}

/// Waits up to 2 seconds for a published state that `done` accepts and
/// returns the last state seen.
fn wait_for(
    state: &tokio::sync::watch::Receiver<Arc<State>>,
    done: impl Fn(&State) -> bool,
) -> Arc<State> {
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        let s = state.borrow().clone();
        if done(&s) {
            return s;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    state.borrow().clone()
}

// @req US-093, FR-214
#[test]
fn a_located_fixture_outputs_full_open_white_without_gobo_and_others_keep_their_output() {
    let (mut engine, spot, _, par) = rig();
    engine.set(&[spot], Attribute::Intensity, Percent(0.0));
    engine.set(&[spot], Attribute::Red, Percent(100.0));
    engine.set(&[spot], Attribute::Gobo, Percent(50.0));
    engine.set(&[par], Attribute::Intensity, Percent(40.0));
    engine.set(&[par], Attribute::Red, Percent(70.0));

    engine.locate(&[spot]);

    assert_eq!(engine.located(), &[spot]);
    assert_eq!(channel(&engine, 1, 1), 255, "intensity 100 %");
    assert_eq!(
        [2, 3, 4, 5].map(|c| channel(&engine, 1, c)),
        [255; 4],
        "open white: red, green, blue and white full"
    );
    assert_eq!(channel(&engine, 1, 6), 0, "no gobo");
    assert_eq!(channel(&engine, 1, 21), Percent(40.0).to_dmx(), "par kept");
    assert_eq!(channel(&engine, 1, 22), Percent(70.0).to_dmx(), "par kept");
}

// @req US-093, FR-214
#[test]
fn a_located_fixture_without_intensity_or_white_outputs_full_red_green_and_blue() {
    let (mut engine, _, bar, _) = rig();
    engine.set(&[bar], Attribute::Blue, Percent(30.0));

    engine.locate(&[bar]);

    assert_eq!([11, 12, 13].map(|c| channel(&engine, 1, c)), [255; 3]);
}

// @req US-093, FR-214
#[test]
fn several_selected_fixtures_are_located_together() {
    let (mut engine, spot, bar, par) = rig();

    engine.locate(&[spot, par]);

    let mut located = engine.located().to_vec();
    located.sort();
    assert_eq!(located, vec![spot, par]);
    assert!(!located.contains(&bar));
    assert_eq!(channel(&engine, 1, 1), 255, "spot intensity");
    assert_eq!(channel(&engine, 1, 21), 255, "par intensity");
}

// @req US-093, FR-214, FR-215
#[test]
fn ending_locate_outputs_at_once_the_values_set_while_located() {
    let (mut engine, spot, _, _) = rig();
    engine.set(&[spot], Attribute::Intensity, Percent(60.0));
    engine.set(&[spot], Attribute::Gobo, Percent(50.0));
    engine.locate(&[spot]);
    engine.set(&[spot], Attribute::Intensity, Percent(20.0));
    assert_eq!(channel(&engine, 1, 1), 255, "locate wins while active");

    engine.end_locate();

    assert!(engine.located().is_empty());
    assert_eq!(channel(&engine, 1, 1), Percent(20.0).to_dmx());
    assert_eq!(channel(&engine, 1, 6), Percent(50.0).to_dmx(), "gobo back");
}

// @req US-093, FR-215
#[test]
fn ending_locate_outputs_the_running_scene_fade_of_that_moment() {
    let (mut engine, spot, _, _) = rig();
    engine.set(&[spot], Attribute::Intensity, Percent(80.0));
    engine
        .save_scene("Look", &[spot], Duration::from_secs(10))
        .unwrap();
    engine.set(&[spot], Attribute::Intensity, Percent(0.0));
    let start = Instant::now();
    engine.locate(&[spot]);
    engine.recall_scene("Look", start).unwrap();
    let halfway = start + Duration::from_secs(5);
    assert_eq!(engine.frame_at(halfway).universe(1)[0], 255, "located");

    engine.end_locate();

    assert_eq!(
        engine.frame_at(halfway).universe(1)[0],
        Percent(40.0).to_dmx(),
        "half of the fade, without a fade from the locate values"
    );
}

// @req US-093, FR-216
#[test]
fn next_locates_the_fixture_with_the_next_start_address_and_restores_the_current_one() {
    let (mut engine, [a, _, c, _]) = dimmers();
    engine.locate(&[a]);
    assert_eq!(channel(&engine, 1, 31), 255, "Spot 3 located");

    engine.locate_next();

    assert_eq!(engine.located(), &[c]);
    assert_eq!(channel(&engine, 1, 41), 255, "C located");
    assert_eq!(
        channel(&engine, 1, 31),
        Percent(10.0).to_dmx(),
        "Spot 3 back"
    );
}

// @req US-093, FR-216
#[test]
fn next_after_the_last_address_of_a_universe_goes_to_the_next_universe() {
    let (mut engine, [_, b, c, _]) = dimmers();
    engine.locate(&[c]);

    engine.locate_next();

    assert_eq!(engine.located(), &[b]);
    assert_eq!(channel(&engine, 2, 1), 255, "B located");
    assert_eq!(channel(&engine, 1, 41), Percent(30.0).to_dmx(), "C back");
}

// @req US-093, FR-216
#[test]
fn previous_locates_the_fixture_with_the_previous_start_address() {
    let (mut engine, [a, _, _, d]) = dimmers();
    engine.locate(&[a]);
    assert_eq!(channel(&engine, 1, 31), 255, "Spot 3 located");

    engine.locate_previous();

    assert_eq!(engine.located(), &[d]);
    assert_eq!(channel(&engine, 1, 1), 255, "D located");
    assert_eq!(
        channel(&engine, 1, 31),
        Percent(10.0).to_dmx(),
        "Spot 3 back"
    );
}

// @req US-093, FR-217, FR-214, FR-215
#[test]
fn every_device_sees_the_located_fixtures_in_the_state() {
    let (engine, spot, _, _) = rig();
    let running = engine::spawn(engine, Output::new().unwrap());
    let state = running.handle().state();

    running.send(Command::Locate {
        fixtures: vec![spot],
    });
    let s = wait_for(&state, |s| !s.located.is_empty());
    assert_eq!(s.located, vec![spot], "located in the state");
    let fixture = s.fixtures.iter().find(|f| f.fixture.id == spot).unwrap();
    assert_eq!(fixture.fixture.name, "Spot 3");
    assert_eq!(fixture.fixture.type_name, "Spot");
    assert_eq!(fixture.fixture.mode, "Standard");
    assert_eq!((fixture.fixture.universe, fixture.fixture.address), (1, 1));

    running.send(Command::EndLocate);
    let s = wait_for(&state, |s| s.located.is_empty());
    assert!(s.located.is_empty(), "locate ended in the state");
    running.stop();
}

// @req US-093, FR-216, FR-217
#[test]
fn every_device_sees_the_next_and_previous_located_fixture() {
    let (engine, [a, _, c, _]) = dimmers();
    let running = engine::spawn(engine, Output::new().unwrap());
    let state = running.handle().state();

    running.send(Command::Locate { fixtures: vec![a] });
    running.send(Command::LocateNext);
    let s = wait_for(&state, |s| s.located == vec![c]);
    assert_eq!(s.located, vec![c], "next in the state");

    running.send(Command::LocatePrevious);
    let s = wait_for(&state, |s| s.located == vec![a]);
    assert_eq!(s.located, vec![a], "previous in the state");
    running.stop();
}

// @req US-093, FR-218
#[test]
fn after_a_restart_no_fixture_is_located_and_the_saved_levels_are_output() {
    let (mut engine, spot, _, _) = rig();
    engine.set(&[spot], Attribute::Intensity, Percent(30.0));
    let running = engine::spawn(engine, Output::new().unwrap());
    let state = running.handle().state();
    running.send(Command::Locate {
        fixtures: vec![spot],
    });
    let saved = wait_for(&state, |s| !s.located.is_empty());
    running.stop();
    assert_eq!(saved.located, vec![spot], "located before the restart");

    let project = Project::from_state("Show", &saved);
    let mut restarted = Engine::new();
    restarted
        .load_project(&project, Instant::now(), Duration::ZERO)
        .unwrap();

    assert!(restarted.located().is_empty(), "locate ended");
    assert_eq!(channel(&restarted, 1, 1), Percent(30.0).to_dmx());
}

// @req US-093, FR-214
#[test]
fn blackout_and_freeze_win_over_locate() {
    let (mut engine, spot, _, _) = rig();
    engine.set(&[spot], Attribute::Intensity, Percent(30.0));

    engine.set_freeze(true, Instant::now());
    engine.locate(&[spot]);
    assert_eq!(channel(&engine, 1, 1), Percent(30.0).to_dmx(), "frozen");
    engine.set_freeze(false, Instant::now());
    assert_eq!(channel(&engine, 1, 1), 255, "located after freeze");

    engine.set_blackout(true);
    assert_eq!(channel(&engine, 1, 1), 0, "blackout");
    engine.set_blackout(false);
    assert_eq!(channel(&engine, 1, 1), 255, "located after blackout");
}

// @req US-093, FR-214
#[test]
fn locate_wins_over_a_channel_set_in_the_channel_view() {
    let (mut engine, spot, _, _) = rig();
    engine.locate(&[spot]);

    engine.set_channel(1, 1, 10).unwrap();
    engine.set_channel(1, 6, 200).unwrap();

    assert_eq!(channel(&engine, 1, 1), 255, "intensity stays located");
    assert_eq!(channel(&engine, 1, 6), 0, "gobo stays open");
    engine.end_locate();
    assert_eq!(channel(&engine, 1, 1), 10, "channel view after locate");
}

// @req US-093, FR-216
#[test]
fn next_after_the_last_fixture_goes_to_the_first_and_previous_before_the_first_to_the_last() {
    let (mut engine, [_, b, _, d]) = dimmers();
    engine.locate(&[b]);

    engine.locate_next();
    assert_eq!(engine.located(), &[d], "after the last comes the first");

    engine.locate_previous();
    assert_eq!(engine.located(), &[b], "before the first comes the last");
}

// @req US-093, FR-216
#[test]
fn with_several_located_next_locates_only_the_fixture_after_the_last_in_patch_order() {
    let (mut engine, [a, b, c, d]) = dimmers();
    engine.locate(&[a, d]);

    engine.locate_next();

    assert_eq!(
        engine.located(),
        &[c],
        "after Spot 3 at 1.31 comes C at 1.41"
    );
    assert_eq!(channel(&engine, 1, 1), Percent(40.0).to_dmx(), "D back");
    assert_eq!(
        channel(&engine, 1, 31),
        Percent(10.0).to_dmx(),
        "Spot 3 back"
    );

    engine.locate(&[c, b]);
    engine.locate_previous();
    assert_eq!(
        engine.located(),
        &[a],
        "before C, the first of them, comes Spot 3"
    );
}

/// A moving head with 16-bit pan (channels 1-2), tilt (3), a gobo wheel
/// whose "Open" range is 10 to 19 (4), a prism (5) and intensity (6), and a
/// spot with a gobo wheel without named ranges (11) and intensity (12).
fn moving_heads() -> (Engine, FixtureId, FixtureId) {
    use dmx_studio::engine::{ChannelDetail, FixtureType, Mode, ValueRange};
    let mut engine = Engine::new();
    let head = FixtureType {
        name: "Head".into(),
        modes: vec![Mode {
            name: "Standard".into(),
            channels: vec![
                Attribute::Pan,
                Attribute::Pan,
                Attribute::Tilt,
                Attribute::Gobo,
                Attribute::Prism,
                Attribute::Intensity,
            ],
            details: vec![
                ChannelDetail::default(),
                ChannelDetail {
                    fine_of: Some(0),
                    ..ChannelDetail::default()
                },
                ChannelDetail::default(),
                ChannelDetail {
                    ranges: vec![
                        ValueRange {
                            name: "Stars".into(),
                            low: 0,
                            high: 9,
                        },
                        ValueRange {
                            name: "Open".into(),
                            low: 10,
                            high: 19,
                        },
                    ],
                    ..ChannelDetail::default()
                },
                ChannelDetail::default(),
                ChannelDetail::default(),
            ],
        }],
        ..Default::default()
    };
    let spot = fixture_type("Spot", &[Attribute::Gobo, Attribute::Intensity]);
    let head = engine.add_fixture("Head", &head, "Standard", 1, 1).unwrap();
    let spot = engine
        .add_fixture("Spot", &spot, "Standard", 1, 11)
        .unwrap();
    (engine, head, spot)
}

// @req US-093, FR-214
#[test]
fn a_located_moving_head_is_centred_without_prism_and_with_the_open_gobo() {
    let (mut engine, head, spot) = moving_heads();
    engine
        .set_orientation(
            head,
            dmx_studio::engine::Orientation {
                invert_pan: true,
                invert_tilt: false,
                swap: true,
            },
        )
        .unwrap();
    engine.set(&[head], Attribute::Pan, Percent(10.0));
    engine.set(&[head], Attribute::Tilt, Percent(90.0));
    engine.set(&[head], Attribute::Prism, Percent(80.0));
    engine.choose_slot(&[head], Attribute::Gobo, "Stars");
    engine.set(&[spot], Attribute::Gobo, Percent(60.0));

    engine.locate(&[head, spot]);

    assert_eq!(
        [1, 2, 3].map(|c| channel(&engine, 1, c)),
        [0x80, 0x00, 128],
        "pan (16 bit) and tilt at their centre"
    );
    let gobo = channel(&engine, 1, 4);
    assert!(
        (10..=19).contains(&gobo),
        "the 'Open' gobo range, is {gobo}"
    );
    assert_eq!(channel(&engine, 1, 5), 0, "no prism");
    assert_eq!(channel(&engine, 1, 6), 255, "intensity 100 %");
    assert_eq!(channel(&engine, 1, 11), 0, "no named open gobo: DMX 0");
}
