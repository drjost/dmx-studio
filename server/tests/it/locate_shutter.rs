// Locate opens the shutter of the located fixtures (US-383).

use std::time::Instant;

use dmx_studio::engine::{
    Attribute, ChannelDetail, Engine, FixtureId, FixtureType, Mode, Percent, ValueRange,
};
use dmx_studio::import;
use serde_json::json;

fn range(name: &str, low: u16, high: u16) -> ValueRange {
    ValueRange {
        name: name.into(),
        low,
        high,
    }
}

fn shutter(default: u8, ranges: Vec<ValueRange>) -> ChannelDetail {
    ChannelDetail {
        default,
        ranges,
        ..ChannelDetail::default()
    }
}

/// A fixture at 1.1 with intensity on channel 1 and one shutter channel per
/// entry of `shutters` from channel 2.
fn patch(shutters: Vec<ChannelDetail>) -> (Engine, FixtureId) {
    let mut channels = vec![Attribute::Intensity];
    let mut details = vec![ChannelDetail::default()];
    for detail in shutters {
        channels.push(Attribute::Shutter);
        details.push(detail);
    }
    add(FixtureType {
        name: "Spot".into(),
        modes: vec![Mode {
            name: "Standard".into(),
            channels,
            details,
        }],
        ..Default::default()
    })
}

fn add(fixture_type: FixtureType) -> (Engine, FixtureId) {
    let mut engine = Engine::new();
    let mode = fixture_type.modes[0].name.clone();
    let id = engine
        .add_fixture("Spot", &fixture_type, &mode, 1, 1)
        .unwrap();
    (engine, id)
}

fn channel(engine: &Engine, channel: u16) -> u8 {
    engine.frame_at(Instant::now()).universe(1)[usize::from(channel) - 1]
}

// @req US-383, FR-727
#[test]
fn a_located_fixture_outputs_the_start_of_the_first_range_named_open() {
    for name in [
        "Open",
        "open",
        "Shutter open",
        "Open shutter",
        "ShutterOpen",
    ] {
        let (mut engine, id) = patch(vec![shutter(
            0,
            vec![
                range("Closed", 0, 9),
                range("Strobe open to close", 10, 19),
                range(name, 20, 29),
                range("Open", 30, 255),
            ],
        )]);
        assert_eq!(channel(&engine, 2), 0, "closed before");

        engine.locate(&[id]);

        assert_eq!(channel(&engine, 2), 20, "start of the range '{name}'");
    }
}

// @req US-383, FR-727
#[test]
fn every_shutter_channel_of_a_located_fixture_gets_its_own_value() {
    let (mut engine, id) = patch(vec![
        shutter(0, vec![range("Closed", 0, 31), range("Open", 32, 255)]),
        shutter(7, vec![range("Off", 0, 9), range("Strobe", 10, 255)]),
        shutter(0, vec![range("Strobe", 0, 199), range("Open", 200, 255)]),
    ]);
    engine.set(&[id], Attribute::Shutter, Percent(100.0));

    engine.locate(&[id]);

    assert_eq!(
        [2, 3, 4].map(|c| channel(&engine, c)),
        [32, 7, 200],
        "open range, starting value of the file, open range"
    );
}

// @req US-383, FR-727
#[test]
fn without_a_range_named_open_locate_outputs_the_starting_value_of_the_file() {
    let (mut engine, id) = patch(vec![shutter(42, Vec::new())]);
    engine.set(&[id], Attribute::Shutter, Percent(100.0));

    engine.locate(&[id]);

    assert_eq!(channel(&engine, 2), 42);
}

// @req US-383, FR-727, FR-215
#[test]
fn ending_locate_outputs_the_shutter_value_of_the_other_sources_again() {
    let (mut engine, id) = patch(vec![shutter(
        0,
        vec![range("Closed", 0, 9), range("Open", 10, 255)],
    )]);
    engine.set(&[id], Attribute::Shutter, Percent(60.0));
    engine.locate(&[id]);
    assert_eq!(channel(&engine, 2), 10, "located");

    engine.end_locate();

    assert_eq!(channel(&engine, 2), Percent(60.0).to_dmx());
}

// @req US-383, FR-727
#[test]
fn an_open_fixture_library_shutter_effect_open_is_located_open() {
    for comment in [None, Some("LED on")] {
        let mut open = json!({
            "dmxRange": [10, 19], "type": "ShutterStrobe", "shutterEffect": "Open"
        });
        if let Some(comment) = comment {
            open["comment"] = json!(comment);
        }
        let file = json!({
            "name": "Test fixture",
            "availableChannels": {
                "Shutter": {
                    "defaultValue": 0,
                    "capabilities": [
                        { "dmxRange": [0, 9], "type": "ShutterStrobe", "shutterEffect": "Closed" },
                        open,
                        { "dmxRange": [20, 255], "type": "ShutterStrobe", "shutterEffect": "Strobe" }
                    ]
                }
            },
            "modes": [ { "name": "Mode", "channels": ["Shutter"] } ]
        })
        .to_string();
        let fixture = import::read("shutter.json", file.as_bytes()).expect("imported");
        let (mut engine, id) = add(fixture);

        engine.locate(&[id]);

        assert_eq!(channel(&engine, 1), 10, "comment {comment:?}");
    }
}

// @req US-383, FR-727
#[test]
fn a_qlc_shutter_open_preset_is_located_open() {
    for text in ["Open", "LED on"] {
        let file = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<FixtureDefinition xmlns="http://www.qlcplus.org/FixtureDefinition">
 <Manufacturer>Test</Manufacturer>
 <Model>Spot 9</Model>
 <Type>Moving Head</Type>
 <Channel Name="Shutter">
  <Group Byte="0">Shutter</Group>
  <Capability Min="0" Max="9" Preset="ShutterClose">Closed</Capability>
  <Capability Min="10" Max="19" Preset="ShutterOpen">{text}</Capability>
  <Capability Min="20" Max="255" Preset="StrobeSlowToFast">Strobe</Capability>
 </Channel>
 <Mode Name="1ch">
  <Channel Number="0">Shutter</Channel>
 </Mode>
</FixtureDefinition>"#
        );
        let fixture = import::read("spot.qxf", file.as_bytes()).expect("imported");
        let (mut engine, id) = add(fixture);

        engine.locate(&[id]);

        assert_eq!(channel(&engine, 1), 10, "capability '{text}'");
    }
}
