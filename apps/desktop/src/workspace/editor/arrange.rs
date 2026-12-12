//! Restacking the selection, through the Session ([`Session::arrange`]).

use super::*;

impl Editor {
    /// Whether `how` would change the Stacking order of the selection.
    pub fn can_arrange(&self, how: Arrange) -> bool {
        self.session.can_arrange(how)
    }

    /// Restacks the selection, as one Undo step named for what it did.
    pub fn arrange_selection(&mut self, how: Arrange) -> bool {
        if !self.session.can_arrange(how) {
            return false;
        }
        self.end_open_gesture();
        let result = self.session.arrange(how);
        self.stepped(result, false, false).unwrap_or(false)
    }
}
