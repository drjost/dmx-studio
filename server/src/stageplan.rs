//! The stage plan: where fixtures stand, for the two-dimensional preview of
//! the show (US-020). The placements are part of the project (Q-191).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::engine::FixtureId;

/// Where a fixture stands on the stage plan, as parts (0 to 1) of its width
/// (`x`, from the left) and depth (`y`, from the back).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Placement {
    pub fixture: FixtureId,
    pub x: f32,
    pub y: f32,
}

impl Placement {
    /// The placement with `x` and `y` kept on the plan; `None` if either is
    /// not a number.
    // @req FR-034
    pub fn on_plan(self) -> Option<Placement> {
        (self.x.is_finite() && self.y.is_finite()).then(|| Placement {
            x: self.x.clamp(0.0, 1.0),
            y: self.y.clamp(0.0, 1.0),
            ..self
        })
    }
}
