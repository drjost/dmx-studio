// Effect instances as sources of channels beside what is set and stored: the
// mix rule, groups that change, palette colours and the speed master.

use crate::common;

use std::time::{Duration, Instant};

use common::effects::*;
use common::output::{dimmers, pars, percent, secs};
use dmx_studio::effects::{EffectDefinition, EffectTarget, StepKind};
use dmx_studio::engine::{
    Attribute, Engine, FixtureId, PaletteColour, PaletteRef, Percent, Rgb, Step,
};

/// The cycle of the ramps.
const CYCLE: Duration = Duration::from_secs(4);

/// Makes the instance `name` of `definition` on `group` and starts it.
fn run(
    engine: &mut Engine,
    name: &str,
    definition: EffectDefinition,
    group: &str,
    attribute: Attribute,
    now: Instant,
) {
    let of = definition.name.clone();
    engine.set_effect_definition(definition).unwrap();
    engine
        .set_effect_instance(on_group(name, &of, group, attribute))
        .unwrap();
    engine.start_effect(name, now).unwrap();
}

/// The time between two frames.
const FRAME: Duration = Duration::from_millis(25);

/// The percent of each of `channels` in every frame of `span` from `from`.
/// Effects move forward with the ticks, so the frames are ticked in order.
fn watch(engine: &mut Engine, from: Instant, span: Duration, channels: &[usize]) -> Vec<Vec<f32>> {
    let mut seen = vec![Vec::new(); channels.len()];
    for k in 0..=(span.as_millis() / FRAME.as_millis()) as u32 {
        let at = from + FRAME * k;
        engine.tick(at);
        for (values, &channel) in seen.iter_mut().zip(channels) {
            values.push(percent(engine, at, channel));
        }
    }
    seen
}

fn range(values: &[f32]) -> (f32, f32) {
    let low = values.iter().copied().fold(f32::MAX, f32::min);
    let high = values.iter().copied().fold(f32::MIN, f32::max);
    (low, high)
}

fn swing(values: &[f32]) -> f32 {
    let (low, high) = range(values);
    high - low
}

/// Two dimmers, the first in the group "Front", with a ramp on "Front".
fn on_front() -> (Engine, Vec<FixtureId>, Instant) {
    let (mut engine, ids) = dimmers(2);
    engine.save_group("Front", &ids[..1]).unwrap();
    let start = Instant::now();
    run(
        &mut engine,
        "Wave",
        sawtooth("Ramp", 4.0),
        "Front",
        Attribute::Intensity,
        start,
    );
    (engine, ids, start)
}

// @req FR-055, FR-815
#[test]
fn an_effect_on_a_group_runs_on_the_current_fixtures_of_the_group() {
    let (mut engine, ids, start) = on_front();
    let seen = watch(&mut engine, start, CYCLE, &[1, 2]);
    assert!(swing(&seen[0]) > 90.0, "dimmer 1 in the group");
    assert_eq!(swing(&seen[1]), 0.0, "dimmer 2 not yet");

    engine.set_group_fixtures("Front", &ids).unwrap();

    let seen = watch(&mut engine, start + CYCLE + FRAME, CYCLE, &[2]);
    assert!(
        swing(&seen[0]) > 90.0,
        "dimmer 2 joins the effect with the group"
    );
}

// @req FR-055
#[test]
fn an_effect_on_a_group_keeps_running_when_the_group_is_renamed() {
    let (mut engine, ids, start) = on_front();

    engine.rename_group("Front", "Stage").unwrap();
    engine.set_group_fixtures("Stage", &ids).unwrap();

    let seen = watch(&mut engine, start, CYCLE, &[1, 2]);
    for (channel, values) in [1, 2].into_iter().zip(&seen) {
        assert!(
            swing(values) > 90.0,
            "channel {channel} follows the renamed group"
        );
    }
}

// @req FR-372, FR-815
#[test]
fn an_effect_wins_on_intensity_only_where_it_is_higher_and_replaces_a_colour() {
    let (mut engine, ids) = pars(1);
    engine.save_group("Par", &ids).unwrap();
    engine.set(&ids, Attribute::Red, Percent(30.0));
    engine.set(&ids, Attribute::Intensity, Percent(30.0));
    let start = Instant::now();

    run(
        &mut engine,
        "Red",
        sawtooth("Ramp", 4.0),
        "Par",
        Attribute::Red,
        start,
    );
    run(
        &mut engine,
        "Light",
        sawtooth("Ramp", 4.0),
        "Par",
        Attribute::Intensity,
        start,
    );

    let seen = watch(&mut engine, start, CYCLE, &[2, 1]);
    let (low, high) = range(&seen[0]);
    assert!(low <= 2.0 && high >= 98.0, "red from {low} % to {high} %");
    let (low, high) = range(&seen[1]);
    assert!(
        (29.0..=31.0).contains(&low) && high >= 98.0,
        "intensity from {low} % to {high} %"
    );
}

const GOLD: Rgb = Rgb {
    red: 100.0,
    green: 80.0,
    blue: 0.0,
};

const ORANGE: Rgb = Rgb {
    red: 100.0,
    green: 40.0,
    blue: 0.0,
};

fn assert_colour(engine: &Engine, at: Instant, colour: Rgb, what: &str) {
    for (channel, level) in [(2, colour.red), (3, colour.green), (4, colour.blue)] {
        let actual = percent(engine, at, channel);
        assert!(
            (actual - level).abs() <= 1.0,
            "{what}: channel {channel} is {actual} %, expected {level} %"
        );
    }
}

// @req FR-941, FR-826
#[test]
fn a_colour_list_follows_a_renamed_and_changed_palette_colour() {
    let (mut engine, ids) = pars(1);
    engine.save_group("Par", &ids).unwrap();
    let gold = PaletteColour {
        name: "Gold".into(),
        colour: GOLD,
    };
    engine.save_palette("Warm", &[gold]).unwrap();
    let mut list = step(
        1,
        StepKind::ColourList,
        &[],
        &[add("R"), add("G"), add("B")],
    );
    list.colours = vec![Step::Palette(PaletteRef {
        palette: "Warm".into(),
        colour: "Gold".into(),
    })];
    engine
        .set_effect_definition(definition("Gold", Vec::new(), vec![list], &["R", "G", "B"]))
        .unwrap();
    let mut instance = on_group("Glow", "Gold", "Par", Attribute::Red);
    instance.outputs = [
        ("R", Attribute::Red),
        ("G", Attribute::Green),
        ("B", Attribute::Blue),
    ]
    .map(|(name, attribute)| (name.to_string(), EffectTarget::Attribute { attribute }))
    .into();
    engine.set_effect_instance(instance).unwrap();
    let start = Instant::now();
    engine.start_effect("Glow", start).unwrap();
    assert_colour(&engine, start + secs(0.5), GOLD, "gold at first");

    engine.rename_palette_colour("Warm", "Gold", "Sun").unwrap();
    engine.set_palette_colour("Warm", "Sun", ORANGE).unwrap();

    assert_colour(&engine, start + secs(1.0), ORANGE, "the renamed colour");
}

// @req FR-106, FR-820
#[test]
fn a_speed_master_of_half_doubles_every_cycle_time_without_restarting() {
    let (mut engine, ids) = dimmers(2);
    engine.save_group("One", &ids[..1]).unwrap();
    engine.save_group("Two", &ids[1..]).unwrap();
    let start = Instant::now();
    let level = Attribute::Intensity;
    run(&mut engine, "A", sawtooth("Fast", 2.0), "One", level, start);
    run(&mut engine, "B", sawtooth("Slow", 4.0), "Two", level, start);
    // Halfway through a cycle of both.
    let change = start + Duration::from_secs(9);
    let seen = watch(&mut engine, start, Duration::from_secs(9), &[1, 2]);
    let before = [*seen[0].last().unwrap(), *seen[1].last().unwrap()];

    engine.set_speed_master(50.0, change);

    let seen = watch(
        &mut engine,
        change + FRAME,
        Duration::from_secs(16),
        &[1, 2],
    );
    for (index, (b, values)) in before.iter().zip(&seen).enumerate() {
        let a = values[0];
        assert!(
            (a - b).abs() < 6.0,
            "effect {} continues from its point: {b} % before, {a} % after",
            index + 1
        );
    }
    for (values, period) in seen.iter().zip([4.0, 8.0]) {
        let frames = (secs(period).as_millis() / FRAME.as_millis()) as usize;
        assert!(swing(values) > 90.0, "the effect still runs");
        for (now, later) in values.iter().zip(&values[frames..]) {
            // A ramp falls from full to zero within one frame.
            assert!(
                (now - later).abs() <= 3.0 || (now - later).abs() >= 97.0,
                "{now} % and {period} s later {later} %"
            );
        }
    }
}
