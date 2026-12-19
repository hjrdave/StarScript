//! Node-edit mode: moving, adding and removing the nodes of a Lake, or the points of a River's
//! path. A Landmass has none: it is shaped with the Land Brush.

use eframe::egui;
use starscript_core::{Command, NodeRef, Point};
use starscript_render::View;

use self::hit::{Edited, NodeHit, hit_outline};
use super::{CanvasFrame, EDGE_GRAB, NODE_GRAB, ToolState};
use crate::editor::Editor;

mod hit;
mod paint;

pub(super) use self::paint::paint_nodes;

/// A node drag in progress: where it began, and the outline's shape then.
pub(super) struct NodeDrag {
    start: Point,
    shape: Vec<usize>,
}

/// Node-edit mode (double-click a Lake or River): click a node to select it (Shift adds),
/// drag nodes to move them, drag empty space to box-select, double-click an edge to add a node,
/// Delete removes the selected nodes, and Escape or a click outside the shape leaves. Each
/// drag is one Undo step.
pub(super) fn node_edit_tool(
    editor: &mut Editor,
    view: &View,
    state: &mut ToolState,
    input: &CanvasFrame,
) -> Option<egui::CursorIcon> {
    let shift = input.shift;
    let mut cursor = None;
    let per_point = input.pixels_per_point / view.zoom;
    let hit_at = |editor: &Editor, pos: egui::Pos2| {
        let point = input.canvas_point(view, pos);
        let (nodes, area) = (editor.edited_outline()?, editor.edited_area()?);
        let edited = Edited {
            nodes: &nodes,
            open: editor.edited_is_path(),
            area,
        };
        Some(hit_outline(
            &edited,
            point,
            NODE_GRAB * per_point,
            EDGE_GRAB * per_point,
        ))
    };

    if let Some(pos) = input.hover_pos
        && state.node_drag.is_none()
        && let Some(NodeHit::Node(_)) = hit_at(editor, pos)
    {
        cursor = Some(egui::CursorIcon::PointingHand);
    }

    // Drag: move nodes, or box-select.
    if input.drag_started && !editor.gesture_open() {
        let origin = input.press_origin.or(input.pointer_pos);
        if let Some(origin) = origin {
            let start = input.canvas_point(view, origin);
            match hit_at(editor, origin) {
                Some(NodeHit::Node(node)) => {
                    let mut nodes = editor
                        .node_edit()
                        .map(|e| e.nodes.clone())
                        .unwrap_or_default();
                    if !nodes.contains(&node) {
                        if shift {
                            nodes.push(node);
                        } else {
                            nodes = vec![node];
                        }
                        editor.select_nodes(nodes);
                    }
                    let shape = editor.edited_shape();
                    if state.begin_held(editor, super::ToolId::Select, "Move Points") {
                        state.node_drag = Some(NodeDrag { start, shape });
                    }
                }
                _ => state.marquee = Some((start, start)),
            }
        }
    }

    if input.dragging
        && let Some(pos) = input.pointer_pos
    {
        let point = input.canvas_point(view, pos);
        // Escape rolled the gesture back.
        if state.node_drag.is_some() && !state.holds_open(editor) {
            state.node_drag = None;
        }
        if let Some(drag) = &state.node_drag {
            if let Some(edit) = editor.node_edit().cloned() {
                let offset = [point[0] - drag.start[0], point[1] - drag.start[1]];
                state.replace_held(
                    editor,
                    Command::MoveNodes {
                        id: edit.id,
                        nodes: edit.nodes,
                        offset,
                    },
                );
            }
        } else if let Some((_, end)) = &mut state.marquee {
            *end = point;
        }
    }

    if input.drag_stopped {
        if let Some(drag) = state.node_drag.take() {
            state.end_held(editor);
            editor.keep_nodes_if_shape(&drag.shape);
        } else if let Some((a, b)) = state.marquee.take() {
            let (min, max) = (
                [a[0].min(b[0]), a[1].min(b[1])],
                [a[0].max(b[0]), a[1].max(b[1])],
            );
            let mut nodes = if shift {
                editor
                    .node_edit()
                    .map(|e| e.nodes.clone())
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            if let Some(outline) = editor.edited_outline() {
                for (part, polygon) in outline.0.iter().enumerate() {
                    for (ring_number, ring) in polygon.rings().enumerate() {
                        for (index, p) in ring.iter().enumerate() {
                            let node = NodeRef {
                                part,
                                ring: ring_number,
                                index,
                            };
                            if p[0] >= min[0]
                                && p[0] <= max[0]
                                && p[1] >= min[1]
                                && p[1] <= max[1]
                                && !nodes.contains(&node)
                            {
                                nodes.push(node);
                            }
                        }
                    }
                }
            }
            editor.select_nodes(nodes);
        }
    }

    if input.double_clicked
        && let Some(pos) = input.pointer_pos
        && let Some(NodeHit::Edge(edge, point)) = hit_at(editor, pos)
    {
        editor.insert_node(edge, point);
        return cursor;
    }

    if input.clicked
        && let Some(pos) = input.pointer_pos
    {
        let current = editor
            .node_edit()
            .map(|e| e.nodes.clone())
            .unwrap_or_default();
        match hit_at(editor, pos) {
            Some(NodeHit::Node(node)) if shift && current.contains(&node) => {
                editor.select_nodes(current.into_iter().filter(|&n| n != node).collect());
            }
            Some(NodeHit::Node(node)) if shift => {
                let mut nodes = current;
                nodes.push(node);
                editor.select_nodes(nodes);
            }
            Some(NodeHit::Node(node)) => editor.select_nodes(vec![node]),
            Some(NodeHit::Edge(..) | NodeHit::Inside) => {
                if !shift {
                    editor.select_nodes(Vec::new());
                }
            }
            Some(NodeHit::Outside) | None => editor.leave_node_edit(),
        }
    }
    cursor
}

#[cfg(test)]
mod tests {
    use super::super::test_util::*;
    use super::*;
    use starscript_core::{Id, MultiPolygon, Polygon};

    fn outline() -> MultiPolygon {
        MultiPolygon(vec![Polygon {
            exterior: vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]],
            holes: Vec::new(),
        }])
    }

    /// An Editor in node-edit mode on a Lake shaped like `outline()`.
    fn node_editor() -> Editor {
        let mut editor = land_editor();
        let group = editor.map().children(None).first().copied();
        let id = Id::new();
        assert!(
            editor
                .run(Command::CreateLake {
                    id,
                    parent: Some(group.unwrap_or_else(Id::new)),
                    index: None,
                    geometry: outline(),
                    fill: None,
                })
                .is_ok()
        );
        assert!(editor.enter_node_edit(id));
        editor
    }

    fn selected_nodes(editor: &Editor) -> Vec<NodeRef> {
        editor
            .node_edit()
            .map(|e| e.nodes.clone())
            .unwrap_or_default()
    }

    #[test]
    fn node_edit_click_selects_a_node_and_shift_adds_another() {
        let mut editor = node_editor();
        let (view, mut state) = (view(), ToolState::default());
        node_edit_tool(&mut editor, &view, &mut state, &click_at(100.0, 0.0));
        let first = NodeRef {
            part: 0,
            ring: 0,
            index: 1,
        };
        assert_eq!(selected_nodes(&editor), vec![first]);
        let shift_click = CanvasFrame {
            shift: true,
            ..click_at(100.0, 100.0)
        };
        node_edit_tool(&mut editor, &view, &mut state, &shift_click);
        assert_eq!(selected_nodes(&editor).len(), 2);
    }

    #[test]
    fn node_edit_click_outside_leaves_node_edit() {
        let mut editor = node_editor();
        let (view, mut state) = (view(), ToolState::default());
        node_edit_tool(&mut editor, &view, &mut state, &click_at(300.0, 300.0));
        assert!(editor.node_edit().is_none());
    }

    #[test]
    fn node_edit_double_click_on_an_edge_adds_a_node() {
        let mut editor = node_editor();
        let (view, mut state) = (view(), ToolState::default());
        let double = CanvasFrame {
            double_clicked: true,
            ..click_at(50.0, 1.0)
        };
        node_edit_tool(&mut editor, &view, &mut state, &double);
        assert_eq!(editor.edited_shape(), vec![5]);
    }

    #[test]
    fn node_edit_drag_moves_the_selected_node_in_one_step() {
        let mut editor = node_editor();
        let (view, mut state) = (view(), ToolState::default());
        node_edit_tool(&mut editor, &view, &mut state, &press(100.0, 0.0));
        node_edit_tool(&mut editor, &view, &mut state, &drag_to(120.0, 10.0));
        node_edit_tool(&mut editor, &view, &mut state, &release(120.0, 10.0));
        let moved = editor.edited_outline().map(|o| o.0[0].exterior[1]);
        assert_eq!(moved, Some([120.0, 10.0]));
    }

    #[test]
    fn node_edit_drag_on_empty_space_box_selects() {
        let mut editor = node_editor();
        let (view, mut state) = (view(), ToolState::default());
        node_edit_tool(&mut editor, &view, &mut state, &press(50.0, 50.0));
        node_edit_tool(&mut editor, &view, &mut state, &drag_to(150.0, 150.0));
        node_edit_tool(&mut editor, &view, &mut state, &release(150.0, 150.0));
        assert_eq!(selected_nodes(&editor).len(), 1);
    }

    #[test]
    fn node_edit_hover_over_a_node_asks_for_a_pointing_hand() {
        let mut editor = node_editor();
        let (view, mut state) = (view(), ToolState::default());
        let hover = |x, y| CanvasFrame {
            hovered: true,
            hover_pos: Some(at(x, y)),
            ..input()
        };
        let icon = node_edit_tool(&mut editor, &view, &mut state, &hover(2.0, 2.0));
        assert_eq!(icon, Some(egui::CursorIcon::PointingHand));
        let icon = node_edit_tool(&mut editor, &view, &mut state, &hover(50.0, 50.0));
        assert_eq!(icon, None);
    }

    /// An Editor in node-edit mode on a River from (0, 0) through (100, 0) to (100, 100).
    fn river_editor() -> Editor {
        use starscript_core::{River, RiverPoint};
        let mut editor = land_editor();
        let group = editor.map().children(None).first().copied();
        let id = Id::new();
        let river = River::new(vec![
            RiverPoint::new([0.0, 0.0], 6.0),
            RiverPoint::new([100.0, 0.0], 6.0),
            RiverPoint::new([100.0, 100.0], 12.0),
        ])
        .with_meander(0.0);
        assert!(
            editor
                .run(Command::CreateRiver {
                    id,
                    parent: Some(group.unwrap_or_else(Id::new)),
                    index: None,
                    river: Box::new(river),
                })
                .is_ok()
        );
        assert!(editor.enter_node_edit(id));
        editor
    }

    fn river_path(editor: &Editor) -> Vec<starscript_core::RiverPoint> {
        editor.selected_rivers()[0].1.path().to_vec()
    }

    #[test]
    fn dragging_a_river_point_moves_it() {
        let mut editor = river_editor();
        assert!(editor.edited_is_path());
        let (view, mut state) = (view(), ToolState::default());
        node_edit_tool(&mut editor, &view, &mut state, &press(100.0, 0.0));
        node_edit_tool(&mut editor, &view, &mut state, &drag_to(120.0, -30.0));
        node_edit_tool(&mut editor, &view, &mut state, &release(120.0, -30.0));
        assert_eq!(river_path(&editor)[1].position, [120.0, -30.0]);
        assert_eq!(editor.undo_label(), Some("Move Points"));
    }

    #[test]
    fn double_clicking_a_river_segment_adds_a_point_and_brackets_widen_it() {
        let mut editor = river_editor();
        let (view, mut state) = (view(), ToolState::default());
        let double = CanvasFrame {
            double_clicked: true,
            ..click_at(50.0, 1.0)
        };
        node_edit_tool(&mut editor, &view, &mut state, &double);
        let path = river_path(&editor);
        assert_eq!(path.len(), 4);
        assert_eq!(path[1].position, [50.0, 0.0]);
        assert_eq!(
            selected_nodes(&editor).len(),
            1,
            "the new point is selected"
        );
        editor.scale_selected_river_widths(2.0);
        assert_eq!(river_path(&editor)[1].width, 12.0);
    }

    #[test]
    fn stepping_the_seed_keeps_the_points() {
        let mut editor = river_editor();
        let before = editor.selected_rivers()[0].1.clone();
        editor.step_river_seeds(1);
        let after = editor.selected_rivers()[0].1.clone();
        assert_eq!(after.seed(), before.seed() + 1);
        assert_eq!(after.path(), before.path());
        assert_eq!(editor.undo_label(), Some("Edit River"));
    }
}
