// Cost of a frame when every fixture is driven through group channels with
// processing (US-123). The measurement on a Raspberry Pi 4 is TC-095 in
// docs/test-plan.adoc.

use crate::common;

use std::time::{Duration, Instant};

use common::effects::{on_group, sawtooth};
use common::fixture_type;
use dmx_studio::effects::EffectTarget;
use dmx_studio::engine::{
    Attribute, Engine, FixtureId, FlowQuery, Percent, Processing, ResponseCurve,
};

/// Four full universes of RGBW pars with intensity (102 per universe), one
/// group per universe; every group channel has a limit, a curve and
/// smoothing, a control on each, and two effects run on every group.
fn full_rig(now: Instant) -> (Engine, Vec<FixtureId>) {
    rig(now, true)
}

/// The same rig; with `through_groups` false, controls and effects go
/// to the fixtures directly and no group channel has processing.
fn rig(now: Instant, through_groups: bool) -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let par = fixture_type(
        "Par",
        &[
            Attribute::Intensity,
            Attribute::Red,
            Attribute::Green,
            Attribute::Blue,
            Attribute::White,
        ],
    );
    engine.set_effect_definition(sawtooth("Ramp", 2.0)).unwrap();
    let mut all = Vec::new();
    for universe in 1..=4u16 {
        let ids: Vec<FixtureId> = (0..102u16)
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
        for (channel, attribute) in [
            ("Intensity", Attribute::Intensity),
            ("Red", Attribute::Red),
            ("Green", Attribute::Green),
            ("Blue", Attribute::Blue),
            ("White", Attribute::White),
        ] {
            if !through_groups {
                engine.set_from("Fader", &ids, attribute, Percent(70.0));
                continue;
            }
            engine
                .set_processing(
                    &group,
                    channel,
                    Processing {
                        limit: 90.0,
                        curve: ResponseCurve::SCurve,
                        strength: 50.0,
                        smooth_ms: 500,
                    },
                )
                .unwrap();
            engine
                .send_group_channel("Fader", &group, channel, Percent(70.0), now)
                .unwrap();
        }
        for (name, attribute) in [("Red", Attribute::Red), ("Intensity", Attribute::Intensity)] {
            let instance = format!("{name} {universe}");
            let mut effect = on_group(&instance, "Ramp", &group, attribute);
            if through_groups {
                effect.outputs = [(
                    "Level".into(),
                    EffectTarget::Channel {
                        channel: name.into(),
                    },
                )]
                .into();
            }
            engine.set_effect_instance(effect).unwrap();
            engine.start_effect(&instance, now).unwrap();
        }
        all.extend(ids);
    }
    (engine, all)
}

/// The average time to compute a frame of `engine` over 40 frames.
fn frame_time(engine: &Engine, now: Instant) -> Duration {
    let frames = 40u32;
    let start = Instant::now();
    for step in 0..frames {
        let frame = engine.frame_at(now + Duration::from_millis(25 * u64::from(step)));
        assert_eq!(frame.universes(), vec![1, 2, 3, 4]);
    }
    start.elapsed() / frames
}

// Absolute times depend on the build (tests run without optimisation and
// with coverage); the cost of group channels is measured against the same
// show driven directly. The real-time check is in tests/timing.rs and
// TC-095.
// @req US-123, NFR-045
#[test]
fn group_channels_with_processing_add_little_to_a_frame() {
    let now = Instant::now();
    let (direct, _) = rig(now, false);
    let (grouped, _) = full_rig(now);
    frame_time(&direct, now);

    let without = frame_time(&direct, now);
    let with = frame_time(&grouped, now);

    assert!(
        with < without * 2,
        "a frame took {with:?} through group channels, {without:?} directly"
    );
}

// @req US-123, NFR-045, NFR-044
#[test]
fn a_watched_report_of_a_fixture_costs_about_a_frame() {
    let now = Instant::now();
    let (engine, ids) = full_rig(now);

    let start = Instant::now();
    for _ in 0..10 {
        let report = engine.flow(
            &FlowQuery::Fixtures {
                fixtures: ids[..4].to_vec(),
            },
            now,
        );
        assert_eq!(report.fixtures.len(), 4);
    }
    let average = start.elapsed() / 10;

    let frame = frame_time(&engine, now);
    assert!(
        average < frame * 3,
        "a report took {average:?} on average, a frame {frame:?}"
    );
}
