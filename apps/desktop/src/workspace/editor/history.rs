use super::*;

impl Editor {
    pub fn can_undo(&self) -> bool {
        self.gesture.is_none() && self.session.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.gesture.is_none() && self.session.can_redo()
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.session.undo_label()
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.session.redo_label()
    }

    /// Every step in the undo history, oldest first, and how many of them are applied. The
    /// steps past that count are the ones undo moved over and redo can bring back.
    pub fn history_steps(&self) -> (Vec<String>, usize) {
        self.session.history_steps()
    }

    /// Moves the Map to the point where `applied` steps are applied, by undoing or redoing
    /// the steps between. Later steps stay available to redo.
    pub fn jump_to_history(&mut self, applied: usize) {
        self.end_open_gesture();
        let total = self.session.undo_len() + self.session.redo_len();
        let applied = applied.min(total);
        // Each pass must move the history, or something is wrong and the jump stops.
        while self.session.undo_len() > applied {
            let before = self.session.undo_len();
            self.undo();
            if self.session.undo_len() == before {
                break;
            }
        }
        while self.session.undo_len() < applied {
            let before = self.session.undo_len();
            self.redo();
            if self.session.undo_len() == before {
                break;
            }
        }
    }

    pub fn undo(&mut self) {
        self.end_open_gesture();
        if let Ok(true) = self.session.undo() {
            self.restored();
        }
    }

    pub fn redo(&mut self) {
        self.end_open_gesture();
        if let Ok(true) = self.session.redo() {
            self.restored();
        }
    }
}
