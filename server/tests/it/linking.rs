// Linking controls: the shaping and send amounts of a control are kept with
// the project (FR-416 to FR-419, FR-1227, ADR-0074).

use dmx_studio::engine::{ResponseCurve, State};
use dmx_studio::layouts::{
    COLUMNS, Control, ControlKind, Layout, Link, Page, ROWS, Shaping, TargetSend,
};
use dmx_studio::projects::{self, Project};

fn shaped() -> Layout {
    let mut fader = Control::new("Front", ControlKind::Fader, 1, 1, 1, 3);
    fader.targets = vec![
        Link::Group {
            name: "Front".into(),
        },
        Link::Channel {
            universe: 1,
            channel: 40,
        },
    ];
    fader.shape = Some(Shaping {
        low: 20.0,
        high: 80.0,
        invert: true,
        curve: ResponseCurve::Square,
        strength: 60.0,
        fan: -40.0,
    });
    fader.sends = vec![TargetSend {
        target: "channel:1.40".into(),
        amount: 50.0,
    }];
    Layout {
        name: "Desk".into(),
        columns: COLUMNS,
        rows: ROWS,
        pages: vec![Page {
            columns: None,
            rows: None,
            name: "Show".into(),
            controls: vec![fader],
            left_out: Vec::new(),
        }],
    }
}

// @req US-166, US-168, FR-416, FR-417, FR-418, FR-419, FR-1227
#[test]
fn shaping_and_send_amounts_are_kept_with_the_project_and_its_file() {
    let state = State {
        layouts: vec![shaped()],
        ..State::default()
    };

    let project = Project::from_state("Gala", &state);
    let imported = projects::from_file(&projects::to_file(&project).unwrap()).unwrap();

    assert_eq!(imported.layouts, vec![shaped()]);
}

// @req US-166, FR-416
#[test]
fn a_control_without_shaping_writes_no_such_fields() {
    let mut layout = shaped();
    layout.pages[0].controls[0].shape = None;
    layout.pages[0].controls[0].sends.clear();
    let json = serde_json::to_string(&layout).unwrap();

    assert!(!json.contains("shape") && !json.contains("sends"), "{json}");
}
