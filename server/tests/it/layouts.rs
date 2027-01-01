// Control pages: layouts shared by every device (US-014).

use crate::common;

use std::time::{Duration, Instant};

use common::fixture_type;
use dmx_studio::engine::{self, Attribute, Command, Engine, Percent, State};
use dmx_studio::layouts::{
    COLUMNS, Control, ControlKind, Layout, Link, Page, ROWS, StoredPosition,
};
use dmx_studio::output::Output;
use dmx_studio::projects::{self, Project};

fn control(name: &str, kind: ControlKind, x: u8, y: u8, w: u8, h: u8) -> Control {
    Control::new(name, kind, x, y, w, h)
}

/// The layout "Phone" on the 8 × 6 grid with one page: a button at 1,1 on
/// "Warm wash" and a fader at 2,1 that is 1 × 4.
fn phone() -> Layout {
    let mut button = control("Warm wash", ControlKind::Button, 1, 1, 1, 1);
    button.targets = vec![Link::Scene {
        name: "Warm wash".into(),
    }];
    Layout {
        name: "Phone".into(),
        columns: COLUMNS,
        rows: ROWS,
        pages: vec![Page {
            columns: None,
            rows: None,
            name: "Show".into(),
            controls: vec![button, control("Front", ControlKind::Fader, 2, 1, 1, 4)],
            left_out: Vec::new(),
        }],
    }
}

fn with_controls(controls: Vec<Control>) -> Layout {
    let mut layout = phone();
    layout.pages[0].controls = controls;
    layout
}

fn wait_for(
    state: &tokio::sync::watch::Receiver<std::sync::Arc<State>>,
    done: impl Fn(&State) -> bool,
) -> State {
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        let s = state.borrow().clone();
        if done(&s) {
            return (*s).clone();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    (*state.borrow().clone()).clone()
}

// @req US-014, FR-039
#[test]
fn a_saved_layout_is_in_the_state_of_every_device() {
    let running = engine::spawn(Engine::new(), Output::new().unwrap());
    let state = running.handle().state();

    running.send(Command::SetLayout { layout: phone() });

    let s = wait_for(&state, |s| !s.layouts.is_empty());
    assert_eq!(s.layouts, vec![phone()]);
    running.stop();
}

// @req US-014, FR-039
#[test]
fn a_moved_and_resized_control_replaces_the_layout_of_the_same_name() {
    let mut engine = Engine::new();
    engine.set_layout(phone()).unwrap();

    let mut changed = phone();
    changed.pages[0].controls[1] = control("Front", ControlKind::Fader, 3, 2, 2, 5);
    changed.pages[0].controls[1].label = Some("Front wash".into());
    engine.set_layout(changed.clone()).unwrap();

    assert_eq!(engine.layouts(), &[changed]);
}

// @req US-014, US-156, FR-039, FR-1622
#[test]
fn a_control_beyond_the_columns_or_rows_of_the_page_is_refused() {
    let mut engine = Engine::new();
    engine.set_layout(phone()).unwrap();

    let wide = with_controls(vec![control("Wide", ControlKind::Fader, 8, 1, 2, 1)]);
    let tall = with_controls(vec![control("Tall", ControlKind::Fader, 1, ROWS, 1, 2)]);
    let zero = with_controls(vec![control("Zero", ControlKind::Button, 0, 1, 1, 1)]);

    for layout in [wide, tall, zero] {
        let error = engine.set_layout(layout).unwrap_err();
        assert!(!error.0.is_empty(), "the refusal names the reason");
    }
    assert_eq!(engine.layouts(), &[phone()], "the layout stays as it was");
}

// @req US-014, FR-039
#[test]
fn overlapping_controls_are_refused_and_named() {
    let mut engine = Engine::new();

    let error = engine
        .set_layout(with_controls(vec![
            control("Pad", ControlKind::PositionPad, 1, 1, 2, 2),
            control("Go", ControlKind::Button, 2, 2, 1, 1),
        ]))
        .unwrap_err();

    assert!(
        error.0.contains("Pad") && error.0.contains("Go"),
        "{}",
        error.0
    );
    assert!(engine.layouts().is_empty());
}

// @req US-014, US-156, FR-039, FR-1622
#[test]
fn a_layout_needs_a_name() {
    let mut engine = Engine::new();

    let unnamed = Layout {
        name: " ".into(),
        ..phone()
    };

    assert!(engine.set_layout(unnamed).is_err());
    assert!(engine.layouts().is_empty());
}

// @req US-156, FR-1622
#[test]
fn every_page_has_8_columns_and_6_rows() {
    assert_eq!((COLUMNS, ROWS), (8, 6));
    let mut engine = Engine::new();
    let full = with_controls(vec![control("All", ControlKind::Label, 1, 1, 8, 6)]);

    engine.set_layout(full.clone()).unwrap();

    assert_eq!(engine.layouts(), &[full]);
}

/// A layout of the column choice (ADR-0022) with 12 columns and 8 rows.
fn old_laptop(controls: Vec<Control>) -> Layout {
    Layout {
        name: "Laptop".into(),
        columns: 12,
        rows: 0,
        pages: vec![Page {
            columns: None,
            rows: None,
            name: "Show".into(),
            controls,
            left_out: Vec::new(),
        }],
    }
}

// @req US-156, FR-544
#[test]
fn a_page_of_the_column_choice_is_placed_on_the_grid_in_its_order() {
    let mut engine = Engine::new();
    let mut go = control("Go", ControlKind::Button, 1, 1, 1, 1);
    go.link = Some(Link::Scene {
        name: "Warm wash".into(),
    });
    let layout = old_laptop(vec![
        control("Far", ControlKind::Fader, 11, 1, 1, 4),
        go,
        control("Low", ControlKind::Button, 3, 8, 1, 1),
    ]);

    engine.set_layout(layout).unwrap();

    let converted = &engine.layouts()[0];
    assert_eq!((converted.columns, converted.rows), (COLUMNS, ROWS));
    let page = &converted.pages[0];
    let at = |name: &str| {
        let c = page.controls.iter().find(|c| c.name == name).unwrap();
        (c.x, c.y, c.w, c.h)
    };
    assert_eq!(
        at("Go"),
        (1, 1, 1, 1),
        "a control that fits keeps its place"
    );
    assert_eq!(at("Far"), (2, 1, 1, 4), "the first free place, row by row");
    assert_eq!(at("Low"), (3, 1, 1, 1));
    let go = page.controls.iter().find(|c| c.name == "Go").unwrap();
    assert_eq!(go.link, None);
    assert_eq!(
        go.targets,
        vec![Link::Scene {
            name: "Warm wash".into()
        }]
    );
    assert!(page.left_out.is_empty());
}

// @req US-156, FR-544
#[test]
fn controls_that_do_not_fit_the_grid_are_named() {
    let mut engine = Engine::new();
    let layout = old_laptop(vec![
        control("Wall", ControlKind::Label, 1, 1, 8, 6),
        control("Extra", ControlKind::Button, 9, 1, 1, 1),
        control("Wide", ControlKind::Fader, 1, 7, 12, 1),
    ]);

    engine.set_layout(layout).unwrap();

    let page = &engine.layouts()[0].pages[0];
    assert_eq!(page.controls.len(), 1);
    assert_eq!(page.left_out, vec!["Extra".to_string(), "Wide".to_string()]);
}

// @req US-156, FR-544
#[test]
fn layouts_of_a_loaded_project_are_converted() {
    let mut engine = Engine::new();
    let project = Project {
        name: "Old".into(),
        layouts: vec![old_laptop(vec![control(
            "Far",
            ControlKind::Button,
            12,
            8,
            1,
            1,
        )])],
        ..Project::default()
    };

    engine
        .load_project(&project, Instant::now(), Duration::ZERO)
        .unwrap();

    let page = &engine.layouts()[0].pages[0];
    assert_eq!((page.controls[0].x, page.controls[0].y), (1, 1));
}

// @req US-155, FR-381
#[test]
fn the_show_tempo_is_kept_from_40_to_240_beats_per_minute() {
    let mut engine = Engine::new();
    let now = Instant::now();
    assert_eq!(engine.show_tempo(), 120.0);
    assert_eq!(engine.beat_one(), None);

    engine.set_show_tempo(128.0, true, now);
    assert_eq!(engine.show_tempo(), 128.0);
    assert_eq!(engine.beat_one(), Some(now));

    engine.set_show_tempo(20.0, false, now + Duration::from_secs(1));
    assert_eq!(engine.show_tempo(), 40.0);
    engine.set_show_tempo(400.0, false, now);
    assert_eq!(engine.show_tempo(), 240.0);
    assert_eq!(
        engine.beat_one(),
        Some(now),
        "only a new count marks beat 1"
    );
}

// @req US-155, FR-381
#[test]
fn the_show_tempo_reaches_every_device_and_stays_with_the_project() {
    let running = engine::spawn(Engine::new(), Output::new().unwrap());
    let state = running.handle().state();

    running.send(Command::SetShowTempo {
        bpm: 96.0,
        beat_one: true,
    });

    let s = wait_for(&state, |s| s.show_tempo == 96.0);
    assert_eq!(s.show_tempo, 96.0);
    running.stop();

    let project = Project::from_state("Gala", &s);
    let imported = projects::from_file(&projects::to_file(&project).unwrap()).unwrap();
    assert_eq!(imported.show_tempo, 96.0);
    let mut engine = Engine::new();
    engine
        .load_project(&imported, Instant::now(), Duration::ZERO)
        .unwrap();
    assert_eq!(engine.show_tempo(), 96.0);
}

// @req US-160, FR-400
#[test]
fn the_scene_recalled_last_is_the_current_scene() {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity]);
    let id = engine.add_fixture("Front", &par, "Standard", 1, 1).unwrap();
    engine.save_scene("Warm", &[id], Duration::ZERO).unwrap();
    engine.save_scene("Cold", &[id], Duration::ZERO).unwrap();
    assert_eq!(engine.current_scene(), None);

    engine.recall_scene("Cold", Instant::now()).unwrap();

    assert_eq!(engine.current_scene(), Some("Cold"));
}

// @req US-163, FR-408
#[test]
fn a_position_preset_moves_each_fixture_to_its_own_position_over_the_move_time() {
    let mut engine = Engine::new();
    let head = fixture_type("Head", &[Attribute::Pan, Attribute::Tilt]);
    let par = fixture_type("Par", &[Attribute::Intensity]);
    let a = engine
        .add_fixture("Spot 1", &head, "Standard", 1, 1)
        .unwrap();
    let b = engine
        .add_fixture("Spot 2", &head, "Standard", 1, 3)
        .unwrap();
    let c = engine.add_fixture("Wash", &par, "Standard", 1, 5).unwrap();
    let start = Instant::now();

    engine.move_positions(
        &[
            StoredPosition {
                fixture: a,
                pan: 100.0,
                tilt: 50.0,
            },
            StoredPosition {
                fixture: b,
                pan: 20.0,
                tilt: 0.0,
            },
            StoredPosition {
                fixture: c,
                pan: 100.0,
                tilt: 100.0,
            },
        ],
        Duration::from_secs(2),
        start,
    );

    let half = engine.frame_at(start + Duration::from_secs(1)).universe(1);
    assert_eq!(
        half[0],
        Percent(50.0).to_dmx(),
        "half way after half the time"
    );
    let end = engine.frame_at(start + Duration::from_secs(3)).universe(1);
    assert_eq!(end[0], Percent(100.0).to_dmx());
    assert_eq!(end[1], Percent(50.0).to_dmx());
    assert_eq!(end[2], Percent(20.0).to_dmx());
    assert_eq!(end[4], 0, "a fixture without pan and tilt is left alone");
}

// @req US-014, FR-039
#[test]
fn a_removed_layout_is_gone_and_an_unknown_one_is_named() {
    let mut engine = Engine::new();
    engine.set_layout(phone()).unwrap();

    engine.delete_layout("Phone").unwrap();
    let error = engine.delete_layout("Phone").unwrap_err();

    assert!(engine.layouts().is_empty());
    assert!(error.0.contains("Phone"), "{}", error.0);
}

// @req US-014, FR-039
#[test]
fn layouts_are_kept_with_the_project_and_its_file() {
    let state = State {
        layouts: vec![phone()],
        ..State::default()
    };

    let project = Project::from_state("Gala", &state);
    let imported = projects::from_file(&projects::to_file(&project).unwrap()).unwrap();

    assert_eq!(project.layouts, vec![phone()]);
    assert_eq!(imported.layouts, vec![phone()]);
}

// @req US-014, FR-039
#[test]
fn switching_projects_brings_the_layouts_of_the_other_project() {
    let mut engine = Engine::new();
    engine.set_layout(phone()).unwrap();
    let laptop = Layout {
        name: "Laptop".into(),
        ..phone()
    };
    let project = Project {
        name: "Other".into(),
        layouts: vec![laptop.clone()],
        ..Project::default()
    };

    engine
        .load_project(&project, Instant::now(), Duration::ZERO)
        .unwrap();

    assert_eq!(engine.layouts(), &[laptop]);
}

// Read the same layout document a device sends, including optional page dimensions.
fn sized_layout(columns: u8, rows: u8, x: u8, y: u8) -> Layout {
    let mut layout = with_controls(vec![control("Mixer", ControlKind::Button, x, y, 1, 1)]);
    layout.pages.push(phone().pages.remove(0));
    layout.pages[1].name = "Second".into();
    let mut value = serde_json::to_value(layout).unwrap();
    value["pages"][0]["columns"] = columns.into();
    value["pages"][0]["rows"] = rows.into();
    serde_json::from_value(value).unwrap()
}

// @req US-903, FR-1622, FR-1623
#[test]
fn one_more_row_is_shared_with_every_device_and_saved_only_on_the_edited_page() {
    let running = engine::spawn(Engine::new(), Output::new().unwrap());
    let state = running.handle().state();
    running.send(Command::SetLayout {
        layout: sized_layout(8, 7, 8, 7),
    });
    let shared = wait_for(&state, |s| !s.layouts.is_empty());
    running.stop();
    assert_eq!(shared.layouts.len(), 1);
    let project = Project::from_state("Gala", &shared);
    let file = projects::to_file(&project).unwrap();
    let imported = projects::from_file(&file).unwrap();
    assert_eq!(imported.layouts, shared.layouts);
    let pages = serde_json::to_value(&imported.layouts[0].pages).unwrap();
    assert_eq!(pages[0]["rows"], 7);
    assert_eq!(pages[0]["controls"][0]["y"], 7);
    assert_eq!(
        pages[1],
        serde_json::to_value(&sized_layout(8, 6, 8, 6).pages[1]).unwrap()
    );
}

// @req US-903, FR-1622, FR-1623
#[test]
fn the_server_checks_each_page_size_and_control_before_replacing_the_layout() {
    let mut engine = Engine::new();
    for (columns, rows) in [(3, 3), (16, 12)] {
        engine
            .set_layout(sized_layout(columns, rows, columns, rows))
            .unwrap();
    }
    let before = engine.layouts().to_vec();
    for (columns, rows, x, y) in [
        (2, 3, 1, 1),
        (3, 2, 1, 1),
        (17, 12, 1, 1),
        (16, 13, 1, 1),
        (7, 6, 8, 6),
        (8, 5, 8, 6),
    ] {
        assert!(
            engine
                .set_layout(sized_layout(columns, rows, x, y))
                .is_err()
        );
        assert_eq!(engine.layouts(), before);
    }
}

// @req US-903, FR-1622
#[test]
fn a_format_five_page_without_dimensions_keeps_the_controls_on_export_as_six() {
    let old = with_controls(vec![control("Mixer", ControlKind::Button, 8, 6, 1, 1)]);
    let state = State {
        layouts: vec![old.clone()],
        ..State::default()
    };
    let project = Project::from_state("Gala", &state);
    let mut file: serde_json::Value =
        serde_json::from_slice(&projects::to_file(&project).unwrap()).unwrap();
    file["version"] = 5.into();
    let page = file["layouts"][0]["pages"][0].as_object_mut().unwrap();
    page.remove("columns");
    page.remove("rows");
    let opened = projects::from_file(file.to_string().as_bytes()).unwrap();
    assert_eq!(opened.layouts, vec![old]);
    let saved: serde_json::Value =
        serde_json::from_slice(&projects::to_file(&opened).unwrap()).unwrap();
    assert_eq!(saved["version"], 6);
    assert_eq!(saved["layouts"][0]["pages"], file["layouts"][0]["pages"]);
}

// @req US-903, FR-1622
#[test]
fn importing_a_project_refuses_an_invalid_page_size_or_a_control_past_its_edge() {
    let state = State {
        layouts: vec![with_controls(vec![control(
            "Mixer",
            ControlKind::Button,
            8,
            6,
            1,
            1,
        )])],
        ..State::default()
    };
    let project = Project::from_state("Gala", &state);
    let mut file: serde_json::Value =
        serde_json::from_slice(&projects::to_file(&project).unwrap()).unwrap();
    for (columns, rows) in [(17, 6), (8, 13), (7, 6), (8, 5)] {
        file["layouts"][0]["pages"][0]["columns"] = columns.into();
        file["layouts"][0]["pages"][0]["rows"] = rows.into();
        assert!(
            projects::from_file(file.to_string().as_bytes()).is_err(),
            "{columns} × {rows}"
        );
    }
}
