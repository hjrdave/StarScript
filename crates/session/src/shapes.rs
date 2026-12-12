//! Union, Subtract and Split apart on the selected Landmasses.

use starscript_core::{Command, Id, Node, ObjectKind};

use crate::step::run_step;
use crate::{EditError, Session};

impl Session {
    /// The selected Landmasses, topmost first.
    pub fn selected_landmasses(&self) -> Vec<Id> {
        let map = self.map();
        let order = map.draw_order();
        let mut ids: Vec<Id> = self
            .selection()
            .iter()
            .copied()
            .filter(|&id| {
                matches!(map.node(id), Some(Node::Object(o)) if matches!(o.kind, ObjectKind::Landmass(_)))
            })
            .collect();
        ids.sort_by_key(|&id| std::cmp::Reverse(order.iter().position(|&o| o == id)));
        ids
    }

    /// How many parts the outline of the Object `id` has; 0 for one with no outline.
    pub fn part_count(&self, id: Id) -> usize {
        match self.map().node(id) {
            Some(Node::Object(o)) => o.kind.geometry().map_or(0, |g| g.0.len()),
            _ => 0,
        }
    }

    /// Whether Union and Subtract have enough to work on: two or more selected Landmasses.
    pub fn can_combine(&self) -> bool {
        self.selected_landmasses().len() >= 2
    }

    /// Whether a selected Landmass has more than one part.
    pub fn can_split(&self) -> bool {
        self.selected_landmasses()
            .iter()
            .any(|&id| self.part_count(id) > 1)
    }

    /// Merges the selected Landmasses into the topmost one, which stays selected. One Undo
    /// step. Returns whether a Landmass was selected.
    pub fn union_selection(&mut self) -> Result<bool, EditError> {
        let ids = self.selected_landmasses();
        let Some(&keeper) = ids.first() else {
            return Ok(false);
        };
        self.run(&Command::Union { ids }, vec![keeper])?;
        Ok(true)
    }

    /// Cuts the topmost selected Landmass out of the others, which stay selected. One Undo
    /// step. Returns whether a Landmass was selected.
    pub fn subtract_selection(&mut self) -> Result<bool, EditError> {
        let ids = self.selected_landmasses();
        if ids.is_empty() {
            return Ok(false);
        }
        let rest: Vec<Id> = ids.iter().skip(1).copied().collect();
        self.run(&Command::Subtract { ids }, rest)?;
        Ok(true)
    }

    /// Makes each part of every selected Landmass a Landmass of its own and selects them all,
    /// as one Undo step. Returns whether any had more than one part.
    pub fn split_selection(&mut self) -> Result<bool, EditError> {
        let targets: Vec<Id> = self
            .selected_landmasses()
            .into_iter()
            .filter(|&id| self.part_count(id) > 1)
            .collect();
        if targets.is_empty() {
            return Ok(false);
        }
        let mut selection = Vec::new();
        let mut commands = Vec::new();
        for id in targets {
            let new_ids: Vec<Id> = (1..self.part_count(id)).map(|_| Id::new()).collect();
            selection.push(id);
            selection.extend(&new_ids);
            commands.push(Command::SplitApart { id, new_ids });
        }
        run_step(self, "Split Apart", commands, Some(selection))?;
        Ok(true)
    }
}
