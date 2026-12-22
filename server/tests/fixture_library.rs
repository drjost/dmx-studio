// The built-in fixture library: find, browse and keep fixture types
// (US-080, US-082; Q-120, Q-121).

mod common;

use std::time::{Duration, Instant};

use common::temp_path;
use dmx_studio::engine::{Attribute, Fixture, FixtureId, FixtureType, Mode, Source};
use dmx_studio::library::{self, Library};
use dmx_studio::projects::{Outputs, Project};
use dmx_studio::store::ProjectStore;

/// A fixture type by `manufacturer` with one mode "RGB".
fn fixture_type(manufacturer: &str, name: &str, version: Option<&str>) -> FixtureType {
    FixtureType {
        manufacturer: manufacturer.into(),
        name: name.into(),
        version: version.map(str::to_string),
        modes: vec![Mode {
            name: "RGB".into(),
            channels: vec![Attribute::Red, Attribute::Green, Attribute::Blue],
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Manufacturer, name and version of each fixture type, sorted.
fn keys(types: &[&FixtureType]) -> Vec<(String, String, Option<String>)> {
    let mut keys: Vec<_> = types
        .iter()
        .map(|t| (t.manufacturer.clone(), t.name.clone(), t.version.clone()))
        .collect();
    keys.sort();
    keys
}

fn key(manufacturer: &str, name: &str, version: Option<&str>) -> (String, String, Option<String>) {
    (
        manufacturer.into(),
        name.into(),
        version.map(str::to_string),
    )
}

fn builtin_from(types: &[FixtureType], source: &str) -> Vec<FixtureType> {
    types
        .iter()
        .filter(|t| matches!(&t.source, Source::Builtin { library, .. } if library == source))
        .cloned()
        .collect()
}

// @req US-080, FR-170
#[test]
fn the_built_in_library_holds_the_fixture_types_of_open_fixture_library_and_qlc() {
    let types = library::builtin();

    let ofl = builtin_from(&types, "Open Fixture Library");
    let qlc = builtin_from(&types, "QLC+");
    // Open Fixture Library alone describes more than a thousand fixtures.
    assert!(
        ofl.len() + qlc.len() >= 1000,
        "{} built-in types",
        ofl.len() + qlc.len()
    );
    assert!(!ofl.is_empty(), "no type from Open Fixture Library");
    assert!(!qlc.is_empty(), "no type from QLC+");
    for t in ofl.iter().chain(&qlc) {
        assert!(!t.manufacturer.is_empty(), "{} has no manufacturer", t.name);
        assert!(
            !t.name.is_empty(),
            "a type of {} has no name",
            t.manufacturer
        );
        assert!(!t.modes.is_empty(), "{} has no mode", t.name);
        for mode in &t.modes {
            assert!(
                !mode.channels.is_empty(),
                "{} {} has no channel",
                t.name,
                mode.name
            );
        }
        let Source::Builtin { licence, .. } = &t.source else {
            unreachable!()
        };
        assert!(!licence.is_empty(), "{} has no licence", t.name);
    }
    let named_ranges = |t: &FixtureType| {
        t.modes
            .iter()
            .flat_map(|m| &m.details)
            .any(|d| !d.ranges.is_empty())
    };
    assert!(
        ofl.iter().chain(&qlc).any(named_ranges),
        "no built-in type names value ranges"
    );
}

// @req US-080, FR-171
#[test]
fn the_search_lists_every_type_whose_manufacturer_name_or_version_contains_the_text_in_any_case() {
    let library = Library::new(vec![
        fixture_type("Lumo", "PAR 7 RGB", None),
        fixture_type("Par 7 Lights", "Wash", None),
        fixture_type("Lumo", "Spot 60", Some("par 7 edition")),
        fixture_type("Lumo", "PAR 64", None),
        fixture_type("Stagecraft", "Bar 10", None),
    ]);

    let found = library.search("par 7");

    assert_eq!(
        keys(&found),
        vec![
            key("Lumo", "PAR 7 RGB", None),
            key("Lumo", "Spot 60", Some("par 7 edition")),
            key("Par 7 Lights", "Wash", None),
        ]
    );
    assert!(library.search("no such fixture").is_empty());
}

// @req US-080, FR-172
#[test]
fn a_manufacturer_lists_its_fixture_types_in_alphabetical_order() {
    let library = Library::new(vec![
        fixture_type("Lumo", "Wash 7", None),
        fixture_type("Stagecraft", "Bar 10", None),
        fixture_type("Lumo", "Spot 60", None),
        fixture_type("Lumo", "Bar 10", None),
    ]);

    assert_eq!(library.manufacturers(), vec!["Lumo", "Stagecraft"]);
    let names: Vec<&str> = library
        .of_manufacturer("Lumo")
        .iter()
        .map(|t| t.name.as_str())
        .collect();
    assert_eq!(names, vec!["Bar 10", "Spot 60", "Wash 7"]);
}

// @req US-080, FR-173
#[test]
fn search_and_manufacturer_list_keep_the_versions_of_types_with_the_same_name() {
    let library = Library::new(vec![
        fixture_type("Lumo", "Spot 60", Some("v2")),
        fixture_type("Lumo", "Spot 60", Some("v1")),
    ]);

    let expected = vec![
        key("Lumo", "Spot 60", Some("v1")),
        key("Lumo", "Spot 60", Some("v2")),
    ];
    assert_eq!(keys(&library.search("spot 60")), expected);
    let listed = library.of_manufacturer("Lumo");
    assert_eq!(keys(&listed), expected);
    assert_eq!(
        listed[0].version.as_deref(),
        Some("v1"),
        "the versions are listed in order"
    );
}

/// The development computer is about five times as fast as a Raspberry Pi 4;
/// TC-045 measures on the Raspberry Pi itself.
const SEARCH_BUDGET: Duration = Duration::from_millis(300 / 5);

// @req US-080, NFR-030
#[test]
fn a_search_in_10000_fixture_types_takes_less_than_a_fifth_of_300_ms() {
    let types: Vec<FixtureType> = (0..10_000)
        .map(|i| {
            fixture_type(
                &format!("Maker {}", i % 200),
                &format!("Model {i}"),
                Some(&format!("v{}", i % 3)),
            )
        })
        .collect();
    let library = Library::new(types);

    let mut times: Vec<Duration> = (0..100)
        .map(|i| {
            let text = format!("model {}", i * 97);
            let start = Instant::now();
            let found = library.search(&text);
            let time = start.elapsed();
            assert!(!found.is_empty(), "'{text}' finds nothing");
            time
        })
        .collect();
    times.sort();

    let p95 = times[94];
    assert!(p95 < SEARCH_BUDGET, "95th percentile {p95:?}");
}

// @req US-082, FR-176
#[test]
fn after_an_update_the_projects_and_the_own_fixture_types_are_unchanged() {
    let path = temp_path("library-update").with_extension("db");
    let old = fixture_type("Lumo", "Spot 60", None);
    let own = FixtureType {
        source: Source::Created,
        ..fixture_type("Own", "Club Bar", None)
    };
    let project = Project {
        name: "Gala".into(),
        fixture_types: vec![old.clone()],
        fixtures: vec![Fixture {
            id: FixtureId(1),
            name: "Spot".into(),
            type_name: old.name.clone(),
            mode: "RGB".into(),
            universe: 1,
            address: 1,
            channels: old.modes[0].channels.clone(),
        }],
        ..Project::default()
    };
    let mut store = ProjectStore::open(&path).unwrap();
    store.import(project, Outputs::FromFile, None).unwrap();
    store.save_fixture_type(&own).unwrap();
    drop(store);

    // A newer server opens the same show file with its own built-in library.
    let store = ProjectStore::open(&path).unwrap();

    let gala = store.load("Gala").unwrap();
    assert_eq!(gala.fixture_types, vec![old.clone()]);
    assert_eq!(gala.fixtures[0].channels, old.modes[0].channels);
    assert!(
        store.library().contains(&own),
        "the own type is gone or changed"
    );
}
