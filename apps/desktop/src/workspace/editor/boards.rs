//! Artboards from the editor's side: making, duplicating, deleting and promoting them, each
//! one Undo step, through the Session. The board selected with the Artboard tool is the
//! Editor's.

use starscript_core::Id;

use super::Editor;

impl Editor {
    /// Adds an Artboard the size of the Canvas, to the right of the other boards, and selects
    /// it ([`Session::new_art_board`](starscript_session::Session::new_art_board)). `None` if
    /// the Command was refused.
    pub fn new_art_board(&mut self) -> Option<Id> {
        let result = self.session.new_art_board();
        let id = self.stepped(result, true, false)?;
        self.select_board(Some(id));
        Some(id)
    }

    /// Adds a copy of the board `id`, with its size and background but none of its Objects,
    /// to the right of the other boards, and selects it.
    pub fn duplicate_board(&mut self, id: Id) -> Option<Id> {
        let result = self.session.duplicate_board(id);
        let copy = self.stepped(result, true, false).flatten()?;
        self.select_board(Some(copy));
        Some(copy)
    }

    /// Deletes the Artboard `id`. Its Objects are kept and sit off the boards. The Canvas is
    /// refused, with a message on the status bar.
    pub fn delete_board(&mut self, id: Id) -> bool {
        let result = self.session.delete_board(id);
        self.ran(result).is_some()
    }

    /// Names the Artboard `id`; `None` or an empty name goes back to the default
    /// "Artboard N". One Undo step.
    pub fn rename_board(&mut self, id: Id, name: Option<String>) -> bool {
        let result = self.session.rename_board(id, name);
        self.ran(result).is_some()
    }

    /// Moves the board `id` up (`delta` -1) or down (+1) among the boards, which draw in this
    /// order, later ones over earlier. `false` at the ends. One Undo step.
    pub fn move_board(&mut self, id: Id, delta: isize) -> bool {
        let result = self.session.move_board(id, delta);
        self.ran(result).unwrap_or(false)
    }

    /// Makes the board `id` the Canvas, which exports. The old Canvas becomes an Artboard and
    /// every Object stays on its board.
    pub fn make_canvas(&mut self, id: Id) -> bool {
        let result = self.session.make_canvas(id);
        self.ran(result).unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use starscript_core::{Canvas, DistanceUnit, Map, Scale};

    fn editor() -> Editor {
        Editor::new(Map::new(Canvas::new(
            500,
            400,
            Scale::new(1.0, DistanceUnit::Miles),
        )))
    }

    #[test]
    fn a_new_or_duplicated_board_is_selected() {
        let mut editor = editor();
        let board = editor.new_art_board().unwrap();
        assert_eq!(editor.selected_board(), Some(board));
        let copy = editor.duplicate_board(board).unwrap();
        assert_eq!(editor.selected_board(), Some(copy));
        assert!(editor.selection().is_empty());
    }

    #[test]
    fn deleting_the_canvas_is_refused_with_a_toast_and_a_deleted_board_is_not_selected() {
        let mut editor = editor();
        let canvas = editor.map().primary_board();
        assert!(!editor.delete_board(canvas));
        let text = &editor.notice().expect("a toast").text;
        assert!(text.contains("can’t be deleted"), "{text}");
        let board = editor.new_art_board().unwrap();
        assert!(editor.delete_board(board));
        assert_eq!(
            editor.selected_board(),
            None,
            "a deleted board is not selected"
        );
    }

    #[test]
    fn making_a_board_the_canvas_keeps_it_selected() {
        let mut editor = editor();
        let board = editor.new_art_board().unwrap();
        assert!(editor.make_canvas(board));
        assert_eq!(editor.selected_board(), Some(board));
    }
}
