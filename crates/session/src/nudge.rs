//! Nudging the Selection by a small offset, as the arrow keys do (#769).

use std::collections::HashSet;

use starscript_core::{Command, Id, Node};

use crate::align::{label_of, moved_label, moved_stamp, stamp_of};
use crate::step::run_step;
use crate::{EditError, Session};

/// The Undo label of a nudge.
pub const NUDGE: &str = "Nudge";

impl Session {
    /// Moves the selected Objects, and whatever is linked to them, by `offset` Canvas units, as
    /// one Undo step named [`NUDGE`]. Refused, moving nothing, when any of them is locked or
    /// pinned. Returns whether anything moved.
    pub fn nudge(&mut self, offset: [f64; 2]) -> Result<bool, EditError> {
        if self.selection().is_empty() {
            return Ok(false);
        }
        let along = self.linked_movers()?;
        let map = self.map();
        let moving: Vec<Id> = self.selection().iter().copied().chain(along).collect();
        for &id in &moving {
            if map.is_locked(id) {
                return Err(EditError::Locked(id));
            }
            if map.is_pinned(id) {
                return Err(EditError::Pinned(id));
            }
        }
        let commands = self.move_commands(&moving, offset);
        if commands.is_empty() {
            return Ok(false);
        }
        run_step(self, NUDGE, commands, None)?;
        Ok(true)
    }

    /// The Commands that move `ids` by `offset`: one for the Landmasses, Lakes and Rivers,
    /// then one per Label and per Stamp. Other nodes don't move.
    fn move_commands(&self, ids: &[Id], offset: [f64; 2]) -> Vec<Command> {
        let map = self.map();
        let mut seen = HashSet::new();
        let ids: Vec<Id> = ids.iter().copied().filter(|&id| seen.insert(id)).collect();
        let outlines: Vec<Id> = ids
            .iter()
            .copied()
            .filter(
                |&id| matches!(map.node(id), Some(Node::Object(o)) if o.kind.geometry().is_some()),
            )
            .collect();
        let translate = (!outlines.is_empty()).then_some(Command::Translate {
            ids: outlines,
            offset,
        });
        let labels = ids.iter().filter_map(|&id| {
            label_of(map, id).map(|label| Command::SetLabel {
                id,
                label: Box::new(moved_label(label, offset)),
            })
        });
        let stamps = ids.iter().filter_map(|&id| {
            stamp_of(map, id).map(|stamp| Command::SetStamp {
                id,
                stamp: Box::new(moved_stamp(stamp, offset)),
            })
        });
        translate.into_iter().chain(labels).chain(stamps).collect()
    }
}
