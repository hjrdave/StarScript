//! Grouping, linking, locking, deleting and duplicating the Selection, and selecting within
//! the active Group.

use std::collections::HashSet;

use starscript_core::{Command, Id, Node};

use crate::step::run_step;
use crate::{EditError, Session};

impl Session {
    /// The active Group, if the Map still has it.
    fn live_active_group(&self) -> Option<Id> {
        self.active_group().filter(|&id| self.map().contains(id))
    }

    /// The selected Groups and Objects that are not inside another selected one, bottom of
    /// the Stacking order first.
    fn selection_roots(&self) -> Vec<Id> {
        let map = self.map();
        let listed: HashSet<Id> = self.selection().iter().copied().collect();
        let mut roots: Vec<(Vec<usize>, Id)> = Vec::new();
        for &id in self.selection() {
            if !map.contains(id) || roots.iter().any(|(_, r)| *r == id) {
                continue;
            }
            let inside = std::iter::successors(map.parent(id), |&p| map.parent(p))
                .any(|ancestor| listed.contains(&ancestor));
            if !inside {
                roots.push((self.stacking_path(id), id));
            }
        }
        roots.sort();
        roots.into_iter().map(|(_, id)| id).collect()
    }

    /// The sibling positions from the root down to `id`: sorting by it gives stacking order.
    fn stacking_path(&self, id: Id) -> Vec<usize> {
        let map = self.map();
        let mut path = Vec::new();
        let mut at = id;
        loop {
            let parent = map.parent(at);
            path.push(
                map.children(parent)
                    .iter()
                    .position(|&c| c == at)
                    .unwrap_or(0),
            );
            match parent {
                Some(parent) => at = parent,
                None => break,
            }
        }
        path.reverse();
        path
    }

    /// Creates an empty Group named "Group 001" (the next free number) above the active one,
    /// or on top, selects it and returns its id (ADR 0018).
    pub fn new_group(&mut self) -> Result<Id, EditError> {
        let (parent, index) = match self.live_active_group() {
            Some(active) => {
                let parent = self.map().parent(active);
                let position = self
                    .map()
                    .children(parent)
                    .iter()
                    .position(|&id| id == active)
                    .map(|position| position + 1);
                (parent, position)
            }
            None => (None, None),
        };
        let id = Id::new();
        let name = self.map().next_name("Group");
        let command = Command::CreateEmptyGroup {
            id,
            parent,
            index,
            name,
        };
        self.run(&command, vec![id])?;
        Ok(id)
    }

    /// Wraps the Selection in a new Group and selects it. One Undo step; refused when the
    /// Selection doesn't share a parent. `None` with nothing selected.
    pub fn group_selection(&mut self) -> Result<Option<Id>, EditError> {
        let ids = self.selection_roots();
        if ids.is_empty() {
            return Ok(None);
        }
        let id = Id::new();
        let name = self.map().next_name("Group");
        self.run(&Command::CreateGroup { id, ids, name }, vec![id])?;
        Ok(Some(id))
    }

    /// Dissolves the selected Groups, selecting what was inside. One Undo step. Returns
    /// whether there was a Group to dissolve.
    pub fn ungroup_selection(&mut self) -> Result<bool, EditError> {
        let map = self.map();
        let ids: Vec<Id> = self
            .selection_roots()
            .into_iter()
            .filter(|&id| map.node(id).is_some_and(Node::is_group))
            .collect();
        if ids.is_empty() {
            return Ok(false);
        }
        let freed: Vec<Id> = ids
            .iter()
            .flat_map(|&id| map.children(Some(id)).to_vec())
            .collect();
        self.run(&Command::Ungroup { ids }, freed)?;
        Ok(true)
    }

    /// The Objects that move or transform with the Selection because of Links. Refused when
    /// a linked Group or Object is locked, as nothing may move then.
    pub fn linked_movers(&self) -> Result<Vec<Id>, EditError> {
        Ok(self.map().linked_movers(self.selection())?)
    }

    /// Whether the Selection holds two or more Groups or Objects to link.
    pub fn can_link(&self) -> bool {
        self.selection()
            .iter()
            .filter(|&&id| self.map().contains(id))
            .count()
            > 1
    }

    /// Links the selected Groups and Objects so they move and transform together, wherever
    /// they sit in the tree. One Undo step. Returns whether there was enough to link.
    pub fn link_selection(&mut self) -> Result<bool, EditError> {
        if !self.can_link() {
            return Ok(false);
        }
        let ids = self.selection().to_vec();
        self.run(
            &Command::Link { id: Id::new(), ids },
            self.selection().to_vec(),
        )?;
        Ok(true)
    }

    /// Whether any selected Group or Object is linked.
    pub fn can_unlink(&self) -> bool {
        self.selection().iter().any(|&id| self.map().is_linked(id))
    }

    /// Takes the selected Groups and Objects out of their Link sets. One Undo step. Returns
    /// whether any was linked.
    pub fn unlink_selection(&mut self) -> Result<bool, EditError> {
        let ids: Vec<Id> = self
            .selection()
            .iter()
            .copied()
            .filter(|&id| self.map().is_linked(id))
            .collect();
        if ids.is_empty() {
            return Ok(false);
        }
        self.run(&Command::Unlink { ids }, self.selection().to_vec())?;
        Ok(true)
    }

    /// Locks or unlocks everything selected, as one Undo step.
    pub fn set_selection_locked(&mut self, locked: bool) -> Result<(), EditError> {
        let ids = self.selection().to_vec();
        if ids.is_empty() {
            return Ok(());
        }
        let label = if locked { "Lock" } else { "Unlock" };
        let commands = ids
            .into_iter()
            .map(|id| Command::SetLocked { id, locked })
            .collect();
        run_step(self, label, commands, None)
    }

    /// Pins the selected Objects to the Canvas, or unpins them, as one Undo step.
    pub fn set_selection_pinned(&mut self, pinned: bool) -> Result<(), EditError> {
        let ids = self.selection().to_vec();
        if ids.is_empty() {
            return Ok(());
        }
        let label = if pinned {
            "Pin to Canvas"
        } else {
            "Unpin from Canvas"
        };
        let commands = ids
            .into_iter()
            .map(|id| Command::SetMoveLocked { id, locked: pinned })
            .collect();
        run_step(self, label, commands, None)
    }

    /// Deletes the Selection, as one Undo step, and returns how many Groups and Objects were
    /// selected; 0 with nothing selected.
    pub fn delete_selection(&mut self) -> Result<usize, EditError> {
        let ids = self.selection().to_vec();
        if ids.is_empty() {
            return Ok(0);
        }
        let count = ids.len();
        self.run(&Command::Delete { ids }, Vec::new())?;
        Ok(count)
    }

    /// A Duplicate of `ids` with fresh ids, and the ids of the copies at the top of each
    /// duplicated item. Ids inside another listed id come with it.
    pub fn duplicate_command(&self, ids: &[Id], offset: [f64; 2]) -> (Command, Vec<Id>) {
        let map = self.map();
        let listed: HashSet<Id> = ids.iter().copied().collect();
        let mut seen = HashSet::new();
        let mut new_ids = Vec::new();
        let mut tops = Vec::new();
        for &id in ids {
            let mut inside = false;
            let mut above = map.parent(id);
            while let Some(ancestor) = above {
                inside |= listed.contains(&ancestor);
                above = map.parent(ancestor);
            }
            if inside || !seen.insert(id) {
                continue;
            }
            let top = Id::new();
            tops.push(top);
            new_ids.push(top);
            let mut pending = map.children(Some(id)).to_vec();
            while let Some(child) = pending.pop() {
                new_ids.push(Id::new());
                pending.extend(map.children(Some(child)));
            }
        }
        let command = Command::Duplicate {
            ids: ids.to_vec(),
            new_ids,
            offset,
        };
        (command, tops)
    }

    /// Duplicates the Selection in place, just above the originals, and selects the copies.
    /// One Undo step. Returns the copies' ids; `None` with nothing selected.
    pub fn duplicate_selection(&mut self) -> Result<Option<Vec<Id>>, EditError> {
        let ids = self.selection().to_vec();
        if ids.is_empty() {
            return Ok(None);
        }
        let only_groups = ids
            .iter()
            .all(|&id| self.map().node(id).is_some_and(Node::is_group));
        let (command, copies) = self.duplicate_command(&ids, [0.0, 0.0]);
        let label = if only_groups {
            "Duplicate Group"
        } else {
            "Duplicate Objects"
        };
        run_step(self, label, vec![command], Some(copies.clone()))?;
        Ok(Some(copies))
    }

    /// The Objects directly in the active Group, or at the top level when no Group is active.
    pub fn active_group_objects(&self) -> Vec<Id> {
        let map = self.map();
        map.children(self.live_active_group())
            .iter()
            .copied()
            .filter(|&id| matches!(map.node(id), Some(Node::Object(_))))
            .collect()
    }

    /// Select All: selects every Object in the active Group. Not a Map edit, so no Undo
    /// step. Returns whether there was anything to select.
    pub fn select_all(&mut self) -> bool {
        let objects = self.active_group_objects();
        if objects.is_empty() {
            return false;
        }
        self.select(objects);
        true
    }

    /// Select Inverse: selects the Objects of the active Group that are not selected, the
    /// set Select All takes, and deselects the rest, including anything outside the Group.
    /// Not a Map edit, so no Undo step. Returns whether the active Group has any Objects.
    pub fn select_inverse(&mut self) -> bool {
        let objects = self.active_group_objects();
        if objects.is_empty() {
            return false;
        }
        let inverse = objects
            .into_iter()
            .filter(|id| !self.selection().contains(id))
            .collect();
        self.select(inverse);
        true
    }

    /// Deletes the active Group with what it holds, as one Undo step. Returns how many were
    /// deleted, as [`Session::delete_selection`]: 0 with no active Group.
    pub fn delete_active_group(&mut self) -> Result<usize, EditError> {
        let Some(group) = self.live_active_group() else {
            return Ok(0);
        };
        self.select(vec![group]);
        self.delete_selection()
    }
}
