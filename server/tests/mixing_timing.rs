// Cost of a frame when every fixture is driven through group channels with
// processing (US-123). The measurement on a Raspberry Pi 4 is TC-095 in
// docs/test-plan.adoc.

mod common;

use std::time::{Duration, Instant};

use common::{anim, fixture_type};
use dmx_studio::engine::{
    Attribute, Engine, FixtureId, FlowQuery, Layer, Percent, Processing, ResponseCurve, Shape,
    Target,
};

/// Four full universes of RGBW pars with intensity (102 per universe), one
/// group per universe; every group channel has a limit, a curve and
/// smoothing, a control on each, and an absolute and a relative animation
/// run on every group.
fn full_rig(now: Instant) -> (Engine, Vec<FixtureId>) {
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
    let mut all = Vec::new();
    for universe in 1..=4u16 {
        let ids: Vec<FixtureId> = (0..102u16)
            .map(|i| {
                engine
                    .add_fixture(&format!("Par {universe}.{i}"), &par, "Standard", universe, 1 + i * 5)
                    .unwrap()
            })
            .collect();
        let group = format!("Universe {universe}");
        engine.save_group(&group, &ids).unwrap();
        for channel in ["Intensity", "Red", "Green", "Blue", "White"] {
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
        let mut chase = anim::shape(&format!("Chase {universe}"), &[], Shape::Sine);
        chase.target = Target::Group(group.clone());
        chase.pattern = dmx_studio::engine::Pattern::Shape {
            shape: Shape::Sine,
            attribute: Attribute::Red,
        };
        engine.start_animation(chase, now).unwrap();
        let mut breathe = anim::shape(&format!("Breathe {universe}"), &[], Shape::Triangle);
        breathe.target = Target::Group(group);
        breathe.layer = Layer::Relative;
        engine.start_animation(breathe, now).unwrap();
        all.extend(ids);
    }
    (engine, all)
}

// @req US-123, NFR-045
#[test]
fn a_frame_through_group_channels_takes_well_under_the_frame_period() {
    let now = Instant::now();
    let (engine, _) = full_rig(now);
    let frames = 40u32;

    let start = Instant::now();
    for step in 0..frames {
        let frame = engine.frame_at(now + Duration::from_millis(25 * u64::from(step)));
        assert_eq!(frame.universes(), vec![1, 2, 3, 4]);
    }
    let average = start.elapsed() / frames;

    assert!(
        average < Duration::from_millis(12),
        "a frame took {average:?} on average"
    );
}

// @req US-123, NFR-045, NFR-044
#[test]
fn a_watched_report_of_a_fixture_is_cheap() {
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

    assert!(
        average < Duration::from_millis(25),
        "a report took {average:?} on average"
    );
}
