// Dark fixtures take their next colour and beam before they light up (US-045).
// The fixtures have no position channels yet; colour and beam stand for the
// attributes that move in black sets.

use crate::common;

use std::time::{Duration, Instant};

use common::fixture_type;
use common::output::{dmx, secs, to_dmx};
use dmx_studio::engine::{Attribute, Engine, FixtureId, Percent, SceneTiming};

/// Two heads with intensity, red and zoom: head 1 (channels 1 to 3) is dark,
/// head 2 (channels 4 to 6) is at 50 %. "Elsewhere" stores both at 100 %
/// with a fade time of 4 s.
fn heads() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let head = fixture_type(
        "Head",
        &[Attribute::Intensity, Attribute::Red, Attribute::Zoom],
    );
    let ids: Vec<FixtureId> = (0..2u16)
        .map(|i| {
            engine
                .add_fixture(&format!("Head {}", i + 1), &head, "Standard", 1, 1 + 3 * i)
                .unwrap()
        })
        .collect();
    for attribute in [Attribute::Intensity, Attribute::Red, Attribute::Zoom] {
        engine.set(&ids, attribute, Percent(100.0));
    }
    engine
        .save_scene("Elsewhere", &ids, Duration::from_secs(4))
        .unwrap();
    for attribute in [Attribute::Intensity, Attribute::Red, Attribute::Zoom] {
        engine.set(&ids, attribute, Percent(0.0));
    }
    engine.set(&ids[1..], Attribute::Intensity, Percent(50.0));
    (engine, ids)
}

/// Red and zoom of the dark head one second after recalling "Elsewhere".
fn dark_head_after_one_second(engine: &mut Engine) -> [u8; 2] {
    let start = Instant::now();
    engine.recall_scene("Elsewhere", start).unwrap();
    let at = start + secs(1.0);
    [dmx(engine, at, 2), dmx(engine, at, 3)]
}

// @req US-045, FR-112
#[test]
fn a_dark_head_takes_colour_and_beam_of_the_scene_before_it_lights_up() {
    let (mut engine, _) = heads();
    let start = Instant::now();

    engine.recall_scene("Elsewhere", start).unwrap();

    let first = start + Duration::from_millis(25);
    if dmx(&engine, first, 1) > 0 {
        assert_eq!(
            [dmx(&engine, first, 2), dmx(&engine, first, 3)],
            [255, 255],
            "colour and beam are set once the intensity rises"
        );
    }
    let at = start + secs(1.0);
    assert_eq!(dmx(&engine, at, 2), 255, "red of the dark head");
    assert_eq!(dmx(&engine, at, 3), 255, "zoom of the dark head");
}

// @req US-045, FR-112
#[test]
fn a_lit_head_and_scenes_that_opt_out_fade_colour_and_beam_as_usual() {
    // Shows that move in black works, so that the cases below mean something.
    let (mut on, _) = heads();
    assert_eq!(dark_head_after_one_second(&mut on), [255, 255]);

    let quarter = to_dmx(25.0);
    let (mut lit, _) = heads();
    let start = Instant::now();
    lit.recall_scene("Elsewhere", start).unwrap();
    let red = dmx(&lit, start + secs(1.0), 5);
    assert!(red.abs_diff(quarter) <= 2, "lit head fades its red: {red}");

    let (mut opted_out, _) = heads();
    let timing = SceneTiming {
        no_move_in_black: true,
        ..SceneTiming::default()
    };
    opted_out.set_scene_timing("Elsewhere", timing).unwrap();
    let [red, zoom] = dark_head_after_one_second(&mut opted_out);
    assert!(
        red.abs_diff(quarter) <= 2 && zoom.abs_diff(quarter) <= 2,
        "opted out: {red}, {zoom}"
    );

    let (mut off, _) = heads();
    off.set_move_in_black(false);
    let [red, zoom] = dark_head_after_one_second(&mut off);
    assert!(
        red.abs_diff(quarter) <= 2 && zoom.abs_diff(quarter) <= 2,
        "switched off: {red}, {zoom}"
    );
}

// @req US-045, FR-112
#[test]
fn a_dark_head_takes_colour_and_beam_of_the_next_scene_of_a_crossfader() {
    let (mut engine, _) = heads();
    let start = Instant::now();

    engine.set_next_scene(1, Some("Elsewhere"), start).unwrap();

    let at = start + Duration::from_millis(25);
    assert_eq!(
        [dmx(&engine, at, 2), dmx(&engine, at, 3)],
        [255, 255],
        "dark head"
    );
    assert_eq!(
        [dmx(&engine, at, 5), dmx(&engine, at, 6)],
        [0, 0],
        "lit head waits"
    );
}
