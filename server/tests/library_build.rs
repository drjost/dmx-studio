// The build of the built-in fixture library with the server's importers
// (ADR-0094), from small hand-written sample sources.

mod common;

use std::path::{Path, PathBuf};

use common::temp_path;
use dmx_studio::engine::{Attribute, FixtureType, Source};
use dmx_studio::library;
use dmx_studio::library_build::{self, Sources};

fn samples(folder: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/library-sources")
        .join(folder)
}

fn source(library: &str, licence: &str) -> Source {
    Source::Builtin {
        library: library.into(),
        licence: licence.into(),
    }
}

fn channels(t: &FixtureType) -> Vec<(&str, &[Attribute])> {
    t.modes
        .iter()
        .map(|m| (m.name.as_str(), m.channels.as_slice()))
        .collect()
}

// @req US-080, FR-170, FR-175
#[test]
fn the_build_keeps_one_type_per_manufacturer_and_name_with_its_source_and_licence() {
    let built = library_build::build(&Sources::pinned(), &samples("ofl"), &samples("qlcplus"))
        .expect("build the sample library");
    let out = temp_path("library-build").join("builtin.json.gz");
    library_build::write(&built, &out).expect("write the sample library");

    // Read back as the server reads its embedded library.
    let types = library::unpack(&std::fs::read(&out).unwrap()).expect("the server loads it");

    let keys: Vec<(&str, &str)> = types
        .iter()
        .map(|t| (t.manufacturer.as_str(), t.name.as_str()))
        .collect();
    assert_eq!(
        keys,
        vec![
            // The folder names the manufacturer a QLC+ file leaves empty.
            ("Lumo Lights", "PAR 7"),
            ("Lumo Lights", "Spot 60"),
            ("Stage Craft", "Bar 10"),
        ]
    );
    let ofl = source("Open Fixture Library", "MIT");
    let qlc = source("QLC+", "Apache-2.0");
    assert_eq!(types[0].source, ofl, "Open Fixture Library comes first");
    assert_eq!(types[1].source, qlc);
    assert_eq!(types[2].source, qlc);
    assert_eq!(
        channels(&types[0]),
        vec![(
            "3ch",
            &[Attribute::Intensity, Attribute::Intensity, Attribute::Red][..]
        )]
    );
    assert_eq!(types[0].modes[0].details[1].fine_of, Some(0));
    assert_eq!(
        channels(&types[1]),
        vec![("1ch", &[Attribute::Blue][..])]
    );
    assert!(types.iter().all(|t| !t.changed && t.version.is_none()));
}

// @req US-080, FR-170, FR-175
#[test]
fn the_report_names_the_refused_files_with_their_reason_and_the_source_tags() {
    let built = library_build::build(&Sources::pinned(), &samples("ofl"), &samples("qlcplus"))
        .expect("build the sample library");
    let out = temp_path("library-report").join("builtin.json.gz");
    library_build::write(&built, &out).expect("write the sample library");

    let report = std::fs::read_to_string(out.with_file_name("REPORT.md")).expect("a report");

    for file in ["no-modes.json", "Lumo-broken.qxf"] {
        assert!(report.contains(file), "{file} is missing:\n{report}");
    }
    assert!(report.contains("the file describes no mode"), "{report}");
    assert!(
        !report.contains("old-par.json"),
        "a redirect is no fixture:\n{report}"
    );
}

// @req US-080, FR-170
#[test]
fn a_source_without_fixture_files_stops_the_build() {
    let empty = temp_path("library-no-sources");

    let refused = library_build::build(&Sources::pinned(), &empty, &samples("qlcplus"));

    assert!(refused.is_err(), "an incomplete library was built");
}

// @req US-080, FR-170
#[test]
fn the_checked_in_source_list_names_both_libraries_and_their_licences() {
    let sources = Sources::pinned();

    assert_eq!(
        (sources.ofl.library.as_str(), sources.ofl.licence.as_str()),
        ("Open Fixture Library", "MIT")
    );
    assert_eq!(
        (sources.qlc.library.as_str(), sources.qlc.licence.as_str()),
        ("QLC+", "Apache-2.0")
    );
}

// @req US-080, FR-170
#[test]
fn a_checkout_that_is_not_at_the_listed_tag_is_refused() {
    let mut list = Sources::pinned().ofl;
    list.tag = Some("no-such-tag".into());
    let folder = temp_path("library-no-checkout");
    std::fs::create_dir_all(&folder).unwrap();

    assert!(list.check_tag(&folder).is_err());
    list.tag = None;
    assert!(list.check_tag(&folder).is_err(), "no tag is pinned");
}
