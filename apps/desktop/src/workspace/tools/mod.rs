//! The tool framework. The active tool is editor state; each tool turns Canvas input into
//! view changes or Commands. Object tools (stamps) arrive with their tickets and register
//! here.

mod brush;
mod canvas_tool;
mod cartography;
mod cartography_preview;
mod drag;
mod export_region;
mod input;
mod label;
mod lasso;
mod node_edit;
mod pan;
mod path;
mod river;
mod scatter;
mod select;
#[cfg(test)]
mod test_util;

use eframe::egui;
use starscript_core::{Command, ExportRegion, Id, Point};
use starscript_render::View;
use starscript_session::export::region::RegionDrag;

use crate::editor::{DrawMode, Editor, GestureId};

use self::brush::Stroke;
use self::drag::Drag;
use self::input::CanvasFrame;
use self::lasso::Lasso;
use self::node_edit::NodeDrag;
use self::path::PathDraft;
use self::river::RiverDraft;
use self::select::SelectBox;

pub(crate) use self::brush::region_mesh;
pub use self::export_region::custom_region;
pub use self::label::TextEditing;
pub(crate) use self::select::{selection_knobs, selection_mode, shown_knobs};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToolId {
    Select,
    Pan,
    LandBrush,
    /// Lakes and Rivers, by its mode ([`crate::editor::WaterMode`]).
    WaterBrush,
    /// Selects and moves Paths, draws them, or edits their points, by its mode
    /// ([`crate::editor::PathMode`]).
    Path,
    Label,
    /// Places Stamps, or erases them, by its mode ([`crate::editor::StampMode`]).
    Stamp,
    /// Selects, moves and turns Windroses and Scale bars, or places them, by its mode
    /// ([`crate::editor::CartographyMode`]).
    Cartography,
    Canvas,
    /// Drawing the custom export region; started from the Export dialog, not the dock.
    ExportRegion,
}

impl ToolId {
    pub const ALL: [ToolId; 9] = [
        ToolId::Select,
        ToolId::Pan,
        ToolId::LandBrush,
        ToolId::WaterBrush,
        ToolId::Path,
        ToolId::Label,
        ToolId::Stamp,
        ToolId::Cartography,
        ToolId::Canvas,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ToolId::Select => "Select",
            ToolId::Pan => "Pan",
            ToolId::LandBrush => "Land Brush",
            ToolId::WaterBrush => "Water Brush",
            ToolId::Path => "Path",
            ToolId::Label => "Label",
            ToolId::Stamp => "Stamp",
            ToolId::Cartography => "Cartography",
            ToolId::Canvas => "Canvas",
            ToolId::ExportRegion => "Export Region",
        }
    }

    /// The key and modifiers that select the tool, if it has a shortcut.
    pub fn shortcut(self) -> Option<(egui::Modifiers, egui::Key)> {
        let none = egui::Modifiers::NONE;
        Some(match self {
            ToolId::Select => (none, egui::Key::V),
            ToolId::Pan => (none, egui::Key::H),
            ToolId::LandBrush => (none, egui::Key::B),
            ToolId::WaterBrush => (none, egui::Key::W),
            ToolId::Path => (none, egui::Key::P),
            ToolId::Label => (none, egui::Key::T),
            ToolId::Stamp => (none, egui::Key::S),
            ToolId::Cartography => (none, egui::Key::C),
            ToolId::Canvas => (none, egui::Key::A),
            ToolId::ExportRegion => return None,
        })
    }

    /// The shortcut as shown in the UI, such as "V" or "⇧S".
    pub fn shortcut_text(self) -> String {
        let Some((modifiers, key)) = self.shortcut() else {
            return String::new();
        };
        let shift = if modifiers.shift { "⇧" } else { "" };
        format!("{shift}{}", key.name())
    }
}

/// The modifier that turns the land brush into an eraser (Option on macOS).
pub const ERASE_MODIFIER: &str = if cfg!(target_os = "macos") {
    "Option"
} else {
    "Alt"
};

/// The keys and mouse gestures that work while drawing but are not in `ToolId::shortcut` or the
/// menus, as (keys, what they do). They are handled in `edit_shortcuts` (app/menus/shortcuts), the
/// canvas view and the tools in this module; the Keyboard Shortcuts window lists them.
pub fn drawing_keys() -> Vec<(String, &'static str)> {
    let erase = ERASE_MODIFIER;
    let mac = cfg!(target_os = "macos");
    let duplicate = if mac { "Option-drag" } else { "Alt-drag" };
    let command = if mac { "⌘" } else { "Ctrl+" };
    vec![
        ("Arrows".into(), "Nudge the selection 1 unit (Select tool)"),
        ("Shift+arrows".into(), "Nudge the selection 10 units"),
        ("Space-drag, middle-drag".into(), "Pan, whatever the tool"),
        ("Shift-click".into(), "Add to or take from the selection"),
        ("Shift while rotating".into(), "Turn in 15° steps"),
        (
            "Double-click".into(),
            "Edit a Label's text, or an outline's points",
        ),
        (
            "Double-click an edge".into(),
            "Add a point there (editing points)",
        ),
        (format!("{erase}-click"), "A straight River stretch"),
        (
            "Shift-drag a Canvas edge".into(),
            "Keep the aspect ratio (Canvas tool)",
        ),
        (
            format!("{erase}-drag a Canvas edge"),
            "Resize about the center (Canvas tool)",
        ),
        (format!("{command}Y"), "Redo"),
        ("Ctrl+Tab, Ctrl+Shift+Tab".into(), "Next or previous tab"),
        ("L".into(), "Paint Lasso (Land Brush)"),
        ("R".into(), "River (Water Brush)"),
        ("E".into(), "Erase Stamps (Stamp tool)"),
        ("[  ]".into(), "Smaller or larger brush or River width"),
        (
            format!("{erase}-draw"),
            "The other mode: erase with a brush or the Stamp tool",
        ),
        (
            "Shift+wheel".into(),
            "Other bends for the River seed (Water Brush River)",
        ),
        ("Shift".into(), "Snap the next River point to 45°"),
        (
            "Shift (Path tool)".into(),
            "Straight segment to the next point",
        ),
        (
            format!("{erase} (Path tool)"),
            "Snap the segment's angle to 15°",
        ),
        (
            "Enter / double-click".into(),
            "Finish a River, Path or Lasso loop",
        ),
        (
            "Esc".into(),
            "Drop the River, Path or Lasso loop in progress",
        ),
        (duplicate.into(), "Duplicate the Objects you drag"),
    ]
}

/// The land brush size range, as a diameter in Canvas units.
pub const BRUSH_SIZES: std::ops::RangeInclusive<f64> = 2.0..=2000.0;

/// Where the Size slider's track ends; the number box types on up to the hard maximum.
pub const BRUSH_SIZE_SLIDER_MAX: f64 = 200.0;

/// Whether the Land Brush is drawing a closed shape rather than a stroke.
fn lassoing(editor: &Editor) -> bool {
    editor.active_tool == ToolId::LandBrush && editor.draw_mode == DrawMode::Lasso
}

/// Whether the tool paints with a brush size.
pub fn uses_brush_size(tool: ToolId) -> bool {
    matches!(tool, ToolId::LandBrush | ToolId::WaterBrush | ToolId::Stamp)
}

/// How close, in egui points, the pointer must be to grab a node or an edge.
const NODE_GRAB: f64 = 8.0;
const EDGE_GRAB: f64 = 6.0;

/// Tool state that lasts across frames.
#[derive(Default)]
pub struct ToolState {
    drag: Option<Drag>,
    stroke: Option<Stroke>,
    /// The Water Brush cursor's Lake, kept until the brush or its seed changes.
    lake_cursor: Option<brush::LakeCursor>,
    /// A Raise or Lower stroke in progress with the Land Brush.
    sculpt: Option<brush::SculptDrag>,
    /// A River being placed with the Water Brush in River mode.
    river: Option<RiverDraft>,
    /// A Path being drawn with the Path tool in Draw mode.
    path: Option<PathDraft>,
    /// Wheel notches turned with Shift held that have not yet made a whole one.
    river_wheel: f32,
    node_drag: Option<NodeDrag>,
    lasso: Option<Lasso>,
    /// An Export Region drag in progress, with the region as it was before the drag.
    region_drag: Option<(RegionDrag, ExportRegion)>,
    /// A board resize in progress.
    canvas_drag: Option<crate::canvas_resize::CanvasDrag>,
    /// A board being moved by its label.
    board_move: Option<crate::canvas_resize::BoardMove>,
    /// A board being drawn on empty pasteboard.
    board_create: Option<crate::canvas_resize::BoardCreate>,
    /// Where each board's label was last drawn, in screen points, for clicking it.
    board_labels: Vec<(Id, egui::Rect)>,
    /// A box-select in node-edit mode: where it began and where the pointer is, in Canvas units.
    marquee: Option<(Point, Point)>,
    /// A box-select dragged from empty Canvas with the Select tool.
    select_box: Option<SelectBox>,
    /// The Label whose text is being typed in the overlay box.
    pub editing: Option<TextEditing>,
    /// The gesture a `drag`, `stroke`, `node_drag`, `canvas_drag`, `board_move` or
    /// `board_create` holds open, and the tool that opened it.
    held: Option<(ToolId, GestureId)>,
}

impl Drop for ToolState {
    fn drop(&mut self) {
        // The Editor goes with the tool state, taking the open gesture with it.
        if let Some((_, id)) = self.held.take() {
            std::mem::forget(id);
        }
    }
}

impl ToolState {
    /// Drops a node drag or box-select in progress, as when node editing ends. The gesture a
    /// node drag held is rolled back.
    pub fn clear_node_gestures(&mut self, editor: &mut Editor) {
        if self.node_drag.take().is_some() {
            self.cancel_held(editor);
        }
        self.marquee = None;
        self.select_box = None;
    }

    /// Opens a gesture for `tool` to hold until [`Self::end_held`] or [`Self::cancel_held`].
    /// `false` if it could not be opened (the status bar says why).
    fn begin_held(&mut self, editor: &mut Editor, tool: ToolId, label: &str) -> bool {
        let id = editor.begin_gesture(label);
        if editor.is_open(&id) {
            self.held = Some((tool, id));
            true
        } else {
            editor.cancel_gesture(id);
            false
        }
    }

    /// Whether the held gesture is still open. Escape or undo can close it under a drag; a
    /// stale token is dropped.
    fn holds_open(&mut self, editor: &mut Editor) -> bool {
        let live = self.held.as_ref().is_some_and(|(_, id)| editor.is_open(id));
        if !live {
            self.cancel_held(editor);
        }
        live
    }

    /// Runs a Command in the held gesture.
    fn run_held(&self, editor: &mut Editor, command: Command) -> bool {
        self.held
            .as_ref()
            .is_some_and(|(_, id)| editor.gesture(id, command))
    }

    /// Replaces what the held gesture has done so far with `command`.
    fn replace_held(&self, editor: &mut Editor, command: Command) -> bool {
        self.held
            .as_ref()
            .is_some_and(|(_, id)| editor.gesture_replace(id, command))
    }

    /// Commits the held gesture as one Undo step.
    fn end_held(&mut self, editor: &mut Editor) {
        if let Some((_, id)) = self.held.take() {
            editor.end_gesture(id);
        }
    }

    /// Hands over the held gesture's token, for a call that ends it.
    fn take_held(&mut self) -> Option<GestureId> {
        self.held.take().map(|(_, id)| id)
    }

    /// Rolls the held gesture back.
    fn cancel_held(&mut self, editor: &mut Editor) {
        if let Some((_, id)) = self.held.take() {
            editor.cancel_gesture(id);
        }
    }

    /// Rolls back a gesture held for a tool that is no longer active, and drops its drag.
    fn drop_held_for_other_tool(&mut self, editor: &mut Editor) {
        // The Path tool's Edit Points mode lends the Select tool's node editing, whose
        // gestures are the Select tool's.
        let active = if editor.editing_path_points() {
            ToolId::Select
        } else {
            editor.active_tool
        };
        if self.held.as_ref().is_some_and(|(tool, _)| *tool != active) {
            self.cancel_held(editor);
            self.drag = None;
            self.stroke = None;
            self.sculpt = None;
            self.node_drag = None;
            self.canvas_drag = None;
            self.board_move = None;
            self.board_create = None;
        }
    }

    /// Shift and the mouse wheel with the Water Brush in River mode: the bends of another seed for each whole
    /// notch turned, for the River being placed, or else for the selected Rivers. Turning the
    /// wheel down goes forward. A trackpad's small steps add up to notches.
    pub fn wheel_river_seed(&mut self, editor: &mut Editor, notches: f32) {
        self.river_wheel += notches;
        let step = self.river_wheel.trunc();
        if step == 0.0 {
            return;
        }
        self.river_wheel -= step;
        let step = -(step.clamp(-8.0, 8.0) as i32);
        match &mut self.river {
            Some(draft) => draft.step_seed(step),
            None => editor.step_river_seeds(step),
        }
    }

    /// Whether a drag is moving, scaling or rotating the selection.
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// The cursor HUD while a board is being resized or drawn, such as "Canvas · 4096 × 2560".
    pub fn canvas_hud(&self, editor: &Editor) -> Option<String> {
        let board = self.canvas_drag.map(|drag| drag.board).or_else(|| {
            self.board_create
                .filter(|create| create.created)
                .map(|create| create.board)
        })?;
        let map = editor.map();
        let canvas = &map.board(board)?.canvas;
        Some(crate::canvas_resize::hud_text(
            &map.board_label(board)?,
            canvas.width,
            canvas.height,
        ))
    }
}

/// Lets the active tool handle Canvas input. Panning with the middle button, or with Space
/// held, works whatever the tool. This is the only place that reads the `egui::Response`; the
/// tools see a `CanvasFrame`.
pub fn canvas_input(
    editor: &mut Editor,
    view: &mut View,
    state: &mut ToolState,
    response: &egui::Response,
    pixels_per_point: f64,
    show_bounds: bool,
) {
    let frame = CanvasFrame {
        show_bounds,
        ..CanvasFrame::from_response(response, pixels_per_point)
    };
    if let Some(icon) = frame_input(editor, view, state, &frame) {
        response.ctx.set_cursor_icon(icon);
    }
}

/// The second click of a double-click whose first click picked a Landmass and so switched
/// to the Land Brush. egui reports it as a click too, which the brush would take as a dab
/// (or, with the lasso, a first corner). The first press after the switch clears the mark,
/// so only that one click is ignored; an ordinary click or drag after it paints.
fn second_click_of_pick(editor: &mut Editor, frame: &CanvasFrame) -> bool {
    if editor.active_tool != ToolId::LandBrush {
        // Another tool was chosen since the pick.
        editor.take_picked_land_brush();
        return false;
    }
    let pressed = frame.drag_started || frame.clicked;
    pressed && editor.take_picked_land_brush() && frame.double_clicked
}

/// What [`canvas_input`] does with one frame's input; the cursor the active tool wants.
fn frame_input(
    editor: &mut Editor,
    view: &mut View,
    state: &mut ToolState,
    frame: &CanvasFrame,
) -> Option<egui::CursorIcon> {
    if editor.wizard_previewing() {
        // The Map's land is hidden under the preview, so no tool may act on it: a drag pans.
        state.cancel_held(editor);
        pan::pan_tool(editor, view, frame);
        return frame.hovered.then_some(egui::CursorIcon::Grab);
    }
    // Node editing is the Select tool's, lent to the Path tool's Edit Points mode.
    if editor.active_tool != ToolId::Select && !editor.editing_path_points() {
        editor.leave_node_edit();
    }
    editor.pick_reach = EDGE_GRAB * frame.pixels_per_point / view.zoom;
    state.drop_held_for_other_tool(editor);
    if editor.draw_mode == DrawMode::Select {
        if editor.active_tool == ToolId::LandBrush {
            // Only the Landmass being painted has a box, whatever else was picked.
            editor.scope_land_selection();
        } else {
            // The Land Brush comes back in the stroke mode, not Select.
            editor.use_stroke_mode();
        }
    }
    // In the Cartography tool's Select mode, only Windroses and Scale bars have a box.
    if editor.cartography_selecting() {
        editor.scope_cartography_selection();
    }
    // In the Path tool's Select mode, only Paths have a box.
    if editor.path_selecting() {
        editor.scope_path_selection();
    }
    // A move or resize ends when its tool or mode no longer selects (B mid-drag).
    if state.drag.is_some() && !editor.selects() {
        state.drag = None;
        state.cancel_held(editor);
    }
    if editor.active_tool != ToolId::Canvas {
        state.board_labels.clear();
        editor.select_board(None);
    }
    if pan::pan_tool(editor, view, frame) || second_click_of_pick(editor, frame) {
        return None;
    }
    let cursor = match editor.active_tool {
        ToolId::Select if editor.node_edit().is_some() => {
            node_edit::node_edit_tool(editor, view, state, frame)
        }
        ToolId::Select => select::select_tool(editor, view, state, frame),
        ToolId::LandBrush if editor.draw_mode == DrawMode::Select => {
            select::landmass_select_tool(editor, view, state, frame)
        }
        ToolId::LandBrush if editor.draw_mode == DrawMode::Lasso => {
            lasso::lasso_tool(editor, view, state, frame);
            frame.hovered.then_some(egui::CursorIcon::Crosshair)
        }
        ToolId::WaterBrush if editor.drawing_river() => {
            river::river_tool(editor, view, state, frame)
        }
        ToolId::LandBrush | ToolId::WaterBrush => {
            let water = editor.active_tool == ToolId::WaterBrush;
            brush::land_brush(editor, view, state, frame, water)
        }
        ToolId::Pan => None,
        ToolId::Stamp => {
            let erase = editor.stamp_erasing(frame.alt);
            scatter::scatter_tool(editor, view, state, frame, erase)
        }
        ToolId::Cartography => cartography::cartography_tool(editor, view, state, frame),
        ToolId::Path => path::path_tool(editor, view, state, frame),
        ToolId::ExportRegion => export_region::export_region_tool(editor, view, state, frame),
        ToolId::Canvas => canvas_tool::canvas_tool(editor, view, state, frame),
        ToolId::Label => {
            label::label_tool(editor, view, state, frame);
            None
        }
    };
    if editor.active_tool != ToolId::ExportRegion {
        state.region_drag = None;
    }
    if !lassoing(editor) {
        state.lasso = None;
    }
    if !editor.drawing_river() {
        state.river = None;
    }
    if !editor.drawing_path() {
        state.path = None;
    }
    let scattering = editor.active_tool == ToolId::Stamp;
    let painting = matches!(editor.active_tool, ToolId::LandBrush | ToolId::WaterBrush)
        && !editor.drawing_river();
    if !scattering && !painting {
        state.stroke = None;
    }
    // A Raise or Lower stroke ends with the mode: its gesture is rolled back.
    if state.sculpt.is_some() && !(editor.active_tool == ToolId::LandBrush && editor.sculpting()) {
        state.sculpt = None;
        state.cancel_held(editor);
    }
    editor.tool_busy = state.lasso.is_some()
        || state.river.is_some()
        || state.path.is_some()
        || state.region_drag.is_some()
        || (scattering && state.stroke.is_some());
    cursor
}

/// Draws what the active tool shows over the Canvas: the land brush's outline under the
/// pointer, and the area a stroke in progress covers.
pub fn paint_overlay(
    painter: &egui::Painter,
    editor: &Editor,
    view: &View,
    state: &mut ToolState,
    origin: egui::Pos2,
    hover: Option<egui::Pos2>,
    ppp: f64,
) {
    if editor.wizard_previewing() {
        return;
    }
    if editor.active_tool == ToolId::Canvas {
        canvas_tool::paint_canvas(painter, editor, view, state, origin, ppp);
    }
    if editor.active_tool == ToolId::Select {
        node_edit::paint_nodes(painter, editor, view, state, origin, hover, ppp);
        select::paint_select_box(painter, view, state, origin, ppp);
    }
    export_region::paint_region(painter, editor, view, origin, ppp);
    if lassoing(editor) {
        lasso::paint_lasso(painter, view, state, origin, hover, ppp);
    }
    if editor.drawing_river() {
        river::paint_river(painter, editor, view, state, origin, hover, ppp);
        return;
    }
    if editor.active_tool == ToolId::Path {
        if editor.path_editing_points() {
            node_edit::paint_nodes(painter, editor, view, state, origin, hover, ppp);
        }
        path::paint_path(painter, editor, view, state, origin, hover, ppp);
        return;
    }
    if editor.active_tool == ToolId::Cartography {
        cartography_preview::paint_preview(painter, editor, view, origin, hover, ppp);
        return;
    }
    if editor.active_tool == ToolId::Stamp {
        scatter::paint_scatter_cursor(painter, editor, view, state, origin, hover, ppp);
        return;
    }
    brush::paint_brush(painter, editor, view, state, origin, hover, ppp);
}

#[cfg(test)]
mod tests {
    use super::test_util::*;
    use super::*;

    fn double_click(x: f32, y: f32) -> CanvasFrame {
        CanvasFrame {
            double_clicked: true,
            ..click(x, y)
        }
    }

    /// The Landmass Wizard's preview hides the Map's land, so nothing on the Canvas may act on
    /// it (#1166): a drag pans, whatever the tool.
    #[test]
    fn while_the_wizard_previews_the_canvas_only_pans() {
        let mut editor = land_editor();
        editor.active_tool = ToolId::LandBrush;
        editor.preview_wizard(&crate::editor::WizardSettings::default());
        let (mut view, mut state) = (view(), ToolState::default());
        let revision = editor.map().revision();
        let before = view.to_canvas([0.0, 0.0]);
        frame_input(&mut editor, &mut view, &mut state, &click(50.0, 50.0));
        assert_eq!(view.to_canvas([0.0, 0.0]), before);
        let drag = CanvasFrame {
            any_dragging: true,
            dragging: true,
            drag_delta: egui::vec2(10.0, 5.0),
            ..input()
        };
        frame_input(&mut editor, &mut view, &mut state, &drag);
        assert_ne!(view.to_canvas([0.0, 0.0]), before);
        assert_eq!(editor.map().revision(), revision);

        editor.end_wizard_preview();
        frame_input(&mut editor, &mut view, &mut state, &click(50.0, 50.0));
        assert_ne!(editor.map().revision(), revision, "the brush paints again");
    }

    #[test]
    fn the_second_click_of_a_double_click_that_picked_a_landmass_does_not_paint() {
        let (mut editor, mut view, mut state) = with_land();
        frame_input(&mut editor, &mut view, &mut state, &click(150.0, 125.0));
        assert_eq!(editor.active_tool, ToolId::LandBrush);
        let (steps, revision) = (editor.history_steps(), editor.map().revision());
        // egui reports the second click as a click as well as a double-click.
        frame_input(
            &mut editor,
            &mut view,
            &mut state,
            &double_click(150.0, 125.0),
        );
        assert_eq!(editor.history_steps(), steps);
        assert_eq!(editor.map().revision(), revision);
        assert!(!editor.gesture_open());
        // The next click is a dab again.
        frame_input(&mut editor, &mut view, &mut state, &click_at(300.0, 300.0));
        assert_eq!(editor.history_steps().1, steps.1 + 1);
    }

    #[test]
    fn a_press_after_the_pick_paints_and_clears_the_mark() {
        let (mut editor, mut view, mut state) = with_land();
        frame_input(&mut editor, &mut view, &mut state, &click(150.0, 125.0));
        assert_eq!(editor.active_tool, ToolId::LandBrush);
        let steps = editor.history_steps().1;
        frame_input(&mut editor, &mut view, &mut state, &press(300.0, 300.0));
        frame_input(&mut editor, &mut view, &mut state, &drag_to(320.0, 320.0));
        frame_input(&mut editor, &mut view, &mut state, &release(320.0, 320.0));
        assert_eq!(editor.history_steps().1, steps + 1);
        // The mark went with that press: a later double-click paints like any click.
        frame_input(
            &mut editor,
            &mut view,
            &mut state,
            &double_click(400.0, 400.0),
        );
        assert_eq!(editor.history_steps().1, steps + 2);
    }

    #[test]
    fn choosing_another_tool_after_the_pick_clears_the_mark() {
        let (mut editor, mut view, mut state) = with_land();
        frame_input(&mut editor, &mut view, &mut state, &click(150.0, 125.0));
        editor.active_tool = ToolId::Pan;
        frame_input(&mut editor, &mut view, &mut state, &input());
        editor.active_tool = ToolId::LandBrush;
        let steps = editor.history_steps().1;
        frame_input(
            &mut editor,
            &mut view,
            &mut state,
            &double_click(400.0, 400.0),
        );
        assert_eq!(editor.history_steps().1, steps + 1);
    }
}
