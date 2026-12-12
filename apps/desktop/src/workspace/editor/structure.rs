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
        let (parent, index) = match self
            .session
            .active_group()
            .filter(|&id| self.session.map().contains(id))
        {
            Some(active) => {
                let parent = self.session.map().parent(active);
                let position = self
                    .session
                    .map()
                    .children(parent)
                    .iter()
                    .position(|&id| id == active)?;
                (parent, Some(position + 1))
            }
            None => (None, None),
        };
        let id = Id::new();
        let name = self.session.map().next_name("Group");
        let command = Command::CreateEmptyGroup {
            id,
            parent,
            index,
            name,
        };
        self.run_selecting(command, vec![id]).is_ok().then_some(id)
    }

    /// Wraps the selection in a new Group and selects it. One Undo step; refused with a
    /// toast when the selection doesn't share a parent.
    pub fn group_selection(&mut self) -> Option<Id> {
        let ids = self.selected_roots();
        if ids.is_empty() {
            return None;
        }
        let id = Id::new();
        let name = self.session.map().next_name("Group");
        self.run_selecting(Command::CreateGroup { id, ids, name }, vec![id])
            .is_ok()
            .then_some(id)
    }

    /// Dissolves the selected Groups and Groups, selecting what was inside. One Undo step.
    pub fn ungroup_selection(&mut self) -> bool {
        let ids: Vec<Id> = self
            .selected_roots()
            .into_iter()
            .filter(|&id| self.session.map().node(id).is_some_and(Node::is_group))
            .collect();
        if ids.is_empty() {
            return false;
        }
        let freed: Vec<Id> = ids
            .iter()
            .flat_map(|&id| self.session.map().children(Some(id)).to_vec())
            .collect();
        self.run_selecting(Command::Ungroup { ids }, freed).is_ok()
    }

    /// The Objects that move or transform with the selection because of Links. When a linked
    /// Group or Object is locked nothing may move, so this says so in the status bar and
    /// returns `None`.
    pub fn linked_movers(&mut self) -> Option<Vec<Id>> {
        match self.session.map().linked_movers(self.session.selection()) {
            Ok(movers) => Some(movers),
            Err(err) => {
                self.refused(&err.into());
                None
            }
        }
    }

    /// Whether the selection holds two or more Groups or Objects to link.
    pub fn can_link(&self) -> bool {
        self.session
            .selection()
            .iter()
            .filter(|&&id| self.session.map().contains(id))
            .count()
            > 1
    }

    /// Links the selected Groups and Objects so they move and transform together, wherever
    /// they sit in the tree. One Undo step.
    pub fn link_selection(&mut self) -> bool {
        if !self.can_link() {
            return false;
        }
        let ids = self.session.selection().to_vec();
        self.run(Command::Link { id: Id::new(), ids }).is_ok()
    }

    /// Whether any selected Group or Object is linked.
    pub fn can_unlink(&self) -> bool {
        self.session
            .selection()
            .iter()
            .any(|&id| self.session.map().is_linked(id))
    }

    /// Takes the selected Groups and Objects out of their Link sets. One Undo step.
    pub fn unlink_selection(&mut self) -> bool {
        let ids: Vec<Id> = self
            .session
            .selection()
            .iter()
            .copied()
            .filter(|&id| self.session.map().is_linked(id))
            .collect();
        !ids.is_empty() && self.run(Command::Unlink { ids }).is_ok()
    }

    /// Locks or unlocks everything selected as one Undo step.
    pub fn set_selection_locked(&mut self, locked: bool) {
        let ids = self.session.selection().to_vec();
        if ids.is_empty() {
            return;
        }
        let label = if locked { "Lock" } else { "Unlock" };
        self.in_gesture(label, |gesture| {
            for id in ids {
                if !gesture.run(Command::SetLocked { id, locked }) {
                    return Err(());
                }
            }
            Ok(())
        });
    }

    /// Pins the selected Objects to the Canvas, or unpins them, as one Undo step.
    pub fn set_selection_pinned(&mut self, pinned: bool) {
        let ids = self.session.selection().to_vec();
        if ids.is_empty() {
            return;
        }
        let label = if pinned {
            "Pin to Canvas"
        } else {
            "Unpin from Canvas"
        };
        self.in_gesture(label, |gesture| {
            for id in ids {
                let command = Command::SetMoveLocked { id, locked: pinned };
                if !gesture.run(command) {
                    return Err(());
                }
            }
            Ok(())
        });
    }

    pub fn delete_selection(&mut self) {
        if self.session.selection().is_empty() {
            return;
        }
        let ids = self.session.selection().to_vec();
        let count = ids.len();
        if self
            .run_selecting(Command::Delete { ids }, Vec::new())
            .is_ok()
        {
            self.info_with_undo(match count {
                1 => "Deleted 1 item".to_string(),
                n => format!("Deleted {n} items"),
            });
        }
    }

    /// A Duplicate of `ids` with fresh ids, and the ids of the copies at the top of each
    /// duplicated item. Ids inside another listed id come with it.
    pub fn duplicate_command(&self, ids: &[Id], offset: [f64; 2]) -> (Command, Vec<Id>) {
        let listed: HashSet<Id> = ids.iter().copied().collect();
        let mut seen = HashSet::new();
        let mut new_ids = Vec::new();
        let mut tops = Vec::new();
        for &id in ids {
            let mut inside = false;
            let mut above = self.session.map().parent(id);
            while let Some(ancestor) = above {
                inside |= listed.contains(&ancestor);
                above = self.session.map().parent(ancestor);
            }
            if inside || !seen.insert(id) {
                continue;
            }
            tops.push(Id::new());
            new_ids.push(tops[tops.len() - 1]);
            let mut pending = self.session.map().children(Some(id)).to_vec();
            while let Some(child) = pending.pop() {
                new_ids.push(Id::new());
                pending.extend(self.session.map().children(Some(child)));
            }
        }
        let command = Command::Duplicate {
            ids: ids.to_vec(),
            new_ids,
            offset,
        };
        (command, tops)
    }

    /// Duplicates the selection in place, just above the originals, and selects the copies.
    /// One Undo step. Returns the copies' ids.
    pub fn duplicate_selection(&mut self) -> Option<Vec<Id>> {
        if self.session.selection().is_empty() || self.gesture.is_some() {
            return None;
        }
        let ids = self.session.selection().to_vec();
        let only_groups = ids
            .iter()
            .all(|&id| self.session.map().node(id).is_some_and(Node::is_group));
        let (command, copies) = self.duplicate_command(&ids, [0.0, 0.0]);
        let label = if only_groups {
            "Duplicate Group"
        } else {
            "Duplicate Objects"
        };
        let done = self.in_gesture(label, |g| {
            if !g.run(command) {
                return Err(());
            }
            g.editor.select(copies.clone());
            Ok(())
        });
        done.is_some_and(|result| result.is_ok()).then_some(copies)
    }

    /// Select All: selects every Object on the active Group.
    pub fn select_all(&mut self) {
        let objects = self.active_group_objects();
        if !objects.is_empty() {
            self.select(objects);
        }
    }

    /// Select Inverse: selects the Objects of the active Group that are not selected, the
    /// set Select All takes, and deselects the rest, including anything outside the Group.
    /// Not a Map edit, so no Undo step.
    pub fn select_inverse(&mut self) {
        let objects = self.active_group_objects();
        if objects.is_empty() {
            return;
        }
        let inverse = objects
            .into_iter()
            .filter(|id| !self.session.selection().contains(id))
            .collect();
        self.select(inverse);
    }

    /// Deselect: empties the Selection; the active Group stays.
    pub fn deselect(&mut self) {
        self.select(Vec::new());
    }

    /// Deletes the active Group with what it holds. One Undo step.
    pub fn delete_active_group(&mut self) {
        if let Some(group) = self
            .session
            .active_group()
            .filter(|&id| self.session.map().contains(id))
        {
            self.select(vec![group]);
            self.delete_selection();
        }
    }
}
