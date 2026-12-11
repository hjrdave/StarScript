//! Bringing the Editor in line after a Session operation (ADR 0029): the Session returns what
//! it did or why it refused, and the Editor syncs its own state and shows refusals as toasts.

use starscript_core::{ExecuteError, HistoryError};
use starscript_session::EditError;

use starscript_core::Id;

use super::Editor;
use super::gesture::lock_refusal;
use crate::layer_tree::node_name;

/// Whether what a Session operation returned means it changed the Map. One that had nothing
/// to work on returns `false`, `None` or 0, and the Editor leaves its own state alone.
pub(super) trait Done {
    /// Whether the operation changed the Map.
    fn done(&self) -> bool;
}

impl Done for bool {
    fn done(&self) -> bool {
        *self
    }
}

impl<T> Done for Option<T> {
    fn done(&self) -> bool {
        self.is_some()
    }
}

impl Done for usize {
    fn done(&self) -> bool {
        *self > 0
    }
}

impl Done for Id {
    fn done(&self) -> bool {
        true
    }
}

impl Done for starscript_session::Aligned {
    fn done(&self) -> bool {
        self.moved
    }
}

impl Done for () {
    fn done(&self) -> bool {
        true
    }
}

impl Editor {
    /// Shows why a Session operation was refused. With `moving`, the operation only moved
    /// Objects, so a lock refusal says nothing, as a drag's doesn't: the colored selection box
    /// already shows the lock.
    pub(super) fn report(&mut self, err: &EditError, moving: bool) {
        match err {
            EditError::Refused(ExecuteError::History(HistoryError::TransactionOpen)) => {
                self.error("Another edit is still in progress");
            }
            EditError::Refused(err) if moving && lock_refusal(err) => {}
            EditError::Refused(err) => self.refused(err),
            EditError::DeleteCanvas => {
                self.error("The Canvas can’t be deleted. Make another board the Canvas first.");
            }
            EditError::Locked(id) | EditError::Pinned(id) => {
                let name = node_name(self.session.map(), *id);
                let why = if matches!(err, EditError::Locked(_)) {
                    "locked"
                } else {
                    "pinned"
                };
                self.error(format!("“{name}” is {why}, so the selection can't move"));
            }
        }
    }

    /// The result of a Session operation that ran one Command as its own Undo step, as
    /// [`Editor::run_selecting`] would: the Editor follows the restored Selection, or shows
    /// the refusal.
    pub(super) fn ran<T: Done>(&mut self, result: Result<T, EditError>) -> Option<T> {
        match result {
            Ok(value) => {
                // Inside an open gesture the Command joined it and the Selection stayed.
                if value.done() && self.gesture.is_none() {
                    self.restored();
                }
                Some(value)
            }
            Err(err) => {
                self.report(&err, false);
                None
            }
        }
    }

    /// The result of a Session operation that ran several Commands as one Undo step, as a
    /// gesture would: `selects` says whether it selected something new for the Editor to
    /// follow, and `moving` whether it only moved Objects ([`Editor::report`]). A refusal
    /// that rolled the step back restores the Selection it began with.
    pub(super) fn stepped<T: Done>(
        &mut self,
        result: Result<T, EditError>,
        selects: bool,
        moving: bool,
    ) -> Option<T> {
        match result {
            Ok(value) => {
                if selects && value.done() {
                    self.selection_replaced();
                }
                Some(value)
            }
            Err(err) => {
                if matches!(err, EditError::Refused(ExecuteError::Command(_))) {
                    self.restored();
                }
                self.report(&err, moving);
                None
            }
        }
    }
}
