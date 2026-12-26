// Group channels: automatic, added and own channels, their routing and their
// processing (US-113, US-114, US-115; ADR-0060).

use crate::common;

use std::time::{Duration, Instant};

use common::effects::{on_group, sawtooth};
use common::fixture_type;
use dmx_studio::effects::EffectTarget;
use dmx_studio::engine::{
    Attribute, ChannelDetail, ChannelRoute, Engine, FixtureId, FixtureType, GroupChannelKind, Mode,
    OfferedAttribute, Percent, Processing, ResponseCurve,
};
use dmx_studio::layouts::{Layout, Link};

/// Two pars with intensity, red, green and blue at addresses 1 and 5 and two
/// with white as well at 9 and 14, all in the group "Front".
fn rig() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let rgb = [
        Attribute::Intensity,
        Attribute::Red,
        Attribute::Green,
        Attribute::Blue,
    ];
    let par = fixture_type("Par", &rgb);
    let mut rgbw = rgb.to_vec();
    rgbw.push(Attribute::White);
    let par_w = fixture_type("Par W", &rgbw);
    let ids = vec![
        engine.add_fixture("Par 1", &par, "Standard", 1, 1).unwrap(),
        engine.add_fixture("Par 2", &par, "Standard", 1, 5).unwrap(),
        engine
            .add_fixture("Par 3", &par_w, "Standard", 1, 9)
            .unwrap(),
        engine
            .add_fixture("Par 4", &par_w, "Standard", 1, 14)
            .unwrap(),
    ];
    engine.save_group("Front", &ids).unwrap();
    (engine, ids)
}

fn output(engine: &Engine, at: Instant, channel: usize) -> u8 {
    engine.frame_at(at).universe(1)[channel - 1]
}

fn dmx(level: f32) -> u8 {
    Percent(level).to_dmx()
}

fn names(engine: &Engine, group: &str) -> Vec<(String, GroupChannelKind)> {
    engine
        .group_channels(group)
        .unwrap()
        .into_iter()
        .map(|c| (c.name, c.kind))
        .collect()
}

fn routed(engine: &Engine, group: &str, channel: &str) -> usize {
    let channels = engine.group_channels(group).unwrap();
    let channel = channels.iter().find(|c| c.name == channel).unwrap();
    channel
        .routes
        .iter()
        .filter(|r| r.attribute.is_some())
        .count()
}

// @req US-113, FR-350, FR-356
#[test]
fn a_group_has_an_automatic_channel_for_each_shared_attribute() {
    let (engine, _) = rig();

    assert_eq!(
        names(&engine, "Front"),
        vec![
            ("Intensity".to_string(), GroupChannelKind::Automatic),
            ("Red".to_string(), GroupChannelKind::Automatic),
            ("Green".to_string(), GroupChannelKind::Automatic),
            ("Blue".to_string(), GroupChannelKind::Automatic),
        ]
    );
    assert_eq!(routed(&engine, "Front", "Red"), 4);
    assert!(engine.group_channels("Back").is_err());
}

// @req US-113, FR-351
#[test]
fn automatic_channels_follow_the_fixtures_of_the_group() {
    let (mut engine, ids) = rig();
    let dimmer = fixture_type("Dimmer", &[Attribute::Intensity]);
    let extra = engine
        .add_fixture("Dimmer", &dimmer, "Standard", 2, 1)
        .unwrap();

    let mut members = ids.clone();
    members.push(extra);
    engine.set_group_fixtures("Front", &members).unwrap();
    assert_eq!(
        names(&engine, "Front"),
        vec![("Intensity".to_string(), GroupChannelKind::Automatic)]
    );

    engine.set_group_fixtures("Front", &ids[2..]).unwrap();
    assert!(
        names(&engine, "Front")
            .iter()
            .any(|(name, kind)| name == "White" && *kind == GroupChannelKind::Automatic)
    );
}

// @req US-113, FR-352
#[test]
fn attributes_of_only_some_fixtures_are_offered_with_their_count() {
    let (engine, _) = rig();

    assert_eq!(
        engine.offered_attributes("Front").unwrap(),
        vec![OfferedAttribute {
            attribute: Attribute::White,
            label: None,
            fixtures: 2,
            of: 4,
        }]
    );
}

// @req US-113, FR-353
#[test]
fn an_added_channel_drives_only_the_fixtures_that_have_the_attribute() {
    let (mut engine, _) = rig();
    let now = Instant::now();

    engine.add_group_channel("Front", Attribute::White).unwrap();
    engine
        .send_group_channel("Fader", "Front", "White", Percent(60.0), now)
        .unwrap();

    assert!(names(&engine, "Front").contains(&("White".to_string(), GroupChannelKind::Added)));
    assert_eq!(routed(&engine, "Front", "White"), 2);
    assert_eq!(output(&engine, now, 13), dmx(60.0), "white of Par 3");
    assert_eq!(output(&engine, now, 18), dmx(60.0), "white of Par 4");
    assert!(engine.offered_attributes("Front").unwrap().is_empty());
}

// @req US-113, FR-354
#[test]
fn an_own_channel_drives_nothing_until_it_is_routed() {
    let (mut engine, _) = rig();
    let now = Instant::now();

    let name = engine.create_group_channel("Front", "Warm").unwrap();
    engine
        .send_group_channel("Fader", "Front", &name, Percent(80.0), now)
        .unwrap();

    assert_eq!(name, "Warm");
    assert!(names(&engine, "Front").contains(&("Warm".to_string(), GroupChannelKind::Own)));
    assert_eq!(routed(&engine, "Front", "Warm"), 0);
    assert!(engine.frame_at(now).universe(1).iter().all(|&v| v == 0));
    engine
        .rename_group_channel("Front", "Warm", "Amber")
        .unwrap();
    assert!(names(&engine, "Front").contains(&("Amber".to_string(), GroupChannelKind::Own)));
}

// @req US-113, FR-354
#[test]
fn a_control_still_drives_an_own_channel_after_it_is_renamed() {
    let (mut engine, ids) = rig();
    let now = Instant::now();
    engine.create_group_channel("Front", "Warm").unwrap();
    engine
        .set_channel_route(
            "Front",
            "Warm",
            ChannelRoute {
                fixture: ids[0],
                attribute: Some(Attribute::Red),
                scale: 100.0,
                invert: false,
            },
        )
        .unwrap();
    let target = |channel: &str| Link::GroupChannel {
        group: "Front".into(),
        channel: channel.into(),
    };
    let layout: Layout = serde_json::from_value(serde_json::json!({
        "name": "Desk", "columns": 8, "rows": 6,
        "pages": [{"name": "Show", "controls": [
            {"name": "Linked", "kind": "Fader", "x": 1, "y": 1, "w": 1, "h": 3,
             "behaviour": "Attribute", "link": target("Warm")},
            {"name": "Targeted", "kind": "Fader", "x": 2, "y": 1, "w": 1, "h": 3,
             "behaviour": "Attribute", "targets": [target("Warm")]},
        ]}],
    }))
    .unwrap();
    engine.set_layout(layout).unwrap();

    engine
        .rename_group_channel("Front", "Warm", "Amber")
        .unwrap();

    let controls = &engine.layouts()[0].pages[0].controls;
    assert_eq!(controls[0].targets, [target("Amber")]);
    assert_eq!(controls[1].targets, [target("Amber")]);
    let Link::GroupChannel { group, channel } = &controls[1].targets[0] else {
        panic!("not a group channel");
    };
    let (group, channel) = (group.clone(), channel.clone());
    engine
        .send_group_channel("Targeted", &group, &channel, Percent(80.0), now)
        .unwrap();
    assert_eq!(output(&engine, now, 2), dmx(80.0), "red of Par 1");
}

// @req US-113, FR-355
#[test]
fn added_and_own_channels_can_be_deleted_and_automatic_ones_cannot() {
    let (mut engine, _) = rig();
    engine.add_group_channel("Front", Attribute::White).unwrap();
    engine.create_group_channel("Front", "Warm").unwrap();

    engine.delete_group_channel("Front", "White").unwrap();
    engine.delete_group_channel("Front", "Warm").unwrap();

    assert_eq!(names(&engine, "Front").len(), 4);
    assert!(engine.delete_group_channel("Front", "Red").is_err());
    assert_eq!(names(&engine, "Front").len(), 4);
}

// @req US-113, FR-356
#[test]
fn a_changed_routing_marks_the_channel_as_changed() {
    let (mut engine, ids) = rig();

    engine
        .set_channel_route(
            "Front",
            "Red",
            ChannelRoute {
                fixture: ids[0],
                attribute: None,
                scale: 100.0,
                invert: false,
            },
        )
        .unwrap();

    let channels = engine.group_channels("Front").unwrap();
    let red = channels.iter().find(|c| c.name == "Red").unwrap();
    assert!(red.changed);
    assert_eq!(red.kind, GroupChannelKind::Automatic);
    assert_eq!(routed(&engine, "Front", "Red"), 3);
}

// @req US-114, FR-357, FR-360
#[test]
fn an_own_channel_drives_the_channel_chosen_for_each_fixture() {
    let (mut engine, ids) = rig();
    let now = Instant::now();
    engine.create_group_channel("Front", "Warm").unwrap();
    for (fixture, attribute) in [(ids[2], Attribute::White), (ids[1], Attribute::Red)] {
        engine
            .set_channel_route(
                "Front",
                "Warm",
                ChannelRoute {
                    fixture,
                    attribute: Some(attribute),
                    scale: 100.0,
                    invert: false,
                },
            )
            .unwrap();
    }

    engine
        .send_group_channel("Fader", "Front", "Warm", Percent(80.0), now)
        .unwrap();

    assert_eq!(output(&engine, now, 13), dmx(80.0), "white of Par 3");
    assert_eq!(output(&engine, now, 6), dmx(80.0), "red of Par 2");
    assert_eq!(output(&engine, now, 2), 0, "Par 1 not routed");
}

// @req US-114, FR-358
#[test]
fn a_scaled_route_passes_the_value_times_its_percentage() {
    let (mut engine, ids) = rig();
    let now = Instant::now();
    engine
        .set_channel_route(
            "Front",
            "Intensity",
            ChannelRoute {
                fixture: ids[1],
                attribute: Some(Attribute::Intensity),
                scale: 50.0,
                invert: false,
            },
        )
        .unwrap();

    engine
        .send_group_channel("Fader", "Front", "Intensity", Percent(80.0), now)
        .unwrap();

    assert_eq!(output(&engine, now, 5), dmx(40.0), "scaled");
    assert_eq!(output(&engine, now, 1), dmx(80.0), "not scaled");
}

// @req US-114, FR-359
#[test]
fn an_inverted_route_passes_the_highest_value_minus_the_scaled_value() {
    let (mut engine, ids) = rig();
    let now = Instant::now();
    engine
        .set_channel_route(
            "Front",
            "Red",
            ChannelRoute {
                fixture: ids[0],
                attribute: Some(Attribute::Red),
                scale: 100.0,
                invert: true,
            },
        )
        .unwrap();

    engine
        .send_group_channel("Fader", "Front", "Red", Percent(30.0), now)
        .unwrap();

    assert_eq!(output(&engine, now, 2), dmx(70.0));
    assert_eq!(output(&engine, now, 6), dmx(30.0));
}

// @req US-114, FR-360
#[test]
fn a_group_channel_sets_both_parts_of_a_16_bit_channel() {
    let mut engine = Engine::new();
    let head = FixtureType {
        name: "Head".into(),
        modes: vec![Mode {
            name: "16 bit".into(),
            channels: vec![Attribute::Pan, Attribute::Pan],
            details: vec![
                ChannelDetail::default(),
                ChannelDetail {
                    fine_of: Some(0),
                    ..Default::default()
                },
            ],
        }],
        ..Default::default()
    };
    let id = engine.add_fixture("Head", &head, "16 bit", 1, 1).unwrap();
    engine.save_group("Heads", &[id]).unwrap();
    let now = Instant::now();

    engine
        .send_group_channel("Pan", "Heads", "Pan", Percent(50.0), now)
        .unwrap();

    let wide = (0.5f32 * 65535.0).round() as u16;
    assert_eq!(output(&engine, now, 1), (wide >> 8) as u8, "coarse");
    assert_eq!(output(&engine, now, 2), (wide & 0xFF) as u8, "fine");
}

// @req US-114, FR-360, FR-815
#[test]
fn an_effect_on_the_group_passes_through_its_group_channel() {
    let (mut engine, _) = rig();
    let now = Instant::now();
    engine
        .set_processing(
            "Front",
            "Intensity",
            Processing {
                limit: 50.0,
                ..Processing::default()
            },
        )
        .unwrap();
    engine.set_effect_definition(sawtooth("Ramp", 4.0)).unwrap();
    let mut chase = on_group("Chase", "Ramp", "Front", Attribute::Intensity);
    chase.outputs = [(
        "Level".into(),
        EffectTarget::Channel {
            channel: "Intensity".into(),
        },
    )]
    .into();
    engine.set_effect_instance(chase).unwrap();

    engine.start_effect("Chase", now).unwrap();

    let highest = (0..16)
        .map(|step| output(&engine, now + Duration::from_millis(250 * step), 1))
        .max()
        .unwrap();
    assert_eq!(highest, dmx(50.0));
}

// @req US-114, FR-361
#[test]
fn returning_to_automatic_discards_the_changed_routing() {
    let (mut engine, ids) = rig();
    let now = Instant::now();
    engine
        .set_channel_route(
            "Front",
            "Intensity",
            ChannelRoute {
                fixture: ids[0],
                attribute: Some(Attribute::Red),
                scale: 20.0,
                invert: true,
            },
        )
        .unwrap();

    engine.reset_group_channel("Front", "Intensity").unwrap();
    engine
        .send_group_channel("Fader", "Front", "Intensity", Percent(60.0), now)
        .unwrap();

    let channels = engine.group_channels("Front").unwrap();
    let intensity = channels.iter().find(|c| c.name == "Intensity").unwrap();
    assert!(!intensity.changed);
    assert!(
        intensity
            .routes
            .iter()
            .all(|r| r.attribute == Some(Attribute::Intensity) && r.scale == 100.0 && !r.invert)
    );
    assert_eq!(output(&engine, now, 1), dmx(60.0));
    assert_eq!(output(&engine, now, 2), 0);
}

// @req US-115, FR-362
#[test]
fn a_limit_caps_every_source_of_the_group_channel() {
    let (mut engine, _) = rig();
    let now = Instant::now();
    engine
        .set_processing(
            "Front",
            "Intensity",
            Processing {
                limit: 75.0,
                ..Processing::default()
            },
        )
        .unwrap();

    engine
        .send_group_channel("Fader", "Front", "Intensity", Percent(100.0), now)
        .unwrap();

    assert_eq!(output(&engine, now, 1), dmx(75.0));
}

// @req US-115, FR-363
#[test]
fn a_curve_reshapes_the_value_to_the_extent_of_its_strength() {
    let (mut engine, _) = rig();
    let now = Instant::now();
    let curve = |curve, strength| Processing {
        curve,
        strength,
        ..Processing::default()
    };
    let cases = [
        (ResponseCurve::Square, 100.0, 50.0, 25.0),
        (ResponseCurve::Square, 50.0, 50.0, 37.5),
        (ResponseCurve::Root, 100.0, 25.0, 50.0),
        (ResponseCurve::SCurve, 100.0, 25.0, 15.625),
        (ResponseCurve::Square, 100.0, 100.0, 100.0),
        (ResponseCurve::Root, 100.0, 0.0, 0.0),
    ];
    for (shape, strength, sent, expected) in cases {
        engine
            .set_processing("Front", "Intensity", curve(shape, strength))
            .unwrap();
        engine
            .send_group_channel("Fader", "Front", "Intensity", Percent(sent), now)
            .unwrap();
        assert_eq!(
            output(&engine, now, 1),
            dmx(expected),
            "{shape:?} at {strength} % with {sent} %"
        );
    }
}

// @req US-115, FR-364
#[test]
fn smoothing_glides_to_a_new_value_over_its_time() {
    let (mut engine, _) = rig();
    let now = Instant::now();
    engine
        .set_processing(
            "Front",
            "Intensity",
            Processing {
                smooth_ms: 2000,
                ..Processing::default()
            },
        )
        .unwrap();

    engine
        .send_group_channel("Fader", "Front", "Intensity", Percent(100.0), now)
        .unwrap();

    assert_eq!(output(&engine, now, 1), 0);
    assert_eq!(output(&engine, now + Duration::from_secs(1), 1), dmx(50.0));
    assert_eq!(output(&engine, now + Duration::from_secs(2), 1), 255);
    assert_eq!(output(&engine, now + Duration::from_secs(3), 1), 255);
}

// @req US-115, FR-365
#[test]
fn limit_then_curve_apply_before_the_scale_of_the_route() {
    let (mut engine, ids) = rig();
    let now = Instant::now();
    engine
        .set_processing(
            "Front",
            "Intensity",
            Processing {
                limit: 50.0,
                curve: ResponseCurve::Square,
                strength: 100.0,
                smooth_ms: 0,
            },
        )
        .unwrap();
    engine
        .set_channel_route(
            "Front",
            "Intensity",
            ChannelRoute {
                fixture: ids[1],
                attribute: Some(Attribute::Intensity),
                scale: 50.0,
                invert: false,
            },
        )
        .unwrap();

    engine
        .send_group_channel("Fader", "Front", "Intensity", Percent(100.0), now)
        .unwrap();

    assert_eq!(
        output(&engine, now, 1),
        dmx(25.0),
        "limit 50 %, then squared"
    );
    assert_eq!(output(&engine, now, 5), dmx(12.5), "then scaled");
}

// @req US-115, FR-543
#[test]
fn group_channels_show_limit_curve_and_smooth_as_one_processing() {
    let (mut engine, _) = rig();
    let processing = Processing {
        limit: 90.0,
        curve: ResponseCurve::SCurve,
        strength: 40.0,
        smooth_ms: 500,
    };

    engine.set_processing("Front", "Red", processing).unwrap();

    let channels = engine.group_channels("Front").unwrap();
    let red = channels.iter().find(|c| c.name == "Red").unwrap();
    assert_eq!(red.processing, processing);
    assert_eq!(Processing::default().limit, 100.0);
    assert_eq!(Processing::default().curve, ResponseCurve::Linear);
    assert!(
        engine
            .set_processing(
                "Front",
                "Red",
                Processing {
                    limit: 120.0,
                    ..processing
                }
            )
            .is_err()
    );
}
