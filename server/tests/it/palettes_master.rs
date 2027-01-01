// The master palette: colour names shared by all palettes, switching the
// master with a cut or a fade, editing, and opening older shows (US-620,
// US-621, US-622).

use crate::common;

use std::time::{Duration, Instant};

use common::effects::*;
use common::fixture_type;
use common::output::{pars, secs};
use dmx_studio::effects::StepKind;
use dmx_studio::engine::{
    self, Attribute, Cell, Command, DEFAULT_COLOUR_NAMES, Engine, FixtureId, FixtureType,
    PaletteChange, PaletteColour, Percent, Rgb, State, Step,
};
use dmx_studio::layouts::{Behaviour, Control, ControlKind, Layout, Link, Page};
use dmx_studio::output::Output;
use dmx_studio::projects::{self, Project};
use serde_json::{Value, json};

const NO_FADE: Duration = Duration::ZERO;

const fn rgb(red: f32, green: f32, blue: f32) -> Rgb {
    Rgb { red, green, blue }
}

const WARM_1: Rgb = rgb(100.0, 0.0, 0.0);
const WARM_A: Rgb = rgb(100.0, 80.0, 0.0);
const WARM_B: Rgb = rgb(40.0, 0.0, 0.0);
const COLD_1: Rgb = rgb(0.0, 0.0, 100.0);
const COLD_A: Rgb = rgb(0.0, 100.0, 100.0);

const CUT: Option<PaletteChange> = Some(PaletteChange {
    fade: false,
    fade_ms: 2000,
});

fn fade(ms: u32) -> Option<PaletteChange> {
    Some(PaletteChange {
        fade: true,
        fade_ms: ms,
    })
}

fn colour(name: &str, value: Rgb) -> PaletteColour {
    PaletteColour {
        name: name.into(),
        colour: value,
    }
}

fn wash() -> FixtureType {
    fixture_type(
        "Wash",
        &[
            Attribute::Intensity,
            Attribute::Red,
            Attribute::Green,
            Attribute::Blue,
        ],
    )
}

/// Three washes at addresses 1, 5 and 9, all in the group "Front"; the
/// master palette "Warm" and the palette "Cold", which lacks "Background".
fn rig() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let ids: Vec<FixtureId> = (0..3u16)
        .map(|i| {
            engine
                .add_fixture(&format!("Wash {i}"), &wash(), "Standard", 1, 1 + i * 4)
                .unwrap()
        })
        .collect();
    engine.save_group("Front", &ids).unwrap();
    engine
        .save_palette(
            "Warm",
            &[
                colour("Primary 1", WARM_1),
                colour("Accent", WARM_A),
                colour("Background", WARM_B),
            ],
        )
        .unwrap();
    engine
        .save_palette(
            "Cold",
            &[colour("Primary 1", COLD_1), colour("Accent", COLD_A)],
        )
        .unwrap();
    (engine, ids)
}

/// The red, green and blue output of the wash at `address` at `now`.
fn shown_at(engine: &Engine, address: usize, now: Instant) -> [u8; 3] {
    let data = engine.frame_at(now).universe(1);
    [data[address], data[address + 1], data[address + 2]]
}

fn shown(engine: &Engine, address: usize) -> [u8; 3] {
    shown_at(engine, address, Instant::now())
}

fn dmx(value: Rgb) -> [u8; 3] {
    [value.red, value.green, value.blue].map(|v| Percent(v).to_dmx())
}

fn layout(control: Control) -> Layout {
    Layout {
        name: "Tablet".into(),
        columns: 8,
        rows: 6,
        pages: vec![Page {
            columns: None,
            rows: None,
            name: "Show".into(),
            left_out: Vec::new(),
            controls: vec![control],
        }],
    }
}

fn palette_button(palette: &str) -> Control {
    Control {
        behaviour: Some(Behaviour::Palette),
        targets: vec![Link::MasterPalette {
            palette: palette.into(),
            change: PaletteChange {
                fade: false,
                fade_ms: 2000,
            },
        }],
        ..Control::new("Cold look", ControlKind::Button, 1, 1, 1, 1)
    }
}

fn saved(engine: &Engine) -> Project {
    Project {
        name: "Gala".into(),
        fixture_types: vec![wash()],
        fixtures: engine.fixtures().to_vec(),
        scenes: engine.scenes().to_vec(),
        groups: engine.groups().to_vec(),
        palettes: engine.palettes().to_vec(),
        colour_names: engine.colour_names().to_vec(),
        master_palette: engine.master_palette().map(str::to_string),
        palette_change: engine.palette_change(),
        kept_colours: engine.shown_colours(),
        layouts: engine.layouts().to_vec(),
        ..Project::default()
    }
}

fn loaded(project: &Project) -> Engine {
    let read = projects::from_file(&projects::to_file(project).unwrap()).unwrap();
    let mut engine = Engine::new();
    engine.load_project(&read, Instant::now(), NO_FADE).unwrap();
    engine
}

// --- Names and master palette ---

// @req US-620, FR-930
#[test]
fn a_new_show_starts_with_six_colour_names() {
    assert_eq!(Engine::new().colour_names(), DEFAULT_COLOUR_NAMES);
}

// @req FR-930
#[test]
fn every_palette_has_the_names_in_the_same_order() {
    let mut engine = Engine::new();
    engine
        .save_palette(
            "A",
            &[colour("Accent", WARM_A), colour("Primary 1", WARM_1)],
        )
        .unwrap();

    let names: Vec<&str> = engine.palettes()[0]
        .colours
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(names, ["Primary 1", "Accent"]);
}

// @req FR-931
#[test]
fn the_first_palette_is_the_master_and_the_next_takes_over_when_it_is_deleted() {
    let (mut engine, _) = rig();
    assert_eq!(engine.master_palette(), Some("Warm"));

    engine.delete_palette("Warm", true, Instant::now()).unwrap();
    assert_eq!(engine.master_palette(), Some("Cold"));

    engine.delete_palette("Cold", true, Instant::now()).unwrap();
    assert_eq!(engine.master_palette(), None);
}

// @req FR-931, FR-934
#[test]
fn master_and_cut_or_fade_are_kept_in_the_project_file() {
    let (mut engine, _) = rig();
    engine.switch_master("Cold", CUT, Instant::now()).unwrap();
    engine
        .set_palette_change(PaletteChange {
            fade: false,
            fade_ms: 700,
        })
        .unwrap();

    let again = loaded(&saved(&engine));

    assert_eq!(again.master_palette(), Some("Cold"));
    assert_eq!(again.palette_change(), engine.palette_change());
    assert_eq!(again.colour_names(), engine.colour_names());
}

// @req FR-934
#[test]
fn a_show_fades_2_seconds_and_refuses_a_time_outside_0_1_to_30_seconds() {
    let mut engine = Engine::new();
    assert_eq!(
        engine.palette_change(),
        PaletteChange {
            fade: true,
            fade_ms: 2000
        }
    );

    for ms in [99, 30_001] {
        assert!(engine.set_palette_change(fade(ms).unwrap()).is_err());
    }
    engine.set_palette_change(fade(100).unwrap()).unwrap();
}

// --- Switching ---

// @req US-620, US-621, FR-932, FR-933, FR-934
#[test]
fn a_cut_changes_active_scenes_and_applied_fixtures_at_once() {
    let (mut engine, ids) = rig();
    engine.apply_colour_name(&ids[..1], "Primary 1").unwrap();
    engine.save_scene("Look", &ids[..1], NO_FADE).unwrap();
    engine.recall_scene("Look", Instant::now()).unwrap();
    engine.apply_colour_name(&ids[1..2], "Accent").unwrap();

    engine.switch_master("Cold", CUT, Instant::now()).unwrap();

    assert_eq!(shown(&engine, 1), dmx(COLD_1));
    assert_eq!(shown(&engine, 5), dmx(COLD_A));
    assert_eq!(engine.scenes()[0].colours[0].colour, "Primary 1");
}

// @req US-620, FR-933
#[test]
fn a_switch_keeps_the_newer_source_winning() {
    let (mut engine, ids) = rig();
    engine.apply_colour_name(&ids[..1], "Primary 1").unwrap();
    engine.save_scene("Look", &ids[..1], NO_FADE).unwrap();
    engine.recall_scene("Look", Instant::now()).unwrap();
    engine.set(&ids[..1], Attribute::Green, Percent(100.0));

    engine.switch_master("Cold", CUT, Instant::now()).unwrap();

    // Green set by hand ends the colour name of the fixture (FR-936).
    assert_eq!(shown(&engine, 1), dmx(rgb(100.0, 100.0, 0.0)));
}

// @req US-620, FR-934
#[test]
fn a_fade_blends_from_the_old_to_the_new_colour() {
    let (mut engine, ids) = rig();
    engine.apply_colour_name(&ids[..1], "Primary 1").unwrap();
    let start = Instant::now();

    engine.switch_master("Cold", None, start).unwrap();

    assert_eq!(shown_at(&engine, 1, start), dmx(WARM_1));
    assert_eq!(
        shown_at(&engine, 1, start + secs(1.0)),
        dmx(rgb(50.0, 0.0, 50.0))
    );
    assert_eq!(shown_at(&engine, 1, start + secs(2.0)), dmx(COLD_1));
}

// @req FR-934
#[test]
fn a_fade_also_blends_a_recalled_scene() {
    let (mut engine, ids) = rig();
    engine.apply_colour_name(&ids[..1], "Primary 1").unwrap();
    engine.save_scene("Look", &ids[..1], NO_FADE).unwrap();
    engine.set(&ids[..1], Attribute::Red, Percent(0.0));
    let start = Instant::now();
    engine.recall_scene("Look", start).unwrap();

    engine.switch_master("Cold", fade(1000), start).unwrap();

    assert_eq!(
        shown_at(&engine, 1, start + secs(0.5)),
        dmx(rgb(50.0, 0.0, 50.0))
    );
    assert_eq!(shown_at(&engine, 1, start + secs(1.0)), dmx(COLD_1));
}

// @req US-620, FR-933
#[test]
fn a_running_effect_takes_the_new_colour_without_restarting() {
    let (mut engine, ids) = pars(1);
    engine.save_group("Par", &ids).unwrap();
    engine
        .save_palette("Warm", &[colour("Accent", WARM_1)])
        .unwrap();
    engine
        .save_palette("Cold", &[colour("Accent", COLD_1)])
        .unwrap();
    let mut list = step(
        1,
        StepKind::ColourList,
        &[],
        &[add("R"), add("G"), add("B")],
    );
    list.colours = vec![Step::Name("Accent".into())];
    engine
        .set_effect_definition(definition("Glow", Vec::new(), vec![list], &["R", "G", "B"]))
        .unwrap();
    let mut instance = on_group("Glow", "Glow", "Par", Attribute::Red);
    instance.channels = drives(&[
        ("R", Attribute::Red),
        ("G", Attribute::Green),
        ("B", Attribute::Blue),
    ]);
    engine.set_effect_instance(instance).unwrap();
    let start = Instant::now();
    engine.start_effect("Glow", start).unwrap();
    engine.tick(start);
    let channels = |engine: &Engine, at| {
        let data = engine.frame_at(at).universe(1);
        [data[1], data[2], data[3]]
    };
    assert_eq!(channels(&engine, start), dmx(WARM_1));

    engine.switch_master("Cold", CUT, start).unwrap();
    let next = start + Duration::from_millis(25);
    engine.tick(next);

    assert_eq!(channels(&engine, next), dmx(COLD_1));

    engine.switch_master("Warm", fade(1000), next).unwrap();
    let half = next + secs(0.5);
    engine.tick(half);
    assert_eq!(channels(&engine, half), dmx(rgb(50.0, 0.0, 50.0)));
}

// @req US-620, FR-935
#[test]
fn a_name_the_new_master_lacks_keeps_its_colour_also_after_loading() {
    let (mut engine, ids) = rig();
    engine.apply_colour_name(&ids[..1], "Background").unwrap();
    engine.save_scene("Look", &ids[..1], NO_FADE).unwrap();

    engine.switch_master("Cold", CUT, Instant::now()).unwrap();

    assert_eq!(shown(&engine, 1), dmx(WARM_B));
    let mut again = loaded(&saved(&engine));
    again.apply_colour_name(&ids[1..2], "Background").unwrap();
    again.recall_scene("Look", Instant::now()).unwrap();
    assert_eq!(shown(&again, 1), dmx(WARM_B));
    assert_eq!(shown(&again, 5), dmx(WARM_B));
}

// --- Applying ---

// @req US-621, FR-936, FR-951
#[test]
fn a_name_applied_to_a_group_follows_the_next_switch() {
    let (mut engine, _) = rig();

    engine
        .apply_colour_name_to_group("Front", "Accent")
        .unwrap();
    engine.switch_master("Cold", CUT, Instant::now()).unwrap();

    for address in [1, 5, 9] {
        assert_eq!(shown(&engine, address), dmx(COLD_A));
    }
}

// @req FR-936
#[test]
fn a_name_without_any_colour_is_refused() {
    let (mut engine, ids) = rig();

    for name in ["Highlight", "Nothing"] {
        let error = engine.apply_colour_name(&ids, name).unwrap_err();
        assert!(error.0.contains(name), "{error}");
    }
}

// --- Editing ---

// @req US-622, FR-940, FR-941
#[test]
fn renaming_a_name_renames_every_use_without_changing_output() {
    let (mut engine, ids) = rig();
    engine.apply_colour_name(&ids[..1], "Primary 1").unwrap();
    engine.save_scene("Look", &ids[..1], NO_FADE).unwrap();
    let mut list = step(
        1,
        StepKind::ColourList,
        &[],
        &[add("R"), add("G"), add("B")],
    );
    list.colours = vec![Step::Name("Primary 1".into())];
    engine
        .set_effect_definition(definition("Glow", Vec::new(), vec![list], &["R", "G", "B"]))
        .unwrap();
    let before = shown(&engine, 1);

    engine.rename_colour_name("Primary 1", "Stage key").unwrap();

    assert_eq!(shown(&engine, 1), before);
    assert_eq!(engine.colour_names()[0], "Stage key");
    assert!(
        engine
            .palettes()
            .iter()
            .all(|p| p.colours[0].name == "Stage key")
    );
    assert_eq!(engine.scenes()[0].colours[0].colour, "Stage key");
    assert_eq!(
        engine.effects().definitions[0].steps[0].colours,
        [Step::Name("Stage key".into())]
    );
    engine.switch_master("Cold", CUT, Instant::now()).unwrap();
    assert_eq!(shown(&engine, 1), dmx(COLD_1));
}

// @req US-622, FR-940
#[test]
fn an_empty_or_used_colour_name_is_refused() {
    let (mut engine, _) = rig();

    for to in ["", " ", "Accent"] {
        let error = engine.rename_colour_name("Primary 1", to).unwrap_err();
        assert!(!error.0.is_empty());
        assert_eq!(engine.colour_names()[0], "Primary 1");
    }
}

// @req US-622, FR-943
#[test]
fn a_moved_name_moves_in_every_palette() {
    let (mut engine, _) = rig();

    engine.move_colour_name("Accent", 0).unwrap();

    assert_eq!(engine.colour_names()[0], "Accent");
    assert!(
        engine
            .palettes()
            .iter()
            .all(|p| p.colours[0].name == "Accent")
    );
}

// @req US-622, FR-944
#[test]
fn a_new_colour_gets_a_free_name_in_every_palette_and_a_colour_in_one() {
    let (mut engine, _) = rig();
    let before = engine.colour_names().len();

    let name = engine.add_colour_name("Cold").unwrap();

    assert_eq!(engine.colour_names().len(), before + 1);
    assert_eq!(engine.colour_names().last(), Some(&name));
    let has = |palette: usize| {
        engine.palettes()[palette]
            .colours
            .iter()
            .any(|c| c.name == name)
    };
    assert!(!has(0), "missing in Warm");
    assert!(has(1), "given to Cold");
}

// @req US-622, FR-945, FR-942
#[test]
fn a_deleted_colour_is_missing_in_its_palette_only_and_can_be_given_again() {
    let (mut engine, ids) = rig();
    engine.apply_colour_name(&ids[..1], "Accent").unwrap();

    engine.remove_palette_colour("Warm", "Accent").unwrap();

    assert_eq!(shown(&engine, 1), dmx(WARM_A), "keeps what it showed");
    assert!(engine.colour_names().iter().any(|n| n == "Accent"));
    engine.set_palette_colour("Warm", "Accent", COLD_A).unwrap();
    assert_eq!(shown(&engine, 1), dmx(COLD_A));
}

// @req US-622, FR-946, FR-947
#[test]
fn new_and_duplicated_palettes_copy_colours_under_free_names() {
    let (mut engine, _) = rig();

    let new = engine.new_palette();
    let copy = engine.duplicate_palette("Cold").unwrap();
    let again = engine.duplicate_palette("Cold").unwrap();

    assert_eq!(new, "Palette 3");
    assert_eq!(copy, "Cold copy");
    assert_ne!(again, copy);
    let colours = |name: &str| {
        engine
            .palettes()
            .iter()
            .find(|p| p.name == name)
            .unwrap()
            .colours
            .clone()
    };
    assert_eq!(colours(&new), colours("Warm"), "those of the master");
    assert_eq!(colours(&copy), colours("Cold"));
    assert_eq!(engine.master_palette(), Some("Warm"));
}

// @req US-622, FR-948
#[test]
fn a_palette_in_use_is_deleted_only_after_confirming() {
    let (mut engine, ids) = rig();
    engine.set_layout(layout(palette_button("Cold"))).unwrap();
    engine.save_scene("Look", &ids[..1], NO_FADE).unwrap();
    engine
        .set_clip(
            "Look",
            "Front",
            Some(Cell::Palette {
                palette: "Cold".into(),
                change: PaletteChange::default(),
            }),
        )
        .unwrap();

    let error = engine
        .delete_palette("Cold", false, Instant::now())
        .unwrap_err();
    assert!(error.0.contains("Cold look"), "{error}");
    assert!(error.0.contains("Look"), "{error}");
    let master = engine
        .delete_palette("Warm", false, Instant::now())
        .unwrap_err();
    assert!(master.0.contains("master"), "{master}");
    assert_eq!(engine.palettes().len(), 2);

    engine.delete_palette("Cold", true, Instant::now()).unwrap();

    assert!(engine.layouts()[0].pages[0].controls[0].targets.is_empty());
    assert!(engine.scenes()[0].clips.is_empty());
}

// @req US-622, FR-953
#[test]
fn a_name_removed_everywhere_leaves_its_last_colour_in_its_users() {
    let (mut engine, ids) = rig();
    engine.apply_colour_name(&ids[..1], "Primary 1").unwrap();
    engine.save_scene("Look", &ids[..1], NO_FADE).unwrap();
    let mut list = step(
        1,
        StepKind::ColourList,
        &[],
        &[add("R"), add("G"), add("B")],
    );
    list.colours = vec![Step::Name("Primary 1".into())];
    engine
        .set_effect_definition(definition("Glow", Vec::new(), vec![list], &["R", "G", "B"]))
        .unwrap();

    let error = engine.remove_colour_name("Primary 1", false).unwrap_err();
    assert!(error.0.contains("Look"), "{error}");
    assert!(error.0.contains("Glow"), "{error}");

    engine.remove_colour_name("Primary 1", true).unwrap();
    engine.switch_master("Cold", CUT, Instant::now()).unwrap();

    assert!(!engine.colour_names().iter().any(|n| n == "Primary 1"));
    assert_eq!(shown(&engine, 1), dmx(WARM_1));
    assert!(engine.scenes()[0].colours.is_empty());
    assert_eq!(
        engine.effects().definitions[0].steps[0].colours,
        [Step::Colour(WARM_1)]
    );
}

// @req FR-953
#[test]
fn a_name_nothing_uses_is_removed_at_once() {
    let (mut engine, _) = rig();

    engine.remove_colour_name("Highlight", false).unwrap();

    assert!(!engine.colour_names().iter().any(|n| n == "Highlight"));
}

// --- Buttons and Session cells ---

// @req US-620, FR-950
#[test]
fn a_launched_session_cell_switches_the_master_with_its_cut_or_fade() {
    let (mut engine, ids) = rig();
    engine.apply_colour_name(&ids, "Primary 1").unwrap();
    engine.add_column("Look").unwrap();
    engine.save_scene("Night", &ids[..1], NO_FADE).unwrap();
    engine
        .set_clip(
            "Night",
            "Look",
            Some(Cell::Palette {
                palette: "Cold".into(),
                change: PaletteChange {
                    fade: false,
                    fade_ms: 2000,
                },
            }),
        )
        .unwrap();
    engine.set_quantise(dmx_studio::engine::Quantise::None);

    engine.launch_row("Night", Instant::now()).unwrap();

    assert_eq!(engine.master_palette(), Some("Cold"));
    assert_eq!(shown(&engine, 1), dmx(COLD_1));
}

// @req FR-950
#[test]
fn a_cell_of_a_missing_palette_is_refused_and_buttons_follow_a_rename() {
    let (mut engine, ids) = rig();
    engine.add_column("Look").unwrap();
    engine.save_scene("Night", &ids[..1], NO_FADE).unwrap();
    let cell = |name: &str| {
        Some(Cell::Palette {
            palette: name.into(),
            change: PaletteChange::default(),
        })
    };
    assert!(engine.set_clip("Night", "Look", cell("Nope")).is_err());
    engine.set_clip("Night", "Look", cell("Cold")).unwrap();
    engine.set_layout(layout(palette_button("Cold"))).unwrap();

    engine.rename_palette("Cold", "Ice").unwrap();

    assert_eq!(scene(&engine, "Night").clips["Look"], cell("Ice").unwrap());
    let again = loaded(&saved(&engine));
    assert_eq!(
        again.layouts()[0].pages[0].controls[0].targets,
        palette_button("Ice").targets
    );
    assert_eq!(scene(&again, "Night").clips["Look"], cell("Ice").unwrap());
}

// --- The state and the commands of devices ---

// @req FR-930, FR-931, FR-935, FR-946
#[test]
fn devices_see_names_master_and_missing_names() {
    let (engine, _) = rig();
    let running = engine::spawn(engine, Output::new().unwrap());
    let state = running.handle().state();
    running.send(Command::SwitchMasterPalette {
        palette: "Cold".into(),
        change: CUT,
    });
    running.send(Command::NewPalette);
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut seen = State::default();
    while Instant::now() < deadline && seen.palettes.len() < 3 {
        seen = state.borrow().as_ref().clone();
        std::thread::sleep(Duration::from_millis(10));
    }
    running.stop();

    assert_eq!(seen.master_palette.as_deref(), Some("Cold"));
    assert!(seen.colour_names.contains(&"Background".to_string()));
    assert_eq!(seen.palette_change, PaletteChange::default());
    assert!(seen.missing_colours["Cold"].contains(&"Background".to_string()));
    let background = seen
        .shown_colours
        .iter()
        .find(|c| c.name == "Background")
        .expect("kept");
    assert_eq!(background.colour, WARM_B);
}

fn scene<'a>(engine: &'a Engine, name: &str) -> &'a dmx_studio::engine::Scene {
    engine.scenes().iter().find(|s| s.name == name).unwrap()
}

// --- Older shows ---

/// The project file of a show of before the master palette: the scene "Look"
/// stores `levels` for the fixtures and refers to "palette + colour".
fn old_file(engine: &mut Engine, ids: &[FixtureId], refs: &[(usize, &str, &str, Rgb)]) -> Vec<u8> {
    for &(at, _, _, value) in refs {
        for (attribute, level) in [
            (Attribute::Red, value.red),
            (Attribute::Green, value.green),
            (Attribute::Blue, value.blue),
        ] {
            engine.set(&[ids[at]], attribute, Percent(level));
        }
    }
    engine.save_scene("Look", ids, NO_FADE).unwrap();
    let mut file: Value =
        serde_json::from_slice(&projects::to_file(&saved(engine)).unwrap()).unwrap();
    for key in ["colour_names", "master_palette", "kept_colours"] {
        file.as_object_mut().unwrap().remove(key);
    }
    file["scenes"][0]["colours"] = refs
        .iter()
        .map(|&(at, palette, name, _)| {
            json!({"fixture": ids[at].0, "palette": palette, "colour": name})
        })
        .collect();
    serde_json::to_vec(&file).unwrap()
}

// @req US-620, FR-952
#[test]
fn a_show_with_one_palette_keeps_its_references_and_its_output() {
    let (mut engine, ids) = rig();
    engine.delete_palette("Cold", true, Instant::now()).unwrap();
    let file = old_file(&mut engine, &ids, &[(0, "Warm", "Accent", WARM_A)]);

    let project = projects::from_file(&file).unwrap();

    assert_eq!(project.master_palette.as_deref(), Some("Warm"));
    assert!(
        project.load_messages.is_empty(),
        "{:?}",
        project.load_messages
    );
    let mut again = Engine::new();
    again
        .load_project(&project, Instant::now(), NO_FADE)
        .unwrap();
    again.recall_scene("Look", Instant::now()).unwrap();
    assert_eq!(shown(&again, 1), dmx(WARM_A));
    assert_eq!(scene(&again, "Look").colours[0].colour, "Accent");
}

// @req US-620, FR-952
#[test]
fn a_show_with_two_palettes_turns_differing_references_into_values() {
    let (mut engine, ids) = rig();
    let file = old_file(
        &mut engine,
        &ids,
        &[
            (0, "Cold", "Accent", COLD_A),
            (1, "Cold", "Primary 1", COLD_1),
            (2, "Warm", "Accent", WARM_A),
        ],
    );

    let project = projects::from_file(&file).unwrap();

    assert_eq!(project.master_palette.as_deref(), Some("Cold"), "most used");
    assert!(project.colour_names.contains(&"Background".to_string()));
    assert_eq!(
        project.load_messages.len(),
        1,
        "{:?}",
        project.load_messages
    );
    assert!(project.load_messages[0].contains("Warm / Accent"));
    let mut again = Engine::new();
    again
        .load_project(&project, Instant::now(), NO_FADE)
        .unwrap();
    again.recall_scene("Look", Instant::now()).unwrap();
    assert_eq!(shown(&again, 1), dmx(COLD_A));
    assert_eq!(shown(&again, 5), dmx(COLD_1));
    assert_eq!(shown(&again, 9), dmx(WARM_A), "as before");
    assert_eq!(scene(&again, "Look").colours.len(), 2);
}

// @req FR-952
#[test]
fn colour_steps_of_an_older_show_become_names_or_values() {
    let (mut engine, _) = rig();
    let mut list = step(
        1,
        StepKind::ColourList,
        &[],
        &[add("R"), add("G"), add("B")],
    );
    list.colours = vec![Step::Name("Accent".into())];
    engine
        .set_effect_definition(definition("Glow", Vec::new(), vec![list], &["R", "G", "B"]))
        .unwrap();
    let mut project = saved(&engine);
    project.effects = engine.effects().clone();
    let mut file: Value = serde_json::from_slice(&projects::to_file(&project).unwrap()).unwrap();
    for key in ["colour_names", "master_palette", "kept_colours"] {
        file.as_object_mut().unwrap().remove(key);
    }
    file["effects"]["definitions"][0]["steps"][0]["colours"] = json!([
        {"Palette": {"palette": "Warm", "colour": "Accent"}},
        {"Palette": {"palette": "Warm", "colour": "Primary 1"}},
        {"Palette": {"palette": "Cold", "colour": "Primary 1"}},
    ]);

    let read = projects::from_file(&serde_json::to_vec(&file).unwrap()).unwrap();

    assert_eq!(
        read.effects.definitions[0].steps[0].colours,
        [
            Step::Name("Accent".into()),
            Step::Name("Primary 1".into()),
            Step::Colour(COLD_1),
        ]
    );
    assert_eq!(read.load_messages.len(), 1);
    assert!(read.load_messages[0].contains("Glow"));
}
