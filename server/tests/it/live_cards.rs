// The fields of the unified Live control cards in show format 4 (US-811,
// US-812; FR-1452 to FR-1457, FR-1465) and the mute of the controls that are
// not a source (FR-1466, ADR-0151, ADR-0152).

use dmx_studio::engine::{Command, Engine};
use dmx_studio::layouts::{
    ButtonSymbol, COLUMNS, Control, ControlKind, Indicator, Layout, Link, LinkRow, Page, ROWS,
    RowDrive, check,
};
use dmx_studio::projects;

fn layout(controls: Vec<Control>) -> Layout {
    Layout {
        name: "Desk".into(),
        columns: COLUMNS,
        rows: ROWS,
        pages: vec![Page {
            columns: None,
            rows: None,
            name: "Show".into(),
            controls,
            left_out: Vec::new(),
        }],
    }
}

fn control(name: &str, kind: ControlKind, x: u8) -> Control {
    Control::new(name, kind, x, 1, 1, 1)
}

fn full_button() -> Control {
    let mut b = control("Chase", ControlKind::Button, 1);
    b.caption = Some("Back chase".into());
    b.fill = Some("#FF2A1F".into());
    b.on_fill = Some("Teal".into());
    b.symbol = Some(ButtonSymbol::Play);
    b.on_symbol = Some(ButtonSymbol::Stop);
    b.badge = Some(3);
    b
}

fn controls(engine: &Engine) -> &[Control] {
    &engine.layouts()[0].pages[0].controls
}

// @req US-811, US-812, FR-1465
#[test]
fn the_description_colours_and_symbols_are_kept_in_format_6() {
    let mut engine = Engine::new();
    engine.set_layout(layout(vec![full_button()])).unwrap();

    let state = dmx_studio::engine::State {
        layouts: engine.layouts().to_vec(),
        ..Default::default()
    };
    let project = projects::Project::from_state("Cards", &state);
    let bytes = projects::to_file(&project).unwrap();
    let read = projects::from_file(&bytes).unwrap();

    assert_eq!(projects::FORMAT_VERSION, 6);
    assert_eq!(read.layouts[0].pages[0].controls[0], full_button());
}

// @req FR-1465
#[test]
fn a_control_without_the_new_fields_writes_none_of_them() {
    let json = serde_json::to_value(control("Plain", ControlKind::Button, 1)).unwrap();

    for field in [
        "caption",
        "fill",
        "on_fill",
        "symbol",
        "on_symbol",
        "badge",
        "muted",
    ] {
        assert!(json.get(field).is_none(), "{field}");
    }
    let back: Control = serde_json::from_value(json).unwrap();
    assert_eq!(back, control("Plain", ControlKind::Button, 1));
}

// @req FR-1452, FR-1456
#[test]
fn a_fill_is_a_control_colour_or_a_hex_colour() {
    let with = |fill: &str, on: bool| {
        let mut b = control("B", ControlKind::Button, 1);
        if on {
            b.on_fill = Some(fill.into());
        } else {
            b.fill = Some(fill.into());
        }
        check(&layout(vec![b]))
    };

    for good in ["Amber", "Grey", "#ff2a1f", "#FF2A1F"] {
        assert!(with(good, false).is_ok(), "{good}");
        assert!(with(good, true).is_ok(), "{good}");
    }
    for bad in ["red", "#ff2a1", "#gg2a1f", "ff2a1f", ""] {
        assert!(with(bad, false).is_err(), "{bad}");
        assert!(with(bad, true).is_err(), "{bad}");
    }
}

// @req FR-1457
#[test]
fn a_number_badge_is_from_1_to_99() {
    let with = |badge| {
        let mut b = control("B", ControlKind::Button, 1);
        b.badge = Some(badge);
        check(&layout(vec![b]))
    };

    assert!(with(1).is_ok());
    assert!(with(99).is_ok());
    assert!(with(0).is_err());
    assert!(with(100).is_err());
}

// @req US-814, FR-1468
#[test]
fn the_light_of_the_first_fixture_is_an_indicator_of_a_fader() {
    let mut fader = control("F", ControlKind::Fader, 1);
    fader.indicator = Some(Indicator::FirstFixture);

    let json = serde_json::to_value(&fader).unwrap();

    assert_eq!(
        json["indicator"],
        serde_json::json!({"type": "FirstFixture"})
    );
    assert_eq!(serde_json::from_value::<Control>(json).unwrap(), fader);
}

// @req FR-1466
#[test]
fn a_button_a_scene_list_and_a_colour_row_can_be_muted() {
    let mut engine = Engine::new();
    let mut fader = control("F", ControlKind::Fader, 4);
    fader.rows.push(LinkRow::new(
        Link::Channel {
            universe: 1,
            channel: 1,
        },
        RowDrive::Value,
    ));
    engine
        .set_layout(layout(vec![
            control("B", ControlKind::Button, 1),
            control("S", ControlKind::SceneList, 2),
            control("R", ControlKind::ColourRow, 3),
            fader,
        ]))
        .unwrap();

    for name in ["B", "S", "R"] {
        engine.set_control_mute(name, true).unwrap();
    }

    assert!(controls(&engine)[..3].iter().all(|c| c.muted));
    engine.set_control_mute("F", true).unwrap();
    assert!(controls(&engine)[3].muted);
    assert!(engine.set_control_mute("Gone", true).is_err());
    engine.set_control_mute("B", false).unwrap();
    assert!(!controls(&engine)[0].muted);
}

// @req FR-1466
#[test]
fn an_edit_of_the_layout_keeps_the_mute_of_every_placement() {
    let mut engine = Engine::new();
    let mut b = control("B", ControlKind::Button, 1);
    b.linked = true;
    let mut other = layout(vec![b.clone()]);
    other.name = "Phone".into();
    engine.set_layout(layout(vec![b.clone()])).unwrap();
    engine.set_layout(other).unwrap();
    engine.set_control_mute("B", true).unwrap();

    // An edit from a device that has not seen the mute yet.
    b.label = Some("Chase".into());
    engine.set_layout(layout(vec![b])).unwrap();

    for l in engine.layouts() {
        assert!(l.pages[0].controls[0].muted, "{}", l.name);
    }
}

// @req FR-1466
#[test]
fn the_mute_of_a_control_is_a_command() {
    let message: dmx_studio::web::ClientMessage =
        serde_json::from_str(r#"{"type":"SetControlMute","control":"B","on":true}"#).unwrap();

    let command = Command::try_from(message).unwrap();

    assert!(matches!(
        command,
        Command::SetControlMute { control, on: true } if control == "B"
    ));
}

// @req US-811, US-812, FR-1464
#[test]
fn the_example_project_has_descriptions_colours_and_symbols() {
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../examples/demo-venue.dmxstudio.json"
    ))
    .unwrap();

    let project = projects::from_file(&bytes).unwrap();

    let all: Vec<&Control> = project
        .layouts
        .iter()
        .flat_map(|l| &l.pages)
        .flat_map(|p| &p.controls)
        .collect();
    assert!(all.iter().any(|c| c.caption.is_some()), "descriptions");
    assert!(all.iter().any(|c| c.fill.is_some()), "coloured buttons");
    assert!(all.iter().any(|c| c.symbol.is_some()), "symbols");
    assert!(all.iter().any(|c| c.on_symbol.is_some()), "on looks");
    assert!(all.iter().any(|c| c.on_fill.is_some()), "on colours");
}
