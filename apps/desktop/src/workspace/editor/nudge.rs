//! Nudging the Selection with the arrow keys (#769).

use std::time::{Duration, Instant};

use super::*;

/// The Undo label of a nudge.
const NUDGE: &str = "Nudge";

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
        let Some(along) = self.linked_movers() else {
            return false;
        };
        let moving: Vec<Id> = self
            .session
            .selection()
            .iter()
            .copied()
            .chain(along)
            .collect();
        // A drag says nothing when a move is refused, since the selection box shows the lock;
        // a key press would otherwise seem ignored.
        let blocked = |map: &Map| {
            moving.iter().find_map(|&id| {
                if map.is_locked(id) {
                    Some((id, "locked"))
                } else if map.is_pinned(id) {
                    Some((id, "pinned"))
                } else {
                    None
                }
            })
        };
        if let Some((id, why)) = blocked(self.session.map()) {
            let name = node_name(self.session.map(), id);
            self.error(format!("“{name}” is {why}, so the selection can't move"));
            return false;
        }
        let commands = self.move_commands(&moving, offset);
        if commands.is_empty() {
            return false;
        }
        let fold = self.last_nudge.as_ref().is_some_and(|last| {
            last.at.elapsed() < FOLD
                && last.undo_len == self.session.undo_len()
                && last.selection == self.session.selection()
                && self.session.undo_label() == Some(NUDGE)
        });
        let moved = self.in_gesture(NUDGE, |gesture| {
            for command in commands {
                if !gesture.run(command) {
                    return Err(());
                }
            }
            Ok(())
        });
        if !matches!(moved, Some(Ok(()))) {
            self.last_nudge = None;
            return false;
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

    /// The Commands that move `ids` by `offset`: one for the Landmasses, Lakes and Rivers,
    /// then one per Label and per Stamp. Other nodes don't move.
    fn move_commands(&self, ids: &[Id], offset: [f64; 2]) -> Vec<Command> {
        let mut seen = HashSet::new();
        let ids: Vec<Id> = ids.iter().copied().filter(|&id| seen.insert(id)).collect();
        let outlines: Vec<Id> = ids
            .iter()
            .copied()
            .filter(|&id| {
                matches!(self.session.map().node(id), Some(Node::Object(o)) if o.kind.geometry().is_some())
            })
            .collect();
        let translate = (!outlines.is_empty()).then_some(Command::Translate {
            ids: outlines,
            offset,
        });
        let labels = ids.iter().filter_map(|&id| {
            self.label(id).map(|label| Command::SetLabel {
                id,
                label: Box::new(crate::handles::moved(label, offset)),
            })
        });
        let stamps = ids.iter().filter_map(|&id| {
            self.stamp(id).map(|stamp| Command::SetStamp {
                id,
                stamp: Box::new(crate::handles::moved_stamp(stamp, offset)),
            })
        });
        translate.into_iter().chain(labels).chain(stamps).collect()
    }
}
