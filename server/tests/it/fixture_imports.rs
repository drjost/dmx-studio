// Importing fixture files of Open Fixture Library, GDTF, QLC+ and
// DMXControl 3 (US-005, US-016, US-017, US-018, US-125; ADR-0069, ADR-0070).
// The sample files in tests/data/fixtures were written for these tests.

use crate::common;

use std::io::{Cursor, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::time::Duration;

use common::{temp_dir, temp_path};
use dmx_studio::engine::{
    self, Attribute, Attribute::*, Engine, FixtureType, Mode, Running, Source, ValueRange,
};
use dmx_studio::import::{self, Refused};
use dmx_studio::output::Output;
use dmx_studio::projects::{Folder, MAX_FILE_BYTES};
use dmx_studio::store::ProjectStore;
use dmx_studio::web::{Assets, WebServer};
use serde_json::Value;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

fn sample(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data/fixtures")
            .join(name),
    )
    .expect("sample file")
}

fn sample_text(name: &str) -> String {
    String::from_utf8(sample(name)).expect("UTF-8 sample")
}

fn range(name: &str, low: u16, high: u16) -> ValueRange {
    ValueRange {
        name: name.into(),
        low,
        high,
    }
}

fn mode<'a>(fixture_type: &'a FixtureType, name: &str) -> &'a Mode {
    fixture_type
        .modes
        .iter()
        .find(|m| m.name == name)
        .unwrap_or_else(|| panic!("no mode '{name}' in {:?}", fixture_type.modes))
}

/// Position (from 0) of each fine channel's coarse channel.
fn fine_of(mode: &Mode) -> Vec<Option<u16>> {
    mode.details.iter().map(|d| d.fine_of).collect()
}

fn defaults(mode: &Mode) -> Vec<u8> {
    mode.details.iter().map(|d| d.default).collect()
}

fn ranges(mode: &Mode, attribute: Attribute) -> Vec<ValueRange> {
    let index = mode
        .channels
        .iter()
        .position(|&a| a == attribute)
        .unwrap_or_else(|| panic!("no {attribute:?} channel"));
    mode.details[index].ranges.clone()
}

fn refused(file: &str, bytes: &[u8]) -> Refused {
    match import::read(file, bytes) {
        Ok(fixture_type) => panic!("{file} was imported: {fixture_type:?}"),
        Err(refused) => refused,
    }
}

/// Checks that a refusal names the file and gives a reason containing `part`.
fn assert_refused(refused: &Refused, file: &str, part: &str) {
    assert_eq!(refused.file, file);
    assert!(
        refused.reason.to_lowercase().contains(&part.to_lowercase()),
        "reason '{}' does not mention '{part}'",
        refused.reason
    );
    let shown = refused.to_string();
    assert!(
        shown.contains(file) && shown.contains(&refused.reason),
        "{shown}"
    );
}

/// A GDTF archive with `files` (name, content), deflated as GDTF Share does.
fn gdtf(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, content) in files {
        writer.start_file(*name, options).expect("entry");
        writer.write_all(content).expect("content");
    }
    writer.finish().expect("archive").into_inner()
}

fn wash_19() -> Vec<u8> {
    gdtf(&[
        ("description.xml", &sample("wash-19-description.xml")),
        ("thumbnail.png", b"\x89PNG\r\n\x1a\n not a real picture"),
    ])
}

// --- Open Fixture Library (US-005) ---

// @req US-005, FR-021
#[test]
fn an_open_fixture_library_file_gives_the_fixture_with_both_modes_channels_and_ranges() {
    let spot = import::read("spot-60.json", &sample("spot-60.json")).expect("imported");

    assert_eq!(spot.name, "Spot 60");
    assert_eq!(
        spot.source,
        Source::Imported {
            file: "spot-60.json".into()
        }
    );
    assert!(!spot.changed);
    let names: Vec<&str> = spot.modes.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["6-channel", "9-channel"]);

    let small = mode(&spot, "6-channel");
    assert_eq!(
        small.channels,
        [Pan, Tilt, Intensity, ColorWheel, Gobo, Focus]
    );
    let full = mode(&spot, "9-channel");
    assert_eq!(
        full.channels,
        [
            Pan, Pan, Tilt, Tilt, Intensity, ColorWheel, Gobo, Focus, Zoom
        ]
    );
    assert_eq!(
        fine_of(full),
        [None, Some(0), None, Some(2), None, None, None, None, None]
    );
    // "50%" and the 16-bit 32768 are both the middle of the coarse channel.
    assert_eq!(defaults(full), [128, 0, 128, 0, 0, 0, 0, 128, 0]);
    assert_eq!(
        ranges(full, ColorWheel),
        [
            range("Open", 0, 9),
            range("Red", 10, 19),
            range("Deep Blue", 20, 29),
            range("Rainbow", 30, 255),
        ]
    );
    assert_eq!(
        ranges(small, Gobo),
        [
            range("Open", 0, 7),
            range("Dots", 8, 15),
            range("Star", 16, 23),
            range("No function", 24, 255),
        ]
    );
    assert!(ranges(full, Pan).is_empty());
}

// @req US-005, FR-025
#[test]
fn a_file_that_is_not_valid_json_is_refused_with_its_name_and_the_reason() {
    let refusal = refused("broken.json", b"{ \"name\": \"Spot 60\", \"modes\": [");

    assert_refused(&refusal, "broken.json", "JSON");
}

// @req US-005, FR-025
#[test]
fn a_file_without_any_mode_is_refused_and_names_the_missing_modes() {
    let mut file: Value = serde_json::from_slice(&sample("spot-60.json")).unwrap();
    file["modes"] = Value::Array(Vec::new());

    let refusal = refused("no-modes.json", file.to_string().as_bytes());

    assert_refused(&refusal, "no-modes.json", "mode");
}

// --- Channels without an attribute (US-211, FR-560) ---

/// The names the file gives the channels of `mode`, as kept by the import.
fn names(mode: &Mode) -> Vec<String> {
    mode.details.iter().map(|d| d.name.clone()).collect()
}

// @req US-211, FR-560, FR-021
#[test]
fn an_open_fixture_library_macro_channel_is_imported_as_a_raw_channel_in_its_place() {
    // A strobe channel has the attribute Shutter since FR-701; a macro
    // channel still has no attribute.
    let mut file: Value = serde_json::from_slice(&sample("spot-60.json")).unwrap();
    file["availableChannels"]["Macro"] = serde_json::json!({
        "capability": { "type": "Effect", "effectName": "Macro" }
    });
    let channels = file["modes"][0]["channels"].as_array_mut().unwrap();
    channels.insert(3, "Macro".into());

    let spot = import::read("macro.json", file.to_string().as_bytes()).expect("imported");

    let six = mode(&spot, "6-channel");
    assert_eq!(
        six.channels,
        [Pan, Tilt, Intensity, Raw(4), ColorWheel, Gobo, Focus],
        "the macro channel keeps its place and every following address"
    );
    assert_eq!(names(six)[3], "Macro");
}

// @req US-211, FR-560, FR-023, FR-701
#[test]
fn qlc_strobe_and_macro_channels_are_imported_named_after_them_and_macro_stays_raw() {
    // The strobe channel (group Shutter) has the attribute Shutter since
    // FR-701; the macro channel stays a raw channel with its ranges.
    let file = sample_text("par-12.qxf")
        .replace("\r\n", "\n")
        .replace(
            " <Mode Name=\"4 Channel\">",
            " <Channel Name=\"Macro\">\n  <Group Byte=\"0\">Effect</Group>\n  <Capability Min=\"0\" Max=\"9\">No macro</Capability>\n  <Capability Min=\"10\" Max=\"255\">Macros</Capability>\n </Channel>\n <Mode Name=\"4 Channel\">",
        )
        .replace(
            "  <Channel Number=\"1\">Green</Channel>\n  <Channel Number=\"2\">Blue</Channel>\n  <Channel Number=\"3\">Master dimmer</Channel>",
            "  <Channel Number=\"1\">Strobe</Channel>\n  <Channel Number=\"2\">Macro</Channel>\n  <Channel Number=\"3\">Master dimmer</Channel>",
        );

    let par = import::read("par-12.qxf", file.as_bytes()).expect("imported");

    let four = mode(&par, "4 Channel");
    assert_eq!(four.channels, [Red, Shutter, Raw(3), Intensity]);
    assert_eq!(names(four)[2], "Macro");
    assert_eq!(
        ranges(four, Shutter),
        [range("Open", 0, 9), range("Strobe slow to fast", 10, 255)]
    );
    assert_eq!(
        ranges(four, Raw(3)),
        [range("No macro", 0, 9), range("Macros", 10, 255)],
        "the named ranges of a raw channel are kept"
    );
}

// @req US-211, FR-560, FR-021
#[test]
fn an_open_fixture_library_switching_channel_is_imported_as_a_raw_channel_under_its_name() {
    // Found with public fixture files: the mode names a channel that only
    // the "switchChannels" of another channel's capabilities define.
    let mut file: Value = serde_json::from_slice(&sample("spot-60.json")).unwrap();
    file["availableChannels"]["Program Mode"] = serde_json::json!({
        "capabilities": [
            { "dmxRange": [0, 127], "type": "Maintenance", "comment": "Colours",
              "switchChannels": { "Program": "Colour Programs" } },
            { "dmxRange": [128, 255], "type": "Maintenance", "comment": "Sound",
              "switchChannels": { "Program": "Sound Programs" } }
        ]
    });
    file["availableChannels"]["Colour Programs"] = serde_json::json!({ "defaultValue": 7, "capability": { "type": "Effect", "effectName": "Colours" } });
    file["availableChannels"]["Sound Programs"] =
        serde_json::json!({ "capability": { "type": "Effect", "effectName": "Sound" } });
    let channels = file["modes"][0]["channels"].as_array_mut().unwrap();
    channels.push("Program Mode".into());
    channels.push("Program".into());

    let spot = import::read("switching.json", file.to_string().as_bytes()).expect("imported");

    let six = mode(&spot, "6-channel");
    let count = six.channels.len();
    assert_eq!(six.channels[count - 1], Raw(u16::try_from(count).unwrap()));
    assert_eq!(names(six)[count - 1], "Program");
    assert_eq!(
        defaults(six)[count - 1],
        7,
        "the default of the first switched channel"
    );
}

// @req US-017, FR-023
#[test]
fn a_qlc_fine_channel_listed_before_its_coarse_channel_is_imported() {
    // Found with public fixture files: "Dimmer fine" comes first in a mode.
    let file = sample_text("par-12.qxf")
        .replace("\r\n", "\n")
        .replace(
            " <Mode Name=\"4 Channel\">",
            " <Channel Name=\"Dimmer fine\" Preset=\"IntensityMasterDimmerFine\"/>\n <Mode Name=\"2 Channel\">\n  <Channel Number=\"0\">Dimmer fine</Channel>\n  <Channel Number=\"1\">Master dimmer</Channel>\n </Mode>\n <Mode Name=\"4 Channel\">",
        );

    let par = import::read("par-12.qxf", file.as_bytes()).expect("imported");

    let two = mode(&par, "2 Channel");
    assert_eq!(two.channels, [Intensity, Intensity]);
    assert_eq!(fine_of(two), [Some(1), None]);
}

// @req US-211, FR-560, FR-021
#[test]
fn an_open_fixture_library_fine_channel_without_its_coarse_channel_is_a_raw_channel() {
    // Found with public fixture files: a mode lists "Pan fine" but not "Pan".
    let mut file: Value = serde_json::from_slice(&sample("spot-60.json")).unwrap();
    let alias = file["availableChannels"]["Pan"]["fineChannelAliases"][0]
        .as_str()
        .map(str::to_string);
    let alias = alias.unwrap_or_else(|| {
        file["availableChannels"]["Pan"]["fineChannelAliases"] = serde_json::json!(["Pan fine"]);
        "Pan fine".to_string()
    });
    file["modes"][0]["channels"][0] = alias.clone().into();

    let spot = import::read("fine.json", file.to_string().as_bytes()).expect("imported");

    let six = mode(&spot, "6-channel");
    assert_eq!(six.channels[0], Raw(1));
    assert_eq!(names(six)[0], alias);
    assert_eq!(fine_of(six)[0], None);
}

// @req US-211, FR-560, FR-021
#[test]
fn an_open_fixture_library_empty_channel_is_a_raw_channel_in_its_place() {
    let mut file: Value = serde_json::from_slice(&sample("spot-60.json")).unwrap();
    file["modes"][0]["channels"]
        .as_array_mut()
        .unwrap()
        .insert(2, Value::Null);

    let spot = import::read("empty.json", file.to_string().as_bytes()).expect("imported");

    let six = mode(&spot, "6-channel");
    assert_eq!(six.channels[..4], [Pan, Tilt, Raw(3), Intensity]);
    assert_eq!(names(six)[2], "(no function)");
}

// @req US-211, FR-560, FR-023
#[test]
fn a_qlc_fine_channel_without_its_coarse_channel_is_a_raw_channel() {
    let file = sample_text("par-12.qxf")
        .replace("\r\n", "\n")
        .replace(
            " <Mode Name=\"4 Channel\">",
            " <Channel Name=\"Dimmer fine\" Preset=\"IntensityMasterDimmerFine\"/>\n <Mode Name=\"Fine only\">\n  <Channel Number=\"0\">Red</Channel>\n  <Channel Number=\"1\">Dimmer fine</Channel>\n </Mode>\n <Mode Name=\"4 Channel\">",
        );

    let par = import::read("par-12.qxf", file.as_bytes()).expect("imported");

    let fine_only = mode(&par, "Fine only");
    assert_eq!(fine_only.channels, [Red, Raw(2)]);
    assert_eq!(names(fine_only)[1], "Dimmer fine");
}

// @req US-017, FR-023
#[test]
fn a_qlc_iris_preset_is_imported_as_iris() {
    let file = sample_text("par-12.qxf")
        .replace("\r\n", "\n")
        .replace(
            " <Mode Name=\"4 Channel\">",
            " <Channel Name=\"Iris\" Preset=\"ShutterIrisMaxToMin\"/>\n <Mode Name=\"Iris\">\n  <Channel Number=\"0\">Master dimmer</Channel>\n  <Channel Number=\"1\">Iris</Channel>\n </Mode>\n <Mode Name=\"4 Channel\">",
        );

    let par = import::read("par-12.qxf", file.as_bytes()).expect("imported");

    assert_eq!(mode(&par, "Iris").channels, [Intensity, Iris]);
}

// @req US-211, FR-560, FR-024
#[test]
fn a_dmxcontrol_fan_channel_is_imported_as_a_raw_channel_and_no_channel_moves() {
    // An amber channel has the attribute Amber since FR-702; a fan channel
    // still has no attribute.
    let file =
        sample_text("beam-7.xml").replace("<dimmer dmxchannel=\"3\"/>", "<fan dmxchannel=\"3\"/>");

    let beam = import::read("beam-7.xml", file.as_bytes()).expect("imported");

    let only = &beam.modes[0];
    assert_eq!(
        only.channels,
        [Pan, Pan, Tilt, Raw(4), Red, Green, Blue, ColorWheel, Zoom]
    );
    assert_eq!(names(only)[3], "Fan");
}

// @req US-211, FR-560, FR-022
#[test]
fn a_gdtf_channel_without_an_attribute_is_imported_as_a_raw_channel() {
    let description = sample_text("wash-19-description.xml").replace("ColorAdd_G", "ColorAdd_A");
    let archive = gdtf(&[("description.xml", description.as_bytes())]);

    let wash = import::read("Wash 19.gdtf", &archive).expect("imported");

    let first = &wash.modes[0];
    let at = first
        .channels
        .iter()
        .position(|a| matches!(a, Raw(_)))
        .expect("a raw channel");
    assert_eq!(first.channels[at], Raw(u16::try_from(at + 1).unwrap()));
    assert_eq!(names(first)[at], "ColorAdd_A");
    assert!(first.channels.contains(&Red) && first.channels.contains(&Blue));
}

// @req US-211, FR-560
#[test]
fn a_raw_channel_is_written_by_name_in_the_project_file_and_read_back() {
    let text = serde_json::to_string(&Raw(4)).unwrap();
    assert_eq!(text, "\"Raw:4\"");
    assert_eq!(serde_json::from_str::<Attribute>(&text).unwrap(), Raw(4));
    assert_eq!(serde_json::to_string(&Red).unwrap(), "\"Red\"");
    assert!(serde_json::from_str::<Attribute>("\"Raw:x\"").is_err());
}

// --- GDTF (US-016) ---

// @req US-016, FR-022
#[test]
fn a_gdtf_file_gives_the_fixture_with_its_modes_channels_and_ranges() {
    let wash = import::read("Example Lights@Wash 19.gdtf", &wash_19()).expect("imported");

    assert_eq!(wash.manufacturer, "Example Lights");
    assert_eq!(wash.name, "Wash 19");
    assert_eq!(
        wash.source,
        Source::Imported {
            file: "Example Lights@Wash 19.gdtf".into()
        }
    );
    let standard = mode(&wash, "Standard");
    assert_eq!(
        standard.channels,
        [Intensity, Intensity, Red, Green, Blue, ColorWheel, Zoom]
    );
    assert_eq!(
        fine_of(standard),
        [None, Some(0), None, None, None, None, None]
    );
    assert_eq!(defaults(standard), [0, 0, 0, 0, 0, 0, 128]);
    // The unnamed set from 60 ends the last named one.
    assert_eq!(
        ranges(standard, ColorWheel),
        [
            range("Open", 0, 19),
            range("Amber", 20, 39),
            range("Lavender", 40, 59),
        ]
    );
    assert_eq!(mode(&wash, "Basic").channels, [Red, Green, Blue]);
}

// @req US-016, FR-022, FR-025
#[test]
fn a_gdtf_archive_without_its_description_is_refused_with_its_name_and_the_reason() {
    let archive = gdtf(&[("thumbnail.png", b"\x89PNG\r\n\x1a\n")]);

    let refusal = refused("empty.gdtf", &archive);

    assert_refused(&refusal, "empty.gdtf", "description.xml");
}

// @req US-016, FR-025
#[test]
fn a_damaged_gdtf_archive_is_refused_with_its_name_and_the_reason() {
    let mut archive = wash_19();
    archive.truncate(archive.len() / 2);

    let refusal = refused("cut.gdtf", &archive);

    assert_refused(&refusal, "cut.gdtf", "archive");
}

// @req US-016, US-125, NFR-011
#[test]
fn a_fixture_file_larger_than_50_mb_is_refused_before_it_is_read() {
    let mut bytes = b"PK\x03\x04".to_vec();
    bytes.resize(MAX_FILE_BYTES + 1, 0);

    let refusal = refused("huge.gdtf", &bytes);

    assert_refused(&refusal, "huge.gdtf", "50 MB");
}

// --- QLC+ (US-017) ---

// @req US-017, FR-023
#[test]
fn a_qlc_file_gives_the_fixture_with_its_modes_channels_and_ranges() {
    let par = import::read("par-12.qxf", &sample("par-12.qxf")).expect("imported");

    assert_eq!(par.manufacturer, "Example Lights");
    assert_eq!(par.name, "Par 12 & Gobo");
    assert_eq!(
        mode(&par, "4 Channel").channels,
        [Red, Green, Blue, Intensity]
    );
    let full = mode(&par, "8 Channel");
    assert_eq!(
        full.channels,
        [Intensity, Red, Green, Blue, Gobo, Pan, Pan, Focus]
    );
    assert_eq!(
        fine_of(full),
        [None, None, None, None, None, None, Some(5), None]
    );
    assert_eq!(defaults(full), [0, 0, 0, 0, 0, 0, 0, 128]);
    assert_eq!(
        ranges(full, Gobo),
        [
            range("Open", 0, 9),
            range("Gobo 1", 10, 19),
            range("Gobo 2", 20, 29),
            range("Shake", 30, 255),
        ]
    );
    // A channel with one capability has no named ranges.
    assert!(ranges(full, Green).is_empty());
}

// @req US-017, FR-023, FR-025
#[test]
fn a_qlc_mode_that_refers_to_an_undefined_channel_is_refused_with_the_reason() {
    let file = sample_text("par-12.qxf").replace(
        "<Channel Number=\"3\">Master dimmer</Channel>",
        "<Channel Number=\"3\">Haze</Channel>",
    );

    let refusal = refused("par-12.qxf", file.as_bytes());

    assert_refused(&refusal, "par-12.qxf", "Haze");
}

// @req US-017, FR-025
#[test]
fn an_xml_file_that_is_not_well_formed_is_refused_with_the_reason() {
    let file = sample_text("par-12.qxf").replace("</Mode>", "");

    let refusal = refused("par-12.qxf", file.as_bytes());

    assert_refused(&refusal, "par-12.qxf", "XML");
}

// --- DMXControl 3 (US-018) ---

// @req US-018, FR-024
#[test]
fn a_dmxcontrol_device_definition_gives_the_fixture_with_its_channels_and_ranges() {
    let beam = import::read("beam-7.xml", &sample("beam-7.xml")).expect("imported");

    assert_eq!(beam.manufacturer, "Example Lights");
    assert_eq!(beam.name, "Beam 7");
    assert_eq!(beam.modes.len(), 1);
    let only = mode(&beam, "9 channel");
    assert_eq!(
        only.channels,
        [
            Pan, Pan, Tilt, Intensity, Red, Green, Blue, ColorWheel, Zoom
        ]
    );
    assert_eq!(
        fine_of(only),
        [None, Some(0), None, None, None, None, None, None, None]
    );
    assert_eq!(
        ranges(only, ColorWheel),
        [
            range("White", 0, 15),
            range("Orange", 16, 31),
            range("Cyan", 32, 47),
        ]
    );
}

// @req US-018, FR-024, FR-025
#[test]
fn valid_xml_that_is_not_a_device_definition_is_refused_with_its_name_and_the_reason() {
    let file = b"<?xml version=\"1.0\"?>\n<playlist><song>Intro</song></playlist>";

    let refusal = refused("playlist.xml", file);

    assert_refused(&refusal, "playlist.xml", "device definition");
}

// @req US-018, FR-024, FR-025
#[test]
fn a_device_definition_with_an_undescribed_channel_is_refused_and_names_it() {
    let file = sample_text("beam-7.xml").replace("<dimmer dmxchannel=\"3\"/>", "");

    let refusal = refused("beam-7.xml", file.as_bytes());

    assert_refused(&refusal, "beam-7.xml", "channel 4");
}

// --- Any format (US-125) ---

// @req US-125, FR-025
#[test]
fn a_file_in_an_unknown_format_is_refused_with_its_name() {
    let refusal = refused("notes.txt", b"Wash 19: 7 channels, address 1");

    assert_refused(&refusal, "notes.txt", "format");
}

// @req US-125, FR-025
#[test]
fn an_empty_file_is_refused_with_its_name() {
    let refusal = refused("empty.qxf", b"");

    assert_refused(&refusal, "empty.qxf", "empty");
}

// --- The library (US-005, US-125) ---

fn store() -> ProjectStore {
    ProjectStore::open(&temp_path("imports").with_extension("db")).expect("show file opens")
}

fn in_library<'a>(types: &'a [FixtureType], name: &str) -> Vec<&'a FixtureType> {
    types.iter().filter(|t| t.name == name).collect()
}

// @req US-005, FR-021, FR-022, FR-023, FR-024
#[test]
fn an_imported_fixture_type_is_added_to_the_library_and_kept() {
    let path = temp_path("imports-kept").with_extension("db");
    let spot = import::read("spot-60.json", &sample("spot-60.json")).unwrap();
    {
        let mut store = ProjectStore::open(&path).unwrap();
        store.import_fixture_type(&spot).expect("added");
    }

    let store = ProjectStore::open(&path).unwrap();
    let library = store.library();
    assert_eq!(in_library(&library, "Spot 60"), [&spot]);
}

// @req US-125, FR-021
#[test]
fn importing_a_newer_file_of_an_imported_fixture_replaces_it() {
    let mut store = store();
    let spot = import::read("spot-60.json", &sample("spot-60.json")).unwrap();
    store.import_fixture_type(&spot).unwrap();
    let mut newer = spot.clone();
    newer.modes.truncate(1);
    newer.source = Source::Imported {
        file: "spot-60-new.json".into(),
    };

    store.import_fixture_type(&newer).expect("replaced");

    assert_eq!(in_library(&store.library(), "Spot 60"), [&newer]);
}

// @req US-125, FR-025
#[test]
fn an_import_never_replaces_a_fixture_type_created_in_dmx_studio() {
    let mut store = store();
    let spot = import::read("spot-60.json", &sample("spot-60.json")).unwrap();
    let created = FixtureType {
        source: Source::Created,
        ..spot.clone()
    };
    store.save_fixture_type(&created).unwrap();

    let error = store.import_fixture_type(&spot).unwrap_err();

    assert!(error.to_string().contains("Spot 60"), "{error}");
    assert_eq!(in_library(&store.library(), "Spot 60"), [&created]);
}

// --- Over HTTP (ADR-0037) ---

struct Server {
    web: WebServer,
    _engine: Running,
}

fn start() -> Server {
    let running = engine::spawn(Engine::new(), Output::new().unwrap());
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/client");
    let web = WebServer::start_with_projects(
        "127.0.0.1:0".parse().unwrap(),
        Assets::Dir(assets),
        running.handle(),
        store(),
        Folder::new(temp_dir("imports-folder")),
    )
    .expect("server starts");
    Server {
        web,
        _engine: running,
    }
}

/// Status code and body of a POST of `body` to `path`.
fn post(addr: SocketAddr, path: &str, origin: Option<&str>, body: &[u8]) -> (u16, String) {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let origin = origin.map_or(String::new(), |o| format!("Origin: {o}\r\n"));
    write!(
        stream,
        "POST {path} HTTP/1.1\r\nHost: {addr}\r\n{origin}Content-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .unwrap();
    let _ = stream.write_all(body);
    let mut response = Vec::new();
    let _ = stream.read_to_end(&mut response);
    let text = String::from_utf8_lossy(&response).to_string();
    let (head, body) = text.split_once("\r\n\r\n").expect("end of headers");
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .expect("status code");
    (status, body.to_string())
}

// @req US-005, FR-021, FR-025
#[test]
fn a_fixture_file_is_imported_over_http_and_a_refusal_names_the_file() {
    let server = start();
    let addr = server.web.local_addr();
    let origin = format!("http://{addr}");

    let (status, body) = post(
        addr,
        "/api/library/files/spot-60.json",
        Some(&origin),
        &sample("spot-60.json"),
    );
    assert_eq!(status, 201, "{body}");
    let key: Value = serde_json::from_str(&body).expect("JSON answer");
    assert_eq!(key["name"], "Spot 60");

    let (status, body) = post(
        addr,
        "/api/library/files/my%20broken.json",
        Some(&origin),
        b"{",
    );
    assert_eq!(status, 422);
    assert!(body.contains("my broken.json"), "{body}");
}

// @req NFR-010
#[test]
fn a_fixture_file_from_a_foreign_website_is_refused() {
    let server = start();
    let addr = server.web.local_addr();

    let (status, _) = post(
        addr,
        "/api/library/files/spot-60.json",
        Some("http://evil.example"),
        &sample("spot-60.json"),
    );

    assert_eq!(status, 403);
}

// --- Fixtures with pixels as flat channels (US-368, FR-711) ---

/// An Open Fixture Library file with `matrix`, red, green, blue and a
/// 16-bit dimmer as template channels, a master dimmer and `modes`.
fn pixel_file(matrix: Value, modes: Value) -> Vec<u8> {
    let colour = |color: &str| serde_json::json!({ "capability": { "type": "ColorIntensity", "color": color } });
    serde_json::json!({
        "name": "Pixel Bar",
        "categories": ["Pixel Bar"],
        "matrix": matrix,
        "availableChannels": {
            "Master": { "capability": { "type": "Intensity" } }
        },
        "templateChannels": {
            "Red $pixelKey": colour("Red"),
            "Green $pixelKey": colour("Green"),
            "Blue $pixelKey": colour("Blue"),
            "Dimmer $pixelKey": {
                "fineChannelAliases": ["Dimmer $pixelKey fine"],
                "capability": { "type": "Intensity" }
            }
        },
        "modes": modes
    })
    .to_string()
    .into_bytes()
}

fn rgb_insert(repeat_for: Value, order: &str) -> Value {
    serde_json::json!({
        "insert": "matrixChannels",
        "repeatFor": repeat_for,
        "channelOrder": order,
        "templateChannels": ["Red $pixelKey", "Green $pixelKey", "Blue $pixelKey"]
    })
}

fn raws(from: u16, to: u16) -> Vec<Attribute> {
    (from..=to).map(Raw).collect()
}

// @req US-368, FR-711, FR-560
#[test]
fn a_pixel_bar_repeated_per_pixel_imports_with_the_first_pixel_and_further_pixels_raw() {
    let file = pixel_file(
        serde_json::json!({ "pixelCount": [10, 1, 1] }),
        serde_json::json!([{
            "name": "31-channel",
            "channels": ["Master", rgb_insert("eachPixelABC".into(), "perPixel")]
        }]),
    );

    let bar = import::read("bar.json", &file).expect("imported");

    let mode = mode(&bar, "31-channel");
    let mut expected = vec![Intensity, Red, Green, Blue];
    expected.extend(raws(5, 31));
    assert_eq!(mode.channels, expected);
    let names = names(mode);
    assert_eq!(names[4..7], ["Red 2", "Green 2", "Blue 2"]);
    assert_eq!(
        names[28..31],
        ["Red 10", "Green 10", "Blue 10"],
        "pixel 10 comes after pixel 9"
    );
    assert_eq!(names[25], "Red 9");
}

// @req US-368, FR-711, FR-560
#[test]
fn a_pixel_bar_repeated_per_channel_keeps_that_order() {
    let file = pixel_file(
        serde_json::json!({ "pixelCount": [10, 1, 1] }),
        serde_json::json!([{
            "name": "30-channel",
            "channels": [rgb_insert("eachPixelABC".into(), "perChannel")]
        }]),
    );

    let bar = import::read("bar.json", &file).expect("imported");

    let mode = mode(&bar, "30-channel");
    let mut expected = vec![Red];
    expected.extend(raws(2, 10));
    expected.push(Green);
    expected.extend(raws(12, 20));
    expected.push(Blue);
    expected.extend(raws(22, 30));
    assert_eq!(mode.channels, expected);
    let names = names(mode);
    assert_eq!(names[1..3], ["Red 2", "Red 3"]);
    assert_eq!(names[9], "Red 10");
    assert_eq!(names[11], "Green 2");
    assert_eq!(names[29], "Blue 10");
}

// @req US-368, FR-711, FR-560
#[test]
fn pixel_groups_are_repeated_in_the_order_of_the_file_and_pixels_by_position() {
    let file = pixel_file(
        serde_json::json!({
            "pixelKeys": [[["O1", "I1", "I2", "O2"]]],
            "pixelGroups": { "Outer": ["O1", "O2"], "Inner": ["I1", "I2"] }
        }),
        serde_json::json!([{
            "name": "groups",
            "channels": [
                {
                    "insert": "matrixChannels",
                    "repeatFor": "eachPixelGroup",
                    "channelOrder": "perPixel",
                    "templateChannels": ["Dimmer $pixelKey"]
                },
                rgb_insert("eachPixelXYZ".into(), "perPixel")
            ]
        }]),
    );

    // `serde_json` writes object keys sorted; the file names "Outer" first.
    let sorted = r#""pixelGroups":{"Inner":["I1","I2"],"Outer":["O1","O2"]}"#;
    let text = String::from_utf8(file).unwrap();
    assert!(text.contains(sorted), "{text}");
    let file = text.replace(
        sorted,
        r#""pixelGroups":{"Outer":["O1","O2"],"Inner":["I1","I2"]}"#,
    );

    let bar = import::read("rings.json", file.as_bytes()).expect("imported");

    let mode = mode(&bar, "groups");
    let mut expected = vec![Intensity, Raw(2), Red, Green, Blue];
    expected.extend(raws(6, 14));
    assert_eq!(mode.channels, expected);
    let names = names(mode);
    assert_eq!(
        names[1], "Dimmer Inner",
        "the group named first in the file comes first"
    );
    assert_eq!(
        names[5..14],
        [
            "Red I1", "Green I1", "Blue I1", "Red I2", "Green I2", "Blue I2", "Red O2", "Green O2",
            "Blue O2"
        ],
        "pixels follow their position from left to right"
    );
}

// @req US-368, FR-711, FR-560
#[test]
fn a_two_dimensional_matrix_names_pixels_by_position_and_keeps_fine_channels_with_their_pixel() {
    let file = pixel_file(
        serde_json::json!({ "pixelCount": [2, 2, 1] }),
        serde_json::json!([{
            "name": "8-channel",
            "channels": [{
                "insert": "matrixChannels",
                "repeatFor": "eachPixelXYZ",
                "channelOrder": "perPixel",
                "templateChannels": ["Dimmer $pixelKey", "Dimmer $pixelKey fine"]
            }]
        }]),
    );

    let matrix = import::read("matrix.json", &file).expect("imported");

    let mode = mode(&matrix, "8-channel");
    assert_eq!(
        mode.channels,
        [
            Intensity,
            Intensity,
            Raw(3),
            Raw(3),
            Raw(5),
            Raw(5),
            Raw(7),
            Raw(7)
        ]
    );
    assert_eq!(
        fine_of(mode),
        [None, Some(0), None, Some(2), None, Some(4), None, Some(6)]
    );
    assert_eq!(
        names(mode)[2..],
        [
            "Dimmer (2, 1)",
            "Dimmer (2, 1) fine",
            "Dimmer (1, 2)",
            "Dimmer (1, 2) fine",
            "Dimmer (2, 2)",
            "Dimmer (2, 2) fine"
        ]
    );
}

// @req US-368, FR-711
#[test]
fn a_mode_may_name_resolved_pixel_channels_directly() {
    let file = pixel_file(
        serde_json::json!({ "pixelCount": [4, 1, 1] }),
        serde_json::json!([{
            "name": "direct",
            "channels": ["Red 1", "Green 1", "Blue 1", "Red 2", "Red 4"]
        }]),
    );

    let bar = import::read("direct.json", &file).expect("imported");

    let mode = mode(&bar, "direct");
    assert_eq!(mode.channels, [Red, Green, Blue, Raw(4), Raw(5)]);
    assert_eq!(names(mode)[3..], ["Red 2", "Red 4"]);
}

// @req US-368, FR-711, FR-025
#[test]
fn a_mode_entry_that_is_neither_a_channel_nor_a_matrix_insert_is_refused() {
    let file = pixel_file(
        serde_json::json!({ "pixelCount": [4, 1, 1] }),
        serde_json::json!([{
            "name": "odd",
            "channels": ["Master", { "insert": "somethingElse" }]
        }]),
    );

    let refused = refused("odd.json", &file);

    assert_refused(
        &refused,
        "odd.json",
        "channel 2 of the mode 'odd' is neither",
    );
}
