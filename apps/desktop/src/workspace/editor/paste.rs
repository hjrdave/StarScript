//! Copy, Cut and Paste in the Editor: a thin layer over the Session's (ADR 0029) that adds what
//! needs the renderer (Label text blocks and Stamp art for the copied center, installed Assets,
//! bundled fonts) and the status bar.

use std::collections::HashMap;

use super::*;

impl Editor {
    /// Whether Paste has anything to paste.
    pub fn has_clipboard(&self) -> bool {
        self.clipboard.has_contents()
    }

    /// Makes `clipboard` what Paste pastes: a Copy or Cut in another tab or Map.
    pub fn set_clipboard(&mut self, clipboard: Clipboard) {
        self.clipboard.set(clipboard);
    }

    /// What Paste would need that this Map lacks. `None` when nothing is copied.
    pub fn paste_gaps(&mut self) -> Option<PasteGaps> {
        self.sync_embedded();
        let clipboard = self.clipboard.contents()?;
        Some(self.session.paste_gaps(
            clipboard,
            |asset| {
                self.caches
                    .sprites()
                    .is_none_or(|sprites| sprites.library().asset(asset).is_some())
            },
            bundled_family,
        ))
    }

    /// The text to mirror to the system clipboard after a Copy or Cut, once.
    pub fn take_clipboard_text(&mut self) -> Option<String> {
        self.clipboard.take_text()
    }

    /// The selected branches, in stacking order, without any that sit inside another selected
    /// branch.
    pub(super) fn selected_roots(&self) -> Vec<Id> {
        self.session.selected_roots()
    }

    /// The boxes the Canvas draws the selected branches' Labels and Stamps in, which the
    /// Session cannot measure: it has no fonts or Stamp art.
    fn selected_extents(&mut self) -> HashMap<Id, Rect> {
        let mut extents = HashMap::new();
        let mut pending = self.session.selected_roots();
        while let Some(id) = pending.pop() {
            pending.extend(self.session.map().children(Some(id)));
            let extent = match self.label_layout(id) {
                Some((label, layout)) => {
                    Bounds::around(&layout.corners(&label)).map(|bounds| Rect {
                        min: bounds.min,
                        max: bounds.max,
                    })
                }
                None => self.stamp_bounds(id),
            };
            if let Some(extent) = extent {
                extents.insert(id, extent);
            }
        }
        extents
    }

    /// Copies the selected Groups and Objects, with everything inside them, locked ones too.
    /// Returns false when nothing is selected.
    pub fn copy_selection(&mut self) -> bool {
        let extents = self.selected_extents();
        let Some(clipboard) = self.session.copy_selection(|id| extents.get(&id).copied()) else {
            return false;
        };
        self.clipboard.copied(clipboard);
        true
    }

    /// Copies the selection, then removes the originals as one Undo step. Locked Groups and
    /// Objects are copied but stay.
    pub fn cut_selection(&mut self) {
        if self.gesture.is_some() {
            return;
        }
        let extents = self.selected_extents();
        let Some(cut) = self.session.cut_selection(|id| extents.get(&id).copied()) else {
            return;
        };
        self.clipboard.copied(cut.clipboard);
        if cut.kept_locked {
            self.info("Locked layers were copied but not cut");
        }
        match cut.removed {
            Some(Ok(())) => self.restored(),
            Some(Err(err)) => self.refused(&err),
            None => {}
        }
    }

    /// Pastes what Copy or Cut took, as one Undo step, with the middle of the pasted Objects
    /// at `at` (Canvas units). It goes above the selected Group, or on top when nothing is
    /// selected, and the pasted items become the Selection. Returns their ids.
    pub fn paste(&mut self, at: [f64; 2]) -> Option<Vec<Id>> {
        if self.gesture.is_some() {
            return None;
        }
        let clipboard = self.clipboard.contents()?.clone();
        self.paste_clipboard(clipboard, at)
    }

    /// Pastes `clipboard` as [`Editor::paste`] does, leaving this Map's own clipboard alone:
    /// what a Group or Object dragged in from another window's Map copies.
    pub fn paste_clipboard(&mut self, clipboard: Clipboard, at: [f64; 2]) -> Option<Vec<Id>> {
        if self.gesture.is_some() {
            return None;
        }
        match self
            .session
            .paste(clipboard, at, bundled_family, FALLBACK_FAMILY)
        {
            Ok(tops) => {
                self.selection_replaced();
                Some(tops)
            }
            Err(PasteError::Command(err)) => {
                self.refused(&err);
                None
            }
            Err(PasteError::History(err)) => {
                self.error(err.to_string());
                None
            }
        }
    }
}
