use super::*;

impl Editor {
    /// Creates an empty Group named "Group 001" (the next free number) above the active one,
    /// or on top, selects it and returns its id (ADR 0018). The name stays until the container
    /// is renamed in code (#640 stage 5).
    pub fn new_empty_group(&mut self) -> Option<Id> {
        self.new_group()
    }

    /// Creates an empty Group above the active one (or on top), selects it and returns its id.
    pub fn new_group(&mut self) -> Option<Id> {
        let result = self.session.new_group();
        self.ran(result)
    }

    /// Wraps the selection in a new Group and selects it. One Undo step; refused with a
    /// toast when the selection doesn't share a parent.
    pub fn group_selection(&mut self) -> Option<Id> {
        let result = self.session.group_selection();
        self.ran(result).flatten()
    }

    /// Dissolves the selected Groups, selecting what was inside. One Undo step.
    pub fn ungroup_selection(&mut self) -> bool {
        let result = self.session.ungroup_selection();
        self.ran(result).unwrap_or(false)
    }

    /// The Objects that move or transform with the selection because of Links. When a linked
    /// Group or Object is locked nothing may move, so this says so in the status bar and
    /// returns `None`.
    pub fn linked_movers(&mut self) -> Option<Vec<Id>> {
        match self.session.linked_movers() {
            Ok(movers) => Some(movers),
            Err(err) => {
                self.report(&err, false);
                None
            }
        }
    }

    /// Whether the selection holds two or more Groups or Objects to link.
    pub fn can_link(&self) -> bool {
        self.session.can_link()
    }

    /// Links the selected Groups and Objects so they move and transform together, wherever
    /// they sit in the tree. One Undo step.
    pub fn link_selection(&mut self) -> bool {
        let result = self.session.link_selection();
        self.ran(result).unwrap_or(false)
    }

    /// Whether any selected Group or Object is linked.
    pub fn can_unlink(&self) -> bool {
        self.session.can_unlink()
    }

    /// Takes the selected Groups and Objects out of their Link sets. One Undo step.
    pub fn unlink_selection(&mut self) -> bool {
        let result = self.session.unlink_selection();
        self.ran(result).unwrap_or(false)
    }

    /// Locks or unlocks everything selected as one Undo step.
    pub fn set_selection_locked(&mut self, locked: bool) {
        let result = self.session.set_selection_locked(locked);
        self.stepped(result, false, false);
    }

    /// Pins the selected Objects to the Canvas, or unpins them, as one Undo step.
    pub fn set_selection_pinned(&mut self, pinned: bool) {
        let result = self.session.set_selection_pinned(pinned);
        self.stepped(result, false, false);
    }

    /// Deletes the selection as one Undo step, with an Undo on the toast that says so.
    pub fn delete_selection(&mut self) {
        let result = self.session.delete_selection();
        self.deleted(result);
    }

    /// Says how many items a delete removed, with an Undo on the toast.
    fn deleted(&mut self, result: Result<usize, starscript_session::EditError>) {
        match self.ran(result) {
            None | Some(0) => {}
            Some(1) => self.info_with_undo("Deleted 1 item"),
            Some(n) => self.info_with_undo(format!("Deleted {n} items")),
        }
    }

    /// A Duplicate of `ids` with fresh ids, and the ids of the copies at the top of each
    /// duplicated item ([`Session::duplicate_command`]).
    pub fn duplicate_command(&self, ids: &[Id], offset: [f64; 2]) -> (Command, Vec<Id>) {
        self.session.duplicate_command(ids, offset)
    }

    /// Duplicates the selection in place, just above the originals, and selects the copies.
    /// One Undo step. Returns the copies' ids.
    pub fn duplicate_selection(&mut self) -> Option<Vec<Id>> {
        if self.gesture.is_some() {
            return None;
        }
        let result = self.session.duplicate_selection();
        self.stepped(result, true, false).flatten()
    }

    /// Select All: selects every Object on the active Group.
    pub fn select_all(&mut self) {
        if self.session.select_all() {
            self.selection_replaced();
        }
    }

    /// Select Inverse: selects the Objects of the active Group that are not selected, the
    /// set Select All takes, and deselects the rest, including anything outside the Group.
    /// Not a Map edit, so no Undo step.
    pub fn select_inverse(&mut self) {
        if self.session.select_inverse() {
            self.selection_replaced();
        }
    }

    /// Deselect: empties the Selection; the active Group stays.
    pub fn deselect(&mut self) {
        self.select(Vec::new());
    }

    /// Deletes the active Group with what it holds. One Undo step.
    pub fn delete_active_group(&mut self) {
        let active = self.session.active_group();
        if active.is_some_and(|id| self.session.map().contains(id)) {
            let result = self.session.delete_active_group();
            self.selection_replaced();
            self.deleted(result);
        }
    }
}
