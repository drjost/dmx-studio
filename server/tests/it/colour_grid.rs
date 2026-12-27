// The Colour grid control: an input to colour channels (US-660).

use crate::common;

use std::time::Instant;

use common::fixture_type;
use dmx_studio::engine::{Attribute, Engine, FixtureId, FlowQuery, Percent, RowKind};
use dmx_studio::layouts::{ControlKind, GridColour, Layout};
use dmx_studio::projects::{self, Project};
use serde_json::{Value, json};

const RED: Attribute = Attribute::Red;
const AMBER: Attribute = Attribute::Amber;

/// An RGBA par at 1 and an RGB par at 10, both in the group "Front".
fn rig() -> (Engine, Vec<FixtureId>) {
    let mut engine = Engine::new();
    let intensity = Attribute::Intensity;
    let rgba = fixture_type(
        "RGBA",
        &[intensity, RED, Attribute::Green, Attribute::Blue, AMBER],
    );
    let rgb = fixture_type("RGB", &[intensity, RED, Attribute::Green, Attribute::Blue]);
    let ids = vec![
        engine.add_fixture("A", &rgba, "Standard", 1, 1).unwrap(),
        engine.add_fixture("B", &rgb, "Standard", 1, 10).unwrap(),
    ];
    engine.save_group("Front", &ids).unwrap();
    (engine, ids)
}

fn layout(extra: Value) -> Layout {
    let mut control = json!({
        "name": "Grid", "kind": "ColourGrid", "x": 1, "y": 1, "w": 3, "h": 2,
        "targets": [{"type": "Group", "name": "Front"}],
    });
    for (key, value) in extra.as_object().unwrap() {
        control[key] = value.clone();
    }
    serde_json::from_value(json!({
        "name": "Desk", "columns": 8, "rows": 6,
        "pages": [{"name": "Main", "controls": [control]}],
    }))
    .unwrap()
}

fn sources(engine: &Engine, id: FixtureId, attribute: Attribute) -> Vec<String> {
    let report = engine.flow(
        &FlowQuery::Fixtures { fixtures: vec![id] },
        Instant::now(),
    );
    report.fixtures[0]
        .channels
        .iter()
        .filter(|c| c.attribute == attribute)
        .flat_map(|c| &c.sources)
        .filter(|s| s.key.as_ref().is_some_and(|k| k.kind == RowKind::Control))
        .map(|s| s.name.clone())
        .collect()
}

// @req US-660, FR-1162
#[test]
fn a_colour_grid_is_a_connected_source_before_any_press() {
    let (mut engine, ids) = rig();
    engine.set_layout(layout(json!({}))).unwrap();

    assert_eq!(sources(&engine, ids[0], RED), ["Grid"]);
    assert_eq!(sources(&engine, ids[0], AMBER), ["Grid"]);
    assert_eq!(sources(&engine, ids[1], RED), ["Grid"]);
    assert!(sources(&engine, ids[0], Attribute::Intensity).is_empty());

    engine
        .set_layout(layout(json!({"grid_intensity": 80})))
        .unwrap();
    assert_eq!(sources(&engine, ids[0], Attribute::Intensity), ["Grid"]);
}

// @req US-660, FR-1161
#[test]
fn the_values_of_a_press_reach_the_output_unchanged() {
    let (mut engine, ids) = rig();
    engine.set_layout(layout(json!({}))).unwrap();
    for value in [1u8, 40, 127, 128, 200, 254, 255] {
        engine.set_from("Grid", &ids, RED, Percent(f32::from(value) / 255.0 * 100.0));
        let frame = engine.frame_at(Instant::now());
        assert_eq!(frame.universe(1)[1], value);
        assert_eq!(frame.universe(1)[10], value);
    }
}

// @req US-660, FR-1167
#[test]
fn the_colours_and_the_intensity_are_kept_in_the_show_file() {
    let saved = layout(json!({
        "grid_intensity": 80,
        "grid": [{"name": "amber", "red": 255, "green": 128, "blue": 0,
                  "amber": 255, "white": 40, "uv": 10}],
    }));
    let control = &saved.pages[0].controls[0];
    assert_eq!(control.kind, ControlKind::ColourGrid);
    assert_eq!(control.grid_intensity, Some(80));
    let colours: &Vec<GridColour> = control.grid.as_ref().unwrap();
    assert_eq!((colours[0].amber, colours[0].uv), (255, 10));

    let project = Project {
        name: "Gala".into(),
        layouts: vec![saved.clone()],
        ..Project::default()
    };
    let read = projects::from_file(&projects::to_file(&project).unwrap()).unwrap();
    assert_eq!(read.layouts, vec![saved]);

    // Every colour removed stays removed.
    let empty = layout(json!({"grid": []}));
    let written = serde_json::to_value(&empty).unwrap();
    assert_eq!(written["pages"][0]["controls"][0]["grid"], json!([]));
}

// @req US-660, FR-1167
#[test]
fn a_control_of_an_older_show_has_no_grid() {
    let old: Layout = serde_json::from_value(json!({
        "name": "Desk", "columns": 8, "rows": 6,
        "pages": [{"name": "Main", "controls": [
            {"name": "Go", "kind": "Button", "x": 1, "y": 1, "w": 1, "h": 1}]}],
    }))
    .unwrap();
    let control = &old.pages[0].controls[0];
    assert_eq!(control.grid, None);
    assert_eq!(control.grid_intensity, None);
    let written = serde_json::to_value(control).unwrap();
    assert!(written.get("grid").is_none() && written.get("grid_intensity").is_none());
}
