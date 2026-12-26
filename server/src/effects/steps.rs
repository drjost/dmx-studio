//! The settings of the steps and what each step computes
//! (FR-826, FR-828). Every value a step computes is 0 to 1 of the range of
//! the lane it writes.
//!
//! @req FR-826, FR-828, FR-829, FR-830, FR-831

use super::{EffectStep, LaneType, StepKind};

/// What values a setting takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SettingRange {
    Number(f32, f32),
    /// Seconds or beats.
    Time(f32, f32),
    Switch,
    /// One of these, held as its place in the list.
    Choice(&'static [&'static str]),
}

/// A setting of a kind of step.
#[derive(Clone, Copy, Debug)]
pub struct SettingSpec {
    pub name: &'static str,
    pub range: SettingRange,
    pub default: f32,
}

const fn number(name: &'static str, default: f32) -> SettingSpec {
    SettingSpec {
        name,
        range: SettingRange::Number(0.0, 1.0),
        default,
    }
}

const fn span(name: &'static str, low: f32, high: f32, default: f32) -> SettingSpec {
    SettingSpec {
        name,
        range: SettingRange::Number(low, high),
        default,
    }
}

const fn time(name: &'static str, low: f32, high: f32, default: f32) -> SettingSpec {
    SettingSpec {
        name,
        range: SettingRange::Time(low, high),
        default,
    }
}

const fn choice(name: &'static str, names: &'static [&'static str], default: f32) -> SettingSpec {
    SettingSpec {
        name,
        range: SettingRange::Choice(names),
        default,
    }
}

const CLOCKS: &[&str] = &["Beats", "Seconds"];

const CLOCK: &[SettingSpec] = &[
    time("cycle", 0.05, 64.0, 4.0),
    choice("clock", CLOCKS, 0.0),
    choice("direction", &["Forward", "Backward", "Ping-pong"], 0.0),
    number("offset", 0.0),
];
const WAVE: &[SettingSpec] = &[
    number("phase", 0.0),
    choice(
        "shape",
        &[
            "Sine",
            "Triangle",
            "Ramp up",
            "Ramp down",
            "Square",
            "Pulse",
        ],
        0.0,
    ),
    number("duty", 0.5),
];
const STEPS: &[SettingSpec] = &[number("phase", 0.0), number("glide", 0.0)];
const RANDOM: &[SettingSpec] = &[
    span("rate", 0.0, 16.0, 1.0),
    choice("clock", CLOCKS, 0.0),
    number("smooth", 0.0),
    SettingSpec {
        name: "per_fixture",
        range: SettingRange::Switch,
        default: 1.0,
    },
];
const COLOUR_LIST: &[SettingSpec] = &[
    number("phase", 0.0),
    choice("blend", &["Cut", "Fade"], 0.0),
    number("mix", 1.0),
];
const HUE: &[SettingSpec] = &[
    number("hue", 0.0),
    number("saturation", 1.0),
    number("brightness", 1.0),
];
const SHAPE: &[SettingSpec] = &[
    number("phase", 0.0),
    choice(
        "figure",
        &["Circle", "Eight", "Line", "Square", "Triangle"],
        0.0,
    ),
    number("size", 0.5),
    number("centre_pan", 0.5),
    number("centre_tilt", 0.5),
    number("rotation", 0.0),
];
const VALUE: &[SettingSpec] = &[number("value", 0.0)];
const MAP: &[SettingSpec] = &[
    number("in", 0.0),
    choice("mode", &["Smooth", "Linear", "Steps"], 0.0),
];
const RANGE: &[SettingSpec] = &[number("in", 0.0), number("low", 0.0), number("high", 1.0)];
const CURVE: &[SettingSpec] = &[
    number("in", 0.0),
    choice(
        "curve",
        &["Ease in", "Ease out", "S-curve", "Exponential"],
        0.0,
    ),
    number("strength", 0.5),
];
const MATH: &[SettingSpec] = &[
    number("a", 0.0),
    number("b", 0.0),
    choice(
        "operation",
        &[
            "Add", "Subtract", "Multiply", "Minimum", "Maximum", "Average",
        ],
        0.0,
    ),
];
const SMOOTH: &[SettingSpec] = &[
    number("in", 0.0),
    time("up", 0.0, 60.0, 0.0),
    time("down", 0.0, 60.0, 0.0),
];
const BLEND: &[SettingSpec] = &[number("a", 0.0), number("b", 0.0), number("amount", 0.5)];
const LIMIT: &[SettingSpec] = &[
    number("in", 0.0),
    number("lowest", 0.0),
    number("highest", 1.0),
];
const SNAP: &[SettingSpec] = &[number("in", 0.0), span("levels", 2.0, 256.0, 4.0)];

const fn switch(name: &'static str) -> SettingSpec {
    SettingSpec {
        name,
        range: SettingRange::Switch,
        default: 0.0,
    }
}

// @req FR-829
const PATTERN: &[SettingSpec] = &[
    choice(
        "pattern",
        &["Odd", "Even", "Every n-th", "Halves", "Blocks"],
        0.0,
    ),
    span("size", 1.0, 32.0, 2.0),
    switch("invert"),
];
// @req FR-830
const SPREAD: &[SettingSpec] = &[
    number("phase", 0.0),
    choice("order", &["Forward", "Mirrored"], 0.0),
    choice(
        "along",
        &["Stage left to right", "Front to back", "Patch order"],
        0.0,
    ),
    number("amount", 1.0),
    span("wings", 1.0, 8.0, 1.0),
];
// @req FR-831
const HOLD: &[SettingSpec] = &[
    number("in", 0.0),
    choice("when", &["Next beat", "Next bar", "Trigger"], 0.0),
    switch("trigger"),
];
const DELAY: &[SettingSpec] = &[
    number("in", 0.0),
    time("time", 0.0, 16.0, 1.0),
    choice("clock", CLOCKS, 0.0),
];
const TRIGGER: &[SettingSpec] = &[
    number("in", 0.0),
    choice("every", &["Beat", "Bar", "Level"], 0.0),
    number("level", 0.5),
];
const ENVELOPE: &[SettingSpec] = &[
    switch("trigger"),
    time("attack", 0.0, 60.0, 0.1),
    time("hold", 0.0, 60.0, 0.2),
    time("release", 0.0, 60.0, 0.5),
];

/// The settings of a kind of step.
pub fn settings(kind: StepKind) -> &'static [SettingSpec] {
    match kind {
        StepKind::Clock => CLOCK,
        StepKind::Wave => WAVE,
        StepKind::Steps => STEPS,
        StepKind::Random => RANDOM,
        StepKind::ColourList => COLOUR_LIST,
        StepKind::Hue => HUE,
        StepKind::Shape => SHAPE,
        StepKind::Value => VALUE,
        StepKind::Map => MAP,
        StepKind::Range => RANGE,
        StepKind::Curve => CURVE,
        StepKind::Math => MATH,
        StepKind::Smooth => SMOOTH,
        StepKind::Blend => BLEND,
        StepKind::Limit => LIMIT,
        StepKind::Snap => SNAP,
        StepKind::Script => &[],
        StepKind::Pattern => PATTERN,
        StepKind::Spread => SPREAD,
        StepKind::Hold => HOLD,
        StepKind::Delay => DELAY,
        StepKind::Trigger => TRIGGER,
        StepKind::Envelope => ENVELOPE,
    }
}

/// How many lanes a kind of step writes; any number for a Script step, and
/// 1 to [`super::MAX_RANDOM_WRITES`] for a Random step.
pub fn writes(kind: StepKind) -> Option<usize> {
    match kind {
        StepKind::ColourList | StepKind::Hue => Some(3),
        StepKind::Shape => Some(2),
        // @req FR-918
        StepKind::Script | StepKind::Random => None,
        _ => Some(1),
    }
}

/// The type of the lane that `step` adds as its write `index`; `lanes` are
/// those before the step. A change step that adds a lane copies the type of
/// the lane it reads first.
// @req FR-804
pub(super) fn added_type(
    step: &EffectStep,
    _index: usize,
    lanes: &[(String, LaneType)],
) -> LaneType {
    let read = |setting: &str| {
        let lane = step.settings.get(setting)?.lane.as_ref()?;
        lanes.iter().find(|l| &l.0 == lane).map(|l| l.1)
    };
    match step.kind {
        StepKind::Steps | StepKind::ColourList | StepKind::Hue | StepKind::Value => LaneType::Dmx8,
        StepKind::Shape => LaneType::Dmx16,
        StepKind::Clock
        | StepKind::Wave
        | StepKind::Random
        | StepKind::Script
        | StepKind::Envelope => LaneType::UNIT,
        StepKind::Pattern | StepKind::Trigger => LaneType::Switch,
        StepKind::Spread => read("phase").unwrap_or(LaneType::UNIT),
        StepKind::Map
        | StepKind::Range
        | StepKind::Curve
        | StepKind::Smooth
        | StepKind::Limit
        | StepKind::Snap
        | StepKind::Hold
        | StepKind::Delay => read("in").unwrap_or(LaneType::UNIT),
        StepKind::Math | StepKind::Blend => read("a").unwrap_or(LaneType::UNIT),
    }
}

/// A wave of `phase` (0 to 1), 0 to 1; `duty` is the width of a square and
/// of a pulse.
pub(super) fn wave(shape: u8, phase: f32, duty: f32) -> f32 {
    let p = phase.rem_euclid(1.0);
    match shape {
        0 => 0.5 - 0.5 * (p * std::f32::consts::TAU).cos(),
        1 => 1.0 - (2.0 * p - 1.0).abs(),
        2 => p,
        3 => 1.0 - p,
        4 => f32::from(u8::from(p < duty)),
        _ => {
            if p < duty {
                (std::f32::consts::PI * p / duty).sin()
            } else {
                0.0
            }
        }
    }
}

/// The value of `values` at `phase`, gliding into the next one over the last
/// `glide` share of each part.
pub(super) fn step_value(values: &[f32], phase: f32, glide: f32) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    let at = phase.rem_euclid(1.0) * values.len() as f32;
    let index = (at as usize).min(values.len() - 1);
    let next = values[(index + 1) % values.len()];
    values[index] + (next - values[index]) * blend_share(at - index as f32, glide)
}

/// How far a part that is `within` (0 to 1) done has moved to the next, when
/// it moves over its last `share`.
pub(super) fn blend_share(within: f32, share: f32) -> f32 {
    if share <= 0.0 {
        0.0
    } else {
        ((within - (1.0 - share)) / share).clamp(0.0, 1.0)
    }
}

/// Red, green and blue (0 to 1) of a hue (0 to 1 turns), saturation and
/// brightness.
pub(super) fn hsv(hue: f32, saturation: f32, brightness: f32) -> [f32; 3] {
    let h = hue.rem_euclid(1.0) * 6.0;
    let channel = |n: f32| {
        let k = (n + h) % 6.0;
        brightness * (1.0 - saturation * k.min(4.0 - k).clamp(0.0, 1.0))
    };
    [channel(5.0), channel(3.0), channel(1.0)]
}

/// Pan and tilt offsets of a figure at `phase`, each from -1 to 1.
pub(super) fn figure(figure: u8, phase: f32) -> (f32, f32) {
    let p = phase.rem_euclid(1.0);
    let angle = p * std::f32::consts::TAU;
    match figure {
        0 => (angle.cos(), angle.sin()),
        1 => (angle.sin(), (2.0 * angle).sin()),
        2 => (angle.cos(), 0.0),
        3 => polygon(&[(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)], p),
        _ => polygon(&[(0.0, 1.0), (-0.866, -0.5), (0.866, -0.5)], p),
    }
}

/// The point at `phase` on the way round a polygon.
fn polygon(corners: &[(f32, f32)], phase: f32) -> (f32, f32) {
    let at = phase * corners.len() as f32;
    let index = (at as usize).min(corners.len() - 1);
    let (from, to) = (corners[index], corners[(index + 1) % corners.len()]);
    let share = at - index as f32;
    (
        from.0 + (to.0 - from.0) * share,
        from.1 + (to.1 - from.1) * share,
    )
}

/// `x` (0 to 1) bent by a response curve with a strength (0 to 1).
pub(super) fn curve(kind: u8, x: f32, strength: f32) -> f32 {
    let k = 1.0 + 3.0 * strength;
    match kind {
        0 => x.powf(k),
        1 => 1.0 - (1.0 - x).powf(k),
        2 => {
            let (a, b) = (x.powf(k), (1.0 - x).powf(k));
            a / (a + b)
        }
        _ => {
            let a = 6.0 * strength;
            if a <= 0.0 {
                x
            } else {
                (a * x).exp_m1() / a.exp_m1()
            }
        }
    }
}

/// The most points of a Map step.
const MAX_POINTS: usize = 32;

/// Whether the points of a Map step are a curve: on the plane, from input 0
/// to input 1, each further right than the one before (FR-827).
pub(super) fn points_hold(points: &[[f32; 2]]) -> bool {
    let inside = |v: f32| (0.0..=1.0).contains(&v);
    (2..=MAX_POINTS).contains(&points.len())
        && points.iter().all(|p| inside(p[0]) && inside(p[1]))
        && points.windows(2).all(|p| p[0][0] < p[1][0])
        && points.first().is_some_and(|p| p[0] == 0.0)
        && points.last().is_some_and(|p| p[0] == 1.0)
}

/// The slope of the part of the curve that starts at point `k`.
fn slope(points: &[[f32; 2]], k: usize) -> f32 {
    let (from, to) = (points[k], points[k + 1]);
    (to[1] - from[1]) / (to[0] - from[0]).max(1e-6)
}

/// The tangent of the smooth curve at point `k` before it is limited.
fn tangent(points: &[[f32; 2]], k: usize) -> f32 {
    let last = points.len() - 1;
    if k == 0 {
        return slope(points, 0);
    }
    if k == last {
        return slope(points, last - 1);
    }
    let (before, after) = (slope(points, k - 1), slope(points, k));
    if before * after <= 0.0 {
        0.0
    } else {
        (before + after) / 2.0
    }
}

/// The output of a Map step at input `x`: a smooth curve that does not
/// overshoot (mode 0), straight lines (1) or steps (2) between the points.
/// Without points the input passes as it is. No allocation (NFR-070).
// @req FR-827
pub fn map(points: &[[f32; 2]], mode: u8, x: f32) -> f32 {
    if points.len() < 2 {
        return x.clamp(0.0, 1.0);
    }
    // The tangents, limited part by part from the left.
    let mut m = [0.0f32; MAX_POINTS];
    let n = points.len().min(MAX_POINTS);
    for (k, value) in m.iter_mut().enumerate().take(n) {
        *value = tangent(&points[..n], k);
    }
    for k in 0..n - 1 {
        let d = slope(points, k);
        if d == 0.0 {
            m[k] = 0.0;
            m[k + 1] = 0.0;
            continue;
        }
        let (a, b) = (m[k] / d, m[k + 1] / d);
        let sum = a * a + b * b;
        if sum > 9.0 {
            let tau = 3.0 / sum.sqrt();
            m[k] = tau * a * d;
            m[k + 1] = tau * b * d;
        }
    }
    let mut k = 0;
    while k < n - 2 && x > points[k + 1][0] {
        k += 1;
    }
    let ([x0, y0], [x1, y1]) = (points[k], points[k + 1]);
    let h = (x1 - x0).max(1e-6);
    let t = ((x - x0) / h).clamp(0.0, 1.0);
    let y = match mode {
        2 => {
            if x >= x1 {
                y1
            } else {
                y0
            }
        }
        1 => y0 + (y1 - y0) * t,
        _ => {
            let (t2, t3) = (t * t, t * t * t);
            (2.0 * t3 - 3.0 * t2 + 1.0) * y0
                + (t3 - 2.0 * t2 + t) * h * m[k]
                + (-2.0 * t3 + 3.0 * t2) * y1
                + (t3 - t2) * h * m[k + 1]
        }
    };
    y.clamp(0.0, 1.0)
}

/// A fixed hash of two numbers, 0 up to 1.
pub(super) fn random(a: u64, b: u64) -> f32 {
    let mut h = a
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(b.wrapping_mul(0xC2B2_AE3D_27D4_EB4F));
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 29;
    (h >> 40) as f32 / (1u64 << 24) as f32
}
