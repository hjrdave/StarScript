//! Node-edit mode on a Path (ADR 0033): its points are the nodes, as one open or closed ring,
//! and every edit replaces the Path through `SetPath`, one Undo step per gesture.

use starscript_core::{Path, snap_angle};

use super::*;

/// The angle step, in degrees, that Option (Alt off macOS) snaps a dragged point's segment to,
/// as the Path tool snaps a segment it draws (#1205).
const PATH_SNAP_DEGREES: f64 = 15.0;

/// What the modifier keys do to a single Path point being dragged, as they do to a segment the
/// Path tool draws (#1205).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PointDrag {
    /// Shift: the segment to the point becomes straight.
    pub straight: bool,
    /// Option (Alt off macOS): the segment's angle snaps to [`PATH_SNAP_DEGREES`].
    pub snap: bool,
}

impl Editor {
    /// The Path in node-edit mode, if a Path is what is being edited.
    pub fn edited_path(&self) -> Option<&Path> {
        match self.session.map().node(self.node_edit.as_ref()?.id)? {
            Node::Object(object) => match &object.kind {
                ObjectKind::Path(path) => Some(path),
                _ => None,
            },
            Node::Group(_) => None,
        }
    }

    /// The drawn line of the Path in node-edit mode, cut at its points: one polyline per
    /// segment, the segment ending at point `i + 1` (or, closing a closed Path, at point 0) at
    /// index `i`. A click near one adds a point there.
    pub fn edited_path_segments(&self) -> Option<Vec<Vec<Point>>> {
        self.edited_path().map(segment_lines)
    }

    /// Makes the segment that ends at Path point `node` straight, or curved again, as Option-
    /// click does. One Undo step. The first point of an open Path has no segment, so nothing
    /// happens there.
    pub fn toggle_point_straight(&mut self, node: NodeRef) {
        let (Some(edit), Some(path)) = (self.node_edit.clone(), self.edited_path()) else {
            return;
        };
        let Some(point) = path.points.get(node.index) else {
            return;
        };
        if !path.closed && node.index == 0 {
            return;
        }
        let straight = !point.straight;
        let path = path.clone().with_straight(node.index, straight);
        let label = if straight {
            "Straighten Segment"
        } else {
            "Curve Segment"
        };
        self.set_edited_path(edit.id, path, label);
    }

    /// Adds a point to the Path being edited on the segment that starts at point `edge`, and
    /// selects it. One Undo step. A point added to a straight segment keeps both halves
    /// straight.
    pub(super) fn insert_path_point(&mut self, id: Id, edge: NodeRef, point: Point) {
        let Some(path) = self.edited_path() else {
            return;
        };
        let at = edge.index + 1;
        if at > path.points.len() {
            return;
        }
        let mut path = path.clone();
        let straight = path
            .points
            .get(at % path.points.len())
            .is_some_and(|p| p.straight);
        path.points.insert(
            at,
            starscript_core::PathPoint {
                position: point,
                straight,
            },
        );
        if self.set_edited_path(id, path, "Add Point") {
            self.select_nodes(vec![NodeRef { index: at, ..edge }]);
        }
    }

    /// Deletes the selected points of the Path being edited. One Undo step; refused if fewer
    /// than two would be left (three on a closed Path), as `Path::problem` requires.
    pub(super) fn delete_path_points(&mut self, id: Id, nodes: &[NodeRef]) {
        let Some(path) = self.edited_path() else {
            return;
        };
        let mut kept = path.clone();
        let mut index = 0;
        kept.points.retain(|_| {
            let keep = !nodes.iter().any(|n| n.index == index);
            index += 1;
            keep
        });
        let fewest = if path.closed { 3 } else { 2 };
        if kept.points.len() < fewest {
            self.error(if path.closed {
                "A closed Path needs at least three points"
            } else {
                "A Path needs at least two points"
            });
            return;
        }
        let count = path.points.len() - kept.points.len();
        if self.set_edited_path(id, kept, "Delete Points") {
            self.select_nodes(Vec::new());
            self.info_with_undo(match count {
                1 => "Deleted 1 point".to_string(),
                n => format!("Deleted {n} points"),
            });
        }
    }

    /// Replaces the Path `id` with `path` as one Undo step named `label`, and says whether it
    /// did.
    fn set_edited_path(&mut self, id: Id, path: Path, label: &str) -> bool {
        let done = self.in_gesture(label, |g| {
            if g.run(Command::SetPath {
                id,
                path: Box::new(path),
            }) {
                Ok(())
            } else {
                Err(())
            }
        });
        matches!(done, Some(Ok(())))
    }
}

/// `path` with the points `nodes` names moved by `offset`. With one point dragged, `drag`'s
/// modifiers apply to it: its segment made straight, or its angle snapped about the point
/// before it (the point after, for the first point of an open Path).
pub fn moved_points(path: &Path, nodes: &[NodeRef], offset: Point, drag: PointDrag) -> Path {
    let mut moved = path.clone();
    for node in nodes {
        if let Some(point) = moved.points.get_mut(node.index) {
            point.position = [point.position[0] + offset[0], point.position[1] + offset[1]];
        }
    }
    if let [node] = nodes
        && node.index < moved.points.len()
    {
        let index = node.index;
        let count = moved.points.len();
        let anchor = match index {
            0 if moved.closed => Some(count - 1),
            0 => (count > 1).then_some(1),
            i => Some(i - 1),
        };
        if drag.snap
            && let Some(anchor) = anchor
        {
            let from = moved.points[anchor].position;
            let to = moved.points[index].position;
            moved.points[index].position = snap_angle(from, to, PATH_SNAP_DEGREES);
        }
        if drag.straight {
            moved.points[index].straight = true;
        }
    }
    moved
}

/// `path`'s drawn line cut into one polyline per segment. Every point placed lies on the line
/// exactly, in order, which is where it is cut.
fn segment_lines(path: &Path) -> Vec<Vec<Point>> {
    let line = path.line();
    let count = path.points.len();
    let segments = if path.closed {
        count
    } else {
        count.saturating_sub(1)
    };
    if line.is_empty() {
        return Vec::new();
    }
    // Where each point placed falls on the line, searching on from the one before.
    let mut starts = Vec::with_capacity(count + 1);
    let mut from = 0;
    for point in &path.points {
        let found = line[from..]
            .iter()
            .position(|p| *p == point.position)
            .map_or(from, |i| from + i);
        starts.push(found);
        from = (found + 1).min(line.len() - 1);
    }
    starts.push(line.len() - 1);
    (0..segments)
        .map(|i| {
            let (a, b) = (starts[i], starts[i + 1].max(starts[i]));
            let mut segment = line[a..=b].to_vec();
            if segment.len() < 2 {
                // Two points in one place: a segment of no length.
                segment.push(line[a]);
            }
            segment
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use starscript_core::PathPoint;

    fn node(index: usize) -> NodeRef {
        NodeRef {
            part: 0,
            ring: 0,
            index,
        }
    }

    fn zigzag(closed: bool) -> Path {
        Path::new(vec![
            PathPoint::new([0.0, 0.0]),
            PathPoint::new([100.0, 0.0]),
            PathPoint::straight([100.0, 100.0]),
        ])
        .with_closed(closed)
    }

    #[test]
    fn segments_run_from_each_point_to_the_next() {
        let path = zigzag(false);
        let segments = segment_lines(&path);
        assert_eq!(segments.len(), 2);
        assert_eq!(segments[0].first(), Some(&[0.0, 0.0]));
        assert_eq!(segments[0].last(), Some(&[100.0, 0.0]));
        assert!(segments[0].len() > 2, "a curved segment has many points");
        assert_eq!(segments[1], vec![[100.0, 0.0], [100.0, 100.0]]);
    }

    #[test]
    fn a_closed_path_has_a_segment_back_to_its_first_point() {
        let segments = segment_lines(&zigzag(true));
        assert_eq!(segments.len(), 3);
        assert_eq!(segments[2].first(), Some(&[100.0, 100.0]));
        assert_eq!(segments[2].last(), Some(&[0.0, 0.0]));
    }

    #[test]
    fn option_snaps_a_dragged_point_about_the_one_before() {
        let path = zigzag(false);
        let drag = PointDrag {
            snap: true,
            ..PointDrag::default()
        };
        // From (100, 0), a point dragged to (98, 50) snaps to straight down.
        let moved = moved_points(&path, &[node(2)], [-2.0, -50.0], drag);
        let [x, y] = moved.points[2].position;
        assert!((x - 100.0).abs() < 1e-9, "x was {x}");
        assert!((y - 50.04).abs() < 0.01, "y was {y}");
    }

    #[test]
    fn shift_makes_a_dragged_points_segment_straight() {
        let drag = PointDrag {
            straight: true,
            ..PointDrag::default()
        };
        let moved = moved_points(&zigzag(false), &[node(1)], [0.0, 10.0], drag);
        assert!(moved.points[1].straight);
        assert_eq!(moved.points[1].position, [100.0, 10.0]);
    }

    #[test]
    fn modifiers_only_apply_to_one_dragged_point() {
        let drag = PointDrag {
            straight: true,
            snap: true,
        };
        let moved = moved_points(&zigzag(false), &[node(0), node(1)], [3.0, 7.0], drag);
        assert_eq!(moved.points[0].position, [3.0, 7.0]);
        assert_eq!(moved.points[1].position, [103.0, 7.0]);
        assert!(!moved.points[1].straight);
    }
}
