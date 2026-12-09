//! Asset packs: loading, adding, deleting and editing them, and the art the open Maps draw
//! from.

use super::*;
use starscript_core::asset::is_zip;

use crate::{dialog, pack_install, pack_page};

/// A Wonderdraft pack the user added again while it is installed, waiting for them to confirm
/// replacing it.
pub(super) struct ReplacePrompt {
    /// The Wonderdraft pack folder.
    folder: PathBuf,
    /// The installed pack it would replace.
    id: String,
    /// Whether to update the open Maps' own copies of its art afterwards.
    update_maps: bool,
}

/// The Edit details dialog for a user pack: its license, author and credits as typed so far,
/// and why the last Save failed.
pub(super) struct DetailsPrompt {
    /// The pack being edited.
    id: String,
    /// Its name, for the title.
    name: String,
    /// The fields as typed.
    details: PackDetails,
    /// Why the last Save failed, shown until the next one.
    error: Option<String>,
}

/// The replace confirmation's offer to update the `maps` open Maps that keep their own copy.
fn update_maps_label(maps: usize) -> String {
    match maps {
        1 => "Also update the open Map that keeps its own copy of this pack’s art".to_owned(),
        n => format!("Also update the {n} open Maps that keep their own copy of this pack’s art"),
    }
}

/// What the user is told about a pack that could not be loaded.
pub(super) fn problem_notice(problem: &starscript_core::asset::LoadProblem) -> String {
    format!("Asset pack problem: {problem}")
}

impl DesktopApp {
    /// Tells the user about the packs that could not be loaded.
    fn notify_pack_problems(&mut self, problems: Vec<starscript_core::asset::LoadProblem>) {
        for problem in &problems {
            self.notify_error(problem_notice(problem));
        }
    }

    /// Loads the packs under `roots` afresh, for after one is installed or deleted. Every
    /// open Map, the Asset picker and the Canvas see the change on the next frame, without a
    /// restart. Returns what could not be loaded.
    pub fn reload_packs(&mut self, roots: &PackRoots) -> Vec<starscript_core::asset::LoadProblem> {
        let (library, problems) = PackLibrary::load(roots);
        self.app.credits = Credits::new(&library);
        self.app.sprites.set_library(Arc::new(library));
        problems
    }

    /// Starts adding the pack folder `folder` in the background. The Asset packs page shows
    /// the progress and the result; the picker and open Maps see the pack once it is in. A
    /// Wonderdraft pack that is already installed is not touched until the user confirms
    /// replacing it. A `.zip` file is unpacked first, and its folder added the same way.
    pub fn add_pack(&mut self, ctx: &egui::Context, folder: PathBuf) {
        if self.win.pack_install.is_running() {
            return;
        }
        if is_zip(&folder) && folder.is_file() {
            self.win.pack_install.unpack(ctx, folder);
            return;
        }
        let library = self.app.sprites.library();
        if let Some(id) = pack_install::installed_import(&folder, &library, &self.app.pack_roots) {
            self.win.pack_replace_prompt = Some(ReplacePrompt {
                folder,
                id,
                update_maps: true,
            });
            return;
        }
        self.win
            .pack_install
            .start(ctx, folder, library, self.app.pack_roots.clone(), None);
    }

    /// Takes in a finished install: reloads the packs so every view sees the new one, then
    /// updates the open Maps' copies of a replaced pack's art if the user asked for it.
    pub(super) fn finish_pack_install(&mut self, ctx: &egui::Context) {
        let installed = self.win.pack_install.poll();
        if let Some(folder) = self.win.pack_install.take_unpacked() {
            self.add_pack(ctx, folder);
        }
        let Some(pack) = installed else {
            return;
        };
        let roots = self.app.pack_roots.clone();
        let problems = self.reload_packs(&roots);
        self.notify_pack_problems(problems);
        if self.win.pack_update_after.take().as_deref() == Some(pack.id.as_str()) {
            self.update_maps_from(&pack);
        }
    }

    /// Updates every open Map's copies of `pack`'s Assets from the newly installed pack, one
    /// Undo step on each, with an Undo on the toast.
    fn update_maps_from(&mut self, pack: &starscript_core::asset::Pack) {
        for tab in &mut self.win.tabs {
            if tab.editor.update_from_pack(Some(&pack.id)) {
                tab.editor
                    .info_with_undo(format!("Updated the art from “{}”", pack.name));
            }
        }
    }

    /// The open Maps that keep their own copy of Assets of pack `id`.
    fn maps_embedding(&self, id: &str) -> usize {
        self.win
            .tabs
            .iter()
            .filter(|tab| tab.editor.embeds_pack(id))
            .count()
    }

    /// Confirms importing again a Wonderdraft pack that is already installed. Cancel is the
    /// default: Enter and Esc cancel.
    pub(super) fn pack_replace_dialog(&mut self, ctx: &egui::Context) {
        let Some(id) = self.win.pack_replace_prompt.as_ref().map(|p| p.id.clone()) else {
            return;
        };
        let library = self.app.sprites.library();
        let name = library
            .pack(&id)
            .map_or_else(|| id.clone(), |pack| pack.name.clone());
        let stamps = self.pack_stamp_count(&id);
        let maps = self.maps_embedding(&id);
        let Some(prompt) = self.win.pack_replace_prompt.as_mut() else {
            return;
        };
        let mut replace = false;
        let mut cancel = false;
        let shown = dialog::show(
            ctx,
            "replace_pack",
            &format!("Replace “{name}”?"),
            400.0,
            |ui| {
                ui.label(format!(
                    "It is already installed. Importing it again replaces it with a fresh \
                     import, and moves the installed copy to the {}, with any changes made to \
                     its pack.toml.",
                    file_actions::TRASH_NAME
                ));
                ui.add_space(6.0);
                ui.label(pack_page::replace_usage_label(stamps));
                if maps > 0 {
                    ui.add_space(6.0);
                    ui.checkbox(&mut prompt.update_maps, update_maps_label(maps));
                }
                dialog::buttons(ui, |ui| {
                    let button = egui::Button::new(egui::RichText::new("Replace").strong());
                    if ui.add(button).clicked() {
                        replace = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            },
        );
        if shown.cancelled || dialog::enter_confirms(ctx) {
            cancel = true;
        }
        if replace {
            let Some(prompt) = self.win.pack_replace_prompt.take() else {
                return;
            };
            self.win.pack_update_after = (prompt.update_maps && maps > 0).then_some(prompt.id);
            self.win.pack_install.start(
                ctx,
                prompt.folder,
                library,
                self.app.pack_roots.clone(),
                Some(self.win.pack_trash),
            );
        } else if cancel {
            self.win.pack_replace_prompt = None;
            self.win.pack_install.discard_unpacked();
        }
    }

    /// Whether the replace-pack confirmation is showing, for tests.
    pub fn pack_replace_prompt_open(&self) -> bool {
        self.win.pack_replace_prompt.is_some()
    }

    /// Sets where packs are loaded from and added to, for tests.
    pub fn set_pack_roots(&mut self, roots: PackRoots) {
        self.app.pack_roots = roots;
    }

    /// The message about the last Add pack, for tests.
    pub fn pack_install_status(&self) -> Option<&pack_install::Status> {
        self.win.pack_install.status()
    }

    /// Whether Home's Add folder dialog is showing, for tests.
    pub fn folder_dialog_open(&self) -> bool {
        self.win.folder_dialog.is_open()
    }

    /// Whether the Add pack folder dialog is showing, for tests.
    pub fn pack_dialog_open(&self) -> bool {
        self.win.pack_dialog.is_open()
    }

    /// The store the open Maps draw from, for tests.
    pub fn sprites(&self) -> &SpriteStore {
        &self.app.sprites
    }

    /// The Editor of the Map showing, for tests; `None` on Home.
    pub fn active_editor_mut(&mut self) -> Option<&mut Editor> {
        if !self.map_showing() {
            return None;
        }
        self.win
            .tabs
            .get_mut(self.win.active)
            .map(|tab| &mut tab.editor)
    }

    /// How many Stamps across the open Maps place an Asset of pack `id`.
    pub fn pack_stamp_count(&self, id: &str) -> usize {
        let library = self.app.sprites.library();
        self.win
            .tabs
            .iter()
            .map(|tab| library.pack_usage(tab.editor.map(), id))
            .sum()
    }

    /// Confirms moving an Asset pack to the Trash. Cancel is the default: Enter and Esc cancel.
    pub(super) fn pack_delete_dialog(&mut self, ctx: &egui::Context) {
        let Some(id) = self.win.pack_delete_prompt.clone() else {
            return;
        };
        let name = self
            .app
            .sprites
            .library()
            .pack(&id)
            .map_or_else(|| id.clone(), |pack| pack.name.clone());
        let stamps = self.pack_stamp_count(&id);
        let mut delete = false;
        let mut cancel = false;
        let shown = dialog::show(
            ctx,
            "delete_pack",
            &format!("Delete “{name}”?"),
            380.0,
            |ui| {
                ui.label(format!(
                    "The pack is moved to the {}, so you can put it back from there.",
                    file_actions::TRASH_NAME
                ));
                ui.add_space(6.0);
                ui.label(pack_page::stamp_usage_label(stamps));
                dialog::buttons(ui, |ui| {
                    let danger = theme::palette(ui.ctx()).danger;
                    let button =
                        egui::Button::new(egui::RichText::new("Delete").strong()).fill(danger);
                    if ui.add(button).clicked() {
                        delete = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            },
        );
        if shown.cancelled || dialog::enter_confirms(ctx) {
            cancel = true;
        }
        if delete {
            self.win.pack_delete_prompt = None;
            let roots = self.app.pack_roots.clone();
            // The library refuses built-in packs and anything outside the user packs folder.
            let mut library = PackLibrary::clone(&self.app.sprites.library());
            match library.delete_pack(&id, &roots, self.win.pack_trash) {
                Ok(_) => {
                    let problems = self.reload_packs(&roots);
                    self.notify_pack_problems(problems);
                }
                Err(err) => self.notify_error(format!("Couldn’t delete “{name}”: {err}")),
            }
        } else if cancel {
            self.win.pack_delete_prompt = None;
        }
    }

    /// Opens Edit details for the user pack `id`, filled in with its license, author and
    /// credits. Does nothing for a built-in pack or one that is gone.
    pub(super) fn open_pack_details(&mut self, id: &str) {
        let library = self.app.sprites.library();
        let Some(pack) = library
            .pack(id)
            .filter(|pack| pack_page::can_edit_details(pack))
        else {
            return;
        };
        self.win.pack_details_prompt = Some(DetailsPrompt {
            id: pack.id.clone(),
            name: pack.name.clone(),
            details: pack.details(),
            error: None,
        });
    }

    /// Edit details: the license, author and credits of a user pack, saved into its
    /// `pack.toml`. Esc and Cancel close it unsaved; a failed Save keeps it open and says why.
    pub(super) fn pack_details_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut prompt) = self.win.pack_details_prompt.take() else {
            return;
        };
        let (mut save, mut cancel) = (false, false);
        let title = format!("Edit details of “{}”", prompt.name);
        let shown = dialog::show(ctx, "pack_details", &title, 420.0, |ui| {
            let p = theme::palette(ui.ctx());
            let details = &mut prompt.details;
            egui::Grid::new("pack details fields")
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    let label = ui.label("License");
                    ui.add(
                        egui::TextEdit::singleline(&mut details.license)
                            .hint_text("CC-BY-4.0")
                            .desired_width(f32::INFINITY),
                    )
                    .labelled_by(label.id);
                    ui.end_row();
                    let label = ui.label("Author");
                    ui.add(
                        egui::TextEdit::singleline(&mut details.author)
                            .hint_text("Who made the art")
                            .desired_width(f32::INFINITY),
                    )
                    .labelled_by(label.id);
                    ui.end_row();
                    let label = ui.label("Credits");
                    ui.add(
                        egui::TextEdit::multiline(&mut details.credits)
                            .hint_text("Shown wherever the pack is credited")
                            .desired_rows(3)
                            .desired_width(f32::INFINITY),
                    )
                    .labelled_by(label.id);
                    ui.end_row();
                });
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(
                    "Saved into the pack’s pack.toml. Maps that keep their own copy of its                      art keep the credits they have.",
                )
                .size(theme::CAPTION)
                .color(p.text_tertiary),
            );
            if let Some(error) = &prompt.error {
                ui.add_space(6.0);
                ui.label(egui::RichText::new(error).color(p.gold_text));
            }
            let enabled = !details.license.trim().is_empty() && !details.credits.trim().is_empty();
            dialog::buttons(ui, |ui| {
                if dialog::primary_button(ui, enabled, "Save").clicked() {
                    save = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });
        if shown.cancelled {
            cancel = true;
        }
        if save {
            let roots = self.app.pack_roots.clone();
            // The library refuses built-in packs and anything outside the user packs folder.
            let mut library = PackLibrary::clone(&self.app.sprites.library());
            match library.edit_pack_details(&prompt.id, &prompt.details, &roots) {
                Ok(_) => {
                    let problems = self.reload_packs(&roots);
                    self.notify_pack_problems(problems);
                }
                Err(err) => {
                    prompt.error = Some(format!("Couldn’t save: {err}"));
                    self.win.pack_details_prompt = Some(prompt);
                }
            }
        } else if !cancel {
            self.win.pack_details_prompt = Some(prompt);
        }
    }

    /// Whether the Edit details dialog is showing, for tests.
    pub fn pack_details_prompt_open(&self) -> bool {
        self.win.pack_details_prompt.is_some()
    }

    /// Sets what moves a pack to the Trash, for tests.
    pub fn set_pack_trash(&mut self, trash: fn(&Path) -> Result<(), TrashError>) {
        self.win.pack_trash = trash;
    }

    /// Whether the delete-pack confirmation is showing, for tests.
    pub fn pack_delete_prompt_open(&self) -> bool {
        self.win.pack_delete_prompt.is_some()
    }
}
