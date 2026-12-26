// Attributes for the common functions of imported fixtures: shutter, amber,
// lime, UV, cyan, magenta, yellow, colour temperature, frost, gobo rotation
// and prism rotation (US-370, US-371), and colour palettes that mix them
// (US-372). The fixture files are small inline snippets.

use crate::common;

use std::io::{Cursor, Write};
use std::time::Instant;

use common::fixture_type;
use dmx_studio::engine::{
    Attribute, Attribute::*, Engine, FixtureId, Mode, PaletteColour, Percent, Rgb,
};
use dmx_studio::import;
use serde_json::{Value, json};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

fn only_mode(fixture_type: &dmx_studio::engine::FixtureType) -> &Mode {
    &fixture_type.modes[0]
}

fn ofl(channels: Value, order: &[&str]) -> Vec<u8> {
    json!({
        "name": "Test fixture",
        "wheels": {
            "Gobo Wheel": { "slots": [ { "type": "Open" }, { "type": "Gobo", "name": "Star" } ] }
        },
        "availableChannels": channels,
        "modes": [ { "name": "Mode", "channels": order } ]
    })
    .to_string()
    .into_bytes()
}

fn names(mode: &Mode) -> Vec<String> {
    mode.details.iter().map(|d| d.name.clone()).collect()
}

// --- Open Fixture Library ---

// @req US-370, FR-701
#[test]
fn an_open_fixture_library_shutter_strobe_channel_gets_the_attribute_shutter() {
    let file = ofl(
        json!({
            "Dimmer": { "capability": { "type": "Intensity" } },
            "Shutter": {
                "defaultValue": 0,
                "capabilities": [
                    { "dmxRange": [0, 9], "type": "ShutterStrobe", "shutterEffect": "Closed", "comment": "Closed" },
                    { "dmxRange": [10, 19], "type": "ShutterStrobe", "shutterEffect": "Open", "comment": "Open" },
                    { "dmxRange": [20, 255], "type": "ShutterStrobe", "shutterEffect": "Strobe", "speedStart": "1Hz", "speedEnd": "20Hz", "comment": "Strobe slow to fast" }
                ]
            },
            "Strobe": { "capability": { "type": "ShutterStrobe", "shutterEffect": "Strobe" } }
        }),
        &["Dimmer", "Shutter"],
    );

    let fixture = import::read("shutter.json", &file).expect("imported");

    let mode = only_mode(&fixture);
    assert_eq!(mode.channels, [Intensity, Shutter]);
    let ranges: Vec<(&str, u16, u16)> = mode.details[1]
        .ranges
        .iter()
        .map(|r| (r.name.as_str(), r.low, r.high))
        .collect();
    assert_eq!(
        ranges,
        [
            ("Closed", 0, 9),
            ("Open", 10, 19),
            ("Strobe slow to fast", 20, 255)
        ]
    );
    assert_eq!(
        mode.details[1].default, 0,
        "the default of the file is kept, even when it closes the shutter (Q-452)"
    );
    assert_eq!(
        names(mode)[1],
        "",
        "a channel with an attribute has no raw name"
    );
}

// @req US-371, FR-702, FR-703, FR-704, FR-705, FR-706
#[test]
fn open_fixture_library_colour_channels_get_their_attributes_and_indigo_stays_raw() {
    let colour = |c: &str| json!({ "capability": { "type": "ColorIntensity", "color": c } });
    let file = ofl(
        json!({
            "Red": colour("Red"),
            "Amber": colour("Amber"),
            "Lime": colour("Lime"),
            "UV": colour("UV"),
            "Cyan": colour("Cyan"),
            "Magenta": colour("Magenta"),
            "Yellow": colour("Yellow"),
            "CTO": { "capability": { "type": "ColorTemperature", "colorTemperatureStart": "6500K", "colorTemperatureEnd": "3200K" } },
            "Indigo": colour("Indigo")
        }),
        &[
            "Red", "Amber", "Lime", "UV", "Cyan", "Magenta", "Yellow", "CTO", "Indigo",
        ],
    );

    let fixture = import::read("colours.json", &file).expect("imported");

    let mode = only_mode(&fixture);
    assert_eq!(
        mode.channels,
        [
            Red,
            Amber,
            Lime,
            UV,
            Cyan,
            Magenta,
            Yellow,
            ColorTemperature,
            Raw(9)
        ]
    );
    assert_eq!(names(mode)[8], "Indigo");
}

// @req US-370, FR-707, FR-708, FR-709
#[test]
fn open_fixture_library_frost_gobo_rotation_and_prism_rotation_get_their_attributes() {
    let file = ofl(
        json!({
            "Gobo Wheel": {
                "capabilities": [
                    { "dmxRange": [0, 127], "type": "WheelSlot", "slotNumber": 1 },
                    { "dmxRange": [128, 255], "type": "WheelSlot", "slotNumber": 2 }
                ]
            },
            "Gobo Wheel Rotation": {
                "capabilities": [
                    { "dmxRange": [0, 127], "type": "WheelSlotRotation", "wheel": "Gobo Wheel", "angleStart": "0deg", "angleEnd": "360deg", "comment": "Index" },
                    { "dmxRange": [128, 255], "type": "WheelSlotRotation", "wheel": "Gobo Wheel", "speedStart": "slow CW", "speedEnd": "fast CW", "comment": "Rotation" }
                ]
            },
            "Gobo Spin": { "capability": { "type": "WheelRotation", "wheel": "Gobo Wheel", "speedStart": "slow CW", "speedEnd": "fast CW" } },
            "Prism": {
                "capabilities": [
                    { "dmxRange": [0, 127], "type": "NoFunction" },
                    { "dmxRange": [128, 255], "type": "Prism", "comment": "3-facet" }
                ]
            },
            "Prism Rotation": { "capability": { "type": "PrismRotation", "speedStart": "slow CW", "speedEnd": "fast CW" } },
            "Frost": { "capability": { "type": "Frost", "frostIntensityStart": "0%", "frostIntensityEnd": "100%" } }
        }),
        &[
            "Gobo Wheel",
            "Gobo Wheel Rotation",
            "Prism",
            "Prism Rotation",
            "Frost",
            "Gobo Spin",
        ],
    );

    let fixture = import::read("beam.json", &file).expect("imported");

    let mode = only_mode(&fixture);
    assert_eq!(
        mode.channels,
        [
            Gobo,
            GoboRotation,
            Prism,
            PrismRotation,
            Frost,
            GoboRotation
        ],
        "every channel keeps its place"
    );
    let index: Vec<&str> = mode.details[1]
        .ranges
        .iter()
        .map(|r| r.name.as_str())
        .collect();
    assert_eq!(index, ["Index", "Rotation"], "the named ranges are kept");
}

// --- QLC+ ---

const QLC: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<FixtureDefinition xmlns="http://www.qlcplus.org/FixtureDefinition">
 <Manufacturer>Test</Manufacturer>
 <Model>Spot 9</Model>
 <Type>Moving Head</Type>
 <Channel Name="Shutter">
  <Group Byte="0">Shutter</Group>
  <Capability Min="0" Max="9" Preset="ShutterClose">Closed</Capability>
  <Capability Min="10" Max="19" Preset="ShutterOpen">Open</Capability>
  <Capability Min="20" Max="255" Preset="StrobeSlowToFast">Strobe slow to fast</Capability>
 </Channel>
 <Channel Name="Strobe" Preset="ShutterStrobeSlowFast"/>
 <Channel Name="Amber" Preset="IntensityAmber"/>
 <Channel Name="Amber fine" Preset="IntensityAmberFine"/>
 <Channel Name="Lime" Preset="IntensityLime"/>
 <Channel Name="UV" Preset="IntensityUV"/>
 <Channel Name="Cyan" Preset="IntensityCyan"/>
 <Channel Name="Magenta">
  <Group Byte="0">Intensity</Group>
  <Colour>Magenta</Colour>
 </Channel>
 <Channel Name="Yellow">
  <Group Byte="0">Intensity</Group>
  <Colour>Yellow</Colour>
 </Channel>
 <Channel Name="CTO" Preset="ColorCTOMixer"/>
 <Channel Name="Frost">
  <Group Byte="0">Beam</Group>
  <Capability Min="0" Max="255">Frost 0 to 100%</Capability>
 </Channel>
 <Channel Name="Gobo wheel">
  <Group Byte="0">Gobo</Group>
  <Capability Min="0" Max="127">Open</Capability>
  <Capability Min="128" Max="255">Star</Capability>
 </Channel>
 <Channel Name="Gobo rotation">
  <Group Byte="0">Gobo</Group>
  <Capability Min="0" Max="127">Index</Capability>
  <Capability Min="128" Max="255">Rotation</Capability>
 </Channel>
 <Channel Name="Prism">
  <Group Byte="0">Prism</Group>
  <Capability Min="0" Max="127">Off</Capability>
  <Capability Min="128" Max="255">3-facet</Capability>
 </Channel>
 <Channel Name="Prism rotation">
  <Group Byte="0">Prism</Group>
  <Capability Min="0" Max="127">Index</Capability>
  <Capability Min="128" Max="255">Rotation</Capability>
 </Channel>
 <Channel Name="Macro">
  <Group Byte="0">Effect</Group>
 </Channel>
 <Mode Name="Full">
  <Channel Number="0">Shutter</Channel>
  <Channel Number="1">Strobe</Channel>
  <Channel Number="2">Amber</Channel>
  <Channel Number="3">Amber fine</Channel>
  <Channel Number="4">Lime</Channel>
  <Channel Number="5">UV</Channel>
  <Channel Number="6">Cyan</Channel>
  <Channel Number="7">Magenta</Channel>
  <Channel Number="8">Yellow</Channel>
  <Channel Number="9">CTO</Channel>
  <Channel Number="10">Frost</Channel>
  <Channel Number="11">Gobo wheel</Channel>
  <Channel Number="12">Gobo rotation</Channel>
  <Channel Number="13">Prism</Channel>
  <Channel Number="14">Prism rotation</Channel>
  <Channel Number="15">Macro</Channel>
 </Mode>
</FixtureDefinition>
"#;

// @req US-370, US-371, FR-701, FR-702, FR-703, FR-704, FR-705, FR-706, FR-707, FR-708, FR-709
#[test]
fn qlc_channels_get_the_new_attributes_by_preset_group_and_colour() {
    let fixture = import::read("spot-9.qxf", QLC.as_bytes()).expect("imported");

    let mode = only_mode(&fixture);
    assert_eq!(
        mode.channels,
        [
            Shutter,
            Shutter,
            Amber,
            Amber,
            Lime,
            UV,
            Cyan,
            Magenta,
            Yellow,
            ColorTemperature,
            Frost,
            Gobo,
            GoboRotation,
            Prism,
            PrismRotation,
            Raw(16)
        ]
    );
    let fine: Vec<Option<u16>> = mode.details.iter().map(|d| d.fine_of).collect();
    assert_eq!(
        fine[3],
        Some(2),
        "the fine amber channel joins the amber channel"
    );
    assert_eq!(names(mode)[15], "Macro");
    let shutter: Vec<&str> = mode.details[0]
        .ranges
        .iter()
        .map(|r| r.name.as_str())
        .collect();
    assert_eq!(shutter, ["Closed", "Open", "Strobe slow to fast"]);
}

// @req US-370, FR-701
#[test]
fn qlc_iris_and_framing_blades_in_the_group_shutter_stay_raw_channels() {
    let file = r#"<?xml version="1.0" encoding="UTF-8"?>
<FixtureDefinition xmlns="http://www.qlcplus.org/FixtureDefinition">
 <Manufacturer>Test</Manufacturer>
 <Model>Profile 4</Model>
 <Channel Name="Strobe"><Group Byte="0">Shutter</Group></Channel>
 <Channel Name="Iris"><Group Byte="0">Shutter</Group></Channel>
 <Channel Name="Blade A"><Group Byte="0">Shutter</Group></Channel>
 <Channel Name="Framing rotation"><Group Byte="0">Shutter</Group></Channel>
 <Mode Name="4 channel">
  <Channel Number="0">Strobe</Channel>
  <Channel Number="1">Iris</Channel>
  <Channel Number="2">Blade A</Channel>
  <Channel Number="3">Framing rotation</Channel>
 </Mode>
</FixtureDefinition>
"#;

    let fixture = import::read("profile-4.qxf", file.as_bytes()).expect("imported");

    let mode = only_mode(&fixture);
    assert_eq!(mode.channels, [Shutter, Raw(2), Raw(3), Raw(4)]);
    assert_eq!(names(mode)[1..], ["Iris", "Blade A", "Framing rotation"]);
}

// --- GDTF and DMXControl 3 ---

fn gdtf_channel(offset: u16, attribute: &str) -> String {
    format!(
        r#"<DMXChannel DMXBreak="1" Offset="{offset}" Highlight="None" Geometry="Beam">
            <LogicalChannel Attribute="{attribute}">
              <ChannelFunction Name="{attribute}" Attribute="{attribute}" DMXFrom="0/1" Default="0/1"/>
            </LogicalChannel>
          </DMXChannel>"#
    )
}

fn gdtf_archive(attributes: &[&str]) -> Vec<u8> {
    let channels: String = attributes
        .iter()
        .zip(1u16..)
        .map(|(a, offset)| gdtf_channel(offset, a))
        .collect();
    let description = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<GDTF DataVersion="1.1">
  <FixtureType Name="Hybrid 4" Manufacturer="Test" LongName="Hybrid 4">
    <DMXModes>
      <DMXMode Name="Standard" Geometry="Body">
        <DMXChannels>{channels}</DMXChannels>
      </DMXMode>
    </DMXModes>
  </FixtureType>
</GDTF>"#
    );
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    writer.start_file("description.xml", options).unwrap();
    writer.write_all(description.as_bytes()).unwrap();
    writer.finish().unwrap().into_inner()
}

// @req US-370, US-371, FR-701, FR-702, FR-703, FR-704, FR-705, FR-706, FR-707, FR-708, FR-709
#[test]
fn gdtf_channels_get_the_new_attributes() {
    let archive = gdtf_archive(&[
        "Shutter1",
        "ColorAdd_RY",
        "ColorAdd_GY",
        "ColorAdd_UV",
        "ColorSub_C",
        "ColorSub_M",
        "ColorSub_Y",
        "CTO",
        "Frost1",
        "Gobo1WheelSpin",
        "Prism1PosRotate",
    ]);

    let fixture = import::read("Hybrid 4.gdtf", &archive).expect("imported");

    assert_eq!(
        only_mode(&fixture).channels,
        [
            Shutter,
            Amber,
            Lime,
            UV,
            Cyan,
            Magenta,
            Yellow,
            ColorTemperature,
            Frost,
            GoboRotation,
            PrismRotation
        ]
    );
}

// @req US-370, US-371, FR-701, FR-702, FR-704, FR-707
#[test]
fn dmxcontrol_shutter_strobe_amber_uv_and_frost_get_their_attributes() {
    let file = r#"<?xml version="1.0" encoding="UTF-8"?>
<device>
  <information><model>Par 5</model><vendor>Test</vendor><mode>5 channel</mode></information>
  <functions>
    <shutter dmxchannel="0"/>
    <strobe dmxchannel="1"/>
    <amber dmxchannel="2"/>
    <uv dmxchannel="3"/>
    <frost dmxchannel="4"/>
  </functions>
</device>"#;

    let fixture = import::read("par-5.xml", file.as_bytes()).expect("imported");

    assert_eq!(
        only_mode(&fixture).channels,
        [Shutter, Shutter, Amber, UV, Frost]
    );
}

// --- The attributes in the show ---

// @req US-370, FR-701, FR-702, FR-703, FR-704, FR-705, FR-706, FR-707, FR-708, FR-709
#[test]
fn the_new_attributes_are_written_by_name_and_read_back() {
    for (attribute, text) in [
        (Shutter, "Shutter"),
        (Amber, "Amber"),
        (Lime, "Lime"),
        (UV, "UV"),
        (Cyan, "Cyan"),
        (Magenta, "Magenta"),
        (Yellow, "Yellow"),
        (ColorTemperature, "ColorTemperature"),
        (Frost, "Frost"),
        (GoboRotation, "GoboRotation"),
        (PrismRotation, "PrismRotation"),
    ] {
        assert_eq!(attribute.to_string(), text);
        assert_eq!(text.parse::<Attribute>(), Ok(attribute));
        assert_eq!(
            serde_json::to_string(&attribute).unwrap(),
            format!("\"{text}\"")
        );
    }
    assert_eq!(
        "Raw:4".parse::<Attribute>(),
        Ok(Raw(4)),
        "raw channels still read"
    );
    assert!(
        Shutter.is_stepped(),
        "a shutter jumps, so that a fade never runs through strobe speeds"
    );
}

// @req US-370, FR-701
#[test]
fn a_shutter_of_two_fixture_types_is_set_by_hand_and_as_a_group_channel() {
    let mut engine = Engine::new();
    let spot = fixture_type("Spot", &[Intensity, Shutter, Pan, Tilt]);
    let wash = fixture_type("Wash", &[Shutter, Intensity, Red, Green, Blue]);
    let a = engine
        .add_fixture("Spot 1", &spot, "Standard", 1, 1)
        .unwrap();
    let b = engine
        .add_fixture("Wash 1", &wash, "Standard", 1, 11)
        .unwrap();

    engine.set(&[a, b], Shutter, Percent(100.0));

    let data = engine.frame_at(Instant::now()).universe(1);
    assert_eq!(
        (data[1], data[10]),
        (255, 255),
        "each fixture on its own shutter channel"
    );

    engine.save_group("Rig", &[a, b]).unwrap();
    let channels = engine.group_channels("Rig").unwrap();
    let shutter = channels
        .iter()
        .find(|c| c.attribute == Some(Shutter))
        .expect("an automatic group channel for the shutter");
    engine
        .set_group_channel_by_hand("Rig", &shutter.name.clone(), Percent(40.0), Instant::now())
        .unwrap();
    let data = engine.frame_at(Instant::now()).universe(1);
    assert_eq!((data[1], data[10]), (102, 102));
}

// --- Colour palettes mix the new colour channels (FR-710) ---

fn palette_rig(channels: &[Attribute]) -> (Engine, FixtureId) {
    let mut engine = Engine::new();
    let id = engine
        .add_fixture("F", &fixture_type("F", channels), "Standard", 1, 1)
        .unwrap();
    let colour = |name: &str, red: f32, green: f32, blue: f32| PaletteColour {
        name: name.into(),
        colour: Rgb { red, green, blue },
    };
    engine
        .save_palette(
            "P",
            &[
                colour("Red", 100.0, 0.0, 0.0),
                colour("White", 100.0, 100.0, 100.0),
                colour("Amber", 100.0, 75.0, 0.0),
                colour("Blue", 0.0, 0.0, 100.0),
                colour("Violet", 50.0, 0.0, 100.0),
                colour("Green", 0.0, 100.0, 0.0),
            ],
        )
        .unwrap();
    (engine, id)
}

fn level(engine: &Engine, id: FixtureId, attribute: Attribute) -> f32 {
    engine
        .level(id, attribute)
        .map_or(-1.0, |p| (p.0 * 10.0).round() / 10.0)
}

// @req US-372, FR-710
#[test]
fn a_palette_colour_sets_cyan_magenta_and_yellow_of_a_fixture_without_rgb() {
    let (mut engine, id) = palette_rig(&[Intensity, Cyan, Magenta, Yellow]);
    let fixture = id;

    engine.apply_palette_colour(&[fixture], "P", "Red").unwrap();
    let cmy = |e: &Engine| {
        [
            level(e, id, Cyan),
            level(e, id, Magenta),
            level(e, id, Yellow),
        ]
    };
    assert_eq!(
        cmy(&engine),
        [0.0, 100.0, 100.0],
        "red filters out green and blue"
    );

    engine
        .apply_palette_colour(&[fixture], "P", "White")
        .unwrap();
    assert_eq!(cmy(&engine), [0.0, 0.0, 0.0], "white opens all flags");
}

// @req US-372, FR-710
#[test]
fn a_palette_colour_sets_amber_and_uv_from_its_hue() {
    let (mut engine, id) = palette_rig(&[Red, Green, Blue, Amber, UV]);
    let fixture = id;

    engine
        .apply_palette_colour(&[fixture], "P", "Amber")
        .unwrap();
    assert_eq!(
        level(&engine, id, Amber),
        100.0,
        "amber is full at the hue of amber"
    );
    assert_eq!(level(&engine, id, Red), 100.0);
    assert_eq!(
        level(&engine, id, Green),
        75.0,
        "red, green and blue show the colour"
    );
    assert_eq!(level(&engine, id, UV), 0.0);

    engine
        .apply_palette_colour(&[fixture], "P", "Blue")
        .unwrap();
    assert_eq!(level(&engine, id, Amber), 0.0, "no amber in blue");

    engine
        .apply_palette_colour(&[fixture], "P", "Violet")
        .unwrap();
    assert_eq!(level(&engine, id, UV), 100.0, "UV is full for violet");

    engine
        .apply_palette_colour(&[fixture], "P", "Green")
        .unwrap();
    assert_eq!(level(&engine, id, UV), 0.0, "no UV in green");
}
