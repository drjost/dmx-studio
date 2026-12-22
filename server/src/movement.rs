//! Shapes that moving heads follow (architecture: building block `engine`).

use std::time::Duration;

/// The path of a movement animation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
/// around `centre` (pan, tilt in percent).
pub fn position(movement: &Movement, centre: (f32, f32), elapsed: Duration) -> (f32, f32) {
    let _ = (movement, elapsed);
    centre
}
