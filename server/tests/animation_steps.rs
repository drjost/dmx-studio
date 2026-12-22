// Colour animations that step through chosen colours (US-040).

mod common;

use std::time::{Duration, Instant};

use common::anim::{dmx, pars, secs, to_dmx};
use dmx_studio::engine::{Animation, Engine, Layer, Pattern, Rgb, Spread, Step};

const RED: Rgb = Rgb {
    red: 100.0,
    green: 0.0,
    blue: 0.0,
};
const AMBER: Rgb = Rgb {
    red: 100.0,
    green: 50.0,
    blue: 0.0,
};
const BLUE: Rgb = Rgb {
    red: 0.0,
    green: 0.0,
    blue: 100.0,
};
const GOLD: Rgb = Rgb {
    red: 100.0,
    green: 84.0,
    blue: 0.0,
};
const ORANGE: Rgb = Rgb {
    red: 100.0,
    green: 40.0,
    blue: 0.0,
};

/// A step animation on the given fixtures, 3 s per cycle, without fades.
fn steps(
    fixtures: &[dmx_studio::engine::FixtureId],
    steps: Vec<Step>,
    transition: f32,
) -> Animation {
    Animation {
        name: "Colours".to_string(),
        fixtures: fixtures.to_vec(),
        pattern: Pattern::Steps { steps, transition },
        size: 100.0,
        cycle: Duration::from_secs(3),
        offset: 0.0,
        spread: Spread::Forward,
        layer: Layer::Absolute,
        fade_in: Duration::ZERO,
        fade_out: Duration::ZERO,
    }
}

/// Red, green and blue of the first par at `at`.
fn colour(engine: &Engine, at: Instant) -> [u8; 3] {
    [dmx(engine, at, 2), dmx(engine, at, 3), dmx(engine, at, 4)]
}

fn expect(rgb: Rgb) -> [u8; 3] {
    [to_dmx(rgb.red), to_dmx(rgb.green), to_dmx(rgb.blue)]
}

fn assert_colour(engine: &Engine, at: Instant, wanted: Rgb, what: &str) {
    let shown = colour(engine, at);
    let wanted = expect(wanted);
    let close = shown.iter().zip(&wanted).all(|(&s, &w)| s.abs_diff(w) <= 2);
    assert!(close, "{what}: shows {shown:?}, expected {wanted:?}");
}

// @req US-040, FR-100
#[test]
fn without_transition_the_colour_switches_every_step() {
    let (mut engine, ids) = pars(1);
    let start = Instant::now();
    let animation = steps(
        &ids,
        vec![Step::Colour(RED), Step::Colour(AMBER), Step::Colour(BLUE)],
        0.0,
    );

    engine.start_animation(animation, start).unwrap();

    assert_colour(&engine, start + secs(0.5), RED, "first second");
    assert_colour(&engine, start + secs(0.95), RED, "end of the first step");
    assert_colour(
        &engine,
        start + secs(1.05),
        AMBER,
        "start of the second step",
    );
    assert_colour(&engine, start + secs(2.5), BLUE, "third second");
    assert_colour(&engine, start + secs(3.5), RED, "starts again with red");
}

// @req US-040, FR-100
#[test]
fn a_transition_share_holds_each_step_then_changes_to_the_next() {
    let (mut engine, ids) = pars(1);
    let start = Instant::now();
    let animation = steps(
        &ids,
        vec![Step::Colour(RED), Step::Colour(AMBER), Step::Colour(BLUE)],
        0.5,
    );

    engine.start_animation(animation, start).unwrap();

    assert_colour(&engine, start + secs(0.25), RED, "held");
    let halfway = Rgb {
        red: 100.0,
        green: 25.0,
        blue: 0.0,
    };
    assert_colour(&engine, start + secs(0.75), halfway, "halfway to amber");
    assert_colour(&engine, start + secs(1.25), AMBER, "amber held");
    let back = Rgb {
        red: 50.0,
        green: 0.0,
        blue: 50.0,
    };
    assert_colour(
        &engine,
        start + secs(2.75),
        back,
        "halfway from blue to red",
    );
}

// @req US-040, FR-101
#[test]
fn a_palette_step_follows_a_change_of_the_palette_colour_without_restarting() {
    let (mut engine, ids) = pars(1);
    engine.set_palette_colour("Gold", GOLD);
    let start = Instant::now();
    let animation = Animation {
        cycle: Duration::from_secs(2),
        ..steps(
            &ids,
            vec![Step::Palette("Gold".into()), Step::Colour(BLUE)],
            0.0,
        )
    };
    engine.start_animation(animation, start).unwrap();
    assert_colour(&engine, start + secs(0.25), GOLD, "gold before the change");

    engine.set_palette_colour("Gold", ORANGE);

    assert_colour(
        &engine,
        start + secs(0.75),
        ORANGE,
        "orange after the change",
    );
    assert_colour(&engine, start + secs(1.5), BLUE, "the cycle goes on");
    assert_colour(&engine, start + secs(2.5), ORANGE, "next cycle");
}

// @req US-040, FR-119
#[test]
fn a_palette_step_keeps_the_last_colour_when_the_palette_colour_is_deleted() {
    let (mut engine, ids) = pars(1);
    engine.set_palette_colour("Gold", GOLD);
    let start = Instant::now();
    let animation = Animation {
        cycle: Duration::from_secs(2),
        ..steps(
            &ids,
            vec![Step::Palette("Gold".into()), Step::Colour(BLUE)],
            0.0,
        )
    };
    engine.start_animation(animation, start).unwrap();

    engine.delete_palette_colour("Gold");

    assert_colour(&engine, start + secs(2.5), GOLD, "still gold");
}
