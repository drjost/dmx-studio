// Helpers for the animation tests: fixtures, animations and measurements of
// the output over time. Measurements do not assume where a shape starts its
// cycle; they compare values across time instead.

use std::time::{Duration, Instant};

use dmx_studio::engine::{
    Animation, Attribute, Engine, FixtureId, Layer, Pattern, Percent, Shape, Spread, Target,
};

use super::fixture_type;

/// `n` dimmers with intensity only, at addresses 1 to `n` of universe 1:
/// fixture `i` (from 0) outputs on channel `i + 1`.
pub fn dimmers(n: u16) -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let dimmer = fixture_type("Dimmer", &[Attribute::Intensity]);
    let ids = (0..n)
        .map(|i| {
            engine
                .add_fixture(&format!("Dimmer {}", i + 1), &dimmer, "Standard", 1, 1 + i)
                .unwrap()
        })
        .collect();
    (engine, ids)
}

/// `n` pars with intensity, red, green and blue: fixture `i` (from 0) starts
/// at channel `1 + 4 * i`.
pub fn pars(n: u16) -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let par = fixture_type(
        "Par",
        &[
            Attribute::Intensity,
            Attribute::Red,
            Attribute::Green,
            Attribute::Blue,
        ],
    );
    let ids = (0..n)
        .map(|i| {
            engine
                .add_fixture(&format!("Par {}", i + 1), &par, "Standard", 1, 1 + 4 * i)
                .unwrap()
        })
        .collect();
    (engine, ids)
}

/// An absolute intensity shape at full size, 4 s per cycle, no offset and
/// no fades, so that tests set only what they look at.
pub fn shape(name: &str, fixtures: &[FixtureId], shape: Shape) -> Animation {
    Animation {
        name: name.to_string(),
        target: Target::Fixtures(fixtures.to_vec()),
        pattern: Pattern::Shape {
            shape,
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

/// `shape` as a relative animation.
pub fn relative(name: &str, fixtures: &[FixtureId], form: Shape) -> Animation {
    Animation {
        layer: Layer::Relative,
        ..shape(name, fixtures, form)
    }
}

/// Seconds as a duration.
pub fn secs(seconds: f32) -> Duration {
    Duration::from_secs_f32(seconds)
}

/// The DMX value of `channel` (from 1) of universe 1 at `at`.
pub fn dmx(engine: &Engine, at: Instant, channel: usize) -> u8 {
    engine.frame_at(at).universe(1)[channel - 1]
}

/// The value of `channel` at `at` in percent.
pub fn percent(engine: &Engine, at: Instant, channel: usize) -> f32 {
    f32::from(dmx(engine, at, channel)) / 255.0 * 100.0
}

/// The DMX value of `level` percent.
pub fn to_dmx(level: f32) -> u8 {
    Percent(level).to_dmx()
}

/// `count` values in percent of `channel`, evenly over `span` from `from`.
pub fn samples(
    engine: &Engine,
    channel: usize,
    from: Instant,
    span: Duration,
    count: u32,
) -> Vec<f32> {
    (0..count)
        .map(|k| percent(engine, from + span * k / count, channel))
        .collect()
}

/// Lowest and highest value in percent of `channel` over one `cycle` from `from`.
pub fn range(engine: &Engine, channel: usize, from: Instant, cycle: Duration) -> (f32, f32) {
    let values = samples(engine, channel, from, cycle, 80);
    let low = values.iter().copied().fold(f32::MAX, f32::min);
    let high = values.iter().copied().fold(f32::MIN, f32::max);
    (low, high)
}

/// How far `channel` swings over one `cycle` from `from`, in percent.
pub fn swing(engine: &Engine, channel: usize, from: Instant, cycle: Duration) -> f32 {
    let (low, high) = range(engine, channel, from, cycle);
    high - low
}

/// How deep `channel` dips below its highest value over one `cycle`, as a
/// share of that value (0 steady, 1 down to 0 %).
pub fn depth(engine: &Engine, channel: usize, from: Instant, cycle: Duration) -> f32 {
    let (low, high) = range(engine, channel, from, cycle);
    assert!(high > 5.0, "channel {channel} is dark ({high} %)");
    (high - low) / high
}

/// Asserts that `channel` repeats every `period` from `from` and changes
/// within it.
pub fn assert_period(engine: &Engine, channel: usize, from: Instant, period: Duration) {
    let mut changes = false;
    for k in 0..20 {
        let at = from + period * k / 20;
        let now = percent(engine, at, channel);
        let later = percent(engine, at + period, channel);
        assert!(
            (now - later).abs() <= 3.0,
            "channel {channel}: {now} % and one period ({period:?}) later {later} %"
        );
        if (now - percent(engine, at + period / 2, channel)).abs() > 20.0 {
            changes = true;
        }
    }
    assert!(
        changes,
        "channel {channel} does not change within {period:?}"
    );
}

/// By which share of `cycle` (0 to 1) the pattern on channel `b` follows the
/// pattern on channel `a`, measured from `from` over one cycle: `b` at time
/// `t` shows what `a` showed at `t - lag × cycle`. Values are scaled to the
/// swing of each channel, so that different sizes compare.
pub fn lag(engine: &Engine, a: usize, b: usize, from: Instant, cycle: Duration) -> f32 {
    let scaled = |channel: usize| {
        let (low, high) = range(engine, channel, from - cycle, cycle * 2);
        assert!(
            high - low > 20.0,
            "channel {channel} does not run an animation ({low} % to {high} %)"
        );
        move |value: f32| (value - low) / (high - low)
    };
    let (scale_a, scale_b) = (scaled(a), scaled(b));
    let steps = 80u32;
    let mut best = (f32::MAX, 0u32);
    for d in 0..steps {
        let error: f32 = (0..40u32)
            .map(|k| {
                let at = from + cycle * k / 40;
                let shown_b = scale_b(percent(engine, at, b));
                let shown_a = scale_a(percent(engine, at - cycle * d / steps, a));
                (shown_b - shown_a).abs()
            })
            .sum();
        if error < best.0 {
            best = (error, d);
        }
    }
    best.1 as f32 / steps as f32
}

/// Asserts that two shares of a cycle are equal, allowing for wrap-around.
pub fn assert_share(actual: f32, expected: f32, what: &str) {
    let difference = (actual - expected).rem_euclid(1.0);
    let distance = difference.min(1.0 - difference);
    assert!(
        distance <= 0.03,
        "{what}: lag {actual} of a cycle, expected {expected}"
    );
}
