//! The Editor's notices: pushing toasts, drawing them and running their actions.

use std::path::{Path, PathBuf};
use std::time::Instant;

use eframe::egui;

use super::Editor;
use crate::file_actions;
use crate::toast::{self, Toast, ToastAction, ToastKind};

impl Editor {
    /// The newest toast still showing.
    pub fn notice(&self) -> Option<&Toast> {
        self.toasts.items().last()
    }

    /// Draws this tab's toasts top-center over `canvas`, expires them, and runs the action the
    /// user clicked. Actions the history has moved past are dropped first.
    pub fn show_toasts(&mut self, ctx: &egui::Context, canvas: egui::Rect) {
        self.drop_stale_toast_actions();
        if let Some(action) = toast::show(ctx, canvas, &mut self.toasts) {
            self.run_toast_action(action);
        }
    }

    /// Strips the actions the history has moved past from the toasts.
    pub(super) fn drop_stale_toast_actions(&mut self) {
        let (open, depth) = (self.gesture_open(), self.history.undo_len());
        self.toasts.retain_actions(|action| match action {
            ToastAction::Undo { steps } => !open && depth == *steps,
            ToastAction::Reveal(_) => true,
        });
    }

    pub fn info(&mut self, text: impl Into<String>) {
        self.toasts
            .push(text, ToastKind::Info, None, Instant::now());
    }

    pub fn error(&mut self, text: impl Into<String>) {
        self.toasts
            .push(text, ToastKind::Error, None, Instant::now());
    }

    /// Tells the user about a Command they might regret, with an Undo on the toast.
    pub(crate) fn info_with_undo(&mut self, text: impl Into<String>) {
        let action = ToastAction::Undo {
            steps: self.history.undo_len(),
        };
        self.toasts
            .push(text, ToastKind::Info, Some(action), Instant::now());
    }

    /// Tells the user about a file just written, with a button that shows it in the system
    /// file manager.
    pub(crate) fn info_with_reveal(&mut self, text: impl Into<String>, path: PathBuf) {
        self.toasts.push(
            text,
            ToastKind::Info,
            Some(ToastAction::Reveal(path)),
            Instant::now(),
        );
    }

    /// Runs the action a toast carried, if it still applies.
    pub fn run_toast_action(&mut self, action: ToastAction) {
        self.run_toast_action_with(action, file_actions::reveal);
    }

    /// [`Self::run_toast_action`], with `reveal` showing a file in the file manager, so tests
    /// can see the call without one opening.
    pub(crate) fn run_toast_action_with(
        &mut self,
        action: ToastAction,
        reveal: impl FnOnce(&Path) -> Result<(), String>,
    ) {
        match action {
            ToastAction::Undo { steps } => {
                if self.history.undo_len() == steps {
                    self.undo();
                }
            }
            ToastAction::Reveal(path) => {
                if let Err(err) = reveal(&path) {
                    self.error(format!("Couldn’t show the file: {err}"));
                }
            }
        }
    }
}
