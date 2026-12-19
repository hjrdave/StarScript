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
/// box-select in progress.
pub(crate) fn paint_nodes(
    painter: &egui::Painter,
    editor: &Editor,
    view: &View,
    state: &ToolState,
    origin: egui::Pos2,
    hover: Option<egui::Pos2>,
    ppp: f64,
) {
    let (Some(edit), Some(outline), Some(area)) = (
        editor.node_edit(),
        editor.edited_outline(),
        editor.edited_area(),
    ) else {
        return;
    };
    let edited = Edited {
        nodes: &outline,
        open: editor.edited_is_path(),
        area,
    };
    let to_screen = |p: Point| crate::handles::to_screen(view, origin, ppp, p);
    let view_area = painter.clip_rect().expand(24.0);
    let select = crate::theme::palette(painter.ctx()).select;
    let line = egui::Stroke::new(1.5, select);

    let mut visible: Vec<(NodeRef, egui::Pos2)> = Vec::new();
    for (part, polygon) in outline.0.iter().enumerate() {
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
                if index >= edges {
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
        let rect = egui::Rect::from_center_size(*pos, egui::vec2(half * 2.0, half * 2.0));
        let (fill, edge) = if selected {
            (select, egui::Color32::WHITE)
        } else {
            (egui::Color32::WHITE, select)
        };
        painter.rect_filled(rect, 1.0, fill);
        painter.rect_stroke(
            rect,
            1.0,
            egui::Stroke::new(1.0, edge),
            egui::StrokeKind::Middle,
        );
    }
    // Double-clicking an edge adds a node there: show where, as a ghost + under the pointer.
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
