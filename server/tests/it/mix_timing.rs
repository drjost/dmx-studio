// NFR-092: with 4 universes whose channels are driven by up to 8 sources
// with rules other than the defaults, effects running and the Signal flow
// report of 100 fixtures watched, each universe is sent 40 times per second.
// These tests check the numbers on the build machine; the measurement on a
// Raspberry Pi 4 (no gap over 50 ms, values shown at least 5 times per
// second) is TC-116 in docs/test-plan.adoc and still to be done (DOD).

use crate::common;

use std::time::{Duration, Instant};

use common::effects::{on_group, sawtooth};
use common::fixture_type;
use dmx_studio::engine::{
    Attribute, ChannelRule, ChannelType, Engine, FixtureId, FlowQuery, Percent,
};

const ATTRIBUTES: [Attribute; 5] = [
    Attribute::Intensity,
    Attribute::Red,
    Attribute::Green,
    Attribute::Blue,
    Attribute::White,
];

/// Four universes of 100 five-channel pars each, in one group per universe.
/// Every channel has 6 controls and an effect or a scene on top of them: up
/// to 8 sources. With `rules`, the channel types take the rules other than
/// the defaults, and every second channel one of its own.
fn rig(rules: bool, now: Instant) -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &ATTRIBUTES);
    engine.set_effect_definition(sawtooth("Ramp", 2.0)).unwrap();
    let mut all = Vec::new();
    for universe in 1..=4u16 {
        let ids: Vec<FixtureId> = (0..100u16)
            .map(|i| {
                engine
                    .add_fixture(
                        &format!("Par {universe}.{i}"),
                        &par,
                        "Standard",
                        universe,
                        1 + i * 5,
                    )
                    .unwrap()
            })
            .collect();
        let group = format!("Universe {universe}");
        engine.save_group(&group, &ids).unwrap();
        all.extend(ids);
        for attribute in [Attribute::Intensity, Attribute::Red] {
            let name = format!("{attribute:?} {universe}");
            let mut effect = on_group(&name, "Ramp", &group, attribute);
            effect.fade_ms = 60_000;
            engine.set_effect_instance(effect).unwrap();
            engine.start_effect(&name, now).unwrap();
        }
    }
    for attribute in ATTRIBUTES {
        engine.set(&all, attribute, Percent(10.0));
        for fader in 0..6u8 {
            let level = Percent(10.0 + f32::from(fader) * 7.0);
            engine.set_from(&format!("Fader {fader}"), &all, attribute, level);
        }
    }
    if rules {
        engine.set_mix_default(ChannelType::Intensity, ChannelRule::Average);
        engine.set_mix_default(ChannelType::Colour, ChannelRule::Lowest);
        for (i, &id) in all.iter().enumerate().step_by(2) {
            let rule = [ChannelRule::Top, ChannelRule::Add, ChannelRule::Highest][i / 2 % 3];
            for attribute in ATTRIBUTES {
                engine.set_channel_rule(id, attribute, Some(rule)).unwrap();
            }
        }
    }
    (engine, all)
}

/// The average time to compute one of 40 frames.
fn frame_time(engine: &Engine, now: Instant) -> Duration {
    let start = Instant::now();
    for step in 0..40 {
        let frame = engine.frame_at(now + Duration::from_millis(25 * step));
        assert_eq!(frame.universes(), vec![1, 2, 3, 4]);
    }
    start.elapsed() / 40
}

// Absolute times depend on the build (tests run without optimisation and
// with coverage), so this run compares with the same show under the default
// rules; the time budget is checked by the test below.
// @req NFR-092
#[test]
fn orders_and_rules_of_their_own_add_little_to_a_frame() {
    let now = Instant::now();
    let (default, _) = rig(false, now);
    let (ruled, _) = rig(true, now);
    frame_time(&default, now);

    let without = frame_time(&default, now);
    let with = frame_time(&ruled, now);

    assert!(
        with < without * 2,
        "a frame took {with:?} with rules of their own, {without:?} by default"
    );
}

// @req NFR-092
#[test]
#[ignore = "real-time test: cargo test --release --test it mix_timing:: -- --ignored, on an idle CPU"]
fn a_watched_frame_of_four_universes_takes_less_than_half_a_frame_period() {
    let now = Instant::now();
    let (engine, ids) = rig(true, now);
    let watched = FlowQuery::Fixtures {
        fixtures: ids[..100].to_vec(),
    };

    let frame = frame_time(&engine, now);
    let start = Instant::now();
    for _ in 0..10 {
        assert_eq!(engine.flow(&watched, now).fixtures.len(), 100);
    }
    let report = start.elapsed() / 10;

    println!("frame {frame:?}, report of 100 fixtures {report:?}");
    assert!(
        frame < Duration::from_micros(12_500),
        "one frame took {frame:?}"
    );
    // The engine thread makes 40 frames and at most 10 reports a second.
    assert!(
        frame * 40 + report * 10 < Duration::from_millis(750),
        "frames of {frame:?} and reports of {report:?}"
    );
}
