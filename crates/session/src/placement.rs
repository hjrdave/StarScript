//! Where new Objects go, and the placing edits that need no tool state: erasing Stamps,
//! shuffling variants and adding the credits Label.

use starscript_core::asset::AssetRef;
use starscript_core::scatter;
use starscript_core::{Align, Command, Id, Label, Node, Point};

use crate::step::run_step;
use crate::{EditError, Session};

/// What is being placed, which picks the template's Group it goes into while no Group is
/// active ([`Session::placement_parent`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Placing {
    /// A Landmass, Lake or River.
    Land,
    /// A Stamp.
    Stamp,
    /// A Label.
    Label,
}

impl Session {
    /// The template's Group for what is being placed, if the Map still has it.
    fn default_group(&self, placing: Placing) -> Option<Id> {
        let groups = &self.default_groups;
        let group = match placing {
            Placing::Land => groups.land,
            Placing::Stamp => groups.assets,
            Placing::Label => groups.labels,
        };
        group.filter(|&id| matches!(self.map().node(id), Some(Node::Group(_))))
    }

    /// The Group new Objects go into: the active Group, else the template's Group for
    /// `placing`. `None` puts them at the top level; tools never create a Group (#640), except
    /// a scatter stroke (ADR 0022). Groups are not categorised (ADR 0014), so what is being
    /// placed does not pick the Group.
    pub fn placement_parent(&self, placing: Placing) -> Option<Id> {
        self.active_group()
            .filter(|&id| self.map().contains(id))
            .or_else(|| self.default_group(placing))
    }

    /// Removes the Stamps in the active Group and the Groups in it (at the top level when no
    /// Group is active) whose Anchor is within `radius` of the stroke `points`, as one Undo
    /// step. Stamps in other Groups are never touched. Returns whether any was removed.
    pub fn erase_stamps(&mut self, points: &[Point], radius: f64) -> Result<bool, EditError> {
        let group = self.active_group().filter(|&id| self.map().contains(id));
        let Some(command) = scatter::erase_command(self.map(), group, points, radius) else {
            return Ok(false);
        };
        self.run(&command, self.selection().to_vec())?;
        Ok(true)
    }

    /// Shuffle variant: each selected Stamp takes a random Asset, picked from `seed`, from its
    /// own Variant group, which `group_of` gives. All as one Undo step. Returns `false` when
    /// no selected Stamp has another variant to take.
    pub fn shuffle_variants(
        &mut self,
        group_of: impl Fn(&AssetRef) -> Vec<AssetRef>,
        seed: u64,
    ) -> Result<bool, EditError> {
        let commands = scatter::shuffle_commands(self.map(), self.selection(), group_of, seed);
        if commands.is_empty() {
            return Ok(false);
        }
        run_step(self, "Shuffle Variant", commands, None)?;
        Ok(true)
    }

    /// Adds `lines`, the credit lines for the Assets the Map uses, as one left-aligned Label
    /// near the bottom-left corner of the Canvas, where new Labels go, as one Undo step
    /// ("Add Credits Label"), and selects it. `None` when there are no lines.
    pub fn add_credits_label(&mut self, lines: &[String]) -> Result<Option<Id>, EditError> {
        if lines.is_empty() {
            return Ok(None);
        }
        let canvas = self.map().canvas();
        let (width, height) = (f64::from(canvas.width), f64::from(canvas.height));
        let size = (width.min(height) / 80.0).max(8.0);
        let line_height = 1.3;
        let margin = size * 2.0;
        let block = size * line_height * lines.len() as f64;
        let label = Label {
            text: lines.join("\n"),
            position: [margin, (height - margin - block / 2.0).max(block / 2.0)],
            align: Align::Left,
            size: Some(size),
            line_height: Some(line_height),
            ..Label::default()
        };
        let id = Id::new();
        let command = Command::CreateLabel {
            id,
            parent: self.placement_parent(Placing::Label),
            index: None,
            label: Box::new(label),
        };
        run_step(self, "Add Credits Label", vec![command], Some(vec![id]))?;
        Ok(Some(id))
    }
}
