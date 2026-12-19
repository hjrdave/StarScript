//! Drawing node-edit mode over the Canvas.

use eframe::egui;
use starscript_core::{NodeRef, Point};
use starscript_render::View;

use super::super::{EDGE_GRAB, NODE_GRAB, ToolState};
use super::hit::{Edited, NodeHit, hit_outline};
use crate::editor::Editor;

/// Past this many nodes in view, unselected ones are thinned out so the Canvas stays legible
/// and responsive.
const MAX_DRAWN_NODES: usize = 3000;

/// Draws the outline being edited, its nodes (those in view, thinned when crowded) and a
/// box-select in progress. A Path's own line is left as drawn, and its points show as
/// circles, or diamonds where the segment to them is straight.
pub(crate) fn paint_nodes(
    painter: &egui::Painter,
    editor: &Editor,
    view: &View,
    state: &ToolState,
    origin: egui::Pos2,
    hover: Option<egui::Pos2>,
    ppp: f64,
) {
    let (Some(edit), Some(edited)) = (editor.node_edit(), Edited::of(editor)) else {
        return;
    };
    let path = editor.edited_path();
    let to_screen = |p: Point| crate::handles::to_screen(view, origin, ppp, p);
    let view_area = painter.clip_rect().expand(24.0);
    let select = crate::theme::palette(painter.ctx()).select;
    let line = egui::Stroke::new(1.5, select);

    let mut visible: Vec<(NodeRef, egui::Pos2)> = Vec::new();
    for (part, polygon) in edited.nodes.0.iter().enumerate() {
        for (ring_number, ring) in polygon.rings().enumerate() {
            let mut run: Vec<egui::Pos2> = Vec::new();
            let screen: Vec<egui::Pos2> = ring.iter().map(|&p| to_screen(p)).collect();
            let edges = edited.edges(screen.len());
            for (index, &a) in screen.iter().enumerate() {
                let b = screen[(index + 1) % screen.len()];
                if view_area.contains(a) {
                    visible.push((
                        NodeRef {
                            part,
                            ring: ring_number,
                            index,
                        },
                        a,
                    ));
                }
                if index >= edges || path.is_some() {
                    continue;
                }
                if view_area.intersects(egui::Rect::from_two_pos(a, b)) {
                    if run.is_empty() {
                        run.push(a);
                    }
                    run.push(b);
                } else if !run.is_empty() {
                    painter.add(egui::Shape::line(std::mem::take(&mut run), line));
                }
            }
            if !run.is_empty() {
                painter.add(egui::Shape::line(run, line));
            }
        }
    }
    let stride = visible.len().div_ceil(MAX_DRAWN_NODES).max(1);
    let hovered = hover.and_then(|pos| {
        let reach = NODE_GRAB as f32;
        visible
            .iter()
            .find(|(_, p)| p.distance(pos) <= reach)
            .map(|(node, _)| *node)
    });
    for (n, (node, pos)) in visible.iter().enumerate() {
        let selected = edit.nodes.contains(node);
        if !selected && hovered != Some(*node) && n % stride != 0 {
            continue;
        }
        let half = if selected || hovered == Some(*node) {
            4.5
        } else {
            3.0
        };
        let (fill, edge) = if selected {
            (select, egui::Color32::WHITE)
        } else {
            (egui::Color32::WHITE, select)
        };
        let stroke = egui::Stroke::new(1.0, edge);
        match path.map(|path| point_mark(path, node.index)) {
            Some(PointMark::Circle) => {
                painter.circle(*pos, half, fill, stroke);
            }
            Some(PointMark::Diamond) => {
                let r = half * std::f32::consts::SQRT_2;
                let corners = [
                    *pos + egui::vec2(0.0, -r),
                    *pos + egui::vec2(r, 0.0),
                    *pos + egui::vec2(0.0, r),
                    *pos + egui::vec2(-r, 0.0),
                ];
                painter.add(egui::Shape::convex_polygon(corners.to_vec(), fill, stroke));
            }
            None => {
                let rect = egui::Rect::from_center_size(*pos, egui::vec2(half * 2.0, half * 2.0));
                painter.rect_filled(rect, 1.0, fill);
                painter.rect_stroke(rect, 1.0, stroke, egui::StrokeKind::Middle);
            }
        }
    }
    // Clicking a Path's line, or double-clicking another edge, adds a node there: show where,
    // as a ghost + under the pointer.
    let per_point = ppp / view.zoom;
    if hovered.is_none()
        && state.node_drag.is_none()
        && state.marquee.is_none()
        && let Some(pos) = hover
        && let Some(on_edge) = {
            let local = pos - origin;
            let point = view.to_canvas([f64::from(local.x) * ppp, f64::from(local.y) * ppp]);
            match hit_outline(&edited, point, NODE_GRAB * per_point, EDGE_GRAB * per_point) {
                NodeHit::Edge(_, on_edge) => Some(on_edge),
                _ => None,
            }
        }
    {
        let at = to_screen(on_edge);
        painter.circle(
            at,
            5.0,
            select.gamma_multiply(0.35),
            egui::Stroke::new(1.0, select),
        );
        let arm = 2.5;
        let plus = egui::Stroke::new(1.25, egui::Color32::WHITE);
        painter.line_segment([at - egui::vec2(arm, 0.0), at + egui::vec2(arm, 0.0)], plus);
        painter.line_segment([at - egui::vec2(0.0, arm), at + egui::vec2(0.0, arm)], plus);
    }
    if let Some((a, b)) = state.marquee {
        let rect = egui::Rect::from_two_pos(to_screen(a), to_screen(b));
        painter.rect_filled(rect, 0.0, select.gamma_multiply(0.16));
        painter.rect_stroke(rect, 0.0, line, egui::StrokeKind::Middle);
    }
}

/// How a Path point is marked in node-edit mode.
#[derive(Debug, PartialEq, Eq)]
enum PointMark {
    Circle,
    /// The segment to the point is straight.
    Diamond,
}

/// The mark for point `index` of `path`. The first point of an open Path has no segment to
/// it, so it is always a circle.
fn point_mark(path: &starscript_core::Path, index: usize) -> PointMark {
    let has_segment = path.closed || index > 0;
    if has_segment && path.points.get(index).is_some_and(|p| p.straight) {
        PointMark::Diamond
    } else {
        PointMark::Circle
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use starscript_core::{Path, PathPoint};

    #[test]
    fn a_straight_points_mark_is_a_diamond() {
        let path = Path::new(vec![
            PathPoint::straight([0.0, 0.0]),
            PathPoint::new([10.0, 0.0]),
            PathPoint::straight([10.0, 10.0]),
        ]);
        assert_eq!(point_mark(&path, 1), PointMark::Circle);
        assert_eq!(point_mark(&path, 2), PointMark::Diamond);
        // Nothing runs to an open Path's first point.
        assert_eq!(point_mark(&path, 0), PointMark::Circle);
        assert_eq!(point_mark(&path.with_closed(true), 0), PointMark::Diamond);
    }
}
