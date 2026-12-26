// Live displays: the four display kinds, their settings in the project and
// what the Status display needs from the server (US-602, US-604).

use crate::common;

use std::time::{Duration, Instant};

use common::fixture_type;
use dmx_studio::engine::{self, Attribute, Command, Engine, FixtureId, Percent, State};
use dmx_studio::layouts::{
    Behaviour, COLUMNS, Control, ControlKind, Display, DisplayLayout, Layout, Link, MeterSource,
    Page, ROWS, TargetSend, ValueShown,
};
use dmx_studio::output::Output;
use dmx_studio::projects::{self, Project};

fn display(name: &str, kind: ControlKind, x: u8, settings: Display) -> Control {
    let mut control = Control::new(name, kind, x, 1, 2, 2);
    control.display = Some(settings);
    control
}

fn layout(controls: Vec<Control>) -> Layout {
    Layout {
        name: "Desk".into(),
        columns: COLUMNS,
        rows: ROWS,
        pages: vec![Page {
            name: "Front".into(),
            controls,
            left_out: Vec::new(),
        }],
    }
}

fn four_displays() -> Layout {
    layout(vec![
        display(
            "Colours",
            ControlKind::FixtureColours,
            1,
            Display {
                group: Some("Wash".into()),
                layout: DisplayLayout::Grid,
                shown: ValueShown::BeforeMasters,
                names: true,
                ..Display::default()
            },
        ),
        display(
            "Plan",
            ControlKind::FixturePlan,
            3,
            Display {
                group: Some("Wash".into()),
                tap_values: false,
                intensity_bar: false,
                ..Display::default()
            },
        ),
        display(
            "Levels",
            ControlKind::LevelMeter,
            5,
            Display {
                meters: vec![
                    MeterSource::Channel {
                        universe: 1,
                        channel: 3,
                    },
                    MeterSource::GroupChannel {
                        group: "Wash".into(),
                        channel: "Dimmer".into(),
                    },
                    MeterSource::Output {
                        instance: "Chase".into(),
                        output: "Level".into(),
                    },
                ],
                ..Display::default()
            },
        ),
        Control::new("Status", ControlKind::Status, 7, 1, 2, 2),
    ])
}

/// An engine with a dimmer and two scenes "Warm" and "Cold" of it.
fn rig() -> (Engine, FixtureId) {
    let mut engine = Engine::new();
    let par = fixture_type("Par", &[Attribute::Intensity]);
    let id = engine.add_fixture("Front", &par, "Standard", 1, 1).unwrap();
    engine.set(&[id], Attribute::Intensity, Percent(50.0));
    engine.save_scene("Warm", &[id], Duration::ZERO).unwrap();
    engine.save_scene("Cold", &[id], Duration::ZERO).unwrap();
    engine.save_scene("Blue", &[id], Duration::ZERO).unwrap();
    engine.save_group("Wash", &[id]).unwrap();
    (engine, id)
}

// @req FR-906, FR-915
#[test]
fn displays_keep_their_settings_in_the_project_file() {
    let state = State {
        layouts: vec![four_displays()],
        ..State::default()
    };

    let project = Project::from_state("Gala", &state);
    let imported = projects::from_file(&projects::to_file(&project).unwrap()).unwrap();

    assert_eq!(imported.layouts, vec![four_displays()]);
}

// @req FR-915
#[test]
fn a_control_saved_without_display_settings_has_none() {
    let old: Control =
        serde_json::from_str(r#"{"name":"A","kind":"Fader","x":1,"y":1,"w":1,"h":3}"#).unwrap();
    assert_eq!(old.display, None);

    let fader = layout(vec![old]);
    let text = serde_json::to_string(&fader).unwrap();
    assert!(!text.contains("display"), "{text}");
}

// @req FR-915
#[test]
fn a_display_without_stored_options_shows_output_as_a_row_with_bar_and_tap() {
    let settings: Display = serde_json::from_str("{}").unwrap();

    assert_eq!(settings.shown, ValueShown::Output);
    assert_eq!(settings.layout, DisplayLayout::Row);
    assert!(settings.intensity_bar);
    assert!(settings.tap_values);
    assert!(!settings.names);
}

// @req FR-907, US-602
#[test]
fn a_display_keeps_no_targets_behaviour_or_sends() {
    let (mut engine, _) = rig();
    let mut control = display(
        "Colours",
        ControlKind::FixtureColours,
        1,
        Display::default(),
    );
    control.targets = vec![Link::Scene {
        name: "Warm".into(),
    }];
    control.behaviour = Some(Behaviour::Level);
    control.sends = vec![TargetSend {
        target: "x".into(),
        amount: 50.0,
    }];
    control.attribute = Some(Attribute::Intensity);

    engine.set_layout(layout(vec![control])).unwrap();

    let kept = &engine.layouts()[0].pages[0].controls[0];
    assert!(kept.targets.is_empty());
    assert_eq!(kept.behaviour, None);
    assert!(kept.sends.is_empty());
    assert_eq!(kept.attribute, None);
}

// @req FR-907
#[test]
fn a_display_of_a_loaded_project_sets_nothing_either() {
    let mut control = display(
        "Colours",
        ControlKind::FixtureColours,
        1,
        Display::default(),
    );
    control.targets = vec![Link::Blackout];
    let project = Project {
        name: "Other".into(),
        layouts: vec![layout(vec![control])],
        ..Project::default()
    };
    let mut engine = Engine::new();

    engine
        .load_project(&project, Instant::now(), Duration::ZERO)
        .unwrap();

    assert!(engine.layouts()[0].pages[0].controls[0].targets.is_empty());
}

// @req FR-906
#[test]
fn a_renamed_group_stays_the_source_of_its_displays() {
    let (mut engine, _) = rig();
    engine.set_layout(four_displays()).unwrap();

    engine.rename_group("Wash", "Front wash").unwrap();

    let controls = &engine.layouts()[0].pages[0].controls;
    let group = |i: usize| controls[i].display.as_ref().unwrap().group.clone();
    assert_eq!(group(0).as_deref(), Some("Front wash"));
    assert_eq!(group(1).as_deref(), Some("Front wash"));
    assert_eq!(
        controls[2].display.as_ref().unwrap().meters[1],
        MeterSource::GroupChannel {
            group: "Front wash".into(),
            channel: "Dimmer".into(),
        }
    );
}

// @req FR-906
#[test]
fn a_group_shown_by_a_display_is_deleted_only_when_confirmed() {
    let (mut engine, _) = rig();
    engine.set_layout(four_displays()).unwrap();

    let error = engine.delete_group("Wash", false).unwrap_err();

    assert!(error.0.contains("Colours"), "{}", error.0);
}

// @req FR-913, US-604
#[test]
fn the_status_scene_is_the_scene_recalled_last_while_its_recall_is_on() {
    let (mut engine, _) = rig();
    let now = Instant::now();
    assert_eq!(engine.status_scene(), None);

    engine.launch_row("Warm", now).unwrap();
    engine.tick(now + Duration::from_secs(5));
    assert_eq!(engine.status_scene(), Some("Warm"));

    // Stopping its column releases what the scene set.
    engine
        .stop_column("Wash", now + Duration::from_secs(5))
        .unwrap();
    engine.tick(now + Duration::from_secs(10));
    assert_eq!(engine.status_scene(), None);
}

// @req FR-913
#[test]
fn stop_all_ends_the_status_scene_but_not_the_current_scene() {
    let (mut engine, _) = rig();
    engine.recall_scene("Warm", Instant::now()).unwrap();

    engine.stop_all(Instant::now());

    assert_eq!(engine.status_scene(), None);
    assert_eq!(engine.current_scene(), Some("Warm"));
}

// @req FR-913
#[test]
fn a_launched_row_is_the_status_scene() {
    let (mut engine, _) = rig();

    engine.launch_row("Cold", Instant::now()).unwrap();
    engine.tick(Instant::now() + Duration::from_secs(5));

    assert_eq!(engine.status_scene(), Some("Cold"));
}

// @req FR-913
#[test]
fn scenes_up_on_scene_faders_are_named() {
    let (mut engine, _) = rig();
    engine.recall_scene("Warm", Instant::now()).unwrap();
    assert!(engine.raised_scenes().is_empty());

    engine.set_scene_fader("Warm", Percent(50.0)).unwrap();
    engine.set_scene_fader("Cold", Percent(50.0)).unwrap();
    engine.set_scene_fader("Blue", Percent(50.0)).unwrap();

    // The status scene itself is not counted.
    assert_eq!(engine.raised_scenes(), vec!["Blue", "Cold"]);
}

// @req FR-913
#[test]
fn the_status_reaches_every_device() {
    let (engine, _) = rig();
    let running = engine::spawn(engine, Output::new().unwrap());
    running.send(Command::RecallScene {
        name: "Warm".into(),
    });
    running.send(Command::SetSceneFader {
        name: "Cold".into(),
        level: Percent(30.0),
    });
    let state = running.handle().state();
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let s = state.borrow().clone();
        if s.status_scene.as_deref() == Some("Warm") && s.raised_scenes == ["Cold"] {
            break;
        }
        assert!(Instant::now() < deadline, "no status in the state");
        std::thread::sleep(Duration::from_millis(10));
    }
}
