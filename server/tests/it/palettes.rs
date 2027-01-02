// Colour palettes: save, maintain and apply them; scenes follow the colour
// names of their colours (US-621, US-622).

use crate::common;

use std::time::{Duration, Instant};

use common::fixture_type;
use dmx_studio::engine::{
    self, Attribute, Command, Engine, FixtureId, FixtureType, Palette, PaletteColour, Percent, Rgb,
    State,
};
use dmx_studio::layouts::{Control, ControlKind, Layout, Link, Page};
use dmx_studio::output::Output;
use dmx_studio::projects::{self, Project};

const NO_FADE: Duration = Duration::ZERO;

const BLUE: Rgb = Rgb {
    red: 0.0,
    green: 0.0,
    blue: 100.0,
};
const GOLD: Rgb = Rgb {
    red: 100.0,
    green: 84.0,
    blue: 0.0,
};
const DARK_GOLD: Rgb = Rgb {
    red: 60.0,
    green: 50.0,
    blue: 0.0,
};
const RED: Rgb = Rgb {
    red: 100.0,
    green: 0.0,
    blue: 0.0,
};

fn colour(name: &str, value: Rgb) -> PaletteColour {
    PaletteColour {
        name: name.into(),
        colour: value,
    }
}

/// An RGB wash with intensity and a dimmer.
fn types() -> [FixtureType; 2] {
    [
        fixture_type(
            "Wash",
            &[
                Attribute::Intensity,
                Attribute::Red,
                Attribute::Green,
                Attribute::Blue,
            ],
        ),
        fixture_type("Dimmer", &[Attribute::Intensity]),
    ]
}

/// Three RGB fixtures with intensity at addresses 1, 5 and 9 and a dimmer
/// at address 13; the palette "Brand" with "Blue" and "Gold".
fn rig() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let [wash, dimmer] = types();
    let mut ids: Vec<FixtureId> = (0..3u16)
        .map(|i| {
            engine
                .add_fixture(&format!("Wash {}", i + 1), &wash, "Standard", 1, 1 + i * 4)
                .unwrap()
        })
        .collect();
    ids.push(
        engine
            .add_fixture("Dimmer", &dimmer, "Standard", 1, 13)
            .unwrap(),
    );
    engine
        .save_palette("Brand", &[colour("Blue", BLUE), colour("Gold", GOLD)])
        .unwrap();
    (engine, ids)
}

fn palette<'a>(engine: &'a Engine, name: &str) -> Option<&'a Palette> {
    engine.palettes().iter().find(|p| p.name == name)
}

fn colour_names(engine: &Engine, name: &str) -> Vec<String> {
    palette(engine, name)
        .unwrap_or_else(|| panic!("palette {name} exists"))
        .colours
        .iter()
        .map(|c| c.name.clone())
        .collect()
}

/// The red, green and blue output of the wash at `address`.
fn shown(engine: &Engine, address: usize) -> [u8; 3] {
    let data = engine.frame_at(Instant::now()).universe(1);
    [data[address], data[address + 1], data[address + 2]]
}

fn dmx(value: Rgb) -> [u8; 3] {
    [
        Percent(value.red).to_dmx(),
        Percent(value.green).to_dmx(),
        Percent(value.blue).to_dmx(),
    ]
}

// @req US-622, FR-930, FR-946
#[test]
fn a_saved_palette_keeps_its_named_colours_in_their_order() {
    let (engine, _) = rig();

    assert_eq!(
        palette(&engine, "Brand").map(|p| p.colours.clone()),
        Some(vec![colour("Blue", BLUE), colour("Gold", GOLD)])
    );
}

// @req FR-930, FR-931
#[test]
fn every_device_sees_a_saved_palette_in_the_state() {
    let running = engine::spawn(Engine::new(), Output::new().unwrap());
    let state = running.handle().state();

    running.send(Command::NewPalette);
    running.send(Command::RenamePalette {
        from: "Palette 1".into(),
        to: "Brand".into(),
    });
    for (name, value) in [("Primary 1", BLUE), ("Primary 2", GOLD)] {
        running.send(Command::SetPaletteColour {
            palette: "Brand".into(),
            colour: name.into(),
            value,
        });
    }
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut seen = State::default();
    while Instant::now() < deadline {
        seen = state.borrow().as_ref().clone();
        if seen.palettes.first().is_some_and(|p| p.colours.len() == 2) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    running.stop();

    assert_eq!(
        seen.palettes,
        vec![Palette {
            name: "Brand".into(),
            colours: vec![colour("Primary 1", BLUE), colour("Primary 2", GOLD)],
        }]
    );
}

// @req FR-931
#[test]
fn palettes_are_kept_in_the_project_file_and_loaded_with_the_project() {
    let brand = Palette {
        name: "Brand".into(),
        colours: vec![colour("Blue", BLUE), colour("Gold", GOLD)],
    };
    let project = Project {
        name: "Gala".into(),
        palettes: vec![brand.clone()],
        ..Project::default()
    };

    let read = projects::from_file(&projects::to_file(&project).unwrap()).unwrap();
    assert_eq!(read.palettes, vec![brand.clone()]);

    let mut loaded = Engine::new();
    loaded.load_project(&read, Instant::now(), NO_FADE).unwrap();
    assert_eq!(loaded.palettes(), &[brand]);
}

// @req FR-931
#[test]
fn a_project_keeps_the_palettes_of_the_state() {
    let state = State {
        palettes: vec![Palette {
            name: "Brand".into(),
            colours: vec![colour("Gold", GOLD)],
        }],
        ..State::default()
    };

    let project = Project::from_state("Gala", &state);

    assert_eq!(project.palettes, state.palettes);
}

// @req US-621, FR-058, FR-936
#[test]
fn a_palette_colour_sets_the_selected_rgb_fixtures_and_leaves_fixtures_without_colour() {
    let (mut engine, ids) = rig();

    engine
        .apply_palette_colour(&[ids[0], ids[3]], "Brand", "Gold")
        .unwrap();

    assert_eq!(shown(&engine, 1), dmx(GOLD));
    assert_eq!(shown(&engine, 5), [0, 0, 0], "not selected");
    assert_eq!(engine.level(ids[3], Attribute::Intensity), None);
}

// @req US-621, FR-951
#[test]
fn a_palette_button_colours_every_fixture_of_the_linked_group() {
    let (mut engine, ids) = rig();
    engine.save_group("Front", &[ids[1], ids[0]]).unwrap();

    engine
        .apply_palette_colour_to_group("Front", "Brand", "Blue")
        .unwrap();

    assert_eq!(shown(&engine, 1), dmx(BLUE));
    assert_eq!(shown(&engine, 5), dmx(BLUE));
    assert_eq!(shown(&engine, 9), [0, 0, 0], "not in the group");
}

// @req FR-951, FR-055
#[test]
fn a_palette_button_reaches_a_fixture_added_to_the_group_later() {
    let (mut engine, ids) = rig();
    engine.save_group("Front", &[ids[0]]).unwrap();
    engine
        .set_group_fixtures("Front", &[ids[0], ids[2]])
        .unwrap();

    engine
        .apply_palette_colour_to_group("Front", "Brand", "Gold")
        .unwrap();

    assert_eq!(shown(&engine, 9), dmx(GOLD));
}

// @req FR-940
#[test]
fn a_renamed_palette_appears_under_the_new_name() {
    let (mut engine, _) = rig();

    engine.rename_palette("Brand", "Sponsor").unwrap();

    assert_eq!(colour_names(&engine, "Sponsor"), ["Blue", "Gold"]);
    assert!(palette(&engine, "Brand").is_none());
}

// @req FR-940
#[test]
fn renaming_a_palette_renames_it_in_every_control_linked_to_it() {
    let (mut engine, _) = rig();
    engine
        .set_layout(Layout {
            name: "Tablet".into(),
            columns: 8,
            rows: 6,
            pages: vec![Page {
                columns: None,
                rows: None,
                name: "Show".into(),
                left_out: Vec::new(),
                controls: vec![Control {
                    link: Some(Link::Palette {
                        palette: "Brand".into(),
                        group: Some("Front".into()),
                    }),
                    ..Control::new("Brand colours", ControlKind::ColourRow, 1, 1, 2, 1)
                }],
            }],
        })
        .unwrap();

    engine.rename_palette("Brand", "Sponsor").unwrap();

    assert_eq!(
        engine.layouts()[0].pages[0].controls[0].targets,
        vec![Link::Palette {
            palette: "Sponsor".into(),
            group: Some("Front".into()),
        }]
    );
}

// @req US-622, FR-226
#[test]
fn saving_a_palette_with_the_name_of_another_palette_adds_nothing_and_states_why() {
    let (mut engine, _) = rig();
    assert_eq!(colour_names(&engine, "Brand"), ["Blue", "Gold"]);

    let refused = engine.save_palette("Brand", &[colour("Red", RED)]);

    let error = refused.expect_err("a palette name is unique");
    assert!(error.0.contains("Brand"), "states the reason: {error}");
    assert_eq!(engine.palettes().len(), 1);
    assert_eq!(colour_names(&engine, "Brand"), ["Blue", "Gold"]);
}

// @req US-026, FR-226
#[test]
fn saving_a_palette_with_an_empty_name_adds_nothing_and_states_why() {
    let (mut engine, _) = rig();
    assert_eq!(engine.palettes().len(), 1, "palette Brand was saved");

    for empty in ["", "  "] {
        let refused = engine.save_palette(empty, &[colour("Red", RED)]);

        let error = refused.expect_err("a palette needs a name");
        assert!(!error.0.trim().is_empty(), "states the reason");
        assert_eq!(engine.palettes().len(), 1);
    }
}

// @req FR-226
#[test]
fn renaming_a_palette_to_an_empty_or_existing_name_keeps_the_old_name() {
    let (mut engine, _) = rig();
    engine
        .save_palette("Sponsor", &[colour("Red", RED)])
        .unwrap();

    for name in ["Sponsor", ""] {
        let refused = engine.rename_palette("Brand", name);

        let error = refused.expect_err("a palette name is unique and not empty");
        assert!(!error.0.trim().is_empty(), "states the reason");
        assert_eq!(colour_names(&engine, "Brand"), ["Blue", "Gold"]);
        assert_eq!(colour_names(&engine, "Sponsor"), ["Red"]);
    }
}

// @req FR-930
#[test]
fn an_added_colour_comes_after_the_others() {
    let (mut engine, _) = rig();

    engine
        .add_palette_colour("Brand", colour("Red", RED))
        .unwrap();

    assert_eq!(colour_names(&engine, "Brand"), ["Blue", "Gold", "Red"]);
}

// @req FR-941
#[test]
fn a_renamed_colour_keeps_its_value_and_place() {
    let (mut engine, _) = rig();

    engine
        .rename_palette_colour("Brand", "Gold", "Amber")
        .unwrap();

    assert_eq!(
        palette(&engine, "Brand").map(|p| p.colours.clone()),
        Some(vec![colour("Blue", BLUE), colour("Amber", GOLD)])
    );
}

// @req US-622, FR-943
#[test]
fn a_colour_moved_to_the_front_comes_first() {
    let (mut engine, _) = rig();

    engine.move_palette_colour("Brand", "Gold", 0).unwrap();

    assert_eq!(colour_names(&engine, "Brand"), ["Gold", "Blue"]);
}

// @req FR-945
#[test]
fn a_removed_colour_is_gone_from_the_palette() {
    let (mut engine, _) = rig();
    assert!(palette(&engine, "Brand").is_some(), "palette was saved");

    engine.remove_palette_colour("Brand", "Blue").unwrap();

    assert_eq!(colour_names(&engine, "Brand"), ["Gold"]);
}

// @req US-620, FR-932, FR-933
#[test]
fn a_recalled_scene_shows_the_changed_palette_colour() {
    let (mut engine, ids) = rig();
    engine
        .apply_palette_colour(&ids[..2], "Brand", "Gold")
        .unwrap();
    engine.save_scene("Gala", &ids[..2], NO_FADE).unwrap();
    engine
        .apply_palette_colour(&ids[..2], "Brand", "Blue")
        .unwrap();

    engine
        .set_palette_colour("Brand", "Gold", DARK_GOLD)
        .unwrap();
    engine.recall_scene("Gala", Instant::now()).unwrap();

    assert_eq!(shown(&engine, 1), dmx(DARK_GOLD));
    assert_eq!(shown(&engine, 5), dmx(DARK_GOLD));
}

// @req US-621, FR-936
#[test]
fn a_fixture_changed_away_from_the_palette_colour_keeps_its_own_value_in_the_scene() {
    let (mut engine, ids) = rig();
    engine
        .apply_palette_colour(&ids[..2], "Brand", "Gold")
        .unwrap();
    engine.set(&[ids[1]], Attribute::Green, Percent(10.0));
    engine.save_scene("Gala", &ids[..2], NO_FADE).unwrap();

    engine
        .set_palette_colour("Brand", "Gold", DARK_GOLD)
        .unwrap();
    engine.recall_scene("Gala", Instant::now()).unwrap();

    assert_eq!(shown(&engine, 1), dmx(DARK_GOLD), "still shows Gold");
    assert_eq!(
        shown(&engine, 5),
        dmx(Rgb {
            green: 10.0,
            ..GOLD
        }),
        "no longer shows Gold"
    );
}

// @req FR-942, FR-933
#[test]
fn an_active_scene_follows_a_changed_palette_colour_without_a_recall() {
    let (mut engine, ids) = rig();
    engine
        .apply_palette_colour(&ids[..1], "Brand", "Gold")
        .unwrap();
    engine.save_scene("Gala", &ids[..1], NO_FADE).unwrap();
    engine.recall_scene("Gala", Instant::now()).unwrap();

    engine
        .set_palette_colour("Brand", "Gold", DARK_GOLD)
        .unwrap();

    assert_eq!(shown(&engine, 1), dmx(DARK_GOLD));
}

// @req FR-941
#[test]
fn a_scene_follows_a_palette_colour_after_it_was_renamed() {
    let (mut engine, ids) = rig();
    engine
        .apply_palette_colour(&ids[..1], "Brand", "Gold")
        .unwrap();
    engine.save_scene("Gala", &ids[..1], NO_FADE).unwrap();
    engine
        .rename_palette_colour("Brand", "Gold", "Amber")
        .unwrap();

    engine
        .set_palette_colour("Brand", "Amber", DARK_GOLD)
        .unwrap();
    engine.recall_scene("Gala", Instant::now()).unwrap();

    assert_eq!(shown(&engine, 1), dmx(DARK_GOLD));
}

// @req US-620, FR-945, FR-935
#[test]
fn a_scene_keeps_the_last_colour_of_a_deleted_palette_colour() {
    let (mut engine, ids) = rig();
    engine
        .apply_palette_colour(&ids[..1], "Brand", "Gold")
        .unwrap();
    engine.save_scene("Gala", &ids[..1], NO_FADE).unwrap();
    engine
        .set_palette_colour("Brand", "Gold", DARK_GOLD)
        .unwrap();

    engine.remove_palette_colour("Brand", "Gold").unwrap();
    engine
        .apply_palette_colour(&ids[..1], "Brand", "Blue")
        .unwrap();
    engine.recall_scene("Gala", Instant::now()).unwrap();

    assert_eq!(shown(&engine, 1), dmx(DARK_GOLD));
}

// @req FR-932, FR-933
#[test]
fn a_scene_still_follows_its_palette_colour_after_the_project_was_saved_and_loaded() {
    let (mut engine, ids) = rig();
    engine
        .apply_palette_colour(&ids[..1], "Brand", "Gold")
        .unwrap();
    engine.save_scene("Gala", &ids[..1], NO_FADE).unwrap();
    let project = Project {
        name: "Gala".into(),
        fixture_types: types().to_vec(),
        fixtures: engine.fixtures().to_vec(),
        scenes: engine.scenes().to_vec(),
        palettes: engine.palettes().to_vec(),
        ..Project::default()
    };
    let mut loaded = Engine::new();
    let read = projects::from_file(&projects::to_file(&project).unwrap()).unwrap();
    loaded.load_project(&read, Instant::now(), NO_FADE).unwrap();

    loaded
        .set_palette_colour("Brand", "Gold", DARK_GOLD)
        .unwrap();
    loaded.recall_scene("Gala", Instant::now()).unwrap();

    assert_eq!(shown(&loaded, 1), dmx(DARK_GOLD));
}
