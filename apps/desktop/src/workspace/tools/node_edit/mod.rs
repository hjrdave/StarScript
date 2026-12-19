//! Node-edit mode: moving, adding and removing the nodes of a Lake, or the points of a River
//! or Path. A Landmass has none: it is shaped with the Land Brush.

use eframe::egui;
use starscript_core::{Command, NodeRef, Path, Point};
use starscript_render::View;

use self::hit::{Edited, NodeHit, hit_outline};
use super::{CanvasFrame, EDGE_GRAB, NODE_GRAB, ToolState};
use crate::editor::{Editor, PointDrag, moved_points};

mod hit;
mod paint;

pub(super) use self::paint::paint_nodes;

/// A node drag in progress: where it began, and the outline's shape then. A Path's points
/// are moved by replacing the Path, so the drag keeps the Path as it was when it began.
pub(super) struct NodeDrag {
    start: Point,
    shape: Vec<usize>,
    path: Option<Path>,
}

/// Node-edit mode (double-click a Lake, River or Path): click a node to select it (Shift adds),
/// drag nodes to move them, drag empty space to box-select, double-click an edge to add a node,
/// Delete removes the selected nodes, and Escape or a click outside the shape leaves. Each
/// drag is one Undo step. On a Path, a single click on its line adds a point, Option-click
/// (Alt off macOS) on a point makes its segment straight or curved again, and while one point
/// is dragged Shift makes its segment straight and Option snaps the segment's angle.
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
        let edited = Edited::of(editor)?;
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
                        let path = editor.edited_path().cloned();
                        state.node_drag = Some(NodeDrag { start, shape, path });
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
                let command = match &drag.path {
                    Some(path) => {
                        let keys = PointDrag {
                            straight: input.shift,
                            snap: input.alt,
                        };
                        Command::SetPath {
                            id: edit.id,
                            path: Box::new(moved_points(path, &edit.nodes, offset, keys)),
                        }
                    }
                    None => Command::MoveNodes {
                        id: edit.id,
                        nodes: edit.nodes,
                        offset,
                    },
                };
                state.replace_held(editor, command);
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
        let hit = hit_at(editor, pos);
        click(editor, hit, input);
    }
    cursor
}

/// A click in node-edit mode that hit `hit`: selects nodes (Shift adds or removes), leaves
/// the mode outside the shape, and on a Path adds a point on its line or, with Option, flips
/// a point's segment between straight and curved.
fn click(editor: &mut Editor, hit: Option<NodeHit>, input: &CanvasFrame) {
    let shift = input.shift;
    let current = editor
        .node_edit()
        .map(|e| e.nodes.clone())
        .unwrap_or_default();
    let on_path = editor.edited_path().is_some();
    match hit {
        Some(NodeHit::Node(node)) if on_path && input.alt => {
            editor.toggle_point_straight(node);
            editor.select_nodes(vec![node]);
        }
        Some(NodeHit::Edge(edge, point)) if on_path => editor.insert_node(edge, point),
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
        assert!(editor.edited_is_river());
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

    /// An Editor in node-edit mode on a straight-lined Path through (0, 0), (100, 0) and
    /// (100, 100), closed or open.
    fn path_editor(closed: bool) -> Editor {
        use starscript_core::{Path, PathPoint};
        let mut editor = land_editor();
        let group = editor.map().children(None).first().copied();
        let id = Id::new();
        let path = Path::new(vec![
            PathPoint::straight([0.0, 0.0]),
            PathPoint::straight([100.0, 0.0]),
            PathPoint::straight([100.0, 100.0]),
        ])
        .with_closed(closed);
        assert!(
            editor
                .run(Command::CreatePath {
                    id,
                    parent: group,
                    index: None,
                    path: Box::new(path),
                })
                .is_ok()
        );
        assert!(editor.enter_node_edit(id));
        editor
    }

    fn path_points(editor: &Editor) -> Vec<starscript_core::PathPoint> {
        editor
            .edited_path()
            .map(|p| p.points.clone())
            .unwrap_or_default()
    }

    fn positions(editor: &Editor) -> Vec<Point> {
        path_points(editor).iter().map(|p| p.position).collect()
    }

    #[test]
    fn entering_node_edit_on_a_path_shows_its_points() {
        let editor = path_editor(false);
        assert_eq!(editor.edited_shape(), vec![3]);
        assert!(editor.edited_is_open());
        assert!(!path_editor(true).edited_is_open());
    }

    #[test]
    fn dragging_a_path_point_moves_it_in_one_step() {
        let mut editor = path_editor(false);
        let (view, mut state) = (view(), ToolState::default());
        node_edit_tool(&mut editor, &view, &mut state, &press(100.0, 0.0));
        node_edit_tool(&mut editor, &view, &mut state, &drag_to(110.0, 5.0));
        node_edit_tool(&mut editor, &view, &mut state, &drag_to(120.0, -30.0));
        node_edit_tool(&mut editor, &view, &mut state, &release(120.0, -30.0));
        assert_eq!(
            positions(&editor),
            vec![[0.0, 0.0], [120.0, -30.0], [100.0, 100.0]]
        );
        assert_eq!(editor.undo_label(), Some("Move Points"));
        editor.undo();
        assert_eq!(
            positions(&editor),
            vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0]]
        );
    }

    #[test]
    fn clicking_a_path_line_adds_a_point_there() {
        let mut editor = path_editor(false);
        let (view, mut state) = (view(), ToolState::default());
        node_edit_tool(&mut editor, &view, &mut state, &click_at(50.0, 1.0));
        assert_eq!(
            positions(&editor),
            vec![[0.0, 0.0], [50.0, 0.0], [100.0, 0.0], [100.0, 100.0]]
        );
        assert!(
            path_points(&editor)[1].straight,
            "the segment stays straight"
        );
        assert_eq!(
            selected_nodes(&editor).len(),
            1,
            "the new point is selected"
        );
        assert_eq!(editor.undo_label(), Some("Add Point"));
    }

    #[test]
    fn a_closed_paths_closing_edge_takes_a_point() {
        let mut editor = path_editor(true);
        let (view, mut state) = (view(), ToolState::default());
        // On the line from (100, 100) back to (0, 0).
        node_edit_tool(&mut editor, &view, &mut state, &click_at(50.0, 50.0));
        assert_eq!(
            positions(&editor),
            vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [50.0, 50.0]]
        );
    }

    #[test]
    fn an_open_path_has_no_closing_edge() {
        let mut editor = path_editor(false);
        let (view, mut state) = (view(), ToolState::default());
        node_edit_tool(&mut editor, &view, &mut state, &click_at(50.0, 50.0));
        assert_ne!(editor.undo_label(), Some("Add Point"));
        assert!(editor.node_edit().is_none(), "a click off the Path leaves");
    }

    #[test]
    fn deleting_path_points_keeps_two_or_three_when_closed() {
        let mut editor = path_editor(false);
        editor.select_nodes(vec![node(1)]);
        editor.delete_selected_nodes();
        assert_eq!(positions(&editor), vec![[0.0, 0.0], [100.0, 100.0]]);
        assert_eq!(editor.undo_label(), Some("Delete Points"));
        editor.select_nodes(vec![node(0)]);
        editor.delete_selected_nodes();
        assert_eq!(path_points(&editor).len(), 2);
        assert!(editor.notice().is_some_and(|notice| notice.is_error()));

        let mut closed = path_editor(true);
        closed.select_nodes(vec![node(1)]);
        closed.delete_selected_nodes();
        assert_eq!(path_points(&closed).len(), 3);
        assert!(closed.notice().is_some_and(|notice| notice.is_error()));
    }

    #[test]
    fn option_clicking_a_path_point_flips_its_segment() {
        let mut editor = path_editor(false);
        let (view, mut state) = (view(), ToolState::default());
        let option_click = CanvasFrame {
            alt: true,
            ..click_at(100.0, 0.0)
        };
        node_edit_tool(&mut editor, &view, &mut state, &option_click);
        assert!(!path_points(&editor)[1].straight);
        assert_eq!(editor.undo_label(), Some("Curve Segment"));
        node_edit_tool(&mut editor, &view, &mut state, &option_click);
        assert!(path_points(&editor)[1].straight);
        assert_eq!(editor.undo_label(), Some("Straighten Segment"));
        assert_eq!(selected_nodes(&editor), vec![node(1)]);
    }

    #[test]
    fn option_snaps_a_dragged_path_points_angle() {
        let mut editor = path_editor(false);
        let (view, mut state) = (view(), ToolState::default());
        node_edit_tool(&mut editor, &view, &mut state, &press(100.0, 100.0));
        let option_drag = CanvasFrame {
            alt: true,
            ..drag_to(103.0, 150.0)
        };
        node_edit_tool(&mut editor, &view, &mut state, &option_drag);
        node_edit_tool(&mut editor, &view, &mut state, &release(103.0, 150.0));
        let [x, _] = positions(&editor)[2];
        assert!((x - 100.0).abs() < 1e-9, "snapped straight down, x was {x}");
    }

    fn node(index: usize) -> NodeRef {
        NodeRef {
            part: 0,
            ring: 0,
            index,
        }
    }
}
