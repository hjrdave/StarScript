//! The Editor's Selection: replacing it, picks that switch tools, and the Canvas or Artboard
//! the Artboard tool selects.

use super::*;

impl Editor {
    pub fn selection(&self) -> &[Id] {
        self.session.selection()
    }

    pub fn active_group(&self) -> Option<Id> {
        self.session.active_group()
    }

    /// Replaces the Selection. The active Group follows it: a selected Group, or the Group
    /// holding a selected Object.
    pub fn select(&mut self, ids: Vec<Id>) {
        self.session.select(ids);
        self.selection_replaced();
    }

    /// Replaces the Selection with what the person picked in the layer tree or with the
    /// Select tool. A pick that changes the Selection to exactly one Landmass makes the Land
    /// Brush the active tool, so a stroke paints into that Landmass. Switching into it from
    /// another tool puts it in Paint; when the Land Brush is already active its mode (Erase,
    /// Raise, Lower, a lasso) stays. Picking the same Selection again leaves the tool alone,
    /// so choosing Select afterwards sticks, and so does a tool the Export dialog is drawing a
    /// region with. Switching tools is not a Map edit: it makes no Undo step.
    pub(crate) fn pick_selection(&mut self, ids: Vec<Id>) {
        let changed = self.session.selection() != ids;
        self.select(ids);
        if changed
            && self.active_tool != ToolId::ExportRegion
            && let [id] = self.session.selection()[..]
            && matches!(
                self.session.map().node(id),
                Some(Node::Object(o)) if matches!(o.kind, ObjectKind::Landmass(_))
            )
        {
            let switching = self.active_tool != ToolId::LandBrush;
            self.active_tool = ToolId::LandBrush;
            if switching {
                self.set_land_mode(LandMode::Paint);
                self.picked_land_brush = true;
            }
        }
    }

    /// Makes `tool` the active tool, as the person picked it from the tool dock or with its
    /// key. Picking the Select tool from another tool starts it fresh: nothing is selected, so
    /// the Properties panel shows the Select tool's empty state. Picking the active tool again
    /// changes nothing.
    pub(crate) fn choose_tool(&mut self, tool: ToolId) {
        if tool == ToolId::Select && self.active_tool != ToolId::Select {
            self.select(Vec::new());
        }
        self.active_tool = tool;
    }

    /// Whether the last pick switched to the Land Brush and no press has come since; the
    /// mark is cleared. See [`crate::tools::canvas_input`].
    pub(crate) fn take_picked_land_brush(&mut self) -> bool {
        std::mem::take(&mut self.picked_land_brush)
    }

    /// The board selected with the Artboard tool: the Canvas or an Artboard. A board that
    /// no longer exists (deleted, or undone away) is not selected.
    pub fn selected_board(&self) -> Option<Id> {
        self.selected_board
            .filter(|&id| self.session.map().board(id).is_some())
    }

    /// Selects the board `id`, which empties the Selection; `None` deselects.
    pub fn select_board(&mut self, id: Option<Id>) {
        if id.is_some() {
            self.select(Vec::new());
        }
        self.selected_board = id.filter(|&id| self.session.map().board(id).is_some());
    }

    /// Whether the Canvas itself is selected (by the Artboard tool).
    pub fn canvas_selected(&self) -> bool {
        self.selected_board() == Some(self.session.map().primary_board())
    }

    /// Selects the Canvas, which empties the Selection; `false` deselects it.
    pub fn select_canvas(&mut self, selected: bool) {
        let canvas = selected.then(|| self.session.map().primary_board());
        self.select_board(canvas);
    }

    /// The selected Landmasses and Lakes, which move and resize with the handles.
    pub fn selected_outlines(&self) -> Vec<Id> {
        self.session.selection()
            .iter()
            .copied()
            .filter(|&id| {
                matches!(self.session.map().node(id), Some(Node::Object(o)) if o.kind.geometry().is_some())
            })
            .collect()
    }

    pub fn is_selected(&self, id: Id) -> bool {
        self.session.selection().contains(&id)
    }
}
