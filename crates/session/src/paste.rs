//! Copy, Cut and Paste on a Session: the selected branches to a [`Clipboard`] and back, each
//! edit through Commands. Reading and writing the system clipboard is the front end's job.

use std::collections::HashSet;

use starscript_core::asset::AssetRef;
use starscript_core::{
    Command, ExecuteError, HistoryError, Id, Node, ObjectKind, PasteGaps, Point, Rect, Subtree,
};

use crate::{Clipboard, Session};

/// What [`Session::cut_selection`] did.
#[derive(Debug)]
pub struct Cut {
    /// The selected branches, copied whole, locked ones too.
    pub clipboard: Clipboard,
    /// Whether some selected branches were locked, or held something locked, so they were
    /// copied but stay.
    pub kept_locked: bool,
    /// Removing the other originals as one Undo step: `None` when every branch was locked.
    pub removed: Option<Result<(), ExecuteError>>,
}

/// Why [`Session::paste`] pasted nothing. The Map is as it was.
#[derive(Debug, thiserror::Error)]
pub enum PasteError {
    /// The Undo step could not be opened, as when another is already open.
    #[error(transparent)]
    History(#[from] HistoryError),
    /// A Command was refused.
    #[error(transparent)]
    Command(#[from] ExecuteError),
}

impl Session {
    /// The selected branches, in stacking order, without any that sit inside another selected
    /// branch.
    pub fn selected_roots(&self) -> Vec<Id> {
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
                roots.push((self.tree_path(id), id));
            }
        }
        roots.sort();
        roots.into_iter().map(|(_, id)| id).collect()
    }

    /// The sibling positions from the root down to `id`: sorting by it gives stacking order.
    fn tree_path(&self, id: Id) -> Vec<usize> {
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

    /// The node `id` and everything inside it, or `None` if there is no such node.
    fn subtree(&self, id: Id) -> Option<Subtree> {
        Some(Subtree {
            id,
            node: self.map().node(id)?.clone(),
            children: self
                .map()
                .children(Some(id))
                .iter()
                .filter_map(|&child| self.subtree(child))
                .collect(),
        })
    }

    /// Copies the selected Groups and Objects, with everything inside them, locked ones too.
    /// `None` when nothing is selected.
    ///
    /// `extent` gives the box a front end draws an Object in when the Map alone cannot say,
    /// such as a Label's text block or a Stamp's art; it is `|_| None` without one. The
    /// clipboard's center is the middle of the copied Objects: their boxes, else their
    /// outlines, else (for a Stamp or a Label) their positions.
    pub fn copy_selection(&self, extent: impl FnMut(Id) -> Option<Rect>) -> Option<Clipboard> {
        let roots = self.selected_roots();
        (!roots.is_empty()).then(|| self.clipboard_of(&roots, extent))
    }

    /// The branches `roots` as a clipboard, with the middle of their Objects as its center.
    fn clipboard_of(&self, roots: &[Id], mut extent: impl FnMut(Id) -> Option<Rect>) -> Clipboard {
        let map = self.map();
        let mut points: Vec<Point> = Vec::new();
        let mut pending = roots.to_vec();
        while let Some(id) = pending.pop() {
            let Some(Node::Object(object)) = map.node(id) else {
                pending.extend(map.children(Some(id)));
                continue;
            };
            if let Some(rect) = extent(id) {
                points.extend([rect.min, rect.max]);
            } else if let Some(geometry) = object.kind.geometry() {
                points.extend(geometry.0.iter().flat_map(|polygon| &polygon.exterior));
            } else {
                match &object.kind {
                    ObjectKind::Stamp(stamp) => points.push(stamp.position),
                    ObjectKind::Label(label) => points.push(label.position),
                    _ => {}
                }
            }
        }
        let center = points.split_first().map(|(&first, rest)| {
            let (min, max) = rest.iter().fold((first, first), |(min, max), &[x, y]| {
                (
                    [min[0].min(x), min[1].min(y)],
                    [max[0].max(x), max[1].max(y)],
                )
            });
            [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0]
        });
        let subtrees = roots.iter().filter_map(|&id| self.subtree(id)).collect();
        Clipboard::new(subtrees, center)
    }

    /// Copies the selection as [`Session::copy_selection`] does, then removes the originals
    /// as one Undo step. Locked Groups and Objects are copied but stay. `None` when nothing
    /// is selected.
    pub fn cut_selection(&mut self, extent: impl FnMut(Id) -> Option<Rect>) -> Option<Cut> {
        let roots = self.selected_roots();
        if roots.is_empty() {
            return None;
        }
        let clipboard = self.clipboard_of(&roots, extent);
        let removable: Vec<Id> = roots
            .iter()
            .copied()
            .filter(|&id| !self.branch_locked(id))
            .collect();
        let kept_locked = removable.len() < roots.len();
        let removed = (!removable.is_empty())
            .then(|| self.run(&Command::Delete { ids: removable }, Vec::new()));
        Some(Cut {
            clipboard,
            kept_locked,
            removed,
        })
    }

    /// Whether `id`, a Group above it or anything inside it is locked.
    fn branch_locked(&self, id: Id) -> bool {
        let map = self.map();
        let mut stack = vec![id];
        map.is_locked(id) || {
            let mut found = false;
            while let Some(at) = stack.pop() {
                found |= map.node(at).is_some_and(Node::locked);
                stack.extend(map.children(Some(at)));
            }
            found
        }
    }

    /// What pasting `clipboard` would need that this Map lacks, for a front end to ask about
    /// before it pastes. `asset_available` says whether an Asset is installed and
    /// `font_available` whether a font family is bundled; what the Map embeds counts too.
    pub fn paste_gaps(
        &self,
        clipboard: &Clipboard,
        asset_available: impl Fn(&AssetRef) -> bool,
        font_available: impl Fn(&str) -> bool,
    ) -> PasteGaps {
        self.map()
            .paste_gaps(&clipboard.subtrees, asset_available, font_available)
    }

    /// Pastes `clipboard` as one Undo step, with the middle of the pasted Objects at `at`
    /// (Canvas units). It goes above the selected Group, or on top when nothing is selected,
    /// and joins the board under `at`. The pasted items become the Selection; their ids are
    /// returned.
    ///
    /// Labels whose style this Map lacks follow its default style, and those whose font
    /// family neither `font_available` nor the Map's embedded fonts provide get
    /// `fallback_family`. Stamps whose Asset is missing paste anyway, as placeholders.
    pub fn paste(
        &mut self,
        mut clipboard: Clipboard,
        at: Point,
        font_available: impl Fn(&str) -> bool,
        fallback_family: &str,
    ) -> Result<Vec<Id>, PasteError> {
        let (parent, index) = self.paste_destination(clipboard.has_objects);
        self.map()
            .fit_for_paste(&mut clipboard.subtrees, font_available, fallback_family);
        let mut new_ids = Vec::new();
        let mut tops = Vec::new();
        for root in &clipboard.subtrees {
            let top = Id::new();
            tops.push(top);
            new_ids.push(top);
            let mut pending: Vec<&Subtree> = root.children.iter().rev().collect();
            while let Some(tree) = pending.pop() {
                new_ids.push(Id::new());
                pending.extend(tree.children.iter().rev());
            }
        }
        let offset = clipboard
            .center
            .map_or([0.0, 0.0], |c| [at[0] - c[0], at[1] - c[1]]);
        let command = Command::Paste {
            parent,
            index,
            subtrees: clipboard.subtrees,
            new_ids: new_ids.clone(),
            offset,
        };
        self.begin_step(command.label())?;
        if let Err(err) = self.paste_in_step(&command, new_ids, at) {
            // Rolling back fails only when no Undo step is open, and one was opened above.
            let _ = self.rollback_step();
            return Err(err.into());
        }
        self.select(tops.clone());
        self.commit_step()?;
        Ok(tops)
    }

    /// Runs the paste `command` in the open Undo step, then moves the pasted Objects onto the
    /// board under `at`: what is pasted belongs to the board it lands on.
    fn paste_in_step(
        &mut self,
        command: &Command,
        new_ids: Vec<Id>,
        at: Point,
    ) -> Result<(), ExecuteError> {
        self.execute(command)?;
        let membership = self.map().membership_at(at);
        let moved: Vec<Id> = new_ids
            .into_iter()
            .filter(|&id| {
                matches!(self.map().node(id), Some(Node::Object(o)) if o.membership != membership)
                    && !self.map().is_locked(id)
            })
            .collect();
        if moved.is_empty() {
            return Ok(());
        }
        self.execute(&Command::SetMembership {
            ids: moved,
            membership,
        })
    }

    /// The Group (`None` for the top level) and position pasted items go in. Groups go just
    /// above the selected item; Objects go on top of the selected Group, or of the Group
    /// holding the selected Object, or of the active Group, else on top of the top level.
    fn paste_destination(&self, has_objects: bool) -> (Option<Id>, Option<usize>) {
        let map = self.map();
        let selected = self.selected_roots().last().copied();
        if !has_objects {
            return match selected {
                Some(id) => {
                    let parent = map.parent(id);
                    let index = map
                        .children(parent)
                        .iter()
                        .position(|&c| c == id)
                        .map(|i| i + 1);
                    (parent, index)
                }
                None => (None, None),
            };
        }
        let group = match selected.and_then(|id| map.node(id).map(|n| (id, n.is_group()))) {
            Some((id, true)) => Some(id),
            Some((id, false)) => map.parent(id),
            None => self.active_group().filter(|&id| map.contains(id)),
        };
        (group, None)
    }
}
