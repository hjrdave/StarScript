//! Map files: opening, saving, the Recovery journal and what a crash left behind.

use std::time::SystemTime;

use super::*;
use crate::editor::WizardSettings;
use crate::open_tabs::OpenTabs;
use crate::{dialog, new_map, recovery};

/// The toast shown after opening a Map saved with paint, which was left out (ADR 0026).
const DROPPED_PAINT: &str =
    "This Map had paint, which StarScript no longer supports. It was left out.";

impl DesktopApp {
    /// Adds `folder` to Home's Folders and shows its Map files; a folder added already is
    /// shown, not added twice. What the Add folder… dialog does, which tests call directly.
    pub fn add_home_folder(&mut self, folder: &Path) {
        let index = self.app.folders.add(folder);
        self.win.home.show_folder(index);
    }

    /// Stops listing `folder` on Home. Nothing on disk is touched.
    pub fn remove_home_folder(&mut self, folder: &Path) {
        if let Some(index) = self.app.folders.remove(folder) {
            self.win.home.folder_removed(folder, index);
        }
    }

    /// The folders added to Home, in the order added.
    pub fn home_folders(&self) -> &[PathBuf] {
        self.app.folders.paths()
    }

    /// Opens a Map file in a new tab and shows it, or shows the tab that already has that
    /// file open.
    pub fn open_path(&mut self, path: &Path) -> bool {
        match self.open_file(path) {
            Ok(()) => true,
            Err(message) => {
                self.notify_error(message);
                false
            }
        }
    }

    /// [`Self::open_path`], returning why the file could not be opened instead of showing it.
    fn open_file(&mut self, path: &Path) -> Result<(), String> {
        if let Some(index) = self.tab_for(path) {
            self.focus_tab(index);
            return Ok(());
        }
        match SaveState::open(path) {
            Ok((document, map)) => {
                let mut tab = self.new_tab(map, document);
                let ctx = self.app.egui_ctx.clone();
                tab.editor
                    .start_background_roughness(move || ctx.request_repaint());
                self.app.recent.add(path);
                self.win.home.forget(path);
                tab.editor.info(format!("Opened “{}”", tab.document.name()));
                if tab.document.dropped_paint() {
                    tab.editor.info(DROPPED_PAINT);
                }
                find_recovery(&mut tab, path);
                self.push_tab(tab);
                Ok(())
            }
            Err(err) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                Err(format!("Couldn’t open “{name}”: {err}"))
            }
        }
    }

    /// Revert to Saved: asks before throwing away the active tab's unsaved changes. Does
    /// nothing unless the Map has a file and unsaved changes.
    pub fn request_revert(&mut self) {
        if self
            .tab()
            .is_some_and(|tab| tab.document.path().is_some() && tab.has_unsaved_changes())
        {
            self.win.revert_prompt = true;
        }
    }

    /// Whether Revert to Saved is asking before it throws the changes away, for tests.
    pub fn revert_prompt_open(&self) -> bool {
        self.win.revert_prompt
    }

    /// Reopens the active tab's Map file in the same tab, throwing away the unsaved changes,
    /// the Undo history and their Recovery journal. If the file can't be read, the tab and
    /// its changes stay and the error shows. Returns whether the Map was reverted.
    pub fn revert_to_saved(&mut self) -> bool {
        let Some(tab) = self.tab_mut() else {
            return false;
        };
        let Some(path) = tab.document.path().map(Path::to_path_buf) else {
            return false;
        };
        tab.editor.end_open_gesture();
        let (document, map) = match SaveState::open(&path) {
            Ok(opened) => opened,
            Err(err) => {
                let name = tab.document.name();
                tab.editor.error(format!("Couldn’t revert “{name}”: {err}"));
                return false;
            }
        };
        let mut fresh = self.new_tab(map, document);
        let ctx = self.app.egui_ctx.clone();
        fresh
            .editor
            .start_background_roughness(move || ctx.request_repaint());
        fresh.editor.info(format!(
            "Reverted “{}” to the last save",
            fresh.document.name()
        ));
        let Some(slot) = self.win.tabs.get_mut(self.win.active) else {
            return false;
        };
        let deleted = std::mem::replace(slot, fresh).recovery.reset();
        self.notify_journal_delete(deleted);
        true
    }

    /// The saved Map files open in tabs, in order, and which one is showing, to reopen at the
    /// next launch. Maps never saved are left out.
    pub fn open_tabs(&self) -> OpenTabs {
        let mut active = None;
        let mut paths = Vec::new();
        for (index, tab) in self.win.tabs.iter().enumerate() {
            if let Some(path) = tab.document.path() {
                if index == self.win.active && !self.win.home_active {
                    active = Some(paths.len());
                }
                paths.push(path.to_path_buf());
            }
        }
        OpenTabs { paths, active }
    }

    /// Reopens the tabs that were open when the app last quit, unless there is a crash's
    /// unsaved Map to recover first. Called at launch when no Map file was passed.
    pub fn restore_last_tabs(&mut self) {
        let Some(tabs) = self.app.last_tabs.take() else {
            return;
        };
        if self.app.unsaved.is_empty() {
            self.restore_tabs(&tabs);
        }
    }

    /// Opens the files in `tabs` in order and shows the one that was showing, or Home if Home
    /// was. A file that no longer exists is skipped quietly; one that fails to open shows why,
    /// and the others still open.
    pub fn restore_tabs(&mut self, tabs: &OpenTabs) {
        let mut showing = None;
        let mut errors = Vec::new();
        for (index, path) in tabs.paths.iter().enumerate() {
            if !path.is_file() {
                continue;
            }
            match self.open_file(path) {
                Ok(()) if tabs.active == Some(index) => showing = self.tab_for(path),
                Ok(()) => {}
                Err(message) => errors.push(message),
            }
        }
        match showing {
            Some(index) => self.focus_tab(index),
            None if tabs.active.is_none() => self.win.home_active = true,
            // The tab that was showing could not be opened: the last one opened shows.
            None => {}
        }
        // Shown where they can be seen, not on a tab opened before the one now showing.
        for message in errors {
            self.notify_error(message);
        }
    }

    /// Opens a new Map from the starter template in a new tab and shows it.
    pub fn new_map(&mut self, canvas: Canvas) {
        self.new_map_from(MapTemplate::starter(), canvas);
    }

    /// Opens a new Map from `template` in a new tab and shows it.
    pub fn new_map_from(&mut self, template: Result<MapTemplate, TemplateError>, canvas: Canvas) {
        self.new_map_with_land(template, canvas, None);
    }

    /// Like [`DesktopApp::new_map_from`], with the random land `land` makes on it.
    pub(super) fn new_map_with_land(
        &mut self,
        template: Result<MapTemplate, TemplateError>,
        canvas: Canvas,
        land: Option<WizardSettings>,
    ) {
        let (map, groups, problem) = new_map::start_map_with_land(template, canvas, land);
        let mut tab = self.new_tab(map, SaveState::default());
        tab.editor.set_default_groups(groups);
        match problem {
            Some(problem) => tab.editor.error(problem),
            None => tab.editor.info("Created a new Map"),
        }
        self.push_tab(tab);
    }

    /// Applies a journal's changes to the Map file it was written against.
    pub(super) fn replay_recovery(&mut self, found: Found) {
        let Some(tab) = self.win.tabs.get_mut(self.win.active) else {
            return;
        };
        let ops = found.recovered.ops.clone();
        match tab.editor.replay(found.recovered.clone()) {
            Ok(()) => {
                if let Err(err) =
                    tab.recovery
                        .resume(&tab.document, tab.editor.map(), &found.path, &ops)
                {
                    tab.editor
                        .error(format!("Couldn’t write the Recovery journal: {err}"));
                    return;
                }
                tab.editor.info(format!(
                    "Recovered the unsaved changes to “{}”",
                    tab.document.name()
                ));
            }
            Err(err) => {
                tab.recovery_prompt = Some(RecoveryPrompt::Copy {
                    found,
                    reason: format!("The unsaved changes no longer apply to it ({err})."),
                });
            }
        }
    }

    /// Saves a journal's changes, applied as far as they go, as a copy beside the active
    /// tab's Map file, which is left as it is.
    pub(super) fn save_recovered_copy(&mut self, found: Found) {
        let Some(tab) = self.win.tabs.get_mut(self.win.active) else {
            return;
        };
        let Some(path) = tab.document.path().map(Path::to_path_buf) else {
            return;
        };
        let mut copy = tab.editor.map().clone();
        let skipped = found.recovered.replay_lenient(&mut copy);
        let copy_path = recovery::recovered_copy_path(&path);
        let copy_name = copy_path.file_name().unwrap_or_default().to_string_lossy();
        match MapFile::create(&copy_path, &copy, None) {
            Ok(_) => {
                if let Err(err) = remove_journal(&found.path) {
                    tab.editor
                        .error(format!("Couldn’t delete the unsaved changes: {err}"));
                }
                self.app.recent.add(&copy_path);
                self.win.home.forget(&copy_path);
                let skipped = match skipped {
                    0 => String::new(),
                    1 => " (1 change no longer applied)".into(),
                    n => format!(" ({n} changes no longer applied)"),
                };
                tab.editor.info(format!(
                    "Saved the recovered changes as “{copy_name}”{skipped}"
                ));
            }
            Err(err) => tab
                .editor
                .error(format!("Couldn’t save “{copy_name}”: {err}")),
        }
    }

    /// Opens a Map never saved from the journal a crash left, in a new tab.
    pub(super) fn recover_unsaved(&mut self, found: Found) {
        let JournalBase::Unsaved { map: view } = found.recovered.base.clone() else {
            return;
        };
        let mut map = match Map::from_view(*view) {
            Ok(map) => map,
            Err(err) => {
                self.notify_error(format!("Couldn’t recover the unsaved Map: {err}"));
                return;
            }
        };
        found.recovered.replay_lenient(&mut map);
        let mut tab = self.new_tab(map, SaveState::recovered());
        if let Err(err) = tab
            .recovery
            .resume(&tab.document, tab.editor.map(), &found.path, &[])
        {
            tab.editor
                .error(format!("Couldn’t write the Recovery journal: {err}"));
        } else {
            tab.editor.info("Recovered an unsaved Map");
        }
        self.push_tab(tab);
    }

    /// Writes the Ops applied this frame, in every tab, to its Recovery journal once they are
    /// due, and wakes up in time for that.
    pub(super) fn journal(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        // What falls due within a frame is written now: egui repaints at once for so short a
        // wait anyway.
        let frame = Duration::from_secs_f32(ctx.input(|input| input.predicted_dt));
        for tab in &mut self.win.tabs {
            tab.recovery.record(tab.editor.take_applied(), now);
            if let Err(err) =
                tab.recovery
                    .flush_if_due(now + frame, &tab.document, tab.editor.map())
            {
                tab.editor
                    .error(format!("Couldn’t write the Recovery journal: {err}"));
            }
            if let Some(wait) = tab.recovery.due_in(now) {
                ctx.request_repaint_after(wait);
            }
        }
    }

    /// Opens each `.ssmap` file dropped onto the window in a tab of its own.
    pub(super) fn open_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|input| input.raw.dropped_files.clone());
        for file in dropped {
            let path = file.path();
            if path
                .extension()
                .is_some_and(|extension| extension == starscript_session::EXTENSION)
            {
                self.open_path(path);
            }
        }
    }

    /// Saves to the open file, or asks where to save a Map that has never been saved.
    pub fn save(&mut self) -> bool {
        // A gesture still open would otherwise reach the journal after the save holding it.
        let Some(tab) = self.tab_mut() else {
            return false;
        };
        tab.editor.end_open_gesture();
        tab.editor.embed_used_assets();
        let preview = self.preview_png();
        let Some(tab) = self.win.tabs.get_mut(self.win.active) else {
            return false;
        };
        match tab.document.save(tab.editor.map(), preview.as_deref()) {
            Some(result) => self.saved(result),
            None => {
                self.show_save_dialog();
                false
            }
        }
    }

    /// Saves a copy at `path` that becomes the active tab's file.
    pub fn save_as_path(&mut self, path: &Path) -> bool {
        let Some(tab) = self.tab_mut() else {
            return false;
        };
        tab.editor.end_open_gesture();
        tab.editor.embed_used_assets();
        let preview = self.preview_png();
        let path = starscript_session::with_extension(path.to_path_buf());
        let Some(tab) = self.win.tabs.get_mut(self.win.active) else {
            return false;
        };
        let result = tab
            .document
            .save_as(&path, tab.editor.map(), preview.as_deref());
        self.saved(result)
    }

    fn saved(&mut self, result: Result<(), starscript_core::file::FileError>) -> bool {
        let Some(tab) = self.win.tabs.get_mut(self.win.active) else {
            return false;
        };
        match result {
            Ok(()) => {
                // The save holds every change so far; the journal starts over.
                tab.editor.take_applied();
                if let Err(err) = tab.recovery.reset() {
                    tab.editor
                        .error(format!("Couldn’t delete the unsaved changes: {err}"));
                }
                if let Some(path) = tab.document.path() {
                    self.app.recent.add(path);
                    self.win.home.forget(path);
                }
                tab.editor.info(format!("Saved “{}”", tab.document.name()));
                true
            }
            Err(err) => {
                let name = tab.document.name();
                tab.editor.error(format!("Couldn’t save “{name}”: {err}"));
                false
            }
        }
    }

    pub(super) fn show_open_dialog(&mut self) {
        let directory = self
            .win
            .tabs
            .get(self.win.active)
            .and_then(|tab| tab.document.path())
            .and_then(Path::parent);
        self.win.open_dialog.open_map(&self.app.egui_ctx, directory);
    }

    pub(super) fn show_save_dialog(&mut self) {
        let Some(tab) = self.win.tabs.get(self.win.active) else {
            return;
        };
        let directory = tab.document.path().and_then(Path::parent);
        self.win
            .save_dialog
            .save_map(&self.app.egui_ctx, directory, &tab.document.name());
    }

    /// The preview PNG stored with each save, rendered like the screen.
    fn preview_png(&mut self) -> Option<Vec<u8>> {
        let render_state = self.app.render_state.as_ref()?;
        let tab = self.win.tabs.get_mut(self.win.active)?;
        let image = canvas_view::render_whole_canvas(
            render_state,
            &mut tab.editor,
            tab.canvas_view.cache(),
            PREVIEW_SIZE,
        )?;
        let mut png = Vec::new();
        image::ImageEncoder::write_image(
            image::codecs::png::PngEncoder::new(&mut png),
            &image.pixels,
            image.width,
            image.height,
            image::ExtendedColorType::Rgba8,
        )
        .ok()?;
        Some(png)
    }

    /// Offers a Recovery journal left by a crash: the active tab's Map file's, or else one of
    /// a Map never saved, which opens in a tab of its own.
    pub(super) fn recovery_dialog(&mut self, ctx: &egui::Context) {
        let tab_asking = self
            .win
            .tabs
            .get(self.win.active)
            .is_some_and(|tab| tab.recovery_prompt.is_some() || tab.pending.is_some());
        if !tab_asking && !self.win.close.is_awaiting_save() {
            self.app.unsaved.offer_next();
        }
        let Some(tab) = self.win.tabs.get(self.win.active) else {
            self.unsaved_journal_dialog(ctx);
            return;
        };
        let Some(prompt) = &tab.recovery_prompt else {
            self.unsaved_journal_dialog(ctx);
            return;
        };
        let name = tab.document.name();
        let (RecoveryPrompt::Replay(found) | RecoveryPrompt::Copy { found, .. }) = prompt;
        let times = found.times(SystemTime::now());
        let (text, recover) = match prompt {
            RecoveryPrompt::Replay(_) => (
                format!(
                    "“{name}” wasn’t closed properly. Recover the changes made since it was \
                     last saved?"
                ),
                "Recover Changes",
            ),
            RecoveryPrompt::Copy { reason, .. } => (
                format!(
                    "“{name}” wasn’t closed properly, but its unsaved changes can’t be \
                     recovered into it. {reason} Save them as a separate copy? “{name}” is \
                     left as it is."
                ),
                "Save Recovered Copy",
            ),
        };
        let Some(choice) = recovery_modal(ctx, &text, times.as_deref(), recover) else {
            return;
        };
        let Some(prompt) = self.tab_mut().and_then(|tab| tab.recovery_prompt.take()) else {
            return;
        };
        match (prompt, choice) {
            (_, RecoveryChoice::Later) => {}
            (RecoveryPrompt::Replay(found), RecoveryChoice::Recover) => {
                self.replay_recovery(found);
            }
            (RecoveryPrompt::Copy { found, .. }, RecoveryChoice::Recover) => {
                self.save_recovered_copy(found);
            }
            (
                RecoveryPrompt::Replay(found) | RecoveryPrompt::Copy { found, .. },
                RecoveryChoice::Discard,
            ) => {
                if let Err(err) = remove_journal(&found.path) {
                    self.notify_error(format!("Couldn’t delete the unsaved changes: {err}"));
                }
            }
        }
    }

    /// Offers the journal of a Map never saved that a crash left: recovering it opens a tab.
    fn unsaved_journal_dialog(&mut self, ctx: &egui::Context) {
        if !self.app.unsaved.is_asking() {
            return;
        }
        let text = "A Map that was never saved wasn’t closed properly. Recover it?";
        let times = self
            .app
            .unsaved
            .prompt()
            .and_then(|found| found.times(SystemTime::now()));
        let Some(choice) = recovery_modal(ctx, text, times.as_deref(), "Recover") else {
            return;
        };
        let Some(found) = self.app.unsaved.take_prompt() else {
            return;
        };
        match choice {
            RecoveryChoice::Recover => self.recover_unsaved(found),
            RecoveryChoice::Discard => {
                if let Err(err) = remove_journal(&found.path) {
                    self.notify_error(format!("Couldn’t delete the unsaved changes: {err}"));
                }
            }
            RecoveryChoice::Later => {}
        }
    }
}

impl DesktopApp {
    /// Shows `path` in the system file manager, or the reason it couldn't as a toast.
    pub(super) fn reveal_file(&mut self, path: &Path) {
        if let Err(err) = (self.win.reveal)(path) {
            self.notify_error(format!("Couldn’t show the file: {err}"));
        }
    }

    /// Test hook: sets what shows a file in the file manager, so tests open nothing.
    pub fn set_reveal(&mut self, reveal: fn(&Path) -> Result<(), String>) {
        self.win.reveal = reveal;
    }
}

/// Why a Map file's journal is offered only as a copy, when its save generation differs.
const CHANGED_SINCE: &str = "The file was replaced or saved elsewhere since they were made.";

/// Offers the Recovery journal a crash left beside the Map file just opened in `tab`: to
/// replay if it was written against this save, or else only as a separate copy.
fn find_recovery(tab: &mut MapTab, path: &Path) {
    match Recovery::find_beside(path) {
        Ok(Some(found)) => {
            let generation = tab.document.save_generation().unwrap_or_default();
            tab.recovery_prompt = Some(if found.recovered.matches(generation) {
                RecoveryPrompt::Replay(found)
            } else {
                RecoveryPrompt::Copy {
                    found,
                    reason: CHANGED_SINCE.into(),
                }
            });
        }
        Ok(None) => {}
        Err(err) => tab.editor.error(format!(
            "Couldn’t read the unsaved changes to “{}”: {err}",
            tab.document.name()
        )),
    }
}

pub(crate) enum RecoveryPrompt {
    /// The tab's Map file's journal, written against its current save.
    Replay(Found),
    /// The tab's Map file's journal, written against another save of it.
    Copy { found: Found, reason: String },
}

/// The answer to a Recovery question.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RecoveryChoice {
    Recover,
    Discard,
    /// Esc: leave the unsaved changes on disk and ask again next time.
    Later,
}

/// Shows the Recovery dialog with `text`, the `times` line under it if there is one, and a
/// `recover` button.
fn recovery_modal(
    ctx: &egui::Context,
    text: &str,
    times: Option<&str>,
    recover: &str,
) -> Option<RecoveryChoice> {
    let mut choice = None;
    let shown = dialog::show(ctx, "recovery", "Recover unsaved changes", 420.0, |ui| {
        ui.label(text);
        if let Some(times) = times {
            ui.add_space(4.0);
            let secondary = theme::palette(ui.ctx()).text_secondary;
            ui.label(egui::RichText::new(times).color(secondary));
        }
        dialog::buttons(ui, |ui| {
            if dialog::primary_button(ui, true, recover).clicked() {
                choice = Some(RecoveryChoice::Recover);
            }
            if ui.button("Discard").clicked() {
                choice = Some(RecoveryChoice::Discard);
            }
        });
    });
    if choice.is_none() {
        if shown.canceled {
            choice = Some(RecoveryChoice::Later);
        } else if dialog::enter_confirms(ctx) {
            choice = Some(RecoveryChoice::Recover);
        }
    }
    choice
}

/// Runs `on_deleted` (closing the tab, forgetting the file) only if the Trash move succeeded.
pub(super) fn after_trash(
    trashed: Result<(), String>,
    on_deleted: impl FnOnce(),
) -> Result<(), String> {
    trashed.map(|()| on_deleted())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_trash_keeps_the_tab_and_recent_entry() {
        let mut cleaned = false;
        let result = after_trash(Err("denied".into()), || cleaned = true);
        assert_eq!(result, Err("denied".to_owned()));
        assert!(!cleaned);
    }

    #[test]
    fn confirmed_delete_closes_the_tab_and_forgets_the_file() {
        let mut cleaned = false;
        assert_eq!(after_trash(Ok(()), || cleaned = true), Ok(()));
        assert!(cleaned);
    }
}
