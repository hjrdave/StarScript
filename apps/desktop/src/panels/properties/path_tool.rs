//! The Path tool's panel (#1205): its Selected Layer empty states, and the Edit Points button
//! a Path selected with the Select tool shows, and the Path style sections (`path.rs`, #1206)
//! under its modes: the selected Paths' in Select and Edit Points, the next Path's in Draw.

use eframe::egui;

use super::{PropertiesPanel, caption, path};
use crate::editor::{Editor, PathMode};

/// What the Path tool's Selected Layer section says with no Path selected.
pub(super) fn path_empty(mode: PathMode) -> &'static str {
    match mode {
        PathMode::Select => "Click a Path to select it.",
        PathMode::Draw => "Click the Canvas to start a Path.",
        PathMode::EditPoints => "Click a Path to edit its points.",
    }
}

/// With one Path selected outside the Path tool: an Edit Points button, which switches to the
/// Path tool in Edit Points mode on it. Nothing for any other Selection.
pub(super) fn edit_points_button(ui: &mut egui::Ui, editor: &mut Editor) {
    let Some(id) = editor.path_target() else {
        return;
    };
    if ui.button("Edit Points").clicked() {
        editor.edit_path_points(id);
    }
    caption(ui, "Or double-click the Path.");
}

impl PropertiesPanel {
    /// Under the Path tool's modes: in Select and Edit Points, the Path style sections and the
    /// Closed switch of the selected Paths; in Draw, the style sections for the next Path,
    /// without the Closed switch, as a Path is closed by clicking its first point (#1208).
    pub(super) fn path_tool_sections(&mut self, ui: &mut egui::Ui, editor: &mut Editor) {
        if editor.path_mode == PathMode::Draw {
            ui.add_space(crate::theme::SPACING[3]);
            next_path_style(ui, editor);
            return;
        }
        if let Some(members) = path::paths(editor.map(), editor.selection()) {
            ui.add_space(crate::theme::SPACING[3]);
            self.path_sections(ui, editor, &members);
        }
    }
}

/// The style sections pointed at the style for the next Path: the preview while drawing and
/// the next Path finished use it, and it stays for the Path after. Not a Map edit, so no Undo
/// step.
fn next_path_style(ui: &mut egui::Ui, editor: &mut Editor) {
    let look = path::Look::of(std::slice::from_ref(&editor.path_style));
    // The style is changed in place, and what changed needs no Undo step.
    let _ = path::path_style_sections(ui, &mut editor.path_style, look);
}
