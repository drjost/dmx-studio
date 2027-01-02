// Scene parts of XY pads, colour mixers and picker sliders (US-870, FR-1520,
// FR-1521).

use crate::common;

use std::time::{Duration, Instant};

use common::fixture_type;
use dmx_studio::engine::{Attribute, Engine, FixtureId, Percent, ScenePart, State};
use dmx_studio::layouts::{
    COLUMNS, Control, ControlKind, Layout, Link, LinkRow, MixerMode, OutputValue, Page, ROWS,
    RowDrive, RowOutput,
};
use dmx_studio::projects::{self, Project};

const SEC: Duration = Duration::from_secs(1);

fn group(name: &str) -> Link {
    Link::Group { name: name.into() }
}

fn output_row(target: &str, output: RowOutput) -> LinkRow {
    LinkRow::new(
        group(target),
        RowDrive::Output {
            output,
            attribute: output.usual(),
        },
    )
}

fn pad(x: u8) -> Control {
    let mut control = Control::new("Pad", ControlKind::PositionPad, x, 1, 2, 2);
    control.rows = vec![
        output_row("Movers", RowOutput::X),
        output_row("Movers", RowOutput::Y),
    ];
    control
}

fn mixer() -> Control {
    let mut control = Control::new("Wash", ControlKind::ColourMixer, 3, 1, 2, 2);
    control.rows = [RowOutput::Red, RowOutput::Green, RowOutput::Blue]
        .map(|o| output_row("Pars", o))
        .to_vec();
    control
}

fn picker() -> Control {
    let mut control = Control::new("Picker", ControlKind::ColourPicker, 5, 1, 2, 2);
    control.mixer = Some(MixerMode::Rgbw);
    control.targets = vec![group("Pars")];
    control.rows = vec![output_row("Pars", RowOutput::White)];
    control
}

/// A pad without rows, which works on the selected fixtures.
fn loose() -> Control {
    Control::new("Loose", ControlKind::PositionPad, 7, 1, 2, 2)
}

/// A mover at channel 1 (Pan, Tilt) and an RGBW par at channel 3.
fn rig() -> (Engine, FixtureId, FixtureId) {
    let mut engine = Engine::new();
    engine
        .open_project(
            &Project {
                name: "Show".into(),
                ..Project::default()
            },
            Instant::now(),
            Duration::ZERO,
        )
        .unwrap();
    let mover = fixture_type("Mover", &[Attribute::Pan, Attribute::Tilt]);
    let par = fixture_type(
        "Par",
        &[
            Attribute::Red,
            Attribute::Green,
            Attribute::Blue,
            Attribute::White,
        ],
    );
    let mover = engine
        .add_fixture("Mover 1", &mover, "Standard", 1, 1)
        .unwrap();
    let par = engine.add_fixture("Par 1", &par, "Standard", 1, 3).unwrap();
    engine.save_group("Movers", &[mover]).unwrap();
    engine.save_group("Pars", &[par]).unwrap();
    engine
        .set_layout(Layout {
            name: "Desk".into(),
            columns: COLUMNS,
            rows: ROWS,
            pages: vec![Page {
                columns: None,
                rows: None,
                name: "Show".into(),
                controls: vec![pad(1), mixer(), picker(), loose()],
                left_out: Vec::new(),
            }],
        })
        .unwrap();
    (engine, mover, par)
}

fn outputs(list: &[(RowOutput, f32)]) -> Vec<OutputValue> {
    list.iter()
        .map(|&(output, level)| OutputValue { output, level })
        .collect()
}

fn move_pad(engine: &mut Engine, x: f32, y: f32) {
    engine
        .set_control_outputs("Pad", &outputs(&[(RowOutput::X, x), (RowOutput::Y, y)]))
        .unwrap();
}

fn move_mixer(engine: &mut Engine, red: f32) {
    let parts = [
        (RowOutput::Red, red),
        (RowOutput::Green, 0.0),
        (RowOutput::Blue, 0.0),
    ];
    engine
        .set_control_outputs("Wash", &outputs(&parts))
        .unwrap();
}

/// The values the control shows on every device.
fn shown(engine: &Engine, name: &str) -> Vec<f32> {
    engine
        .control_outputs()
        .into_iter()
        .find(|c| c.control == name)
        .map(|c| c.outputs.iter().map(|o| o.level).collect())
        .unwrap_or_default()
}

fn part(name: &str) -> ScenePart {
    ScenePart::Control { name: name.into() }
}

fn dmx(engine: &Engine, now: Instant, channel: usize) -> u8 {
    engine.frame_at(now).universe(1)[channel - 1]
}

// @req US-870, FR-1520
#[test]
fn a_scene_holds_the_outputs_of_controls_with_rows_only() {
    let (mut engine, _, _) = rig();
    let now = Instant::now();
    move_pad(&mut engine, 40.0, 75.0);
    engine
        .set_control_outputs("Picker", &outputs(&[(RowOutput::White, 50.0)]))
        .unwrap();

    let name = engine.save_scene_as_new(now).unwrap();

    let scene = engine.scenes().iter().find(|s| s.name == name).unwrap();
    assert_eq!(scene.outputs["Pad"][&RowOutput::X], 40.0);
    assert_eq!(scene.outputs["Pad"][&RowOutput::Y], 75.0);
    assert_eq!(scene.outputs["Wash"].len(), 3, "one per output");
    assert_eq!(scene.outputs["Picker"][&RowOutput::White], 50.0);
    assert!(!scene.outputs.contains_key("Loose"), "it has no rows");
}

// @req US-870, FR-1520
#[test]
fn a_moved_pad_is_a_changed_part_that_save_takes_in() {
    let (mut engine, _, _) = rig();
    let now = Instant::now();
    let name = engine.save_scene_as_new(now).unwrap();
    engine
        .set_scene_part(&name, &part("Pad"), false, now)
        .unwrap();
    assert!(engine.changed_parts().is_empty());

    move_pad(&mut engine, 40.0, 75.0);
    assert!(engine.changed_parts().contains(&part("Pad")));
    assert!(!engine.scene_modified(), "the scene does not hold it");

    engine.save_current_scene(&[part("Pad")], now).unwrap();
    assert!(!engine.scene_modified());
    move_pad(&mut engine, 41.0, 75.0);
    assert!(engine.scene_modified());
}

// @req US-870, FR-1521
#[test]
fn a_recall_fades_the_outputs_and_the_light_over_the_scene_fade() {
    let (mut engine, _, _) = rig();
    let t0 = Instant::now();
    move_pad(&mut engine, 40.0, 80.0);
    move_mixer(&mut engine, 100.0);
    let name = engine.save_scene_as_new(t0).unwrap();
    engine.set_scene_fade(&name, 2 * SEC).unwrap();
    move_pad(&mut engine, 0.0, 0.0);
    move_mixer(&mut engine, 0.0);

    engine.recall_scene(&name, t0).unwrap();
    engine.tick(t0 + SEC);
    assert_eq!(shown(&engine, "Pad"), [20.0, 40.0]);
    assert_eq!(dmx(&engine, t0 + SEC, 1), 51, "pan 20 %");
    assert_eq!(dmx(&engine, t0 + SEC, 3), 128, "red 50 %");

    engine.tick(t0 + 3 * SEC);
    assert_eq!(shown(&engine, "Pad"), [40.0, 80.0]);
    assert_eq!(dmx(&engine, t0 + 3 * SEC, 1), 102, "pan 40 %");
    assert_eq!(dmx(&engine, t0 + 3 * SEC, 2), 204, "tilt 80 %");
    assert_eq!(dmx(&engine, t0 + 3 * SEC, 3), 255, "red 100 %");
}

// @req US-870, FR-1521
#[test]
fn a_move_by_hand_ends_the_fade_of_that_control_only() {
    let (mut engine, _, _) = rig();
    let t0 = Instant::now();
    move_pad(&mut engine, 100.0, 100.0);
    move_mixer(&mut engine, 100.0);
    let name = engine.save_scene_as_new(t0).unwrap();
    engine.set_scene_fade(&name, 2 * SEC).unwrap();
    move_pad(&mut engine, 0.0, 0.0);
    move_mixer(&mut engine, 0.0);
    engine.recall_scene(&name, t0).unwrap();
    engine.tick(t0 + SEC);

    move_mixer(&mut engine, 10.0);
    engine.tick(t0 + 3 * SEC);

    assert_eq!(shown(&engine, "Wash"), [10.0, 0.0, 0.0]);
    assert_eq!(shown(&engine, "Pad"), [100.0, 100.0]);
}

// @req US-870, FR-1521
#[test]
fn outputs_the_scene_does_not_hold_stay() {
    let (mut engine, _, _) = rig();
    let now = Instant::now();
    move_pad(&mut engine, 40.0, 75.0);
    move_mixer(&mut engine, 100.0);
    let name = engine.save_scene_as_new(now).unwrap();
    engine.set_scene_fade(&name, Duration::ZERO).unwrap();
    engine
        .set_scene_part(&name, &part("Wash"), false, now)
        .unwrap();
    move_pad(&mut engine, 0.0, 0.0);
    move_mixer(&mut engine, 20.0);

    engine.recall_scene(&name, now).unwrap();

    assert_eq!(shown(&engine, "Pad"), [40.0, 75.0]);
    assert_eq!(shown(&engine, "Wash"), [20.0, 0.0, 0.0]);
    assert_eq!(dmx(&engine, now, 3), 51);
}

// @req US-870, FR-1521, FR-1145
#[test]
fn a_crossfader_halfway_moves_the_outputs_halfway() {
    let (mut engine, _, _) = rig();
    let now = Instant::now();
    move_pad(&mut engine, 100.0, 60.0);
    let name = engine.save_scene_as_new(now).unwrap();
    move_pad(&mut engine, 20.0, 20.0);
    engine.set_next_scene(1, Some(&name), now).unwrap();

    engine.move_crossfader(1, Percent(50.0), now).unwrap();

    assert_eq!(shown(&engine, "Pad"), [60.0, 40.0]);
    assert_eq!(dmx(&engine, now, 1), 153);
}

// @req US-870, FR-1521, FR-1408
#[test]
fn a_recall_of_the_state_slot_brings_the_pad_back() {
    let (mut engine, _, _) = rig();
    let now = Instant::now();
    move_pad(&mut engine, 40.0, 80.0);
    engine.save_state(now);
    move_pad(&mut engine, 0.0, 0.0);

    engine.recall_state(now);

    assert_eq!(shown(&engine, "Pad"), [40.0, 80.0]);
    assert_eq!(dmx(&engine, now, 1), 102);
}

// @req US-870, FR-1520
#[test]
fn outputs_are_kept_with_the_project() {
    let (mut engine, _, _) = rig();
    let now = Instant::now();
    move_pad(&mut engine, 40.0, 75.0);
    let name = engine.save_scene_as_new(now).unwrap();
    let state = State {
        scenes: engine.scenes().to_vec(),
        ..State::default()
    };
    let file = projects::to_file(&Project::from_state("Show", &state)).unwrap();

    let project = projects::from_file(&file).unwrap();
    let scene = project.scenes.iter().find(|s| s.name == name).unwrap();
    assert_eq!(scene.outputs["Pad"][&RowOutput::X], 40.0);
}
