use std::time::{Duration, Instant};

use super::*;

/// How long after an arrow key press the nudge stays one Undo step. Held keys repeat faster.
pub(crate) const NUDGE_PAUSE: Duration = Duration::from_millis(700);

impl Editor {
    /// Moves the selection, and what is linked to it, by `delta` Canvas units: an arrow key
    /// press. Presses less than [`NUDGE_PAUSE`] apart fold into one Undo step, which
    /// [`Editor::end_idle_nudge`] or [`Editor::end_nudge`] closes. Returns whether it moved.
    pub fn nudge_selection(&mut self, delta: [f64; 2], now: Instant) -> bool {
        if self.selection.is_empty() || (self.gesture.is_some() && self.nudged.is_none()) {
            return false;
        }
        let Some(commands) = crate::tools::nudge_commands(self, delta) else {
            return false;
        };
        if self.nudged.is_none() && self.open_gesture("Nudge").is_none() {
            return false;
        }
        let mut moved = true;
        for command in commands {
            moved &= self.execute_in_gesture(&command).is_ok();
        }
        self.nudged = Some(now);
        moved
    }

    /// Ends the nudge, if one is open, as one Undo step.
    pub fn end_nudge(&mut self) {
        if self.nudged.take().is_some() {
            self.close_gesture(true);
        }
    }

    /// Ends the nudge once [`NUDGE_PAUSE`] has passed since the last press. Returns whether
    /// one is still open, so the caller can ask for a repaint to check again.
    pub fn end_idle_nudge(&mut self, now: Instant) -> bool {
        match self.nudged {
            Some(last) if now.saturating_duration_since(last) >= NUDGE_PAUSE => {
                self.end_nudge();
                false
            }
            Some(_) => true,
            None => false,
        }
    }
}
