//! The Path tool (#1205): roads, trails, sea routes and borders. Select mode selects a Path by
//! a click on its line and moves it with a drag; Draw mode places a new Path's points, as the
//! Water Brush's River mode places a River's; Edit Points mode edits the selected Path's points
//! through node-edit mode.

use eframe::egui;
use starscript_core::{Path, PathPoint, PathStyle, Point, snap_angle};
use starscript_render::View;

use super::cartography::Motion;
use super::drag::{follow_drag, grip_cursor, grip_under, start_drag};
use super::{CanvasFrame, NODE_GRAB, ToolState, shown_knobs};
use crate::editor::{Editor, PathMode};
use crate::handles::Bounds;

/// `path` after `motion`: each of its points moves, scales or turns; its width stays.
pub(super) fn moved_path(path: &Path, motion: &Motion) -> Path {
    let mut moved = path.clone();
    for point in &mut moved.points {
        point.position = motion.place(point.position);
    }
    moved
}

/// The angle step, in degrees, the erase modifier snaps a segment to.
const SNAP_DEGREES: f64 = 15.0;

/// A Path being drawn: its points so far.
#[derive(Default)]
pub(super) struct PathDraft {
    points: Vec<PathPoint>,
}

/// The Path tool, in its mode.
pub(super) fn path_tool(
    editor: &mut Editor,
    view: &View,
    state: &mut ToolState,
    input: &CanvasFrame,
) -> Option<egui::CursorIcon> {
    match editor.path_mode {
        PathMode::Select => select_mode(editor, view, state, input),
        PathMode::Draw => draw_mode(editor, view, state, input),
        PathMode::EditPoints => edit_points_mode(editor, view, state, input),
    }
}

/// Select mode: a click on a Path's line selects it, and on empty Canvas clears the
/// Selection. A drag on a Path or inside the selection's box moves it as one Undo step,
/// through the Select tool's drags, without leaving the tool. A double-click on a Path
/// switches to Edit Points on it.
fn select_mode(
    editor: &mut Editor,
    view: &View,
    state: &mut ToolState,
    input: &CanvasFrame,
) -> Option<egui::CursorIcon> {
    let bounds = Bounds::of_selection(editor);
    let knobs = shown_knobs(editor, input.show_bounds);
    let grip_at = |pos: egui::Pos2| grip_under(bounds, knobs, view, input, pos);
    let cursor = grip_cursor(state, input, &grip_at);
    if input.drag_started
        && !editor.gesture_open()
        && let Some(pos) = input.press_origin
    {
        let point = input.canvas_point(view, pos);
        let grip = grip_at(pos);
        if grip.is_some() || bounds.is_some_and(|b| b.contains(point)) {
            start_drag(editor, state, bounds, grip, point, false);
        } else if let Some(id) = editor.pick_path(point) {
            editor.pick_selection(vec![id]);
            let bounds = Bounds::of_selection(editor);
            start_drag(editor, state, bounds, None, point, false);
        }
    }
    follow_drag(editor, view, state, input);
    if let Some(pos) = input.pointer_pos {
        let hit = editor.pick_path(input.canvas_point(view, pos));
        if input.double_clicked {
            if let Some(id) = hit {
                editor.edit_path_points(id);
            }
        } else if input.clicked {
            editor.pick_selection(hit.into_iter().collect());
        }
    }
    cursor
}

/// Edit Points mode: node editing on the selected Path. A click on another Path's line
/// edits that one's points instead.
fn edit_points_mode(
    editor: &mut Editor,
    view: &View,
    state: &mut ToolState,
    input: &CanvasFrame,
) -> Option<egui::CursorIcon> {
    if (input.clicked || input.double_clicked)
        && let Some(pos) = input.pointer_pos
        && let Some(id) = editor.pick_path(input.canvas_point(view, pos))
        && editor.node_edit().is_none_or(|edit| edit.id != id)
    {
        editor.enter_node_edit(id);
        return None;
    }
    if editor.node_edit().is_some() {
        return super::node_edit::node_edit_tool(editor, view, state, input);
    }
    None
}

/// Draw mode: click to place a Path's points; double-click or Enter finishes it, and Escape
/// drops it. Shift makes the segment to the next point straight, and the erase modifier
/// (Option) snaps its angle to 15°. Clicking the first point again closes the Path. Finishing
/// is one Undo step.
fn draw_mode(
    editor: &mut Editor,
    view: &View,
    state: &mut ToolState,
    input: &CanvasFrame,
) -> Option<egui::CursorIcon> {
    let cursor = input.hovered.then_some(egui::CursorIcon::Crosshair);
    if std::mem::take(&mut editor.cancel_tool) {
        state.path = None;
        return cursor;
    }
    let reach = NODE_GRAB * input.pixels_per_point / view.zoom;
    let mut finish = input.enter;
    let mut closed = false;
    // The second click of a double-click that already finished starts nothing.
    let starts = !input.double_clicked || state.path.is_some();
    if (input.clicked || input.double_clicked)
        && starts
        && let Some(pos) = input.pointer_pos
    {
        let draft = state.path.get_or_insert_with(PathDraft::default);
        let position = input.canvas_point(view, pos);
        if draft.closes_at(position, reach) {
            // The closing segment runs into the first point, so Shift makes it straight.
            draft.points[0].straight = input.shift;
            closed = true;
            finish = true;
        } else {
            let point = next_point(draft, position, input.shift, input.alt);
            // The second click of a double-click lands on the point the first one placed.
            let repeat = draft
                .points
                .last()
                .is_some_and(|last| distance(last.position, point.position) <= reach);
            if !repeat {
                draft.points.push(point);
            }
            finish |= input.double_clicked;
        }
    }
    if finish && let Some(draft) = state.path.take() {
        if draft.points.len() < 2 {
            editor.info("A Path needs at least two points");
        } else {
            editor.finish_path(&draft.points, closed);
        }
    }
    cursor
}

impl PathDraft {
    /// Whether a click at `position` closes the Path: it lands on the first point, and there
    /// are enough points for a closed Path.
    fn closes_at(&self, position: Point, reach: f64) -> bool {
        self.points.len() >= 3 && distance(self.points[0].position, position) <= reach
    }
}

/// The point a click at the Canvas point `position` places after `draft`'s: straight with
/// `shift`, its angle from the last point snapped to 15° with `alt` (the erase modifier).
fn next_point(draft: &PathDraft, position: Point, shift: bool, alt: bool) -> PathPoint {
    let Some(last) = draft.points.last() else {
        return PathPoint::new(position);
    };
    let position = if alt {
        snap_angle(last.position, position, SNAP_DEGREES)
    } else {
        position
    };
    PathPoint {
        position,
        straight: shift,
    }
}

fn distance(a: Point, b: Point) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// Draws the Path being drawn in the style for the next Path, its pattern too: its line on to the pointer, as the next
/// click would place it, a square on each point, and "Click to close" by the first point
/// while the pointer is on it.
pub(super) fn paint_path(
    painter: &egui::Painter,
    editor: &Editor,
    view: &View,
    state: &ToolState,
    origin: egui::Pos2,
    hover: Option<egui::Pos2>,
    ppp: f64,
) {
    let Some(draft) = &state.path else {
        return;
    };
    let palette = crate::theme::palette(painter.ctx());
    let to_screen = |p: Point| crate::handles::to_screen(view, origin, ppp, p);
    let reach = NODE_GRAB * ppp / view.zoom;
    let modifiers = painter.ctx().input(|i| i.modifiers);
    let hover_position = hover.map(|pos| {
        let local = pos - origin;
        view.to_canvas([f64::from(local.x) * ppp, f64::from(local.y) * ppp])
    });
    let closing = hover_position.is_some_and(|p| draft.closes_at(p, reach));
    let hover_point = hover_position.map(|p| next_point(draft, p, modifiers.shift, modifiers.alt));
    let mut planned = draft.points.clone();
    if let Some(point) = hover_point.filter(|_| !closing) {
        planned.push(point);
    }
    let scale = (view.zoom / ppp) as f32;
    painter.extend(preview_line(
        &editor.path_style,
        planned,
        closing,
        to_screen,
        scale,
    ));
    for point in &draft.points {
        let rect = egui::Rect::from_center_size(to_screen(point.position), egui::vec2(6.0, 6.0));
        painter.rect_filled(rect, 0.0, palette.bg_panel);
        painter.rect_stroke(
            rect,
            0.0,
            egui::Stroke::new(1.5, palette.select),
            egui::StrokeKind::Middle,
        );
    }
    if closing && let Some(first) = draft.points.first() {
        let at = to_screen(first.position) + egui::vec2(10.0, -10.0);
        painter.text(
            at,
            egui::Align2::LEFT_BOTTOM,
            "Click to close",
            egui::FontId::proportional(crate::theme::CAPTION),
            palette.text_primary,
        );
    }
}

/// The line of the Path being drawn through `planned`, closed with `closing`, in `style` (the
/// style for the next Path) at 80% opacity: what the Path will look like once finished.
fn preview_line(
    style: &PathStyle,
    planned: Vec<PathPoint>,
    closing: bool,
    to_screen: impl Fn(Point) -> egui::Pos2,
    scale: f32,
) -> Vec<egui::Shape> {
    let color = egui::Color32::from_rgba_unmultiplied(
        style.color.r,
        style.color.g,
        style.color.b,
        style.color.a,
    )
    .gamma_multiply(0.8);
    let path = Path::new(planned)
        .with_closed(closing)
        .with_style(style.clone());
    crate::path_stroke::styled_line(&path, to_screen, scale, 1.0, color)
}

#[cfg(test)]
mod tests {
    use super::super::test_util::*;
    use super::super::{ToolId, frame_input};
    use super::*;
    use starscript_core::{Command, Id};

    fn enter_key() -> CanvasFrame {
        CanvasFrame {
            enter: true,
            ..input()
        }
    }

    fn double_click(x: f32, y: f32) -> CanvasFrame {
        CanvasFrame {
            double_clicked: true,
            ..click_at(x, y)
        }
    }

    /// The Path tool in Draw mode over an empty Map with a Group to draw into.
    fn drawing() -> (Editor, View, ToolState) {
        let mut editor = land_editor();
        editor.active_tool = ToolId::Path;
        editor.path_mode = PathMode::Draw;
        (editor, view(), ToolState::default())
    }

    fn run(editor: &mut Editor, view: &View, state: &mut ToolState, frame: &CanvasFrame) {
        frame_input(editor, &mut view.clone(), state, frame);
    }

    fn selected_path(editor: &Editor) -> Path {
        let &[id] = editor.selection() else {
            panic!("one Path is selected");
        };
        editor.path(id).cloned().expect("a Path")
    }

    #[test]
    fn clicks_then_enter_add_one_path_as_one_undo_step_and_select_it() {
        let (mut editor, view, mut state) = drawing();
        let group = editor.active_group();
        let before = editor.history_steps().1;
        for (x, y) in [(100.0, 100.0), (200.0, 150.0), (300.0, 120.0)] {
            run(&mut editor, &view, &mut state, &click_at(x, y));
        }
        assert!(editor.tool_busy, "Escape would drop the Path");
        run(&mut editor, &view, &mut state, &enter_key());
        assert!(state.path.is_none());
        assert_eq!(editor.history_steps().1, before + 1);
        assert_eq!(editor.undo_label(), Some("Add Path"));
        let path = selected_path(&editor);
        let points: Vec<Point> = path.points.iter().map(|p| p.position).collect();
        assert_eq!(points, [[100.0, 100.0], [200.0, 150.0], [300.0, 120.0]]);
        assert!(!path.closed);
        assert_eq!(
            path.style, editor.path_style,
            "the tool's style for the next Path"
        );
        let id = editor.selection()[0];
        assert_eq!(editor.map().parent(id), group);
        assert_eq!(editor.path_mode, PathMode::Draw, "the tool stays in Draw");
    }

    #[test]
    fn each_path_drawn_takes_the_style_for_the_next_path_and_leaves_it_for_the_one_after() {
        let (mut editor, view, mut state) = drawing();
        let border = PathStyle::picked("Border").expect("a preset");
        editor.path_style = border.clone();
        for _ in 0..2 {
            run(&mut editor, &view, &mut state, &click_at(100.0, 100.0));
            run(&mut editor, &view, &mut state, &click_at(200.0, 150.0));
            run(&mut editor, &view, &mut state, &enter_key());
            assert_eq!(selected_path(&editor).style, border);
            assert_eq!(editor.path_style, border);
        }
    }

    #[test]
    fn the_preview_draws_the_style_for_the_next_path() {
        let planned = vec![PathPoint::new([0.0, 0.0]), PathPoint::new([200.0, 0.0])];
        let at = |[x, y]: Point| egui::pos2(x as f32, y as f32);
        let solid = PathStyle::picked("Road").expect("a preset");
        let line = preview_line(&solid, planned.clone(), false, at, 1.0);
        let [egui::Shape::Path(stroke)] = line.as_slice() else {
            panic!("one line: {line:?}");
        };
        assert!((stroke.stroke.width - solid.width as f32).abs() < 1e-6);
        let dotted = PathStyle {
            pattern: starscript_core::PathPattern::Dotted,
            ..solid
        };
        let dots = preview_line(&dotted, planned, false, at, 1.0);
        assert!(dots.len() > 1);
        assert!(dots.iter().all(|s| matches!(s, egui::Shape::Circle(_))));
    }

    #[test]
    fn a_double_click_places_the_last_point_and_finishes() {
        let (mut editor, view, mut state) = drawing();
        run(&mut editor, &view, &mut state, &click_at(100.0, 100.0));
        run(&mut editor, &view, &mut state, &click_at(250.0, 100.0));
        run(&mut editor, &view, &mut state, &double_click(250.0, 100.0));
        assert!(state.path.is_none());
        assert_eq!(selected_path(&editor).points.len(), 2);
    }

    #[test]
    fn escape_drops_the_path_and_one_point_is_not_a_path() {
        let (mut editor, view, mut state) = drawing();
        let before = editor.history_steps().1;
        run(&mut editor, &view, &mut state, &click_at(100.0, 100.0));
        run(&mut editor, &view, &mut state, &click_at(200.0, 100.0));
        editor.cancel_tool = true;
        run(&mut editor, &view, &mut state, &input());
        assert!(state.path.is_none());
        assert!(!editor.tool_busy);
        run(&mut editor, &view, &mut state, &click_at(100.0, 100.0));
        run(&mut editor, &view, &mut state, &enter_key());
        assert_eq!(editor.history_steps().1, before);
        assert!(editor.selection().is_empty());
    }

    #[test]
    fn shift_makes_a_segment_straight_and_option_snaps_its_angle() {
        let (mut editor, view, mut state) = drawing();
        run(&mut editor, &view, &mut state, &click_at(100.0, 100.0));
        let shift = CanvasFrame {
            shift: true,
            ..click_at(200.0, 100.0)
        };
        run(&mut editor, &view, &mut state, &shift);
        // 100 across and 8 down from the last point snaps to level.
        let option = CanvasFrame {
            alt: true,
            ..click_at(300.0, 108.0)
        };
        run(&mut editor, &view, &mut state, &option);
        run(&mut editor, &view, &mut state, &enter_key());
        let path = selected_path(&editor);
        assert!(!path.points[0].straight);
        assert!(path.points[1].straight);
        assert!(!path.points[2].straight);
        let [x, y] = path.points[2].position;
        assert!((y - 100.0).abs() < 1e-9, "{y}");
        assert!((x - 300.0).abs() < 0.5, "{x}");
    }

    #[test]
    fn clicking_the_first_point_again_closes_the_path() {
        let (mut editor, view, mut state) = drawing();
        for (x, y) in [(100.0, 100.0), (200.0, 100.0), (150.0, 200.0)] {
            run(&mut editor, &view, &mut state, &click_at(x, y));
        }
        run(&mut editor, &view, &mut state, &click_at(102.0, 99.0));
        assert!(state.path.is_none());
        let path = selected_path(&editor);
        assert!(path.closed);
        assert_eq!(path.points.len(), 3);
        // The double-click's second click starts nothing.
        let steps = editor.history_steps().1;
        run(&mut editor, &view, &mut state, &double_click(102.0, 99.0));
        assert!(state.path.is_none());
        assert_eq!(editor.history_steps().1, steps);
    }

    #[test]
    fn shift_or_option_on_the_first_point_still_closes_and_shift_straightens_the_closing_segment() {
        for (shift, alt) in [(true, false), (false, true)] {
            let (mut editor, view, mut state) = drawing();
            for (x, y) in [(100.0, 100.0), (200.0, 100.0), (150.0, 200.0)] {
                run(&mut editor, &view, &mut state, &click_at(x, y));
            }
            let close = CanvasFrame {
                shift,
                alt,
                ..click_at(101.0, 103.0)
            };
            run(&mut editor, &view, &mut state, &close);
            let path = selected_path(&editor);
            assert!(path.closed, "shift {shift}, alt {alt}");
            assert_eq!(path.points.len(), 3);
            assert_eq!(path.points[0].straight, shift);
        }
    }

    /// The Path tool in Select mode over a Map with a level Path from (100, 100) to
    /// (300, 100), and nothing selected.
    fn selecting() -> (Editor, View, ToolState, Id) {
        let mut editor = editor();
        let id = Id::new();
        editor
            .run(Command::CreatePath {
                id,
                parent: None,
                index: None,
                path: Box::new(Path::new(vec![
                    PathPoint::new([100.0, 100.0]),
                    PathPoint::new([300.0, 100.0]),
                ])),
            })
            .unwrap();
        editor.select(Vec::new());
        editor.active_tool = ToolId::Path;
        editor.path_mode = PathMode::Select;
        (editor, view(), ToolState::default(), id)
    }

    #[test]
    fn in_select_mode_a_click_on_the_line_selects_the_path_and_off_it_clears() {
        let (mut editor, view, mut state, id) = selecting();
        run(&mut editor, &view, &mut state, &click(200.0, 104.0));
        assert_eq!(editor.selection(), [id]);
        run(&mut editor, &view, &mut state, &click(200.0, 160.0));
        assert!(editor.selection().is_empty());
    }

    #[test]
    fn in_select_mode_a_drag_moves_the_path_as_one_undo_step() {
        let (mut editor, view, mut state, id) = selecting();
        let steps = editor.history_steps().1;
        run(&mut editor, &view, &mut state, &press(200.0, 100.0));
        run(&mut editor, &view, &mut state, &drag_to(210.0, 120.0));
        run(&mut editor, &view, &mut state, &drag_to(220.0, 150.0));
        run(&mut editor, &view, &mut state, &release(220.0, 150.0));
        assert_eq!(editor.selection(), [id]);
        let moved = editor.path(id).cloned().unwrap();
        assert_eq!(moved.points[0].position, [120.0, 150.0]);
        assert_eq!(editor.history_steps().1, steps + 1);
        assert_eq!(editor.undo_label(), Some("Move"));
        assert_eq!(editor.active_tool, ToolId::Path);
        editor.undo();
        assert_eq!(editor.path(id).unwrap().points[0].position, [100.0, 100.0]);
    }

    #[test]
    fn a_double_click_on_a_path_switches_to_edit_points_on_it() {
        let (mut editor, view, mut state, id) = selecting();
        run(&mut editor, &view, &mut state, &click(200.0, 100.0));
        run(&mut editor, &view, &mut state, &double_click(200.0, 100.0));
        assert_eq!(editor.path_mode, PathMode::EditPoints);
        assert_eq!(editor.node_edit().map(|edit| edit.id), Some(id));
        // Node editing stays on while the Path tool edits points.
        run(&mut editor, &view, &mut state, &input());
        assert_eq!(editor.node_edit().map(|edit| edit.id), Some(id));
        assert_eq!(editor.active_tool, ToolId::Path);
    }

    #[test]
    fn edit_points_mode_edits_the_selected_path_or_the_one_clicked() {
        let (mut editor, view, mut state, id) = selecting();
        editor.select(vec![id]);
        editor.set_path_mode(PathMode::EditPoints);
        assert_eq!(editor.node_edit().map(|edit| edit.id), Some(id));
        editor.set_path_mode(PathMode::Select);
        assert!(editor.node_edit().is_none());
        editor.select(Vec::new());
        editor.set_path_mode(PathMode::EditPoints);
        assert!(editor.node_edit().is_none());
        run(&mut editor, &view, &mut state, &click(150.0, 100.0));
        assert_eq!(editor.node_edit().map(|edit| edit.id), Some(id));
        assert_eq!(editor.selection(), [id]);
    }

    #[test]
    fn a_double_click_on_a_path_with_the_select_tool_switches_to_edit_points() {
        let (mut editor, view, mut state, id) = selecting();
        editor.active_tool = ToolId::Select;
        run(&mut editor, &view, &mut state, &click(200.0, 100.0));
        run(&mut editor, &view, &mut state, &double_click(200.0, 100.0));
        assert_eq!(editor.active_tool, ToolId::Path);
        assert_eq!(editor.path_mode, PathMode::EditPoints);
        assert_eq!(editor.node_edit().map(|edit| edit.id), Some(id));
    }

    #[test]
    fn in_edit_points_mode_dragging_a_point_moves_it_as_one_undo_step() {
        let (mut editor, view, mut state, id) = selecting();
        editor.select(vec![id]);
        editor.set_path_mode(PathMode::EditPoints);
        let steps = editor.history_steps().1;
        for frame in [
            press(300.0, 100.0),
            drag_to(300.0, 120.0),
            drag_to(300.0, 140.0),
            release(300.0, 140.0),
        ] {
            run(&mut editor, &view, &mut state, &frame);
        }
        assert_eq!(editor.path(id).unwrap().points[1].position, [300.0, 140.0]);
        assert_eq!(editor.history_steps().1, steps + 1);
        assert_eq!(editor.active_tool, ToolId::Path);
    }

    #[test]
    fn node_editing_on_anything_but_a_path_ends_in_edit_points_mode() {
        let (mut editor, view, mut state, _) = selecting();
        let river = Id::new();
        editor
            .run(Command::CreateRiver {
                id: river,
                parent: None,
                index: None,
                river: Box::new(starscript_core::River::new(vec![
                    starscript_core::RiverPoint::new([50.0, 300.0], 8.0),
                    starscript_core::RiverPoint::new([250.0, 300.0], 8.0),
                ])),
            })
            .unwrap();
        assert!(editor.enter_node_edit(river));
        editor.path_mode = PathMode::EditPoints;
        run(&mut editor, &view, &mut state, &input());
        assert!(editor.node_edit().is_none());
    }

    #[test]
    fn select_mode_keeps_only_paths_selected() {
        let (mut editor, view, mut state, id) = selecting();
        let label = Id::new();
        editor
            .run(Command::CreateLabel {
                id: label,
                parent: None,
                index: None,
                label: Box::new(starscript_core::Label {
                    text: "Road".into(),
                    ..starscript_core::Label::default()
                }),
            })
            .unwrap();
        editor.select(vec![label, id]);
        run(&mut editor, &view, &mut state, &input());
        assert_eq!(editor.selection(), [id]);
    }

    #[test]
    fn the_select_tool_picks_a_path_by_its_line_and_by_a_box_and_drags_it() {
        let (mut editor, view, mut state, id) = selecting();
        editor.active_tool = ToolId::Select;
        run(&mut editor, &view, &mut state, &click(150.0, 103.0));
        assert_eq!(editor.selection(), [id]);
        run(&mut editor, &view, &mut state, &click(150.0, 140.0));
        assert!(editor.selection().is_empty());
        // A box that meets the line picks it; one inside its bounds that misses it doesn't.
        for frame in [
            press(180.0, 80.0),
            drag_to(220.0, 120.0),
            release(220.0, 120.0),
        ] {
            run(&mut editor, &view, &mut state, &frame);
        }
        assert_eq!(editor.selection(), [id]);
        editor.select(Vec::new());
        let steps = editor.history_steps().1;
        for frame in [
            press(200.0, 100.0),
            drag_to(200.0, 130.0),
            release(200.0, 130.0),
        ] {
            run(&mut editor, &view, &mut state, &frame);
        }
        assert_eq!(editor.selection(), [id]);
        assert_eq!(editor.path(id).unwrap().points[1].position, [300.0, 130.0]);
        assert_eq!(editor.history_steps().1, steps + 1);
    }

    #[test]
    fn a_select_box_skips_a_path_whose_line_it_misses() {
        let mut editor = editor();
        let id = Id::new();
        // An L: its bounds reach (300, 300), but nothing of it is near (280, 120).
        editor
            .run(Command::CreatePath {
                id,
                parent: None,
                index: None,
                path: Box::new(Path::new(vec![
                    PathPoint::new([100.0, 100.0]),
                    PathPoint::straight([100.0, 300.0]),
                    PathPoint::straight([300.0, 300.0]),
                ])),
            })
            .unwrap();
        editor.select(Vec::new());
        let (view, mut state) = (view(), ToolState::default());
        for frame in [
            press(260.0, 110.0),
            drag_to(290.0, 130.0),
            release(290.0, 130.0),
        ] {
            run(&mut editor, &view, &mut state, &frame);
        }
        assert!(editor.selection().is_empty());
    }
}
