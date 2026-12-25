//! Importers of fixture files (architecture: building block `library`).
//!
//! One importer per format reads a file into the internal fixture model
//! (ADR-0043, ADR-0044): Open Fixture Library (JSON), GDTF (a zip archive
//! with `description.xml`, ADR-0070), QLC+ (.qxf) and DMXControl 3 (DDF).
//! The XML formats are read with `quick-xml` into a small, bounded tree
//! (ADR-0069). The format is recognised by the content, not the file name.
//! Every importer gives one fixture type or the reason it cannot, so the
//! library stays unchanged when a file is refused (FR-025).

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::io::{Cursor, Read};

use quick_xml::events::Event;
use quick_xml::events::attributes::Attribute as XmlAttribute;
use serde_json::Value;

use crate::engine::{
    Attribute, ChannelDetail, FixtureType, Mode, Source, ValueRange, names_open_shutter,
};
use crate::library;
use crate::projects::MAX_FILE_BYTES;

/// Most bytes a file may unpack to (NFR-011).
pub const MAX_UNPACKED_BYTES: usize = 200 * 1024 * 1024;

/// Deepest nesting of XML elements the importers read.
const MAX_DEPTH: usize = 64;

/// Most XML elements the importers read from one file.
const MAX_ELEMENTS: usize = 1_000_000;

/// The description inside a GDTF archive (DIN SPEC 15800).
const GDTF_DESCRIPTION: &str = "description.xml";

/// Why a fixture file was not imported: the file name and the reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    pub file: String,
    pub reason: String,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.file, self.reason)
    }
}

impl std::error::Error for Refused {}

/// Reads the fixture file named `file` with the content `bytes` into a
/// fixture type with the source "imported from `file`".
// @req FR-021, FR-022, FR-023, FR-024, FR-025, NFR-011
pub fn read(file: &str, bytes: &[u8]) -> Result<FixtureType, Refused> {
    read_limited(file, bytes, MAX_UNPACKED_BYTES)
}

fn read_limited(file: &str, bytes: &[u8], unpack_limit: usize) -> Result<FixtureType, Refused> {
    let refuse = |reason: String| Refused {
        file: file.to_string(),
        reason,
    };
    let draft = parse(bytes, unpack_limit).map_err(refuse)?;
    let mut fixture_type = draft.finish().map_err(refuse)?;
    fixture_type.source = Source::Imported { file: file.into() };
    library::check(&fixture_type).map_err(refuse)?;
    Ok(fixture_type)
}

fn parse(bytes: &[u8], unpack_limit: usize) -> Result<Draft, String> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(format!(
            "the file has more than {} MB",
            MAX_FILE_BYTES / (1024 * 1024)
        ));
    }
    if bytes.starts_with(b"PK\x03\x04") {
        let description = gdtf_description(bytes, unpack_limit)?;
        return gdtf(&xml_tree(&description)?);
    }
    let text = text_of(bytes);
    let start = text.trim_start();
    if start.is_empty() {
        return Err("the file is empty".into());
    }
    if start.starts_with('{') {
        return ofl(start);
    }
    if start.starts_with('<') {
        let root = xml_tree(&text)?;
        return match root.name.as_str() {
            "FixtureDefinition" => qlc(&root),
            "device" => ddf(&root),
            "GDTF" => gdtf(&root),
            other => Err(format!(
                "the XML file is neither a QLC+ fixture definition nor a DMXControl 3 device definition (its root element is '{other}')"
            )),
        };
    }
    Err("the file has an unknown format; dmx-studio imports Open Fixture Library (.json), GDTF (.gdtf), QLC+ (.qxf) and DMXControl 3 (.xml) files".into())
}

/// The text of a file: UTF-8 without a byte order mark, or else Latin-1.
fn text_of(bytes: &[u8]) -> Cow<'_, str> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => Cow::Borrowed(text),
        Err(_) => Cow::Owned(bytes.iter().map(|&b| char::from(b)).collect()),
    }
}

// --- The common draft ---

/// One channel of a mode as a file describes it.
#[derive(Debug, Default)]
struct Channel {
    /// The name the file gives the channel, for messages.
    name: String,
    /// `None`: a function dmx-studio has no attribute for; it becomes a
    /// raw channel (FR-560).
    attribute: Option<Attribute>,
    /// Position (from 0) of the coarse channel of a fine channel.
    fine_of: Option<usize>,
    default: u8,
    ranges: Vec<ValueRange>,
}

#[derive(Debug, Default)]
struct Draft {
    manufacturer: String,
    name: String,
    modes: Vec<(String, Vec<Channel>)>,
}

impl Draft {
    // @req FR-560, FR-025
    fn finish(self) -> Result<FixtureType, String> {
        if self.name.trim().is_empty() {
            return Err("the file gives the fixture no name".into());
        }
        if self.modes.is_empty() {
            return Err("the file describes no mode".into());
        }
        let mut modes = Vec::new();
        for (mode, channels) in self.modes {
            if channels.is_empty() {
                return Err(format!("the mode '{mode}' has no channels"));
            }
            let mut attributes = Vec::new();
            let mut details = Vec::new();
            for (index, channel) in channels.iter().enumerate() {
                // A channel without an attribute is a raw channel in its own
                // place, so every following address stays (FR-560); its fine
                // channel shares it.
                let coarse = channel.fine_of.unwrap_or(index);
                let raw = channels.get(coarse).is_some_and(|c| c.attribute.is_none());
                let attribute = match channels.get(coarse).and_then(|c| c.attribute) {
                    Some(attribute) => attribute,
                    None => Attribute::Raw(u16::try_from(coarse + 1).unwrap_or(u16::MAX)),
                };
                attributes.push(attribute);
                details.push(ChannelDetail {
                    default: channel.default,
                    fine_of: channel.fine_of.and_then(|c| u16::try_from(c).ok()),
                    ranges: channel.ranges.clone(),
                    name: if raw {
                        channel.name.clone()
                    } else {
                        String::new()
                    },
                });
            }
            modes.push(Mode {
                name: mode,
                channels: attributes,
                details,
            });
        }
        Ok(FixtureType {
            manufacturer: self.manufacturer.trim().to_string(),
            name: self.name.trim().to_string(),
            version: None,
            modes,
            source: Source::Created,
            changed: false,
        })
    }
}

/// Named ranges from their starts: each range ends where the next starts;
/// unnamed starts only end the range before them.
fn ranges_from_starts(mut starts: Vec<(String, u16)>) -> Vec<ValueRange> {
    starts.sort_by_key(|(_, low)| *low);
    starts.dedup_by_key(|(_, low)| *low);
    if starts.iter().filter(|(name, _)| !name.is_empty()).count() < 2 {
        return Vec::new();
    }
    let highs: Vec<u16> = starts
        .iter()
        .skip(1)
        .map(|(_, low)| low.saturating_sub(1))
        .chain([255])
        .collect();
    starts
        .into_iter()
        .zip(highs)
        .filter(|((name, _), _)| !name.is_empty())
        .map(|((name, low), high)| ValueRange { name, low, high })
        .collect()
}

/// The coarse value of a value of `bytes` bytes, as an 8-bit DMX value.
fn coarse(value: u64, bytes: u32) -> u8 {
    let shift = 8 * bytes.saturating_sub(1);
    u8::try_from(value.checked_shr(shift).unwrap_or(0).min(255)).unwrap_or(255)
}

fn number(text: &str, what: &str) -> Result<u64, String> {
    text.trim()
        .parse::<u64>()
        .map_err(|_| format!("{what} '{text}' is not a whole number"))
}

// --- Open Fixture Library (FR-021) ---

// @req FR-701, FR-702, FR-703, FR-704, FR-705, FR-706, FR-707, FR-708, FR-709
fn ofl_attribute(capability: &Value, channel: &str) -> Option<Attribute> {
    let text = |key: &str| capability.get(key).and_then(Value::as_str).unwrap_or("");
    let wheel = || {
        match text("wheel") {
            "" => channel,
            wheel => wheel,
        }
        .to_lowercase()
    };
    match text("type") {
        "Intensity" => Some(Attribute::Intensity),
        "ColorIntensity" => match text("color") {
            "Red" => Some(Attribute::Red),
            "Green" => Some(Attribute::Green),
            "Blue" => Some(Attribute::Blue),
            "White" => Some(Attribute::White),
            "Amber" => Some(Attribute::Amber),
            "Lime" => Some(Attribute::Lime),
            "UV" => Some(Attribute::UV),
            "Cyan" => Some(Attribute::Cyan),
            "Magenta" => Some(Attribute::Magenta),
            "Yellow" => Some(Attribute::Yellow),
            _ => None,
        },
        "ShutterStrobe" => Some(Attribute::Shutter),
        "ColorTemperature" => Some(Attribute::ColorTemperature),
        "Frost" => Some(Attribute::Frost),
        "PrismRotation" => Some(Attribute::PrismRotation),
        "WheelSlotRotation" | "WheelRotation" if wheel().contains("gobo") => {
            Some(Attribute::GoboRotation)
        }
        "Pan" => Some(Attribute::Pan),
        "Tilt" => Some(Attribute::Tilt),
        "Zoom" => Some(Attribute::Zoom),
        "Focus" => Some(Attribute::Focus),
        "Iris" => Some(Attribute::Iris),
        "Prism" => Some(Attribute::Prism),
        "WheelSlot" => {
            let wheel = wheel();
            if wheel.contains("gobo") {
                Some(Attribute::Gobo)
            } else if wheel.contains("colo") {
                Some(Attribute::ColorWheel)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// "ShutterStrobe" as "Shutter strobe".
fn words(camel: &str) -> String {
    let mut out = String::new();
    for (i, c) in camel.chars().enumerate() {
        if i > 0 && c.is_uppercase() {
            out.push(' ');
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// The name of a range that the file marks as an open shutter: its text,
/// marked "Open" where the text does not say so, so that locate finds it.
// @req FR-727
fn open_range_name(text: &str) -> String {
    if names_open_shutter(text) {
        text.to_string()
    } else if text.is_empty() {
        "Open".to_string()
    } else {
        format!("Open ({text})")
    }
}

/// The name of a range of an OFL capability: its comment, the name of its
/// wheel slot, or its type in words.
fn ofl_range_name(capability: &Value, channel: &str, wheels: &Value) -> String {
    let comment = capability.get("comment").and_then(Value::as_str);
    if capability.get("shutterEffect").and_then(Value::as_str) == Some("Open") {
        return open_range_name(comment.unwrap_or(""));
    }
    if let Some(comment) = comment {
        return comment.to_string();
    }
    let kind = capability.get("type").and_then(Value::as_str).unwrap_or("");
    if kind == "WheelSlot" {
        let wheel = capability
            .get("wheel")
            .and_then(Value::as_str)
            .unwrap_or(channel);
        let slot = capability.get("slotNumber").and_then(Value::as_u64);
        if let Some(slot) = slot {
            let entry = wheels
                .get(wheel)
                .and_then(|w| w.get("slots"))
                .and_then(|s| s.get(usize::try_from(slot).ok()?.checked_sub(1)?));
            if let Some(entry) = entry {
                if let Some(name) = entry.get("name").and_then(Value::as_str) {
                    return name.to_string();
                }
                if let Some(kind) = entry.get("type").and_then(Value::as_str) {
                    return words(kind);
                }
            }
            return format!("Slot {slot}");
        }
    }
    words(kind)
}

/// A DMX value of OFL: a number of `bytes` bytes or a percentage.
fn ofl_value(value: &Value, bytes: u32) -> u8 {
    match value {
        Value::String(text) => text
            .strip_suffix('%')
            .and_then(|p| p.trim().parse::<f64>().ok())
            .map_or(0, |p| (p.clamp(0.0, 100.0) / 100.0 * 255.0).round() as u8),
        Value::Number(n) => coarse(n.as_u64().unwrap_or(0), bytes),
        _ => 0,
    }
}

/// A channel of `availableChannels` and its fine aliases.
fn ofl_channel(name: &str, channel: &Value, wheels: &Value) -> Channel {
    let fine_count = channel
        .get("fineChannelAliases")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let bytes = match channel.get("dmxValueResolution").and_then(Value::as_str) {
        Some("8bit") => 1,
        Some("16bit") => 2,
        Some("24bit") => 3,
        _ => u32::try_from(fine_count).unwrap_or(0) + 1,
    };
    let capabilities: Vec<&Value> = match channel.get("capabilities").and_then(Value::as_array) {
        Some(list) => list.iter().collect(),
        None => channel.get("capability").into_iter().collect(),
    };
    // The first function the channel has; a gobo wheel that can also spin
    // stays a gobo wheel (FR-708).
    let found: Vec<Attribute> = capabilities
        .iter()
        .filter_map(|c| ofl_attribute(c, name))
        .collect();
    let attribute = match found.first() {
        Some(Attribute::GoboRotation) if found.contains(&Attribute::Gobo) => Some(Attribute::Gobo),
        first => first.copied(),
    };
    let ranges = if capabilities.len() > 1 {
        capabilities
            .iter()
            .filter_map(|c| {
                let range = c.get("dmxRange")?.as_array()?;
                let low = coarse(range.first()?.as_u64()?, bytes);
                let high = coarse(range.get(1)?.as_u64()?, bytes);
                Some(ValueRange {
                    name: ofl_range_name(c, name, wheels),
                    low: u16::from(low),
                    high: u16::from(high),
                })
            })
            .collect()
    } else {
        Vec::new()
    };
    Channel {
        name: name.to_string(),
        attribute,
        fine_of: None,
        default: channel
            .get("defaultValue")
            .map_or(0, |v| ofl_value(v, bytes)),
        ranges,
    }
}

/// "american-dj" as "American Dj".
fn title(key: &str) -> String {
    key.split(['-', '_', ' '])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            chars
                .next()
                .map(|c| c.to_uppercase().chain(chars).collect::<String>())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

// --- Pixels of Open Fixture Library fixtures (FR-711) ---

/// The most pixels a matrix may have; more than a universe can address.
const MAX_PIXELS: u64 = 4096;

/// The keys of a JSON object in the order of the file; `serde_json`
/// keeps them sorted.
struct KeysInOrder(Vec<String>);

impl<'de> serde::Deserialize<'de> for KeysInOrder {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Keys;
        impl<'de> serde::de::Visitor<'de> for Keys {
            type Value = KeysInOrder;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("an object")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<KeysInOrder, A::Error> {
                let mut keys = Vec::new();
                while let Some(key) = map.next_key::<String>()? {
                    map.next_value::<serde::de::IgnoredAny>()?;
                    keys.push(key);
                }
                Ok(KeysInOrder(keys))
            }
        }
        deserializer.deserialize_map(Keys)
    }
}

/// The pixels of a fixture's `matrix`.
struct Matrix {
    /// Pixel keys with their position (x, y, z from 1), sorted as
    /// "eachPixelABC" sorts them.
    pixels: Vec<(String, [u64; 3])>,
    /// Pixel group keys in the order of the file.
    groups: Vec<String>,
}

/// Compares "Pixel 2" before "Pixel 10": runs of digits by their number.
fn natural_order(a: &str, b: &str) -> std::cmp::Ordering {
    fn runs(text: &str) -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = Vec::new();
        for c in text.chars() {
            let digit = c.is_ascii_digit();
            match out.last_mut() {
                Some((d, run)) if *d == digit => run.push(c),
                _ => out.push((digit, c.to_string())),
            }
        }
        out
    }
    let (ra, rb) = (runs(a), runs(b));
    for ((da, ta), (db, tb)) in ra.iter().zip(&rb) {
        let order = if *da && *db {
            let (na, nb) = (ta.trim_start_matches('0'), tb.trim_start_matches('0'));
            na.len().cmp(&nb.len()).then_with(|| na.cmp(nb))
        } else {
            ta.to_lowercase().cmp(&tb.to_lowercase())
        };
        if order.is_ne() {
            return order;
        }
    }
    ra.len().cmp(&rb.len()).then_with(|| a.cmp(b))
}

// @req FR-711
impl Matrix {
    fn read(matrix: &Value, text: &str) -> Result<Matrix, String> {
        let mut pixels = Vec::new();
        if let Some(count) = matrix.get("pixelCount").and_then(Value::as_array) {
            let size: Vec<u64> = (0..3)
                .map(|i| count.get(i).and_then(Value::as_u64).unwrap_or(1).max(1))
                .collect();
            if size
                .iter()
                .try_fold(1u64, |all, n| all.checked_mul(*n))
                .is_none_or(|n| n > MAX_PIXELS)
            {
                return Err(format!("the matrix has more than {MAX_PIXELS} pixels"));
            }
            let axes: Vec<usize> = (0..3).filter(|&i| size[i] > 1).collect();
            for z in 1..=size[2] {
                for y in 1..=size[1] {
                    for x in 1..=size[0] {
                        let position = [x, y, z];
                        // The default keys of the Open Fixture Library.
                        let key = match axes.as_slice() {
                            [] => "1".to_string(),
                            [axis] => position[*axis].to_string(),
                            [first, last] => format!("({}, {})", position[*first], position[*last]),
                            _ => format!("({x}, {y}, {z})"),
                        };
                        pixels.push((key, position));
                    }
                }
            }
        } else if let Some(keys) = matrix.get("pixelKeys").and_then(Value::as_array) {
            for (z, plane) in keys.iter().enumerate() {
                for (y, row) in plane.as_array().into_iter().flatten().enumerate() {
                    for (x, key) in row.as_array().into_iter().flatten().enumerate() {
                        if let Some(key) = key.as_str() {
                            let position =
                                [x, y, z].map(|i| u64::try_from(i).unwrap_or(u64::MAX - 1) + 1);
                            pixels.push((key.to_string(), position));
                        }
                    }
                }
            }
            if u64::try_from(pixels.len()).unwrap_or(u64::MAX) > MAX_PIXELS {
                return Err(format!("the matrix has more than {MAX_PIXELS} pixels"));
            }
        } else {
            return Err("the matrix gives neither 'pixelCount' nor 'pixelKeys'".into());
        }
        pixels.sort_by(|a, b| natural_order(&a.0, &b.0));
        #[derive(serde::Deserialize)]
        struct File {
            matrix: Option<MatrixGroups>,
        }
        #[derive(serde::Deserialize)]
        struct MatrixGroups {
            #[serde(rename = "pixelGroups")]
            pixel_groups: Option<KeysInOrder>,
        }
        let groups = match serde_json::from_str::<File>(text) {
            Ok(File {
                matrix:
                    Some(MatrixGroups {
                        pixel_groups: Some(KeysInOrder(keys)),
                    }),
            }) => keys,
            _ => matrix
                .get("pixelGroups")
                .and_then(Value::as_object)
                .map(|groups| groups.keys().cloned().collect())
                .unwrap_or_default(),
        };
        Ok(Matrix { pixels, groups })
    }

    /// The pixel or pixel group keys of a `repeatFor`, in its order.
    fn repeat_for(&self, repeat_for: &Value) -> Option<Vec<String>> {
        if let Some(keys) = repeat_for.as_array() {
            return keys
                .iter()
                .map(|k| k.as_str().map(str::to_string))
                .collect();
        }
        let keyword = repeat_for.as_str()?;
        if keyword == "eachPixelGroup" {
            return Some(self.groups.clone());
        }
        if keyword == "eachPixelABC" {
            return Some(self.pixels.iter().map(|(k, _)| k.clone()).collect());
        }
        // "eachPixelXYZ": X changes fastest, then Y, then Z.
        let axes: Vec<usize> = keyword
            .strip_prefix("eachPixel")?
            .chars()
            .map(|c| match c {
                'X' => Some(0),
                'Y' => Some(1),
                'Z' => Some(2),
                _ => None,
            })
            .collect::<Option<_>>()?;
        let [first, second, third] = axes.as_slice() else {
            return None;
        };
        let mut pixels = self.pixels.clone();
        pixels.sort_by_key(|(_, p)| (p[*third], p[*second], p[*first]));
        Some(pixels.into_iter().map(|(k, _)| k).collect())
    }
}

/// A template channel resolved for one pixel: `$pixelKey` replaced in
/// every key and text.
fn resolve_pixel(value: &Value, pixel: &str) -> Value {
    match value {
        Value::String(text) => Value::String(text.replace("$pixelKey", pixel)),
        Value::Array(list) => Value::Array(list.iter().map(|v| resolve_pixel(v, pixel)).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.replace("$pixelKey", pixel), resolve_pixel(v, pixel)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// The available channels with the template channels resolved for every
/// pixel and pixel group (an available channel overrides a resolved one),
/// and each resolved channel name, fine alias and switching channel with
/// its template channel and pixel.
// @req FR-711
fn ofl_pixel_channels(
    data: &Value,
    available: &serde_json::Map<String, Value>,
    matrix: Option<&Matrix>,
) -> (
    serde_json::Map<String, Value>,
    HashMap<String, (String, String)>,
) {
    let mut all = serde_json::Map::new();
    let mut pixel_of = HashMap::new();
    let templates = data.get("templateChannels").and_then(Value::as_object);
    if let (Some(templates), Some(matrix)) = (templates, matrix) {
        let keys = matrix.pixels.iter().map(|(k, _)| k).chain(&matrix.groups);
        for pixel in keys {
            for (template, channel) in templates {
                let key = template.replace("$pixelKey", pixel);
                let resolved = resolve_pixel(channel, pixel);
                let aliases = resolved
                    .get("fineChannelAliases")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten();
                let switching = resolved
                    .get("capabilities")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|c| c.get("switchChannels")?.as_object())
                    .flat_map(|s| s.keys());
                for name in aliases
                    .filter_map(Value::as_str)
                    .chain(switching.map(String::as_str))
                {
                    pixel_of.insert(name.to_string(), (template.clone(), pixel.clone()));
                }
                pixel_of.insert(key.clone(), (template.clone(), pixel.clone()));
                all.insert(key, resolved);
            }
        }
    }
    for (key, channel) in available {
        all.insert(key.clone(), channel.clone());
    }
    (all, pixel_of)
}

/// The channel names of a mode with its matrix channel inserts resolved;
/// `None` is an empty channel.
// @req FR-711
fn ofl_mode_channels(
    mode: &Value,
    mode_name: &str,
    matrix: Option<&Matrix>,
) -> Result<Vec<Option<String>>, String> {
    let mut out = Vec::new();
    for (index, entry) in mode
        .get("channels")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        if entry.is_null() {
            out.push(None);
            continue;
        }
        if let Some(key) = entry.as_str() {
            out.push(Some(key.to_string()));
            continue;
        }
        if entry.get("insert").and_then(Value::as_str) != Some("matrixChannels") {
            return Err(format!(
                "channel {} of the mode '{mode_name}' is neither a channel name nor a matrix channel insert",
                index + 1
            ));
        }
        let Some(matrix) = matrix else {
            return Err(format!(
                "the mode '{mode_name}' repeats channels per pixel, but the file has no 'matrix'"
            ));
        };
        let pixels = entry
            .get("repeatFor")
            .and_then(|r| matrix.repeat_for(r))
            .ok_or_else(|| format!("the mode '{mode_name}' repeats channels for unknown pixels"))?;
        let templates: Vec<Option<&str>> = entry
            .get("templateChannels")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(Value::as_str)
            .collect();
        let resolve =
            |template: Option<&str>, pixel: &str| template.map(|t| t.replace("$pixelKey", pixel));
        if entry.get("channelOrder").and_then(Value::as_str) == Some("perChannel") {
            for template in &templates {
                out.extend(pixels.iter().map(|p| resolve(*template, p)));
            }
        } else {
            for pixel in &pixels {
                out.extend(templates.iter().map(|t| resolve(*t, pixel)));
            }
        }
    }
    Ok(out)
}

fn ofl(text: &str) -> Result<Draft, String> {
    let data: Value =
        serde_json::from_str(text).map_err(|e| format!("the file is not valid JSON ({e})"))?;
    if !data.is_object() {
        return Err("the JSON file is not an Open Fixture Library fixture".into());
    }
    let name = data.get("name").and_then(Value::as_str).unwrap_or("");
    let Some(available) = data.get("availableChannels").and_then(Value::as_object) else {
        return Err(
            "the JSON file is not an Open Fixture Library fixture: it has no 'availableChannels'"
                .into(),
        );
    };
    let manufacturer = match data.get("manufacturer") {
        Some(Value::String(name)) => name.clone(),
        Some(Value::Object(m)) => m
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        _ => data
            .get("manufacturerKey")
            .and_then(Value::as_str)
            .map(title)
            .unwrap_or_default(),
    };
    let wheels = data.get("wheels").cloned().unwrap_or(Value::Null);
    let matrix = match data.get("matrix") {
        Some(matrix) => Some(Matrix::read(matrix, text)?),
        None => None,
    };
    let (available, pixel_of) = ofl_pixel_channels(&data, available, matrix.as_ref());
    let available = &available;
    // Channel name to (channel, name of the coarse channel of a fine alias).
    let mut channels: HashMap<String, (Channel, Option<String>)> = HashMap::new();
    for (key, channel) in available {
        let described = ofl_channel(key, channel, &wheels);
        let aliases = channel
            .get("fineChannelAliases")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for (index, alias) in aliases.iter().enumerate() {
            if let Some(alias) = alias.as_str() {
                // Only the first fine byte is kept as a fine channel; a
                // third byte of a 24-bit channel has no place in the model.
                let fine = (index == 0).then(|| key.clone());
                let channel = Channel {
                    name: alias.to_string(),
                    attribute: if fine.is_some() {
                        described.attribute
                    } else {
                        None
                    },
                    ..Channel::default()
                };
                channels.insert(alias.to_string(), (channel, fine));
            }
        }
        channels.insert(key.clone(), (described, None));
    }
    // A switching channel takes the function of another channel depending
    // on the value of a third; it has no single attribute and is imported
    // as a raw channel under its own name (FR-560).
    for channel in available.values() {
        for capability in channel
            .get("capabilities")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            for (key, target) in capability
                .get("switchChannels")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
            {
                if channels.contains_key(key) {
                    continue;
                }
                let default = target
                    .as_str()
                    .and_then(|t| channels.get(t))
                    .map_or(0, |(c, _)| c.default);
                let channel = Channel {
                    name: key.clone(),
                    default,
                    ..Channel::default()
                };
                channels.insert(key.clone(), (channel, None));
            }
        }
    }
    let mut modes = Vec::new();
    for mode in data
        .get("modes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let mode_name = mode
            .get("name")
            .or_else(|| mode.get("shortName"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let mut list: Vec<Channel> = Vec::new();
        let mut names: Vec<String> = Vec::new();
        let mut coarse_names: Vec<Option<String>> = Vec::new();
        // Template channel to the pixel whose channels keep their
        // attributes: the first one the mode repeats it for (FR-711).
        let mut first_pixel: HashMap<&str, &str> = HashMap::new();
        for entry in ofl_mode_channels(mode, &mode_name, matrix.as_ref())? {
            let Some(key) = entry else {
                // An empty channel: the fixture ignores it, but it takes an
                // address, so it is a raw channel in its place (FR-560).
                list.push(Channel {
                    name: "(no function)".into(),
                    ..Channel::default()
                });
                names.push(String::new());
                coarse_names.push(None);
                continue;
            };
            let key = key.as_str();
            let Some((channel, coarse_name)) = channels.get(key) else {
                return Err(format!(
                    "the mode '{mode_name}' refers to the channel '{key}', which the file does not define"
                ));
            };
            // The channels of further pixels are raw channels under their
            // resolved names, such as "Red 3" (FR-711, FR-560).
            let further_pixel = pixel_of.get(key).is_some_and(|(template, pixel)| {
                first_pixel
                    .entry(template.as_str())
                    .or_insert(pixel.as_str())
                    != pixel
            });
            list.push(Channel {
                name: channel.name.clone(),
                attribute: if further_pixel {
                    None
                } else {
                    channel.attribute
                },
                fine_of: None,
                default: channel.default,
                ranges: channel.ranges.clone(),
            });
            names.push(key.to_string());
            coarse_names.push(coarse_name.clone());
        }
        // A fine channel belongs to its coarse channel before or after it
        // (a raw coarse channel shares its raw channel with it); without its
        // coarse channel in the mode it is a raw channel of its own (FR-560).
        for index in 0..list.len() {
            let Some(coarse_name) = &coarse_names[index] else {
                continue;
            };
            match names.iter().position(|n| n == coarse_name) {
                Some(coarse) => list[index].fine_of = Some(coarse),
                None => list[index].attribute = None,
            }
        }
        modes.push((mode_name, list));
    }
    Ok(Draft {
        manufacturer,
        name: name.to_string(),
        modes,
    })
}

// --- A small XML tree (ADR-0069) ---

/// An XML element: its local name, attributes, text and children.
#[derive(Debug, Default)]
struct Element {
    name: String,
    attributes: Vec<(String, String)>,
    text: String,
    children: Vec<Element>,
}

impl Element {
    fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    fn child(&self, name: &str) -> Option<&Element> {
        self.children.iter().find(|c| c.name == name)
    }

    fn children<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
        self.children.iter().filter(move |c| c.name == name)
    }

    fn child_text(&self, name: &str) -> &str {
        self.child(name).map_or("", |c| c.text.trim())
    }
}

fn local(name: &str) -> String {
    name.rsplit_once(':')
        .map_or(name, |(_, local)| local)
        .to_string()
}

fn element(start: &quick_xml::events::BytesStart<'_>) -> Result<Element, String> {
    let mut attributes = Vec::new();
    for attribute in start.attributes() {
        let attribute: XmlAttribute<'_> =
            attribute.map_err(|e| format!("the file is not valid XML ({e})"))?;
        let value = attribute
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(|e| format!("the file is not valid XML ({e})"))?;
        attributes.push((local(attribute.key.as_ref()), value.into_owned()));
    }
    Ok(Element {
        name: local(start.name().as_ref()),
        attributes,
        ..Element::default()
    })
}

/// The root element of `text`, without DTDs or external entities.
fn xml_tree(text: &str) -> Result<Element, String> {
    let invalid = |e: quick_xml::Error| format!("the file is not valid XML ({e})");
    let mut reader = quick_xml::Reader::from_str(text);
    reader.config_mut().check_end_names = true;
    let mut stack: Vec<Element> = Vec::new();
    let mut root: Option<Element> = None;
    let mut count = 0usize;
    loop {
        let event = reader.read_event().map_err(invalid)?;
        match event {
            Event::Start(_) | Event::Empty(_) if root.is_some() => {
                return Err("the file is not valid XML (content after the root element)".into());
            }
            Event::Start(start) => {
                count += 1;
                if stack.len() >= MAX_DEPTH || count > MAX_ELEMENTS {
                    return Err("the XML file is nested too deeply or too large".into());
                }
                stack.push(element(&start)?);
            }
            Event::Empty(start) => {
                count += 1;
                if count > MAX_ELEMENTS {
                    return Err("the XML file is too large".into());
                }
                let done = element(&start)?;
                match stack.last_mut() {
                    Some(parent) => parent.children.push(done),
                    None => root = Some(done),
                }
            }
            Event::End(_) => {
                let done = stack.pop().ok_or("the file is not valid XML")?;
                match stack.last_mut() {
                    Some(parent) => parent.children.push(done),
                    None => root = Some(done),
                }
            }
            Event::Text(text) => {
                if let Some(current) = stack.last_mut() {
                    current.text.push_str(&text.xml10_content());
                }
            }
            Event::CData(data) => {
                if let Some(current) = stack.last_mut() {
                    current.text.push_str(&data.xml10_content());
                }
            }
            Event::GeneralRef(reference) => {
                let resolved = match reference.resolve_char_ref().map_err(invalid)? {
                    Some(c) => c,
                    None => match &*reference {
                        "lt" => '<',
                        "gt" => '>',
                        "amp" => '&',
                        "apos" => '\'',
                        "quot" => '"',
                        other => {
                            return Err(format!(
                                "the file is not valid XML (unknown entity '&{other};')"
                            ));
                        }
                    },
                };
                if let Some(current) = stack.last_mut() {
                    current.text.push(resolved);
                }
            }
            Event::Eof => break,
            Event::Comment(_) | Event::Decl(_) | Event::PI(_) | Event::DocType(_) => {}
        }
    }
    if !stack.is_empty() {
        return Err("the file is not valid XML (it ends inside an element)".into());
    }
    root.ok_or_else(|| "the file is not valid XML (no root element)".into())
}

// --- GDTF (FR-022, ADR-0070) ---

/// The text of `description.xml` in the GDTF archive `bytes`, unpacking at
/// most `limit` bytes whatever the archive claims (NFR-011).
fn gdtf_description(bytes: &[u8], limit: usize) -> Result<String, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| format!("the GDTF archive is damaged ({e})"))?;
    let mut description = match archive.by_name(GDTF_DESCRIPTION) {
        Ok(file) => file,
        Err(zip::result::ZipError::FileNotFound) => {
            return Err(format!(
                "the GDTF archive has no {GDTF_DESCRIPTION} with the fixture description"
            ));
        }
        Err(e) => return Err(format!("the GDTF archive is damaged ({e})")),
    };
    let too_large = || {
        format!(
            "the {GDTF_DESCRIPTION} of the GDTF archive unpacks to more than {} MB",
            limit / (1024 * 1024)
        )
    };
    if description.size() > limit as u64 {
        return Err(too_large());
    }
    let mut content = Vec::new();
    (&mut description)
        .take(limit as u64 + 1)
        .read_to_end(&mut content)
        .map_err(|e| format!("the GDTF archive is damaged ({e})"))?;
    if content.len() > limit {
        return Err(too_large());
    }
    Ok(text_of(&content).into_owned())
}

// @req FR-701, FR-702, FR-703, FR-704, FR-705, FR-706, FR-707, FR-708, FR-709
fn gdtf_attribute(name: &str) -> Option<Attribute> {
    let numbered = |prefix: &str| {
        name.strip_prefix(prefix)
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    // "Gobo1PosRotate": the prefix, a number and one of `suffixes`.
    let numbered_with = |prefix: &str, suffixes: &[&str]| {
        name.strip_prefix(prefix).is_some_and(|rest| {
            let suffix = rest.trim_start_matches(|c: char| c.is_ascii_digit());
            suffix.len() < rest.len() && suffixes.contains(&suffix)
        })
    };
    match name {
        "Dimmer" => Some(Attribute::Intensity),
        "Pan" => Some(Attribute::Pan),
        "Tilt" => Some(Attribute::Tilt),
        "ColorAdd_R" | "ColorRGB_Red" => Some(Attribute::Red),
        "ColorAdd_G" | "ColorRGB_Green" => Some(Attribute::Green),
        "ColorAdd_B" | "ColorRGB_Blue" => Some(Attribute::Blue),
        "ColorAdd_W" => Some(Attribute::White),
        "ColorAdd_RY" => Some(Attribute::Amber),
        "ColorAdd_GY" => Some(Attribute::Lime),
        "ColorAdd_UV" => Some(Attribute::UV),
        "ColorSub_C" => Some(Attribute::Cyan),
        "ColorSub_M" => Some(Attribute::Magenta),
        "ColorSub_Y" => Some(Attribute::Yellow),
        "CTO" | "CTC" | "CTB" => Some(Attribute::ColorTemperature),
        "Zoom" => Some(Attribute::Zoom),
        "Iris" => Some(Attribute::Iris),
        "Focus" => Some(Attribute::Focus),
        _ if numbered("Focus") => Some(Attribute::Focus),
        _ if numbered("Gobo") => Some(Attribute::Gobo),
        _ if numbered("Color") => Some(Attribute::ColorWheel),
        _ if numbered("Prism") => Some(Attribute::Prism),
        _ if numbered_with("Shutter", &["", "Strobe"]) => Some(Attribute::Shutter),
        _ if numbered("Frost") => Some(Attribute::Frost),
        _ if numbered_with("Gobo", &["Pos", "PosRotate", "WheelSpin", "WheelIndex"]) => {
            Some(Attribute::GoboRotation)
        }
        _ if numbered_with("Prism", &["Pos", "PosRotate"]) => Some(Attribute::PrismRotation),
        _ => None,
    }
}

/// A GDTF DMX value "value/bytes" (or a plain value of one byte) as an
/// 8-bit value.
fn gdtf_value(text: &str) -> Result<Option<u8>, String> {
    let text = text.trim();
    if text.is_empty() || text == "None" {
        return Ok(None);
    }
    let (value, bytes) = match text.split_once('/') {
        Some((value, bytes)) => (value, number(bytes, "the DMX value")?),
        None => (text, 1),
    };
    let bytes = u32::try_from(bytes).unwrap_or(u32::MAX);
    Ok(Some(coarse(number(value, "the DMX value")?, bytes)))
}

fn gdtf_channel(channel: &Element) -> Result<Channel, String> {
    let logical = channel.child("LogicalChannel");
    let functions: Vec<&Element> = logical
        .map(|l| l.children("ChannelFunction").collect())
        .unwrap_or_default();
    let attribute_name = logical
        .and_then(|l| l.attribute("Attribute"))
        .or_else(|| functions.first().and_then(|f| f.attribute("Attribute")))
        .unwrap_or("");
    let default = match channel.attribute("Default") {
        Some(text) => gdtf_value(text)?,
        None => None,
    };
    let default = match default {
        Some(value) => value,
        None => match functions.first().and_then(|f| f.attribute("Default")) {
            Some(text) => gdtf_value(text)?.unwrap_or(0),
            None => 0,
        },
    };
    let mut starts = Vec::new();
    for function in &functions {
        let sets: Vec<&Element> = function.children("ChannelSet").collect();
        if sets.is_empty()
            && let Some(low) = gdtf_value(function.attribute("DMXFrom").unwrap_or("0/1"))?
        {
            let name = function.attribute("Name").unwrap_or("").to_string();
            starts.push((name, u16::from(low)));
        }
        for set in sets {
            if let Some(low) = gdtf_value(set.attribute("DMXFrom").unwrap_or(""))? {
                let name = set.attribute("Name").unwrap_or("").to_string();
                starts.push((name, u16::from(low)));
            }
        }
    }
    let name = match channel.attribute("Name") {
        Some(name) if !name.is_empty() => name.to_string(),
        _ => attribute_name.to_string(),
    };
    Ok(Channel {
        name,
        attribute: gdtf_attribute(attribute_name),
        fine_of: None,
        default,
        ranges: ranges_from_starts(starts),
    })
}

fn gdtf(root: &Element) -> Result<Draft, String> {
    let Some(fixture) = root.child("FixtureType") else {
        return Err(format!("the {GDTF_DESCRIPTION} describes no fixture type"));
    };
    let mut modes = Vec::new();
    for mode in fixture
        .child("DMXModes")
        .into_iter()
        .flat_map(|m| m.children("DMXMode"))
    {
        let mode_name = mode.attribute("Name").unwrap_or("").to_string();
        let mut slots: Vec<Option<Channel>> = Vec::new();
        for channel in mode
            .child("DMXChannels")
            .into_iter()
            .flat_map(|c| c.children("DMXChannel"))
        {
            let offsets = channel.attribute("Offset").unwrap_or("").trim();
            if offsets.is_empty() || offsets == "None" {
                continue; // a virtual channel without a DMX address
            }
            match channel.attribute("DMXBreak").unwrap_or("1").trim() {
                "1" | "Overwrite" => {}
                _ => {
                    return Err(format!(
                        "the mode '{mode_name}' uses more than one DMX break, which dmx-studio does not import"
                    ));
                }
            }
            let offsets: Vec<usize> = offsets
                .split(',')
                .map(|o| {
                    number(o, "the channel offset").and_then(|n| {
                        usize::try_from(n)
                            .ok()
                            .filter(|&n| (1..=crate::engine::CHANNELS).contains(&n))
                            .ok_or_else(|| format!("the channel offset '{o}' is outside 1 to 512"))
                    })
                })
                .collect::<Result<_, _>>()?;
            let described = gdtf_channel(channel)?;
            if offsets.len() > 2 {
                return Err(format!(
                    "the channel '{}' of the mode '{mode_name}' has {} bytes; dmx-studio imports at most 16 bit",
                    described.name,
                    offsets.len()
                ));
            }
            let coarse_at = offsets[0] - 1;
            let mut place = |at: usize, channel: Channel| -> Result<(), String> {
                if slots.len() <= at {
                    slots.resize_with(at + 1, || None);
                }
                if slots[at].is_some() {
                    return Err(format!(
                        "the mode '{mode_name}' describes channel {} twice",
                        at + 1
                    ));
                }
                slots[at] = Some(channel);
                Ok(())
            };
            if let Some(&fine) = offsets.get(1) {
                let fine_channel = Channel {
                    name: format!("{} fine", described.name),
                    attribute: described.attribute,
                    fine_of: Some(coarse_at),
                    ..Channel::default()
                };
                place(fine - 1, fine_channel)?;
            }
            place(coarse_at, described)?;
        }
        modes.push((mode_name.clone(), complete(slots, &mode_name)?));
    }
    Ok(Draft {
        manufacturer: fixture.attribute("Manufacturer").unwrap_or("").to_string(),
        name: fixture
            .attribute("Name")
            .filter(|n| !n.trim().is_empty())
            .or_else(|| fixture.attribute("LongName"))
            .unwrap_or("")
            .to_string(),
        modes,
    })
}

/// The channels of a mode by position; every position up to the last must
/// be described.
fn complete(slots: Vec<Option<Channel>>, mode: &str) -> Result<Vec<Channel>, String> {
    slots
        .into_iter()
        .enumerate()
        .map(|(index, slot)| {
            slot.ok_or_else(|| format!("the mode '{mode}' does not describe channel {}", index + 1))
        })
        .collect()
}

// --- QLC+ (FR-023) ---

/// Attribute and whether the channel is the fine part, by QLC+ preset.
fn qlc_preset(preset: &str) -> Option<(Attribute, bool)> {
    use Attribute::*;
    Some(match preset {
        "IntensityMasterDimmer" | "IntensityDimmer" => (Intensity, false),
        "IntensityMasterDimmerFine" | "IntensityDimmerFine" => (Intensity, true),
        "IntensityRed" => (Red, false),
        "IntensityRedFine" => (Red, true),
        "IntensityGreen" => (Green, false),
        "IntensityGreenFine" => (Green, true),
        "IntensityBlue" => (Blue, false),
        "IntensityBlueFine" => (Blue, true),
        "IntensityWhite" => (White, false),
        "IntensityWhiteFine" => (White, true),
        "PositionPan" => (Pan, false),
        "PositionPanFine" => (Pan, true),
        "PositionTilt" => (Tilt, false),
        "PositionTiltFine" => (Tilt, true),
        "ColorWheel" => (ColorWheel, false),
        "ColorWheelFine" => (ColorWheel, true),
        "GoboWheel" => (Gobo, false),
        "GoboWheelFine" => (Gobo, true),
        "BeamZoomSmallBig" | "BeamZoomBigSmall" => (Zoom, false),
        "BeamZoomFine" => (Zoom, true),
        "BeamFocusNearFar" | "BeamFocusFarNear" => (Focus, false),
        "BeamFocusFine" => (Focus, true),
        "ShutterIrisMinToMax" | "ShutterIrisMaxToMin" => (Iris, false),
        "ShutterIrisFine" => (Iris, true),
        "ShutterStrobeSlowFast" | "ShutterStrobeFastSlow" => (Shutter, false),
        "IntensityAmber" => (Amber, false),
        "IntensityAmberFine" => (Amber, true),
        "IntensityLime" => (Lime, false),
        "IntensityLimeFine" => (Lime, true),
        "IntensityUV" => (UV, false),
        "IntensityUVFine" => (UV, true),
        "IntensityCyan" => (Cyan, false),
        "IntensityCyanFine" => (Cyan, true),
        "IntensityMagenta" => (Magenta, false),
        "IntensityMagentaFine" => (Magenta, true),
        "IntensityYellow" => (Yellow, false),
        "IntensityYellowFine" => (Yellow, true),
        "ColorCTOMixer" | "ColorCTBMixer" | "ColorCTCMixer" => (ColorTemperature, false),
        "GoboIndex" => (GoboRotation, false),
        "GoboIndexFine" => (GoboRotation, true),
        "PrismRotationSlowFast" | "PrismRotationFastSlow" => (PrismRotation, false),
        _ => return None,
    })
}

/// What the name of a QLC+ channel says beyond its group: colour
/// temperature, frost, or the rotation of a gobo or prism. "Rotating gobo"
/// and "rotation gobos" name a wheel of rotating gobos, not a rotation.
// @req FR-706, FR-707, FR-708, FR-709
fn qlc_named(name: &str) -> (bool, bool, bool) {
    let mut name = name.to_lowercase();
    for wheel in [
        "rotating gobos",
        "rotating gobo",
        "rotation gobos",
        "rotation gobo",
        "rotating prism",
        "(rotating)",
    ] {
        name = name.replace(wheel, " ");
    }
    let temperature = [
        "cto",
        "ctb",
        "ctc",
        "temperature",
        "color temp",
        "colour temp",
    ]
    .iter()
    .any(|w| name.contains(w));
    let frost = name.contains("frost") || name.contains("diffus");
    let rotation = ["rot", "index", "spin"].iter().any(|w| name.contains(w));
    (temperature, frost, rotation)
}

/// Attribute (if known) and whether the channel is a fine part.
// @req FR-023, FR-701, FR-702, FR-703, FR-704, FR-705, FR-706, FR-707, FR-708, FR-709
fn qlc_function(channel: &Element) -> (Option<Attribute>, bool) {
    if let Some(found) = channel.attribute("Preset").and_then(qlc_preset) {
        return (Some(found.0), found.1);
    }
    let Some(group) = channel.child("Group") else {
        return (None, false);
    };
    let fine = group.attribute("Byte") == Some("1");
    let name = channel.attribute("Name").unwrap_or("");
    let (temperature, frost, rotation) = qlc_named(name);
    let lower = name.to_lowercase();
    let attribute = match group.text.trim() {
        "Intensity" => match channel.child_text("Colour") {
            "" | "Generic" if temperature => Some(Attribute::ColorTemperature),
            "" | "Generic" => Some(Attribute::Intensity),
            "Red" => Some(Attribute::Red),
            "Green" => Some(Attribute::Green),
            "Blue" => Some(Attribute::Blue),
            "White" => Some(Attribute::White),
            "Amber" => Some(Attribute::Amber),
            "Lime" => Some(Attribute::Lime),
            "UV" => Some(Attribute::UV),
            "Cyan" => Some(Attribute::Cyan),
            "Magenta" => Some(Attribute::Magenta),
            "Yellow" => Some(Attribute::Yellow),
            _ => None,
        },
        "Colour" if temperature => Some(Attribute::ColorTemperature),
        "Colour" => Some(Attribute::ColorWheel),
        "Gobo" if rotation => Some(Attribute::GoboRotation),
        "Gobo" => Some(Attribute::Gobo),
        "Prism" if rotation => Some(Attribute::PrismRotation),
        "Prism" => Some(Attribute::Prism),
        "Beam" | "Effect" | "Shutter" if frost => Some(Attribute::Frost),
        // QLC+ files also put the iris and framing blades in the group
        // Shutter; they stay raw channels.
        "Shutter"
            if ["iris", "blade", "fram", "rot"]
                .iter()
                .any(|w| lower.contains(w)) =>
        {
            None
        }
        "Shutter" => Some(Attribute::Shutter),
        "Speed" | "Effect" if rotation && lower.contains("gobo") => Some(Attribute::GoboRotation),
        "Speed" | "Effect" if rotation && lower.contains("prism") => Some(Attribute::PrismRotation),
        "Pan" => Some(Attribute::Pan),
        "Tilt" => Some(Attribute::Tilt),
        _ => None,
    };
    (attribute, fine)
}

fn qlc_byte(text: &str, what: &str) -> Result<u16, String> {
    let value = number(text, what)?;
    u16::try_from(value)
        .ok()
        .filter(|&v| v <= 255)
        .ok_or_else(|| format!("{what} '{text}' is not within 0 to 255"))
}

fn qlc(root: &Element) -> Result<Draft, String> {
    // Channel name to (channel, is fine).
    let mut defined: HashMap<&str, (Channel, bool)> = HashMap::new();
    for channel in root.children("Channel") {
        let name = channel.attribute("Name").unwrap_or("");
        let (attribute, fine) = qlc_function(channel);
        let capabilities: Vec<&Element> = channel.children("Capability").collect();
        let mut ranges = Vec::new();
        if capabilities.len() > 1 {
            for capability in capabilities {
                let text = capability.text.trim();
                let name = if capability.attribute("Preset") == Some("ShutterOpen") {
                    open_range_name(text)
                } else {
                    text.to_string()
                };
                ranges.push(ValueRange {
                    name,
                    low: qlc_byte(capability.attribute("Min").unwrap_or("0"), "the value")?,
                    high: qlc_byte(capability.attribute("Max").unwrap_or("255"), "the value")?,
                });
            }
        }
        let default = match channel.attribute("Default") {
            Some(text) => u8::try_from(qlc_byte(text, "the default value")?).unwrap_or(0),
            None => 0,
        };
        defined.insert(
            name,
            (
                Channel {
                    name: name.to_string(),
                    attribute,
                    fine_of: None,
                    default,
                    ranges,
                },
                fine,
            ),
        );
    }
    let mut modes = Vec::new();
    for mode in root.children("Mode") {
        let mode_name = mode.attribute("Name").unwrap_or("").to_string();
        let mut numbered = Vec::new();
        for entry in mode.children("Channel") {
            let position = number(
                entry.attribute("Number").unwrap_or("0"),
                "the channel number",
            )?;
            numbered.push((position, entry.text.trim()));
        }
        numbered.sort_by_key(|(position, _)| *position);
        let mut list: Vec<Channel> = Vec::new();
        let mut fine_flags = Vec::new();
        for (_, name) in numbered {
            let Some((channel, fine)) = defined.get(name) else {
                return Err(format!(
                    "the mode '{mode_name}' refers to the channel '{name}', which the file does not define"
                ));
            };
            fine_flags.push(*fine && channel.attribute.is_some());
            list.push(Channel {
                name: channel.name.clone(),
                attribute: channel.attribute,
                fine_of: None,
                default: channel.default,
                ranges: channel.ranges.clone(),
            });
        }
        // A fine channel belongs to the nearest coarse channel of its
        // attribute before it, or else to the first one after it: some
        // files list the fine part first (FR-023).
        for index in 0..list.len() {
            if !fine_flags[index] {
                continue;
            }
            let attribute = list[index].attribute;
            let is_coarse = |i: usize| !fine_flags[i] && list[i].attribute == attribute;
            let coarse = (0..index)
                .rev()
                .find(|&i| is_coarse(i))
                .or_else(|| (index + 1..list.len()).find(|&i| is_coarse(i)));
            // A fine channel whose coarse channel the mode lacks, or which
            // stays raw, is a raw channel of its own (FR-560).
            let Some(coarse) = coarse else {
                list[index].attribute = None;
                continue;
            };
            let channel = &mut list[index];
            channel.fine_of = Some(coarse);
            channel.default = 0;
            channel.ranges = Vec::new();
        }
        modes.push((mode_name, list));
    }
    Ok(Draft {
        manufacturer: root.child_text("Manufacturer").to_string(),
        name: root.child_text("Model").to_string(),
        modes,
    })
}

// --- DMXControl 3 (FR-024) ---

// @req FR-701, FR-702, FR-703, FR-704, FR-705, FR-706, FR-707, FR-708, FR-709
fn ddf_attribute(element: &str) -> Option<Attribute> {
    Some(match element {
        "dimmer" => Attribute::Intensity,
        "red" => Attribute::Red,
        "green" => Attribute::Green,
        "blue" => Attribute::Blue,
        "white" => Attribute::White,
        "pan" => Attribute::Pan,
        "tilt" => Attribute::Tilt,
        "zoom" => Attribute::Zoom,
        "focus" => Attribute::Focus,
        "iris" => Attribute::Iris,
        "gobowheel" => Attribute::Gobo,
        "colorwheel" => Attribute::ColorWheel,
        "prism" => Attribute::Prism,
        "shutter" | "strobe" => Attribute::Shutter,
        "amber" => Attribute::Amber,
        "lime" => Attribute::Lime,
        "uv" => Attribute::UV,
        "cyan" => Attribute::Cyan,
        "magenta" => Attribute::Magenta,
        "yellow" => Attribute::Yellow,
        "colortemperature" | "cto" | "ctb" => Attribute::ColorTemperature,
        "frost" => Attribute::Frost,
        "goborotation" | "goboindex" => Attribute::GoboRotation,
        "prismrotation" | "prismindex" => Attribute::PrismRotation,
        _ => return None,
    })
}

/// Collects the channels of the functions below `element` by position.
fn ddf_functions(element: &Element, slots: &mut Vec<Option<Channel>>) -> Result<(), String> {
    for function in &element.children {
        let Some(at) = function.attribute("dmxchannel") else {
            ddf_functions(function, slots)?;
            continue;
        };
        // Steps and ranges with a caption; each ends at its own maximum,
        // or else where the next one starts.
        let mut starts = Vec::new();
        let mut ends = HashMap::new();
        for step in function
            .children
            .iter()
            .filter(|c| c.name == "step" || c.name == "range")
        {
            let caption = step
                .attribute("caption")
                .or_else(|| step.attribute("name"))
                .unwrap_or("");
            if let Some(low) = step.attribute("mindmx") {
                let low = qlc_byte(low, "the value")?;
                if let Some(high) = step.attribute("maxdmx") {
                    ends.insert(low, qlc_byte(high, "the value")?);
                }
                starts.push((caption.to_string(), low));
            }
        }
        let mut ranges = ranges_from_starts(starts);
        for range in &mut ranges {
            if let Some(&high) = ends.get(&range.low) {
                range.high = high;
            }
        }
        let attribute = ddf_attribute(&function.name);
        let default = match function.attribute("default") {
            Some(text) => u8::try_from(qlc_byte(text, "the default value")?).unwrap_or(0),
            None => 0,
        };
        let mut place = |at: &str, channel: Channel| -> Result<usize, String> {
            let index = usize::try_from(number(at, "the DMX channel")?)
                .ok()
                .filter(|&i| i < crate::engine::CHANNELS)
                .ok_or_else(|| format!("the DMX channel '{at}' is outside 0 to 511"))?;
            if slots.len() <= index {
                slots.resize_with(index + 1, || None);
            }
            if slots[index].is_some() {
                return Err(format!(
                    "the device definition describes channel {} twice",
                    index + 1
                ));
            }
            slots[index] = Some(channel);
            Ok(index)
        };
        let coarse_at = place(
            at,
            Channel {
                name: capitalised(&function.name),
                attribute,
                fine_of: None,
                default,
                ranges,
            },
        )?;
        if let Some(fine) = function.attribute("finedmxchannel") {
            place(
                fine,
                Channel {
                    name: format!("{} fine", capitalised(&function.name)),
                    attribute,
                    fine_of: Some(coarse_at),
                    ..Channel::default()
                },
            )?;
        }
    }
    Ok(())
}

/// "amber" as "Amber", the name of a DDF function for a raw channel.
fn capitalised(name: &str) -> String {
    let mut chars = name.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

fn ddf(root: &Element) -> Result<Draft, String> {
    let (Some(information), Some(functions)) = (root.child("information"), root.child("functions"))
    else {
        return Err(
            "the XML file is not a DMXControl 3 device definition: it lacks 'information' or 'functions'"
                .into(),
        );
    };
    let mut slots = Vec::new();
    ddf_functions(functions, &mut slots)?;
    let mode = match information.child_text("mode") {
        "" => format!("{} channels", slots.len()),
        mode => mode.to_string(),
    };
    let channels = complete(slots, &mode)?;
    Ok(Draft {
        manufacturer: information.child_text("vendor").to_string(),
        name: information.child_text("model").to_string(),
        modes: if channels.is_empty() {
            Vec::new()
        } else {
            vec![(mode, channels)]
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, content) in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(content).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    // @req US-016, NFR-011
    #[test]
    fn a_description_that_unpacks_beyond_the_limit_is_refused() {
        let description = vec![b' '; 4096];
        let bytes = archive(&[(GDTF_DESCRIPTION, &description)]);
        assert!(bytes.len() < 1024, "the archive packs well");

        let refused = read_limited("bomb.gdtf", &bytes, 1024).unwrap_err();

        assert_eq!(refused.file, "bomb.gdtf");
        assert!(refused.reason.contains("unpacks to more than"), "{refused}");
    }

    // @req US-016, NFR-011
    #[test]
    fn unpacking_stops_at_the_limit_even_if_the_archive_claims_less() {
        let description = vec![b' '; 4096];
        let mut bytes = archive(&[(GDTF_DESCRIPTION, &description)]);
        // Make both headers claim 10 bytes instead of 4096.
        let claimed = 4096u32.to_le_bytes();
        let fake = 10u32.to_le_bytes();
        let positions: Vec<usize> = bytes
            .windows(4)
            .enumerate()
            .filter(|(_, w)| *w == claimed)
            .map(|(i, _)| i)
            .collect();
        assert!(!positions.is_empty());
        for at in positions {
            bytes[at..at + 4].copy_from_slice(&fake);
        }

        let error = gdtf_description(&bytes, 1024).unwrap_err();

        assert!(
            error.contains("unpacks to more than") || error.contains("damaged"),
            "{error}"
        );
    }

    // @req FR-025
    #[test]
    fn named_ranges_end_where_the_next_one_starts() {
        let ranges =
            ranges_from_starts(vec![("B".into(), 20), ("A".into(), 0), (String::new(), 40)]);
        assert_eq!(
            ranges,
            [
                ValueRange {
                    name: "A".into(),
                    low: 0,
                    high: 19
                },
                ValueRange {
                    name: "B".into(),
                    low: 20,
                    high: 39
                },
            ]
        );
    }
}
