//! The geometry of a Path's line: smoothing its points, snapping a segment's angle, and
//! whether a segment passes through a box.

use crate::geometry::{Point, Rect};
use crate::river::{catmull_rom, mirror};

use super::PathPoint;

/// About how far apart, in Canvas units, the smoothed line's points are.
const STEP: f64 = 4.0;

/// The most points a smoothed line has; longer Paths spread them out.
const MAX_SAMPLES: usize = 8192;

/// The smoothed line through `points`, which must be valid (see `Path::problem`). Every
/// point placed is on the line exactly; a straight segment is just its two ends.
pub(super) fn smoothed(points: &[PathPoint], closed: bool) -> Vec<Point> {
    let positions: Vec<Point> = points.iter().map(|p| p.position).collect();
    let count = positions.len();
    let last = count - 1;
    // Around a closed Path the neighbours wrap; past the ends of an open one, mirror the
    // neighbouring point, so the curve leaves the ends straight.
    let at = |i: isize| -> Point {
        if closed {
            positions[i.rem_euclid(count as isize) as usize]
        } else if i < 0 {
            mirror(positions[0], positions[1])
        } else if i as usize > last {
            mirror(positions[last], positions[last - 1])
        } else {
            positions[i as usize]
        }
    };
    let segments = if closed { count } else { last };
    let steps: Vec<usize> = (0..segments)
        .map(|i| {
            let end = (i + 1) % count;
            if points[end].straight {
                1
            } else {
                (distance(positions[i], positions[end]) / STEP)
                    .ceil()
                    .max(1.0) as usize
            }
        })
        .collect();
    let thin = steps.iter().sum::<usize>().div_ceil(MAX_SAMPLES).max(1);
    let mut line = Vec::new();
    for (segment, &n) in steps.iter().enumerate() {
        let i = segment as isize;
        let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        line.push(p1);
        for k in 1..n.div_ceil(thin).max(1) {
            let u = k as f64 / n.div_ceil(thin) as f64;
            line.push(catmull_rom(p0, p1, p2, p3, u));
        }
    }
    line.push(if closed {
        positions[0]
    } else {
        positions[last]
    });
    line
}

/// `to`, turned about `from` to the nearest multiple of `step` degrees (0 pointing right,
/// increasing clockwise on the Canvas), at the same distance: how a segment's angle snaps
/// while it is drawn. A `step` that is not positive and finite leaves `to` as it is.
pub fn snap_angle(from: Point, to: Point, step: f64) -> Point {
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    let length = (dx * dx + dy * dy).sqrt();
    if !(step.is_finite() && step > 0.0) || length == 0.0 {
        return to;
    }
    let step = step.to_radians();
    let angle = (dy.atan2(dx) / step).round() * step;
    [
        from[0] + length * angle.cos(),
        from[1] + length * angle.sin(),
    ]
}

/// Whether the segment from `a` to `b` touches `rect`.
pub(super) fn segment_meets(a: Point, b: Point, rect: &Rect) -> bool {
    // Liang-Barsky: clip the segment's parameter range to each side of the box in turn.
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let mut range = (0.0_f64, 1.0_f64);
    let sides = [
        (-dx, a[0] - rect.min[0]),
        (dx, rect.max[0] - a[0]),
        (-dy, a[1] - rect.min[1]),
        (dy, rect.max[1] - a[1]),
    ];
    for (p, q) in sides {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                range.0 = range.0.max(t);
            } else {
                range.1 = range.1.min(t);
            }
            if range.0 > range.1 {
                return false;
            }
        }
    }
    true
}

pub(super) fn distance(a: Point, b: Point) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    (dx * dx + dy * dy).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Point, b: Point) -> bool {
        distance(a, b) < 1e-9
    }

    #[test]
    fn an_angle_snaps_to_the_nearest_step_at_the_same_distance() {
        let snapped = snap_angle([0.0, 0.0], [10.0, 1.0], 15.0);
        assert!(close(snapped, [101.0_f64.sqrt(), 0.0]), "{snapped:?}");

        let diagonal = snap_angle([10.0, 10.0], [20.0, 19.0], 45.0);
        let side = 181.0_f64.sqrt() / 2.0_f64.sqrt();
        assert!(close(diagonal, [10.0 + side, 10.0 + side]), "{diagonal:?}");

        let up = snap_angle([0.0, 0.0], [1.0, -30.0], 90.0);
        assert!(close(up, [0.0, -901.0_f64.sqrt()]), "{up:?}");
    }

    #[test]
    fn a_bad_step_or_no_length_leaves_the_point() {
        assert_eq!(snap_angle([0.0, 0.0], [3.0, 1.0], 0.0), [3.0, 1.0]);
        assert_eq!(snap_angle([0.0, 0.0], [3.0, 1.0], f64::NAN), [3.0, 1.0]);
        assert_eq!(snap_angle([2.0, 2.0], [2.0, 2.0], 15.0), [2.0, 2.0]);
    }

    #[test]
    fn a_segment_meets_a_box_it_crosses_or_ends_in() {
        let rect = Rect {
            min: [0.0, 0.0],
            max: [10.0, 10.0],
        };
        assert!(segment_meets([5.0, 5.0], [50.0, 50.0], &rect));
        assert!(segment_meets([-5.0, 5.0], [15.0, 5.0], &rect));
        assert!(!segment_meets([-5.0, 12.0], [15.0, 12.0], &rect));
        assert!(!segment_meets([12.0, -5.0], [30.0, 5.0], &rect));
        assert!(segment_meets([10.0, 10.0], [20.0, 20.0], &rect));
    }

    #[test]
    fn smoothed_points_are_about_a_step_apart() {
        let points = [PathPoint::new([0.0, 0.0]), PathPoint::new([40.0, 0.0])];
        let line = smoothed(&points, false);
        assert_eq!(line.len(), 11);
        assert!(close(line[1], [4.0, 0.0]), "{:?}", line[1]);
    }
}
