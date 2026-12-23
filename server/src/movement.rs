//! Shapes that moving heads follow (architecture: building block `engine`).

use std::time::Duration;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The path of a movement animation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, rename = "MoveShape")]
pub enum Shape {
    Circle,
    FigureEight,
    Line,
}

/// A movement animation as the operator sets it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Movement {
    pub shape: Shape,
    /// Distance from the centre to the edge of the shape, in percent of the
    /// pan and tilt range.
    pub size: f32,
    /// Time for one pass along the shape.
    pub cycle: Duration,
}

/// Pan and tilt in percent at `elapsed` after the start of `movement`
/// around `centre` (pan, tilt in percent). A shape that reaches beyond the
/// range stays at its end instead of jumping to the other side.
// @req FR-017
pub fn position(movement: &Movement, centre: (f32, f32), elapsed: Duration) -> (f32, f32) {
    let cycle = movement.cycle.as_secs_f64();
    if cycle <= 0.0 {
        return centre;
    }
    let angle = (elapsed.as_secs_f64() % cycle / cycle * std::f64::consts::TAU) as f32;
    let size = movement.size;
    let (pan, tilt) = match movement.shape {
        Shape::Circle => (size * angle.cos(), size * angle.sin()),
        Shape::FigureEight => (size * angle.sin(), size / 2.0 * (2.0 * angle).sin()),
        Shape::Line => (size * angle.sin(), 0.0),
    };
    (
        (centre.0 + pan).clamp(0.0, 100.0),
        (centre.1 + tilt).clamp(0.0, 100.0),
    )
}
