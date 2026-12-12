//! Artboards: making, duplicating, deleting, renaming, reordering and promoting them, each one
//! Undo step.

use starscript_core::{Command, Id, Point};

use crate::step::run_step;
use crate::{EditError, Session};

/// The empty space left between a new board and the ones before it, in Canvas units.
pub const BOARD_GAP: f64 = 256.0;

impl Session {
    /// Where a new board goes: level with the Canvas's top, to the right of every board.
    fn next_board_origin(&self) -> Point {
        let right = self
            .map()
            .boards()
            .iter()
            .map(|board| board.canvas.rect().max[0])
            .fold(f64::MIN, f64::max);
        [right + BOARD_GAP, self.map().canvas().origin[1]]
    }

    /// Adds an Artboard the size of the Canvas, to the right of the other boards, and
    /// returns its id. Empties the Selection, so a front end can select the new board.
    pub fn new_art_board(&mut self) -> Result<Id, EditError> {
        let canvas = self.map().canvas();
        let (width, height) = (canvas.width, canvas.height);
        let id = Id::new();
        let command = Command::CreateBoard {
            id,
            name: None,
            origin: self.next_board_origin(),
            width,
            height,
            index: None,
        };
        run_step(self, "Add Artboard", vec![command], Some(Vec::new()))?;
        Ok(id)
    }

    /// Adds a copy of the board `id`, with its size and background but none of its Objects,
    /// to the right of the other boards, and returns the copy's id. Empties the Selection, as
    /// [`Session::new_art_board`] does. `None` when there is no board `id`.
    pub fn duplicate_board(&mut self, id: Id) -> Result<Option<Id>, EditError> {
        let Some(source) = self.map().board(id).map(|board| board.canvas.clone()) else {
            return Ok(None);
        };
        let Some(label) = self.map().board_label(id) else {
            return Ok(None);
        };
        let copy = Id::new();
        let create = Command::CreateBoard {
            id: copy,
            name: Some(format!("{label} copy")),
            origin: self.next_board_origin(),
            width: source.width,
            height: source.height,
            index: None,
        };
        let background = Command::SetBoardBackground {
            id: copy,
            background: source.background,
        };
        run_step(
            self,
            "Duplicate Artboard",
            vec![create, background],
            Some(Vec::new()),
        )?;
        Ok(Some(copy))
    }

    /// Deletes the Artboard `id`. Its Objects are kept and sit off the boards. The Canvas is
    /// refused.
    pub fn delete_board(&mut self, id: Id) -> Result<(), EditError> {
        if id == self.map().primary_board() {
            return Err(EditError::DeleteCanvas);
        }
        self.run(&Command::DeleteBoard { id }, self.selection().to_vec())?;
        Ok(())
    }

    /// Names the Artboard `id`; `None` or a blank name goes back to the default
    /// "Artboard N". One Undo step.
    pub fn rename_board(&mut self, id: Id, name: Option<String>) -> Result<(), EditError> {
        let name = name
            .map(|name| name.trim().to_owned())
            .filter(|n| !n.is_empty());
        self.run(
            &Command::RenameBoard { id, name },
            self.selection().to_vec(),
        )?;
        Ok(())
    }

    /// Moves the board `id` up (`delta` -1) or down (+1) among the boards, which draw in this
    /// order, later ones over earlier. Returns `false` at the ends. One Undo step.
    pub fn move_board(&mut self, id: Id, delta: isize) -> Result<bool, EditError> {
        let boards = self.map().boards();
        let Some(index) = boards
            .iter()
            .position(|board| board.id == id)
            .and_then(|at| at.checked_add_signed(delta))
            .filter(|&index| index < boards.len())
        else {
            return Ok(false);
        };
        self.run(
            &Command::ReorderBoard { id, index },
            self.selection().to_vec(),
        )?;
        Ok(true)
    }

    /// Makes the board `id` the Canvas, which exports. The old Canvas becomes an Artboard and
    /// every Object stays on its board. Returns `false` when it already is the Canvas.
    pub fn make_canvas(&mut self, id: Id) -> Result<bool, EditError> {
        if id == self.map().primary_board() {
            return Ok(false);
        }
        self.run(&Command::SetPrimaryBoard { id }, self.selection().to_vec())?;
        Ok(true)
    }
}
