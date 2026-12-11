//! Editing selected Rivers: their bends and the widths of their points.

use starscript_core::{Command, Id, Node, NodeRef, ObjectKind, River};

use crate::step::run_step;
use crate::{EditError, Session};

impl Session {
    /// The selected Rivers, with their contents.
    pub fn selected_rivers(&self) -> Vec<(Id, River)> {
        self.selection()
            .iter()
            .filter_map(|&id| match self.map().node(id) {
                Some(Node::Object(object)) => match &object.kind {
                    ObjectKind::River(river) => Some((id, (**river).clone())),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    /// Gives every selected River the bends of the seed `step` along from its own, as one
    /// Undo step. Their points stay where they are. Returns whether a River was selected.
    pub fn step_river_seeds(&mut self, step: i32) -> Result<bool, EditError> {
        let rivers = self.selected_rivers();
        if rivers.is_empty() {
            return Ok(false);
        }
        let commands = rivers
            .into_iter()
            .map(|(id, river)| {
                let seed = river.seed().wrapping_add_signed(step);
                Command::SetRiver {
                    id,
                    river: Box::new(river.with_seed(seed)),
                }
            })
            .collect();
        run_step(self, "Edit River", commands, None)?;
        Ok(true)
    }

    /// Scales the widths of the points `nodes` of the River `id` by `factor`, kept in range.
    /// One Undo step. Returns `false`, changing nothing, when `id` is not a River or `nodes`
    /// is empty.
    pub fn scale_river_widths(
        &mut self,
        id: Id,
        nodes: &[NodeRef],
        factor: f64,
    ) -> Result<bool, EditError> {
        let Some(Node::Object(object)) = self.map().node(id) else {
            return Ok(false);
        };
        let ObjectKind::River(river) = &object.kind else {
            return Ok(false);
        };
        if nodes.is_empty() {
            return Ok(false);
        }
        let mut path = river.path().to_vec();
        for node in nodes {
            if let Some(point) = path.get_mut(node.index) {
                point.width = (point.width * factor).clamp(
                    starscript_core::MIN_RIVER_WIDTH,
                    starscript_core::MAX_RIVER_WIDTH,
                );
            }
        }
        let river = Box::new((**river).clone().with_path(path));
        self.run(&Command::SetRiver { id, river }, self.selection().to_vec())?;
        Ok(true)
    }
}
