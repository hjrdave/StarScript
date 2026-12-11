//! Nudging the Selection with the arrow keys (#769), through the Session
//! ([`Session::nudge`]). Folding a held key's repeats into one Undo step is the Editor's.

use std::time::{Duration, Instant};

use starscript_session::{EditError, NUDGE};

use super::*;

/// Nudges this close together join one Undo step, as holding an arrow key repeats it.
const FOLD: Duration = Duration::from_millis(1000);

/// When the last nudge was, and what History and the Selection looked like after it.
pub(super) struct LastNudge {
    at: Instant,
    undo_len: usize,
    selection: Selection,
}

impl Editor {
    /// Moves the selected Objects, and whatever is linked to them, by `offset` Canvas units, as
    /// a move drag does. A nudge of the same Selection soon after the last one, with no other
    /// edit between, joins its Undo step. Locked or pinned Objects stay put and the status bar
    /// says why. Returns whether anything moved.
    pub fn nudge_selection(&mut self, offset: [f64; 2]) -> bool {
        if self.session.selection().is_empty() || self.gesture.is_some() {
            return false;
        }
        let fold = self.last_nudge.as_ref().is_some_and(|last| {
            last.at.elapsed() < FOLD
                && last.undo_len == self.session.undo_len()
                && last.selection == self.session.selection()
                && self.session.undo_label() == Some(NUDGE)
        });
        let result = self.session.nudge(offset);
        // A refused Command forgets the last nudge; a Selection that can't move doesn't.
        let refused = matches!(result, Err(EditError::Refused(_)));
        match self.stepped(result, false, true) {
            Some(true) => {}
            Some(false) => return false,
            None => {
                if refused {
                    self.last_nudge = None;
                }
                return false;
            }
        }
        if fold && let Err(err) = self.session.merge_last() {
            self.error(err.to_string());
        }
        self.last_nudge = Some(LastNudge {
            at: Instant::now(),
            undo_len: self.session.undo_len(),
            selection: self.session.selection().to_vec(),
        });
        true
    }
}
