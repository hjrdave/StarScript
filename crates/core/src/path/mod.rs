//! Paths: roads, trails, sea routes and borders (ADR 0033). A Path stores the points placed and
//! its Path style; the curve drawn through them is generated with the River's smoothing.

mod line;
mod style;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::extra::Extra;
use crate::geometry::{Point, Rect};
use crate::id::Id;
use crate::map::Map;
use crate::node::{Node, Object, ObjectKind};

pub use line::snap_angle;
pub use style::{MAX_PATH_WIDTH, MIN_PATH_WIDTH, PathPattern, PathStroke, PathStyle};

/// The most points a Path can have.
pub const MAX_PATH_POINTS: usize = 4096;

/// One point of a Path.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct PathPoint {
    /// Where the Path passes, in Canvas units.
    pub position: Point,
    /// Whether the Path runs to this point in a straight line from the point before, instead
    /// of curving.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub straight: bool,
}

impl PathPoint {
    /// A point at `position`, reached through a curve.
    pub fn new(position: Point) -> Self {
        Self {
            position,
            straight: false,
        }
    }

    /// A point at `position`, reached in a straight line.
    pub fn straight(position: Point) -> Self {
        Self {
            position,
            straight: true,
        }
    }
}

/// A line through points, smoothed into a curve and drawn in a Path style. An open Path runs
/// from its first point to its last; a closed one, such as a border, joins the last to the
/// first.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Path {
    /// The points in order.
    pub points: Vec<PathPoint>,
    /// Whether the last point joins back to the first.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    /// How the line is drawn.
    #[serde(default)]
    pub style: PathStyle,
    /// Fields from a newer file format that this version keeps without reading.
    #[serde(flatten)]
    pub extra: Extra,
}

impl Path {
    /// An open Path through `points` in the default Path style.
    pub fn new(points: Vec<PathPoint>) -> Self {
        Self {
            points,
            closed: false,
            style: PathStyle::default(),
            extra: Extra::new(),
        }
    }

    /// This Path, closed or opened.
    pub fn with_closed(self, closed: bool) -> Self {
        Self { closed, ..self }
    }

    /// This Path in `style`.
    pub fn with_style(self, style: PathStyle) -> Self {
        Self { style, ..self }
    }

    /// This Path with the segment that ends at point `index` made straight (or curved again).
    /// On a closed Path, index 0 is the segment that joins the last point to the first. An
    /// `index` past the last point changes nothing.
    pub fn with_straight(mut self, index: usize, straight: bool) -> Self {
        if let Some(point) = self.points.get_mut(index) {
            point.straight = straight;
        }
        self
    }

    /// This Path moved by `offset`.
    pub fn translated(&self, offset: Point) -> Self {
        let mut moved = self.clone();
        for point in &mut moved.points {
            point.position = [point.position[0] + offset[0], point.position[1] + offset[1]];
        }
        moved
    }

    /// The smoothed line the Path is drawn along: a centripetal Catmull-Rom curve through
    /// every point (as a River's, ADR 0012), with straight segments kept straight. A closed
    /// Path's line ends where it starts. Empty when the Path has a [`Path::problem`].
    pub fn line(&self) -> Vec<Point> {
        if self.problem().is_some() {
            return Vec::new();
        }
        line::smoothed(&self.points, self.closed)
    }

    /// How long the smoothed line is, in Canvas units: the length the Path style's dashes
    /// and dots are laid along.
    pub fn length(&self) -> f64 {
        self.line()
            .windows(2)
            .map(|pair| line::distance(pair[0], pair[1]))
            .sum()
    }

    /// The box around the smoothed line, widened by half the stroke width.
    pub fn bounds(&self) -> Option<Rect> {
        Rect::around(self.line()).map(|rect| self.widened(&rect))
    }

    /// Whether the drawn line passes through `rect`, counting half the stroke width.
    pub fn meets(&self, rect: &Rect) -> bool {
        let widened = self.widened(rect);
        self.line()
            .windows(2)
            .any(|pair| line::segment_meets(pair[0], pair[1], &widened))
    }

    /// `rect` grown by half the stroke width on every side.
    fn widened(&self, rect: &Rect) -> Rect {
        let half = self.style.width / 2.0;
        Rect {
            min: [rect.min[0] - half, rect.min[1] - half],
            max: [rect.max[0] + half, rect.max[1] + half],
        }
    }

    /// Why this cannot be a Path, if it cannot: it needs two to [`MAX_PATH_POINTS`] points
    /// (three when closed) with finite positions that are not all in one place, and a valid
    /// Path style.
    pub fn problem(&self) -> Option<String> {
        let points = &self.points;
        let fewest = if self.closed { 3 } else { 2 };
        if points.len() < fewest {
            return Some(if self.closed {
                "a closed Path needs at least three points".into()
            } else {
                "a Path needs at least two points".into()
            });
        }
        if points.len() > MAX_PATH_POINTS {
            return Some(format!("a Path can have at most {MAX_PATH_POINTS} points"));
        }
        if let Some(point) = points
            .iter()
            .position(|p| p.position.iter().any(|v| !v.is_finite()))
        {
            return Some(format!("point {point} has a coordinate that is not finite"));
        }
        if points.iter().all(|p| p.position == points[0].position) {
            return Some("a Path's points cannot all be in one place".into());
        }
        self.style.problem()
    }
}

/// The unlocked Paths whose drawn line passes through `rect`, lowest in the draw order first:
/// what a select box picks.
pub fn paths_in_box(map: &Map, rect: &Rect) -> Vec<Id> {
    map.draw_order()
        .into_iter()
        .filter(|&id| !map.is_locked(id))
        .filter(|&id| match map.node(id) {
            Some(Node::Object(Object {
                kind: ObjectKind::Path(path),
                ..
            })) => path.meets(rect),
            _ => false,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zigzag() -> Path {
        Path::new(vec![
            PathPoint::new([0.0, 0.0]),
            PathPoint::new([100.0, 50.0]),
            PathPoint::new([200.0, 0.0]),
        ])
    }

    #[test]
    fn the_line_passes_through_every_point() {
        let line = zigzag().line();
        for point in zigzag().points {
            assert!(
                line.iter()
                    .any(|p| line::distance(*p, point.position) < 1e-9),
                "{point:?}"
            );
        }
        assert_eq!(line.first(), Some(&[0.0, 0.0]));
        assert_eq!(line.last(), Some(&[200.0, 0.0]));
    }

    #[test]
    fn a_smoothed_segment_curves_and_a_straight_one_does_not() {
        let curved = zigzag().line();
        // Between the points the curve bulges above the straight chord at x = 50.
        let near_middle = curved
            .iter()
            .min_by(|a, b| (a[0] - 50.0).abs().total_cmp(&(b[0] - 50.0).abs()))
            .copied()
            .unwrap();
        assert!(near_middle[1] > 25.5, "{near_middle:?}");

        let straight = zigzag().with_straight(1, true).line();
        let first_leg: Vec<Point> = straight
            .iter()
            .copied()
            .take_while(|p| p[0] <= 100.0)
            .collect();
        assert_eq!(first_leg, vec![[0.0, 0.0], [100.0, 50.0]]);
    }

    #[test]
    fn the_curve_between_points_has_the_expected_values() {
        // The points are evenly spaced, so the centripetal curve is the uniform one: halfway
        // along the first segment it bulges above the chord's (50, 25) to (50, 31.25).
        let line = zigzag().line();
        let halfway = line[14];
        assert!(line::distance(halfway, [50.0, 31.25]) < 1e-6, "{halfway:?}");
        assert_eq!(line.len(), 2 * 28 + 1);
    }

    #[test]
    fn a_closed_path_ends_where_it_starts() {
        let line = zigzag().with_closed(true).line();
        assert_eq!(line.first(), line.last());
        assert!(line.len() > 4);
    }

    #[test]
    fn a_two_point_path_is_a_straight_line() {
        let path = Path::new(vec![
            PathPoint::new([0.0, 0.0]),
            PathPoint::new([30.0, 40.0]),
        ]);
        assert!((path.length() - 50.0).abs() < 1e-9);
        for p in path.line() {
            assert!((p[0] * 4.0 - p[1] * 3.0).abs() < 1e-9, "{p:?}");
        }
    }

    #[test]
    fn problems_are_named() {
        let one = Path::new(vec![PathPoint::new([0.0, 0.0])]);
        assert!(one.problem().is_some());
        let stacked = Path::new(vec![PathPoint::new([1.0, 1.0]); 3]);
        assert!(stacked.problem().is_some());
        let two_closed = Path::new(vec![PathPoint::new([0.0, 0.0]), PathPoint::new([1.0, 0.0])])
            .with_closed(true);
        assert!(two_closed.problem().is_some());
        let infinite = Path::new(vec![
            PathPoint::new([0.0, 0.0]),
            PathPoint::new([f64::INFINITY, 0.0]),
        ]);
        assert!(infinite.problem().is_some());
        assert!(infinite.line().is_empty());
        assert_eq!(zigzag().problem(), None);
    }

    #[test]
    fn a_box_meets_a_path_only_where_its_line_passes() {
        let path = zigzag();
        let on_the_line = Rect {
            min: [95.0, 30.0],
            max: [105.0, 60.0],
        };
        assert!(path.meets(&on_the_line));
        // Inside the bounds but under the bend, where the line does not pass.
        let under_the_bend = Rect {
            min: [90.0, 0.0],
            max: [110.0, 10.0],
        };
        assert!(path.bounds().unwrap().contains([100.0, 5.0]));
        assert!(!path.meets(&under_the_bend));
        // A box crossed by a segment with no point inside it.
        let crossed = Rect {
            min: [-10.0, -1.0],
            max: [210.0, 1.0],
        };
        assert!(path.meets(&crossed));
    }
}
