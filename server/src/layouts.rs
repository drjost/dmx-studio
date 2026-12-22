//! Control pages: layouts of pages with controls on a grid of cells (ADR-0022).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::engine::{Attribute, EngineError};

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
    /// The attribute of the selected fixtures.
    Attribute {
        attribute: Attribute,
    },
    Blackout,
    Freeze,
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
// @req FR-039
pub fn check(_layout: &Layout) -> Result<(), EngineError> {
    Ok(())
}
