//! Control pages: layouts of pages with controls on a grid of cells (ADR-0022).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::engine::{Attribute, EngineError, FlashTarget};

/// Rows of every page; a phone page has 4 × 8 cells (ADR-0022).
pub const ROWS: u8 = 8;

/// The column counts a layout can have (FR-131).
pub const COLUMNS: [u8; 3] = [4, 8, 12];

/// What a control looks like and how it is operated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum ControlKind {
    Button,
    Fader,
    ColourPicker,
    PositionPad,
}

/// What a control operates (FR-040).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type")]
#[ts(export)]
pub enum Link {
    Scene {
        name: String,
    },
    /// The attribute of the current fixtures of the group `group`, or of the
    /// selected fixtures without a group.
    Attribute {
        attribute: Attribute,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        group: Option<String>,
    },
    /// The colours of the palette `palette` as buttons, for the current
    /// fixtures of the group `group`, or for the selected fixtures without a
    /// group.
    Palette {
        palette: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        group: Option<String>,
    },
    /// Starts and stops the animation `name`.
    Animation {
        name: String,
    },
    Blackout,
    Freeze,
    /// A button that flashes its target while it is held.
    Flash {
        target: FlashTarget,
    },
    /// The crossfader of this number; controls with the same number drive
    /// the same crossfader (ADR-0049).
    Crossfader {
        number: u32,
    },
    /// Launches the clip of `scene` in the Session column `column` (FR-458).
    Clip {
        column: String,
        scene: String,
    },
    /// Launches the row of `scene` on the Session page (FR-458).
    Row {
        scene: String,
    },
    /// Stops the Session column `column` (FR-458).
    StopColumn {
        column: String,
    },
    /// Moves the macro `name` of the Session column `column` (FR-458).
    Macro {
        column: String,
        name: String,
    },
}

/// A control on a page; `x` and `y` count cells from 1.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Control {
    pub name: String,
    pub kind: ControlKind,
    pub x: u8,
    pub y: u8,
    pub w: u8,
    pub h: u8,
    pub link: Option<Link>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Page {
    pub name: String,
    pub controls: Vec<Control>,
}

/// A named set of control pages.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Layout {
    pub name: String,
    pub columns: u8,
    pub pages: Vec<Page>,
}

/// Checks that the layout has a name, 4, 8 or 12 columns, and that every
/// control lies inside its page and overlaps no other control.
// @req FR-039, FR-131
pub fn check(layout: &Layout) -> Result<(), EngineError> {
    if layout.name.trim().is_empty() {
        return Err(EngineError("a layout needs a name".into()));
    }
    if !COLUMNS.contains(&layout.columns) {
        return Err(EngineError(format!(
            "layout '{}' has {} columns; choose 4, 8 or 12",
            layout.name, layout.columns
        )));
    }
    for page in &layout.pages {
        for control in &page.controls {
            let inside = control.x >= 1
                && control.y >= 1
                && control.w >= 1
                && control.h >= 1
                && u16::from(control.x) + u16::from(control.w) - 1 <= u16::from(layout.columns)
                && u16::from(control.y) + u16::from(control.h) - 1 <= u16::from(ROWS);
            if !inside {
                return Err(EngineError(format!(
                    "control '{}' lies outside page '{}'",
                    control.name, page.name
                )));
            }
        }
        for (i, a) in page.controls.iter().enumerate() {
            if let Some(b) = page.controls[i + 1..].iter().find(|b| overlap(a, b)) {
                return Err(EngineError(format!(
                    "controls '{}' and '{}' overlap on page '{}'",
                    a.name, b.name, page.name
                )));
            }
        }
    }
    Ok(())
}

fn overlap(a: &Control, b: &Control) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}
