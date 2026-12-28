// A new show starts with the Standard palette (US-803, FR-1414).

use crate::common;

use common::temp_path;
use dmx_studio::engine::{DEFAULT_COLOUR_NAMES, Rgb};
use dmx_studio::projects::{self, Project};
use dmx_studio::store::ProjectStore;

const fn rgb(red: f32, green: f32, blue: f32) -> Rgb {
    Rgb { red, green, blue }
}

fn check(project: &Project) {
    assert_eq!(project.colour_names, DEFAULT_COLOUR_NAMES);
    assert_eq!(project.master_palette.as_deref(), Some("Standard"));
    assert_eq!(project.palettes.len(), 1);
    assert_eq!(project.palettes[0].name, "Standard");
    let colours: Vec<(&str, Rgb)> = project.palettes[0]
        .colours
        .iter()
        .map(|c| (c.name.as_str(), c.colour))
        .collect();
    assert_eq!(
        colours,
        [
            ("Primary 1", rgb(100.0, 0.0, 0.0)),
            ("Primary 2", rgb(0.0, 0.0, 100.0)),
            ("Secondary", rgb(100.0, 63.0, 0.0)),
            ("Accent", rgb(100.0, 0.0, 100.0)),
            ("Highlight", rgb(100.0, 100.0, 100.0)),
            ("Background", rgb(0.0, 0.0, 40.0)),
        ]
    );
}

// @req US-803, FR-1414
#[test]
fn a_new_show_has_the_standard_palette_as_master() {
    let path = temp_path("standard").with_extension("db");
    let mut store = ProjectStore::open(&path).unwrap();
    // The first show of a new installation is a new show too.
    let first = store.active().unwrap();
    check(&store.load(&first).unwrap());

    store.create("Concert").unwrap();
    check(&store.load("Concert").unwrap());
}

// @req US-803, FR-1414
#[test]
fn a_show_without_palettes_gets_none_when_it_is_opened() {
    let old = Project {
        name: "Old".into(),
        ..Project::default()
    };
    let read = projects::from_file(&projects::to_file(&old).unwrap()).unwrap();
    assert!(read.palettes.is_empty());
    assert_eq!(read.master_palette, None);
}
