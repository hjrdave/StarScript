//! The Select tool: click, box-select, move/scale/rotate drags, and double-click to edit.

use eframe::egui;
use starscript_core::{Id, Point};
use starscript_render::View;

use super::drag::{drag_commands, membership_command, start_drag};
use super::{CanvasFrame, ToolState};
use crate::editor::Editor;
use crate::handles::{self, Bounds};

/// A box-select in progress, in Canvas units. Shift keeps what was selected when it began.
pub(super) struct SelectBox {
    start: Point,
    end: Point,
    keep: Vec<Id>,
}

/// The Select tool: click, box-select, move/scale/rotate drags, and double-click to edit.
pub(super) fn select_tool(
    editor: &mut Editor,
    view: &View,
    state: &mut ToolState,
    input: &CanvasFrame,
) -> Option<egui::CursorIcon> {
    let shift = input.shift;
    let bounds = Bounds::of_selection(editor);
    let knobs = shown_knobs(editor, input.show_bounds);
    let grip_at = |pos: egui::Pos2| grip_under(bounds, knobs, view, input, pos);
    let mut cursor = grip_cursor(state, input, &grip_at);
    if input.drag_started
        && !editor.gesture_open()
        && let Some(pos) = input.press_origin
    {
        let duplicate = input.alt;
        let point = input.canvas_point(view, pos);
        let grip = grip_at(pos);
        let on_selection = bounds.is_some_and(|b| b.contains(point));
        if grip.is_none() && !on_selection && editor.pick(point).is_none() {
            // Empty Canvas or off-Canvas: the drag draws a selection box.
            let keep = if shift {
                editor.selection().to_vec()
            } else {
                Vec::new()
            };
            state.select_box = Some(SelectBox {
                start: point,
                end: point,
                keep,
            });
        } else {
            start_drag(editor, state, bounds, grip, point, duplicate);
        }
    }
    select_box_tool(editor, view, state, input);
    let over_selection = || {
        let pos = input.hover_pos?;
        let inside = grip_at(pos).is_none()
            && bounds.is_some_and(|b| b.contains(input.canvas_point(view, pos)));
        inside.then_some(())
    };
    if state
        .drag
        .as_ref()
        .is_some_and(|drag| drag.copies.is_some())
        || (state.drag.is_none() && input.alt && over_selection().is_some())
    {
        cursor = Some(egui::CursorIcon::Copy);
    }
    follow_drag(editor, view, state, input);
    if let Some(pos) = input.pointer_pos {
        let point = input.canvas_point(view, pos);
        if input.double_clicked {
            if let Some(id) = editor.pick(point) {
                if state.editing.as_ref().is_some_and(|e| e.id == id) {
                    // Already typing in it: the editor places the caret.
                } else if editor.label(id).is_some() {
                    editor.select(vec![id]);
                    state.edit_text(editor, id);
                } else if !editor.enter_node_edit(id) {
                    // A Landmass has no node-edit mode: the double-click is a click.
                    click_select(editor, Some(id), shift);
                }
            }
        } else if input.clicked {
            let hit = editor.pick(point);
            click_select(editor, hit, shift);
        }
    }
    cursor
}

/// The Land Brush's Select mode: the Select tool's move and handles on the Landmass the brush
/// paints into, which is the whole Selection ([`Editor::scope_land_selection`]). A drag inside
/// its box or on a handle moves or resizes it as one Undo step, through the same Commands as
/// the Select tool; a click or drag anywhere else does nothing, so no other Object is picked.
pub(super) fn landmass_select_tool(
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
        }
    }
    follow_drag(editor, view, state, input);
    cursor
}

/// The handle of the selection's box under `pos`, if any. With no knobs shown there is none.
fn grip_under(
    bounds: Option<Bounds>,
    knobs: Option<handles::Knobs>,
    view: &View,
    input: &CanvasFrame,
    pos: egui::Pos2,
) -> Option<handles::Grip> {
    handles::hit(
        &bounds?,
        view,
        input.rect_min,
        input.pixels_per_point,
        pos,
        knobs?,
    )
}

/// The cursor of the handle under the pointer, while nothing is being dragged.
fn grip_cursor(
    state: &ToolState,
    input: &CanvasFrame,
    grip_at: &impl Fn(egui::Pos2) -> Option<handles::Grip>,
) -> Option<egui::CursorIcon> {
    if state.drag.is_some() {
        return None;
    }
    grip_at(input.hover_pos?).map(|grip| grip.cursor())
}

/// Carries a move, resize, rotate or arch drag on with the pointer, in the held gesture, and
/// commits it as one Undo step on release. Shift keeps proportions or snaps, as the drag kind
/// says.
fn follow_drag(editor: &mut Editor, view: &View, state: &mut ToolState, input: &CanvasFrame) {
    // Escape or undo ended the gesture under the drag.
    if state.drag.is_some() && !state.holds_open(editor) {
        state.drag = None;
    }
    if let Some(drag) = &state.drag
        && input.dragging
        && let Some(pos) = input.pointer_pos
        && let Some(commands) = drag_commands(drag, input.canvas_point(view, pos), input.shift)
    {
        let mut commands = commands.into_iter();
        if let Some(first) = commands.next() {
            state.replace_held(editor, first);
        }
        for command in commands {
            state.run_held(editor, command);
        }
        if let Some(command) = membership_command(editor, drag, input.canvas_point(view, pos)) {
            state.run_held(editor, command);
        }
    }
    if input.drag_stopped && state.drag.take().is_some() {
        state.end_held(editor);
    }
}

/// Grows the box-select started with the Select tool while the pointer drags, and selects the
/// Objects inside it on release.
fn select_box_tool(editor: &mut Editor, view: &View, state: &mut ToolState, input: &CanvasFrame) {
    let Some(select_box) = &mut state.select_box else {
        return;
    };
    if input.dragging
        && let Some(pos) = input.pointer_pos
    {
        select_box.end = input.canvas_point(view, pos);
    }
    if input.drag_stopped
        && let Some(done) = state.select_box.take()
    {
        let mut selection = done.keep;
        for id in objects_in_box(editor, done.start, done.end) {
            if !selection.contains(&id) {
                selection.push(id);
            }
        }
        editor.pick_selection(selection);
    }
}

/// Draws a box-select in progress.
pub(super) fn paint_select_box(
    painter: &egui::Painter,
    view: &View,
    state: &ToolState,
    origin: egui::Pos2,
    ppp: f64,
) {
    if let Some(select_box) = &state.select_box {
        let select = crate::theme::palette(painter.ctx()).select;
        let to_screen = |p: Point| crate::handles::to_screen(view, origin, ppp, p);
        let rect = egui::Rect::from_two_pos(to_screen(select_box.start), to_screen(select_box.end));
        painter.rect_filled(rect, 0.0, select.gamma_multiply(0.16));
        painter.rect_stroke(
            rect,
            0.0,
            egui::Stroke::new(1.5, select),
            egui::StrokeKind::Middle,
        );
    }
}

/// The unlocked Objects whose bounds meet the box between `a` and `b`, in draw order. Reaches
/// the off-Canvas as well as the Canvas.
fn objects_in_box(editor: &mut Editor, a: Point, b: Point) -> Vec<Id> {
    let (min, max) = (
        [a[0].min(b[0]), a[1].min(b[1])],
        [a[0].max(b[0]), a[1].max(b[1])],
    );
    let candidates: Vec<Id> = editor
        .map()
        .draw_order()
        .into_iter()
        .filter(|&id| !editor.map().is_locked(id))
        .collect();
    candidates
        .into_iter()
        .filter(|&id| {
            Bounds::of_ids(editor, &[id]).is_some_and(|bounds| {
                bounds.min[0] <= max[0]
                    && bounds.max[0] >= min[0]
                    && bounds.min[1] <= max[1]
                    && bounds.max[1] >= min[1]
            })
        })
        .collect()
}

/// A click: selects what is under the pointer, Shift adds or removes it, and empty Canvas
/// clears the Selection.
fn click_select(editor: &mut Editor, hit: Option<Id>, shift: bool) {
    match (hit, shift) {
        (Some(id), true) => {
            let mut selection = editor.selection().to_vec();
            match selection.iter().position(|&s| s == id) {
                Some(i) => {
                    selection.remove(i);
                }
                None => selection.push(id),
            }
            editor.pick_selection(selection);
        }
        (Some(id), false) => editor.pick_selection(vec![id]),
        (None, true) => {}
        (None, false) => editor.pick_selection(Vec::new()),
    }
}

/// The knobs the selection shows and offers to drag: none while Show Bounds is off, whatever
/// the tool; otherwise [`selection_knobs`], so a Pinned or Locked box has no resize handles.
pub(crate) fn shown_knobs(editor: &Editor, show_bounds: bool) -> Option<handles::Knobs> {
    show_bounds.then(|| selection_knobs(editor))
}

/// The knobs the selection offers: rotate for a Label or Stamp, and arch for a single Label.
pub(crate) fn selection_knobs(editor: &Editor) -> handles::Knobs {
    let arch = match editor.selection() {
        [id] => editor.map().resolved_label(*id).map(|label| label.arch),
        _ => None,
    };
    // Pinned and Locked boxes are plain outlines. Pin keeps settings editable, so a Pinned
    // Label keeps its arch knob; a Locked one has no knobs.
    match selection_mode(editor) {
        SelectionMode::Neither => handles::Knobs {
            rotate: selection_has_label(editor),
            arch,
            plain: false,
        },
        SelectionMode::Pinned => handles::Knobs {
            rotate: false,
            arch,
            plain: true,
        },
        SelectionMode::Locked => handles::Knobs {
            rotate: false,
            arch: None,
            plain: true,
        },
    }
}

/// How the selection's box is drawn: whether a drag would move it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SelectionMode {
    /// Not all Pinned or Locked.
    Neither,
    /// Everything selected is Pinned to the Canvas, itself or through a Group.
    Pinned,
    /// Everything selected is Locked, itself or through a Group. Wins over Pinned.
    Locked,
}

impl SelectionMode {
    /// The box and handle color for this mode.
    pub(crate) fn color(self, palette: &crate::theme::Palette) -> egui::Color32 {
        match self {
            Self::Neither => palette.select,
            Self::Pinned => palette.pinned,
            Self::Locked => palette.locked,
        }
    }
}

/// The mode of the selection: all Locked is Locked, else all Pinned is Pinned, else Neither.
/// Inherited Locks and Pins count.
pub(crate) fn selection_mode(editor: &Editor) -> SelectionMode {
    let (map, ids) = (editor.map(), editor.selection());
    if ids.is_empty() {
        SelectionMode::Neither
    } else if ids.iter().all(|&id| map.is_locked(id)) {
        SelectionMode::Locked
    } else if ids.iter().all(|&id| map.is_pinned(id)) {
        SelectionMode::Pinned
    } else {
        SelectionMode::Neither
    }
}

/// Whether the selection holds a Label or a Stamp, the only selected things that rotate.
pub(crate) fn selection_has_label(editor: &Editor) -> bool {
    editor
        .selection()
        .iter()
        .any(|&id| editor.label(id).is_some() || editor.stamp(id).is_some())
}

#[cfg(test)]
mod tests {
    use super::super::ToolId;
    use super::super::label::label_tool;
    use super::super::test_util::*;
    use super::*;
    use starscript_core::Command;

    #[test]
    fn a_select_box_selects_the_objects_it_meets_on_release() {
        let (mut editor, view, mut state) = (land_editor(), view(), ToolState::default());
        paint_stroke(&mut editor, &view, &mut state, false);
        editor.select(Vec::new());
        state.select_box = Some(SelectBox {
            start: [0.0, 0.0],
            end: [0.0, 0.0],
            keep: Vec::new(),
        });
        select_box_tool(&mut editor, &view, &mut state, &drag_to(300.0, 300.0));
        assert_eq!(
            state.select_box.as_ref().map(|b| b.end),
            Some([300.0, 300.0])
        );
        assert!(editor.selection().is_empty());
        select_box_tool(&mut editor, &view, &mut state, &release(300.0, 300.0));
        assert!(state.select_box.is_none());
        assert_eq!(editor.selection().len(), 1);
    }

    #[test]
    fn a_select_box_keeps_the_selection_it_was_given() {
        let (mut editor, view, mut state) = (land_editor(), view(), ToolState::default());
        let kept = Id::new();
        state.select_box = Some(SelectBox {
            start: [400.0, 400.0],
            end: [400.0, 400.0],
            keep: vec![kept],
        });
        select_box_tool(&mut editor, &view, &mut state, &release(450.0, 450.0));
        assert_eq!(editor.selection(), [kept]);
    }

    fn alt(input: CanvasFrame) -> CanvasFrame {
        CanvasFrame { alt: true, ..input }
    }

    #[test]
    fn a_click_selects_the_object_under_it_and_empty_space_clears() {
        let (mut editor, view, mut state) = with_land();
        select_tool(&mut editor, &view, &mut state, &click(150.0, 125.0));
        assert_eq!(editor.selection().len(), 1);
        select_tool(&mut editor, &view, &mut state, &click(400.0, 400.0));
        assert!(editor.selection().is_empty());
    }

    #[test]
    fn a_select_drag_on_empty_space_box_selects() {
        let (mut editor, view, mut state) = with_land();
        select_tool(&mut editor, &view, &mut state, &press(50.0, 50.0));
        assert!(state.select_box.is_some());
        select_tool(&mut editor, &view, &mut state, &drag_to(300.0, 300.0));
        select_tool(&mut editor, &view, &mut state, &release(300.0, 300.0));
        assert!(state.select_box.is_none());
        assert_eq!(editor.selection().len(), 1);
    }

    fn unlock_selection(editor: &mut Editor) {
        for id in editor.selection().to_vec() {
            assert!(
                editor
                    .run(Command::SetMoveLocked { id, locked: false })
                    .is_ok()
            );
        }
    }

    /// [`with_land`] in the Land Brush's Select mode, with its island being painted into.
    fn land_selecting() -> (Editor, View, ToolState) {
        let (mut editor, view, mut state) = with_land();
        select_tool(&mut editor, &view, &mut state, &click(150.0, 125.0));
        unlock_selection(&mut editor);
        editor.active_tool = ToolId::LandBrush;
        editor.set_land_mode(crate::editor::LandMode::Select);
        (editor, view, state)
    }

    #[test]
    fn the_land_brush_s_select_mode_moves_its_landmass_in_one_undo_step() {
        use super::super::frame_input;
        let (mut editor, mut view, mut state) = land_selecting();
        let island = editor.selection().to_vec();
        assert_eq!(island.len(), 1);
        let before = editor.history_steps().1;
        let start = Bounds::of_selection(&mut editor).map(|b| b.min);
        for frame in [
            press(150.0, 125.0),
            drag_to(170.0, 145.0),
            drag_to(190.0, 165.0),
        ] {
            frame_input(&mut editor, &mut view, &mut state, &frame);
        }
        assert!(editor.gesture_open());
        frame_input(&mut editor, &mut view, &mut state, &release(190.0, 165.0));
        assert_ne!(Bounds::of_selection(&mut editor).map(|b| b.min), start);
        assert_eq!(editor.history_steps().1, before + 1);
        assert_eq!(editor.undo_label(), Some("Move"));
        // Still the Land Brush, in Select mode, on the same Landmass.
        assert!(editor.land_selecting());
        assert_eq!(editor.selection(), island);
    }

    #[test]
    fn the_land_brush_s_select_mode_picks_nothing_else() {
        use super::super::frame_input;
        let (mut editor, mut view, mut state) = land_selecting();
        let island = editor.selection().to_vec();
        let steps = editor.history_steps();
        // A click or a drag off the box neither selects nor box-selects nor paints.
        frame_input(&mut editor, &mut view, &mut state, &click(400.0, 400.0));
        for frame in [
            press(400.0, 400.0),
            drag_to(450.0, 450.0),
            release(450.0, 450.0),
        ] {
            frame_input(&mut editor, &mut view, &mut state, &frame);
        }
        assert!(state.select_box.is_none());
        assert_eq!(editor.selection(), island);
        assert_eq!(editor.history_steps(), steps);
        // Whatever else gets selected, only the Landmass being painted keeps a box.
        editor.select(Vec::new());
        frame_input(&mut editor, &mut view, &mut state, &input());
        assert!(editor.selection().is_empty());
    }

    #[test]
    fn leaving_the_land_brush_in_select_mode_brings_it_back_in_paint() {
        use super::super::frame_input;
        let (mut editor, mut view, mut state) = land_selecting();
        // B mid-drag ends the move without an Undo step.
        let steps = editor.history_steps();
        frame_input(&mut editor, &mut view, &mut state, &press(150.0, 125.0));
        frame_input(&mut editor, &mut view, &mut state, &drag_to(170.0, 145.0));
        editor.use_stroke_mode();
        frame_input(&mut editor, &mut view, &mut state, &input());
        assert!(state.drag.is_none() && !editor.gesture_open());
        assert_eq!(editor.history_steps(), steps);

        editor.set_land_mode(crate::editor::LandMode::Select);
        editor.active_tool = ToolId::Pan;
        frame_input(&mut editor, &mut view, &mut state, &input());
        editor.active_tool = ToolId::LandBrush;
        assert_eq!(editor.land_mode(), crate::editor::LandMode::Paint);
    }

    #[test]
    fn dragging_a_move_locked_object_leaves_it_in_place() {
        let (mut editor, view, mut state) = with_land();
        select_tool(&mut editor, &view, &mut state, &click(150.0, 125.0));
        for id in editor.selection().to_vec() {
            assert!(
                editor
                    .run(Command::SetMoveLocked { id, locked: true })
                    .is_ok()
            );
        }
        let start = Bounds::of_selection(&mut editor).map(|b| b.min);
        select_tool(&mut editor, &view, &mut state, &press(150.0, 125.0));
        select_tool(&mut editor, &view, &mut state, &drag_to(170.0, 145.0));
        select_tool(&mut editor, &view, &mut state, &release(170.0, 145.0));
        assert_eq!(Bounds::of_selection(&mut editor).map(|b| b.min), start);
    }

    #[test]
    fn dragging_the_selection_moves_it_in_one_undo_step() {
        let (mut editor, view, mut state) = with_land();
        select_tool(&mut editor, &view, &mut state, &click(150.0, 125.0));
        unlock_selection(&mut editor);
        let before = editor.history_steps().1;
        let start = Bounds::of_selection(&mut editor).map(|b| b.min);
        select_tool(&mut editor, &view, &mut state, &press(150.0, 125.0));
        select_tool(&mut editor, &view, &mut state, &drag_to(170.0, 145.0));
        select_tool(&mut editor, &view, &mut state, &drag_to(190.0, 165.0));
        assert!(editor.gesture_open());
        select_tool(&mut editor, &view, &mut state, &release(190.0, 165.0));
        assert_ne!(Bounds::of_selection(&mut editor).map(|b| b.min), start);
        assert!(state.drag.is_none() && !editor.gesture_open());
        assert_eq!(editor.history_steps().1, before + 1);
    }

    #[test]
    fn switching_tools_cancels_a_selection_drag() {
        let (mut editor, view, mut state) = with_land();
        select_tool(&mut editor, &view, &mut state, &click(150.0, 125.0));
        let start = Bounds::of_selection(&mut editor).map(|b| b.min);
        let before = editor.history_steps().1;
        select_tool(&mut editor, &view, &mut state, &press(150.0, 125.0));
        select_tool(&mut editor, &view, &mut state, &drag_to(190.0, 165.0));
        assert!(state.drag.is_some());
        editor.active_tool = ToolId::Pan;
        state.drop_held_for_other_tool(&mut editor);
        assert!(state.drag.is_none() && !editor.gesture_open());
        assert_eq!(Bounds::of_selection(&mut editor).map(|b| b.min), start);
        assert_eq!(editor.history_steps().1, before);
    }

    #[test]
    fn double_click_on_a_landmass_selects_it_without_node_edit() {
        let (mut editor, view, mut state) = with_land();
        let double = CanvasFrame {
            double_clicked: true,
            ..click(150.0, 125.0)
        };
        select_tool(&mut editor, &view, &mut state, &double);
        assert!(editor.node_edit().is_none());
        // As a click would: the Landmass is selected, and the Land Brush picks it up.
        assert_eq!(editor.selection().len(), 1);
        assert_eq!(
            editor.land_brush_target(),
            editor.selection().first().copied()
        );
        assert_eq!(editor.active_tool, ToolId::LandBrush);
    }

    #[test]
    fn double_click_on_a_lake_or_river_enters_node_edit() {
        let mut editor = land_editor();
        let group = editor.map().children(None).first().copied();
        let (lake, river) = (Id::new(), Id::new());
        let square = starscript_core::MultiPolygon(vec![starscript_core::Polygon {
            exterior: vec![
                [300.0, 300.0],
                [400.0, 300.0],
                [400.0, 400.0],
                [300.0, 400.0],
            ],
            holes: Vec::new(),
        }]);
        let path = starscript_core::River::new(vec![
            starscript_core::RiverPoint::new([50.0, 450.0], 8.0),
            starscript_core::RiverPoint::new([250.0, 450.0], 8.0),
        ])
        .with_meander(0.0);
        for command in [
            Command::CreateLake {
                id: lake,
                parent: group,
                index: None,
                geometry: square,
                fill: None,
            },
            Command::CreateRiver {
                id: river,
                parent: group,
                index: None,
                river: Box::new(path),
            },
        ] {
            assert!(editor.run(command).is_ok());
        }
        let (view, mut state) = (view(), ToolState::default());
        editor.active_tool = ToolId::Select;
        for ((x, y), id) in [((350.0, 350.0), lake), ((150.0, 450.0), river)] {
            editor.leave_node_edit();
            let double = CanvasFrame {
                double_clicked: true,
                ..click(x, y)
            };
            select_tool(&mut editor, &view, &mut state, &double);
            assert_eq!(editor.node_edit().map(|edit| edit.id), Some(id));
        }
    }

    #[test]
    fn double_click_on_a_label_opens_its_text() {
        let (mut editor, view, mut state) = with_land();
        editor.active_tool = ToolId::Label;
        label_tool(&mut editor, &view, &mut state, &click(300.0, 300.0));
        assert_eq!(editor.active_tool, ToolId::Select);
        let placed = state.editing.take();
        assert!(placed.is_some());
        if let Some(editing) = placed {
            editing.finish(&mut editor);
        }
        editor.select(Vec::new());
        let double = CanvasFrame {
            double_clicked: true,
            ..click(300.0, 300.0)
        };
        select_tool(&mut editor, &view, &mut state, &double);
        let reopened = state.editing.take();
        // Opens on the Label's own text, with the editor still to select it.
        let id = editor.selection().first().copied();
        assert!(reopened.as_ref().is_some_and(|e| {
            e.just_opened
                && Some(e.id) == id
                && Some(e.text.as_str()) == editor.label(e.id).map(|l| l.text.as_str())
        }));
        if let Some(editing) = reopened {
            editing.finish(&mut editor);
        }
    }

    /// Places a Label at (300, 300) and leaves it selected with its text done.
    fn with_label() -> (Editor, View, ToolState, Id) {
        let (mut editor, view, mut state) = with_land();
        editor.active_tool = ToolId::Label;
        label_tool(&mut editor, &view, &mut state, &click(300.0, 300.0));
        let id = state.editing.as_ref().map(|e| e.id).unwrap();
        state.editing.take().unwrap().finish(&mut editor);
        editor.select(vec![id]);
        (editor, view, state, id)
    }

    #[test]
    fn typing_in_a_label_is_one_undo_step_and_a_handle_ends_it() {
        let (mut editor, view, mut state, id) = with_label();
        let before = editor.history_steps().1;
        editor.active_tool = ToolId::Select;
        state.edit_text(&mut editor, id);
        let Some(label) = editor.label(id).cloned() else {
            panic!("no Label");
        };
        for text in ["a", "ab", "abc"] {
            let label = Box::new(starscript_core::Label {
                text: text.into(),
                ..label.clone()
            });
            let ran = state
                .editing
                .as_mut()
                .is_some_and(|e| e.run(&mut editor, Command::SetLabel { id, label }));
            assert!(ran);
        }
        // A handle takes over: the text so far is committed as its own step, and the
        // Label stays open for typing.
        if let Some(editing) = state.editing.as_mut() {
            editing.commit(&mut editor);
        }
        assert!(!editor.gesture_open());
        assert_eq!(editor.history_steps().1, before + 1);
        let knob = Bounds::of_selection(&mut editor).map(|b| b.center());
        assert!(knob.is_some() && state.editing.is_some());
        let more = Box::new(starscript_core::Label {
            text: "abcd".into(),
            ..label
        });
        let ran = state
            .editing
            .as_mut()
            .is_some_and(|e| e.run(&mut editor, Command::SetLabel { id, label: more }));
        assert!(ran && editor.gesture_open());
        if let Some(editing) = state.editing.take() {
            editing.finish(&mut editor);
        }
        assert_eq!(editor.history_steps().1, before + 2);
        let _ = view;
    }

    #[test]
    fn the_selection_mode_follows_pins_and_locks() {
        let (mut editor, view, mut state) = (land_editor(), view(), ToolState::default());
        paint_stroke(&mut editor, &view, &mut state, false);
        let first = editor.selection().to_vec();
        assert_eq!(first.len(), 1);
        // A new Landmass starts unpinned and unlocked.
        assert_eq!(selection_mode(&editor), SelectionMode::Neither);
        editor.set_selection_pinned(true);
        assert_eq!(selection_mode(&editor), SelectionMode::Pinned);
        // A Locked and Pinned Object shows the stricter Locked.
        editor.set_selection_locked(true);
        assert_eq!(selection_mode(&editor), SelectionMode::Locked);
        editor.set_selection_locked(false);
        assert_eq!(selection_mode(&editor), SelectionMode::Pinned);
        editor.set_selection_pinned(false);
        assert_eq!(selection_mode(&editor), SelectionMode::Neither);
        // Several Objects: a mixed selection is Neither, all Pinned is Pinned.
        // A Label starts unpinned.
        editor.active_tool = ToolId::Label;
        label_tool(&mut editor, &view, &mut state, &click(300.0, 300.0));
        let Some(label) = state.editing.take() else {
            panic!("no Label");
        };
        let second = vec![label.id];
        label.finish(&mut editor);
        let both = [first, second.clone()].concat();
        editor.select(both.clone());
        assert_eq!(selection_mode(&editor), SelectionMode::Neither);
        editor.select(second);
        editor.set_selection_pinned(true);
        editor.select(both);
        assert_eq!(selection_mode(&editor), SelectionMode::Neither, "mixed");
        editor.set_selection_pinned(true);
        assert_eq!(selection_mode(&editor), SelectionMode::Pinned);
        editor.select(Vec::new());
        assert_eq!(selection_mode(&editor), SelectionMode::Neither);
    }

    #[test]
    fn pinned_and_locked_selections_hide_their_handles() {
        let (mut editor, view, mut state) = (land_editor(), view(), ToolState::default());
        paint_stroke(&mut editor, &view, &mut state, false);
        editor.set_selection_pinned(false);
        assert!(!selection_knobs(&editor).plain);
        editor.set_selection_pinned(true);
        assert!(selection_knobs(&editor).plain);
        editor.set_selection_locked(true);
        let locked = selection_knobs(&editor);
        assert!(locked.plain && !locked.rotate && locked.arch.is_none());

        // A Label's rotate knob goes when Pinned, its arch knob stays; Locked has neither.
        let (mut editor, _, _, id) = with_label();
        editor.select(vec![id]);
        let free = selection_knobs(&editor);
        assert!(!free.plain && free.rotate && free.arch.is_some());
        editor.set_selection_pinned(true);
        let pinned = selection_knobs(&editor);
        assert!(pinned.plain && !pinned.rotate && pinned.arch.is_some());
        editor.set_selection_locked(true);
        let locked = selection_knobs(&editor);
        assert!(locked.plain && !locked.rotate && locked.arch.is_none());
    }

    #[test]
    fn a_hidden_handle_does_not_resize_a_pinned_selection() {
        let (mut editor, view, mut state) = with_land();
        select_tool(&mut editor, &view, &mut state, &click(150.0, 125.0));
        editor.set_selection_pinned(true);
        assert_eq!(selection_mode(&editor), SelectionMode::Pinned);
        let Some(bounds) = Bounds::of_selection(&mut editor) else {
            panic!("no bounds");
        };
        let (x, y) = (bounds.max[0] as f32, bounds.max[1] as f32);
        let ids = editor.selection().to_vec();
        select_tool(&mut editor, &view, &mut state, &bounds_on(press(x, y)));
        let to = (x + 40.0, y + 40.0);
        select_tool(
            &mut editor,
            &view,
            &mut state,
            &bounds_on(drag_to(to.0, to.1)),
        );
        select_tool(
            &mut editor,
            &view,
            &mut state,
            &bounds_on(release(to.0, to.1)),
        );
        let after = Bounds::of_ids(&mut editor, &ids).map(|b| (b.min, b.max));
        assert_eq!(after, Some((bounds.min, bounds.max)), "not resized");
    }

    type Tool = fn(&mut Editor, &View, &mut ToolState, &CanvasFrame) -> Option<egui::CursorIcon>;
    type Setup = fn() -> (Editor, View, ToolState);

    /// The Select tool on [`with_land`]'s island, selected and free to move.
    fn selecting() -> (Editor, View, ToolState) {
        let (mut editor, view, mut state) = with_land();
        select_tool(&mut editor, &view, &mut state, &click(150.0, 125.0));
        unlock_selection(&mut editor);
        (editor, view, state)
    }

    /// The Select tool and the Land Brush's Select mode, each with its island selected.
    const SELECTING: [(Setup, Tool); 2] = [
        (selecting, select_tool),
        (land_selecting, landmass_select_tool),
    ];

    /// Drags the selection's bottom-right handle 40 points out with `tool`, Show Bounds as
    /// given, and says whether the selection's size changed, then selects it again.
    fn corner_drag_resizes(
        (editor, view, state): &mut (Editor, View, ToolState),
        tool: Tool,
        show_bounds: bool,
    ) -> bool {
        let Some(bounds) = Bounds::of_selection(editor) else {
            panic!("no bounds");
        };
        let ids = editor.selection().to_vec();
        let (x, y) = (bounds.max[0] as f32, bounds.max[1] as f32);
        let shown = |frame: CanvasFrame| CanvasFrame {
            show_bounds,
            ..frame
        };
        tool(editor, view, state, &shown(press(x, y)));
        tool(editor, view, state, &shown(drag_to(x + 40.0, y + 40.0)));
        tool(editor, view, state, &shown(release(x + 40.0, y + 40.0)));
        let size = |b: Bounds| [b.max[0] - b.min[0], b.max[1] - b.min[1]];
        let resized = Bounds::of_ids(editor, &ids).map(size) != Some(size(bounds));
        // Away from a handle the Select tool box-selects, which may drop the selection.
        editor.select(ids);
        resized
    }

    #[test]
    fn handles_resize_only_with_show_bounds_on_and_neither_pin_nor_lock() {
        for (setup, tool) in SELECTING {
            let mut fixture = setup();
            assert!(!corner_drag_resizes(&mut fixture, tool, false), "off");
            assert!(corner_drag_resizes(&mut fixture, tool, true), "on");
            fixture.0.set_selection_pinned(true);
            assert!(!corner_drag_resizes(&mut fixture, tool, true), "pinned");
            fixture.0.set_selection_pinned(false);
            fixture.0.set_selection_locked(true);
            assert!(!corner_drag_resizes(&mut fixture, tool, true), "locked");
        }
    }

    #[test]
    fn with_show_bounds_off_a_drag_inside_the_box_still_moves() {
        for (setup, tool) in SELECTING {
            let (mut editor, view, mut state) = setup();
            let start = Bounds::of_selection(&mut editor).map(|b| b.min);
            tool(&mut editor, &view, &mut state, &press(150.0, 125.0));
            tool(&mut editor, &view, &mut state, &drag_to(190.0, 165.0));
            tool(&mut editor, &view, &mut state, &release(190.0, 165.0));
            assert_ne!(Bounds::of_selection(&mut editor).map(|b| b.min), start);
            assert_eq!(editor.undo_label(), Some("Move"));
        }
    }

    #[test]
    fn an_inherited_lock_or_pin_counts() {
        let (mut editor, view, mut state) = (land_editor(), view(), ToolState::default());
        paint_stroke(&mut editor, &view, &mut state, false);
        let object = editor.selection().to_vec();
        let Some(group) = editor.map().parent(object[0]) else {
            panic!("no parent Layer");
        };
        editor.set_selection_pinned(false);
        assert_eq!(selection_mode(&editor), SelectionMode::Neither);
        editor.select(vec![group]);
        editor.set_selection_pinned(true);
        editor.select(object.clone());
        assert_eq!(selection_mode(&editor), SelectionMode::Pinned);
        editor.select(vec![group]);
        editor.set_selection_locked(true);
        editor.select(object);
        assert_eq!(selection_mode(&editor), SelectionMode::Locked);
    }

    #[test]
    fn each_mode_has_its_own_color_in_both_themes() {
        use crate::theme::Palette;
        for p in [&Palette::DARK, &Palette::LIGHT] {
            assert_eq!(SelectionMode::Neither.color(p), p.select);
            assert_eq!(SelectionMode::Pinned.color(p), p.pinned);
            assert_eq!(SelectionMode::Locked.color(p), p.locked);
            assert_ne!(p.pinned, p.locked);
            assert_ne!(p.pinned, p.select);
        }
    }

    #[test]
    fn the_arch_handle_arches_the_label_in_one_undo_step() {
        let (mut editor, view, mut state, id) = with_label();
        let Some(bounds) = Bounds::of_selection(&mut editor) else {
            panic!("no bounds");
        };
        let knobs = selection_knobs(&editor);
        assert_eq!(knobs.arch, Some(0.0), "a straight Label offers the handle");
        let Some((_, layout)) = editor.label_layout(id) else {
            panic!("no layout");
        };
        let [min, max] = layout.bounds();
        let (x, y) = (bounds.center()[0] as f32, bounds.max[1] as f32 + 20.0);
        let before = editor.history_steps().1;
        select_tool(&mut editor, &view, &mut state, &bounds_on(press(x, y)));
        assert!(state.drag.is_some());
        select_tool(
            &mut editor,
            &view,
            &mut state,
            &bounds_on(drag_to(x, y - 10.0)),
        );
        select_tool(
            &mut editor,
            &view,
            &mut state,
            &bounds_on(drag_to(x, y - 20.0)),
        );
        select_tool(
            &mut editor,
            &view,
            &mut state,
            &bounds_on(release(x, y - 20.0)),
        );
        let arch = editor.label(id).and_then(|l| l.arch);
        let expected = handles::arched_by(0.0, [0.0, -20.0], 0.0, max[0] - min[0]);
        assert!(arch.is_some_and(|a| a > 0.0 && (a - expected).abs() < 1e-9));
        let (steps, applied) = editor.history_steps();
        assert_eq!(applied, before + 1);
        assert_eq!(
            steps.get(applied - 1).map(String::as_str),
            Some("Change Label Arch")
        );
        // The handle follows the Label's arch, as the Properties field does.
        assert_eq!(selection_knobs(&editor).arch, arch);
    }

    #[test]
    fn rotate_and_resize_handles_still_work_on_a_label() {
        let (mut editor, view, mut state, id) = with_label();
        let Some(bounds) = Bounds::of_selection(&mut editor) else {
            panic!("no bounds");
        };
        let size = |editor: &mut Editor| editor.label_layout(id).map(|(l, _)| l.size);
        let start = size(&mut editor);
        let (x, y) = (bounds.max[0] as f32, bounds.max[1] as f32);
        select_tool(&mut editor, &view, &mut state, &bounds_on(press(x, y)));
        select_tool(
            &mut editor,
            &view,
            &mut state,
            &bounds_on(drag_to(x + 40.0, y + 20.0)),
        );
        select_tool(
            &mut editor,
            &view,
            &mut state,
            &bounds_on(release(x + 40.0, y + 20.0)),
        );
        assert!(size(&mut editor) > start);
        let Some(bounds) = Bounds::of_selection(&mut editor) else {
            panic!("no bounds");
        };
        let knob = (bounds.center()[0] as f32, bounds.min[1] as f32 - 20.0);
        select_tool(
            &mut editor,
            &view,
            &mut state,
            &bounds_on(press(knob.0, knob.1)),
        );
        select_tool(
            &mut editor,
            &view,
            &mut state,
            &bounds_on(drag_to(knob.0 + 60.0, knob.1 + 40.0)),
        );
        select_tool(
            &mut editor,
            &view,
            &mut state,
            &bounds_on(release(knob.0 + 60.0, knob.1 + 40.0)),
        );
        assert!(editor.label(id).is_some_and(|l| l.rotation != 0.0));
    }

    #[test]
    fn an_alt_drag_copies_the_selection() {
        let (mut editor, view, mut state) = with_land();
        select_tool(&mut editor, &view, &mut state, &click(150.0, 125.0));
        let original = editor.selection().to_vec();
        select_tool(&mut editor, &view, &mut state, &alt(press(150.0, 125.0)));
        assert!(state.drag.as_ref().is_some_and(|d| d.copies.is_some()));
        let cursor = select_tool(&mut editor, &view, &mut state, &alt(drag_to(250.0, 225.0)));
        assert_eq!(cursor, Some(egui::CursorIcon::Copy));
        select_tool(&mut editor, &view, &mut state, &release(250.0, 225.0));
        assert!(!editor.gesture_open());
        assert_ne!(editor.selection(), original);
    }
}
