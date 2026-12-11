//! What a widget did this frame, and the gesture that turns those edits into one Undo step.

use super::*;

/// What a widget did this frame. A scrub drag begins, changes many times, then finishes;
/// typed entry and a click on a segment do all three in one frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Edit {
    pub began: bool,
    pub changed: bool,
    pub finished: bool,
    /// The reset arrow of an overridden property was clicked.
    pub reset: bool,
}

impl Edit {
    pub fn instant() -> Self {
        Edit {
            began: true,
            changed: true,
            finished: true,
            reset: false,
        }
    }
}

/// Turns [`Edit`]s into one gesture on the Editor: one Undo step per scrub.
#[derive(Default)]
pub struct LiveEdit {
    /// The gesture this edit opened; `None` when it opened none, or joins someone else's.
    owns_gesture: Option<GestureId>,
}

impl Drop for LiveEdit {
    fn drop(&mut self) {
        // The Editor goes with the panel state, taking the open gesture with it.
        if let Some(id) = self.owns_gesture.take() {
            std::mem::forget(id);
        }
    }
}

impl LiveEdit {
    /// Applies `command` (built only when the value changed) to the open gesture, opening
    /// it with `label` first, and closes it when the edit finishes. A gesture someone else
    /// opened is joined and left open.
    pub fn apply(
        &mut self,
        editor: &mut Editor,
        edit: Edit,
        label: &str,
        command: impl FnOnce() -> Command,
    ) {
        self.apply_all(editor, edit, label, || vec![command()]);
    }

    /// [`Self::apply`] for an edit that is several Commands, one per selected item: all of them
    /// are one gesture, so one Undo step puts every item back.
    pub fn apply_all(
        &mut self,
        editor: &mut Editor,
        edit: Edit,
        label: &str,
        commands: impl FnOnce() -> Vec<Command>,
    ) {
        let commands = edit.changed.then(commands);
        // An edit of the "new Landmass" settings changes no Map: no gesture, no Undo step. A
        // gesture a drag's first frame opened has done nothing, so closing it adds no step.
        if let Some(commands) = &commands
            && editor.edit_draft(commands)
        {
            if let Some(id) = self.owns_gesture.take() {
                editor.end_gesture(id);
            }
            return;
        }
        if (edit.began || edit.changed) && self.owns_gesture.is_none() && !editor.gesture_open() {
            let id = editor.begin_gesture(label);
            if editor.is_open(&id) {
                self.owns_gesture = Some(id);
            } else {
                editor.cancel_gesture(id);
            }
        }
        // Escape or undo closed the gesture: a later change is a step of its own.
        if let Some(id) = self.owns_gesture.take_if(|id| !editor.is_open(id)) {
            editor.end_gesture(id);
        }
        if let Some(commands) = commands {
            for (i, command) in commands.into_iter().enumerate() {
                match &self.owns_gesture {
                    Some(id) if i == 0 => {
                        editor.gesture_replace(id, command);
                    }
                    Some(id) => {
                        editor.gesture(id, command);
                    }
                    // Joins a gesture someone else opened, or is a step of its own.
                    None => {
                        let _ = editor.run(command);
                    }
                }
            }
        }
        if edit.finished
            && let Some(id) = self.owns_gesture.take()
        {
            editor.end_gesture(id);
        }
    }
}

/// Runs `command` as a step of its own, or takes it into the "new Landmass" settings when it
/// is aimed at their draft id, with no Undo step.
pub(crate) fn run_or_draft(editor: &mut Editor, command: Command) {
    if !editor.edit_draft(std::slice::from_ref(&command)) {
        let _ = editor.run(command);
    }
}
