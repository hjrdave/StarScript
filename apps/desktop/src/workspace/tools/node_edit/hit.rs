//! Where the pointer is in the nodes being edited: on a node, on an edge, inside or outside.

use std::borrow::Cow;

use starscript_core::{MultiPolygon, NodeRef, Point};

use crate::editor::Editor;

/// Where the pointer is in an outline being edited.
pub(super) enum NodeHit {
    Node(NodeRef),
    /// On an edge: the edge's first node, and the nearest point on it.
    Edge(NodeRef, Point),
    Inside,
    Outside,
}

/// The nodes being edited, as [`Editor::edited_outline`] gives them, and what a hit test
/// needs to know about them.
pub(super) struct Edited<'a> {
    pub(super) nodes: Cow<'a, MultiPolygon>,
    /// A River's path or an open Path: no edge runs from its last point back to its first.
    pub(super) open: bool,
    /// What counts as inside: the outline, which for a River is generated from its path. A
    /// Path has no inside.
    pub(super) area: Option<&'a MultiPolygon>,
    /// A Path's drawn line, one polyline per edge ([`Editor::edited_path_segments`]): the
    /// edges follow it instead of running straight between the nodes.
    pub(super) segments: Option<Vec<Vec<Point>>>,
}

impl<'a> Edited<'a> {
    /// What `editor` is node-editing, if anything.
    pub(super) fn of(editor: &'a Editor) -> Option<Self> {
        Some(Self {
            nodes: editor.edited_outline()?,
            open: editor.edited_is_open(),
            area: editor.edited_area(),
            segments: editor.edited_path_segments(),
        })
    }

    /// The line edge `index` of `ring` runs along: a Path's drawn segment, or else the
    /// straight line from its node to the next.
    pub(super) fn edge_line(&self, ring: &[Point], index: usize) -> Cow<'_, [Point]> {
        match self.segments.as_ref().and_then(|s| s.get(index)) {
            Some(segment) => Cow::Borrowed(segment),
            None => Cow::Owned(vec![ring[index], ring[(index + 1) % ring.len()]]),
        }
    }

    /// The edges of a ring of `len` points, by the node each starts from.
    pub(super) fn edges(&self, len: usize) -> usize {
        if self.open {
            len.saturating_sub(1)
        } else {
            len
        }
    }
}

pub(super) fn hit_outline(
    edited: &Edited<'_>,
    point: Point,
    node_reach: f64,
    edge_reach: f64,
) -> NodeHit {
    let mut best_node: Option<(f64, NodeRef)> = None;
    let mut best_edge: Option<(f64, NodeRef, Point)> = None;
    for (part, polygon) in edited.nodes.0.iter().enumerate() {
        for (ring_number, ring) in polygon.rings().enumerate() {
            let edges = edited.edges(ring.len());
            for (index, &a) in ring.iter().enumerate() {
                let node = NodeRef {
                    part,
                    ring: ring_number,
                    index,
                };
                let d = (a[0] - point[0]).hypot(a[1] - point[1]);
                if d <= node_reach && best_node.is_none_or(|(best, _)| d < best) {
                    best_node = Some((d, node));
                }
                if index >= edges {
                    continue;
                }
                let Some((d, nearest)) = edited
                    .edge_line(ring, index)
                    .windows(2)
                    .map(|pair| nearest_on_segment(pair[0], pair[1], point))
                    .min_by(|x, y| x.0.total_cmp(&y.0))
                else {
                    continue;
                };
                if d <= edge_reach && best_edge.is_none_or(|(best, ..)| d < best) {
                    best_edge = Some((d, node, nearest));
                }
            }
        }
    }
    if let Some((_, node)) = best_node {
        NodeHit::Node(node)
    } else if let Some((_, edge, nearest)) = best_edge {
        NodeHit::Edge(edge, nearest)
    } else if edited.area.is_some_and(|area| area.contains(point)) {
        NodeHit::Inside
    } else {
        NodeHit::Outside
    }
}

pub(super) fn nearest_on_segment(a: Point, b: Point, p: Point) -> (f64, Point) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length_squared = dx * dx + dy * dy;
    let t = if length_squared == 0.0 {
        0.0
    } else {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length_squared).clamp(0.0, 1.0)
    };
    let nearest = [a[0] + t * dx, a[1] + t * dy];
    ((p[0] - nearest[0]).hypot(p[1] - nearest[1]), nearest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use starscript_core::Polygon;

    fn closed(outline: &MultiPolygon) -> Edited<'_> {
        Edited {
            nodes: Cow::Borrowed(outline),
            open: false,
            area: Some(outline),
            segments: None,
        }
    }

    fn outline() -> MultiPolygon {
        MultiPolygon(vec![Polygon {
            exterior: vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]],
            holes: Vec::new(),
        }])
    }

    #[test]
    fn hit_outline_finds_a_node_within_reach() {
        let hit = hit_outline(&closed(&outline()), [103.0, 2.0], 5.0, 5.0);
        let node = NodeRef {
            part: 0,
            ring: 0,
            index: 1,
        };
        assert!(matches!(hit, NodeHit::Node(found) if found == node));
    }

    #[test]
    fn hit_outline_prefers_a_node_over_an_edge() {
        // Within reach of both the corner and the two edges meeting there.
        let hit = hit_outline(&closed(&outline()), [1.0, 1.0], 5.0, 5.0);
        assert!(matches!(hit, NodeHit::Node(NodeRef { index: 0, .. })));
    }

    #[test]
    fn hit_outline_finds_the_nearest_point_on_an_edge() {
        match hit_outline(&closed(&outline()), [50.0, 3.0], 5.0, 5.0) {
            NodeHit::Edge(edge, nearest) => {
                assert_eq!(edge.index, 0);
                assert_eq!(nearest, [50.0, 0.0]);
            }
            _ => panic!("expected an edge hit"),
        }
    }

    #[test]
    fn hit_outline_checks_the_closing_edge() {
        match hit_outline(&closed(&outline()), [2.0, 50.0], 5.0, 5.0) {
            NodeHit::Edge(edge, nearest) => {
                assert_eq!(edge.index, 3);
                assert_eq!(nearest, [0.0, 50.0]);
            }
            _ => panic!("expected an edge hit"),
        }
    }

    #[test]
    fn hit_outline_tells_inside_from_outside() {
        let inside = hit_outline(&closed(&outline()), [50.0, 50.0], 5.0, 5.0);
        assert!(matches!(inside, NodeHit::Inside));
        let outside = hit_outline(&closed(&outline()), [150.0, 50.0], 5.0, 5.0);
        assert!(matches!(outside, NodeHit::Outside));
    }

    #[test]
    fn a_river_path_has_no_closing_edge() {
        let path = MultiPolygon(vec![Polygon {
            exterior: vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0]],
            holes: Vec::new(),
        }]);
        let open = Edited {
            open: true,
            ..closed(&path)
        };
        // On the line from the last point back to the first, which a River doesn't have.
        assert!(!matches!(
            hit_outline(&open, [50.0, 50.0], 5.0, 5.0),
            NodeHit::Edge(..)
        ));
        assert!(matches!(
            hit_outline(&closed(&path), [50.0, 50.0], 5.0, 5.0),
            NodeHit::Edge(..)
        ));
    }

    #[test]
    fn a_path_edge_follows_its_drawn_line_and_has_no_inside() {
        let nodes = MultiPolygon(vec![Polygon {
            exterior: vec![[0.0, 0.0], [100.0, 0.0]],
            holes: Vec::new(),
        }]);
        // The drawn line bows down to y = 40 between the two points.
        let path = Edited {
            open: true,
            area: None,
            segments: Some(vec![vec![[0.0, 0.0], [50.0, 40.0], [100.0, 0.0]]]),
            ..closed(&nodes)
        };
        match hit_outline(&path, [50.0, 43.0], 5.0, 5.0) {
            NodeHit::Edge(edge, nearest) => {
                assert_eq!(edge.index, 0);
                assert_eq!(nearest, [50.0, 40.0]);
            }
            _ => panic!("expected an edge hit"),
        }
        // Straight between the points is off the drawn line, and not inside anything.
        assert!(matches!(
            hit_outline(&path, [50.0, 1.0], 5.0, 5.0),
            NodeHit::Outside
        ));
    }

    #[test]
    fn nearest_on_segment_projects_onto_the_segment() {
        let (d, nearest) = nearest_on_segment([0.0, 0.0], [10.0, 0.0], [4.0, 3.0]);
        assert_eq!((d, nearest), (3.0, [4.0, 0.0]));
    }

    #[test]
    fn nearest_on_segment_clamps_to_the_ends() {
        let (d, nearest) = nearest_on_segment([0.0, 0.0], [10.0, 0.0], [-3.0, 4.0]);
        assert_eq!((d, nearest), (5.0, [0.0, 0.0]));
        let (d, nearest) = nearest_on_segment([0.0, 0.0], [10.0, 0.0], [13.0, 4.0]);
        assert_eq!((d, nearest), (5.0, [10.0, 0.0]));
    }

    #[test]
    fn nearest_on_segment_handles_a_zero_length_segment() {
        let (d, nearest) = nearest_on_segment([2.0, 2.0], [2.0, 2.0], [5.0, 6.0]);
        assert_eq!((d, nearest), (5.0, [2.0, 2.0]));
    }
}
