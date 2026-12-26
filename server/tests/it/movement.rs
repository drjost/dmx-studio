// Movement animations: shapes that moving heads follow (US-012).

use std::time::Duration;

use dmx_studio::movement::{Movement, Shape, position};

const CYCLE: Duration = Duration::from_secs(4);
const STEP: Duration = Duration::from_millis(10);

fn movement(shape: Shape, size: f32) -> Movement {
    Movement {
        shape,
        size,
        cycle: CYCLE,
    }
}

/// Positions of one cycle, one every `STEP`.
fn samples(movement: &Movement, centre: (f32, f32)) -> Vec<(f32, f32)> {
    let steps = (CYCLE.as_millis() / STEP.as_millis()) as u32;
    (0..steps)
        .map(|i| position(movement, centre, STEP * i))
        .collect()
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.05
}

fn assert_repeats_each_cycle(movement: &Movement, centre: (f32, f32)) {
    for i in [0u32, 37, 150, 333] {
        let t = STEP * i;
        let (now, later) = (
            position(movement, centre, t),
            position(movement, centre, t + CYCLE),
        );
        assert!(
            close(now.0, later.0) && close(now.1, later.1),
            "{now:?} one cycle later is {later:?}"
        );
    }
}

// @req US-012, FR-017
#[test]
fn a_circle_runs_around_the_point_with_the_set_size_and_speed() {
    let circle = movement(Shape::Circle, 10.0);
    let centre = (50.0, 40.0);

    for (pan, tilt) in samples(&circle, centre) {
        let distance = (pan - centre.0).hypot(tilt - centre.1);
        assert!(
            close(distance, 10.0),
            "({pan}, {tilt}) is {distance} from the point"
        );
    }
    assert_repeats_each_cycle(&circle, centre);
    for i in [0u32, 37, 150] {
        let t = STEP * i;
        let p = position(&circle, centre, t);
        let quarter = position(&circle, centre, t + CYCLE / 4);
        let half = position(&circle, centre, t + CYCLE / 2);
        let dot =
            (p.0 - centre.0) * (quarter.0 - centre.0) + (p.1 - centre.1) * (quarter.1 - centre.1);
        assert!(
            dot.abs() < 1.0,
            "a quarter cycle turns by 90 degrees: {p:?}, {quarter:?}"
        );
        assert!(
            close(half.0, 2.0 * centre.0 - p.0) && close(half.1, 2.0 * centre.1 - p.1),
            "half a cycle later the opposite side: {p:?}, {half:?}"
        );
    }
}

// @req US-012, FR-017
#[test]
fn a_figure_eight_crosses_the_point_and_reaches_the_set_size() {
    let eight = movement(Shape::FigureEight, 10.0);
    let centre = (50.0, 50.0);
    let points = samples(&eight, centre);

    let widest = points
        .iter()
        .map(|p| (p.0 - centre.0).abs())
        .fold(0.0, f32::max);
    let highest = points
        .iter()
        .map(|p| (p.1 - centre.1).abs())
        .fold(0.0, f32::max);
    let nearest = points
        .iter()
        .map(|p| (p.0 - centre.0).hypot(p.1 - centre.1))
        .fold(f32::MAX, f32::min);
    assert!(close(widest, 10.0), "reaches {widest} to the side");
    assert!(
        highest > 1.0 && highest <= 10.05,
        "reaches {highest} up and down"
    );
    assert!(nearest < 0.5, "comes within {nearest} of the point");
    assert_repeats_each_cycle(&eight, centre);
}

// @req US-012, FR-017
#[test]
fn a_line_sweeps_pan_through_the_point_with_the_set_size() {
    let line = movement(Shape::Line, 10.0);
    let centre = (50.0, 40.0);
    let points = samples(&line, centre);

    let right = points
        .iter()
        .map(|p| p.0 - centre.0)
        .fold(f32::MIN, f32::max);
    let left = points
        .iter()
        .map(|p| p.0 - centre.0)
        .fold(f32::MAX, f32::min);
    assert!(
        close(right, 10.0) && close(left, -10.0),
        "sweeps from {left} to {right}"
    );
    assert!(
        points.iter().all(|p| close(p.1, centre.1)),
        "tilt stays at the point"
    );
    assert_repeats_each_cycle(&line, centre);
}

// @req US-012, FR-017
#[test]
fn a_shape_beyond_the_range_stays_at_its_end_without_jumping() {
    for (shape, centre) in [(Shape::Circle, (95.0, 50.0)), (Shape::Line, (3.0, 50.0))] {
        let points = samples(&movement(shape, 10.0), centre);

        let highest = points.iter().map(|p| p.0).fold(f32::MIN, f32::max);
        let lowest = points.iter().map(|p| p.0).fold(f32::MAX, f32::min);
        assert!(
            (0.0..=100.0).contains(&lowest) && highest <= 100.0,
            "{shape:?} within the range"
        );
        let end = if centre.0 > 50.0 { highest } else { lowest };
        assert_eq!(
            end,
            if centre.0 > 50.0 { 100.0 } else { 0.0 },
            "{shape:?} reaches the end"
        );
        for pair in points.windows(2) {
            assert!(
                (pair[1].0 - pair[0].0).abs() < 1.0,
                "{shape:?} jumps from {:?} to {:?}",
                pair[0],
                pair[1]
            );
        }
    }
}
