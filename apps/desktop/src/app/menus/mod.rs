//! The menu bar, menu commands and keyboard shortcuts.

use super::*;
use crate::editor::Arrange;

mod commands;
mod shortcuts;

/// The arrange Commands, in the order of `menu::State::can_arrange`.
const ARRANGE_COMMANDS: [(menu::Command, Arrange); 4] = [
    (menu::Command::BringForward, Arrange::Forward),
    (menu::Command::SendBackward, Arrange::Backward),
    (menu::Command::BringToFront, Arrange::Front),
    (menu::Command::SendToBack, Arrange::Back),
];

impl DesktopApp {
    /// Stops the egui handler from reacting to `command`'s key, or starts again.
    pub fn set_shortcut_enabled(&mut self, command: menu::Command, enabled: bool) {
        if enabled {
            self.app.shortcuts_off.remove(&command);
        } else {
            self.app.shortcuts_off.insert(command);
        }
    }

    /// What the menus depend on, from the active tab.
    pub(super) fn menu_state(&self) -> menu::State {
        let mut state = menu::State {
            updates_at_startup: self.app.updates.enabled() == Some(true),
            checking_for_updates: self.app.updates.is_checking(),
            tabs: self
                .win
                .tabs
                .iter()
                .enumerate()
                .map(|(index, tab)| menu::TabState {
                    name: tab.name(),
                    active: !self.home_active() && index == self.win.active,
                })
                .collect(),
            can_reopen_tab: self.can_reopen_tab(),
            ..menu::State::default()
        };
        if !self.map_showing() {
            return state;
        }
        let Some(tab) = self.tab() else {
            return state;
        };
        let editor = &tab.editor;
        state.has_map = true;
        state.node_edit = editor.node_edit().is_some();
        state.nodes_selected = editor
            .node_edit()
            .is_some_and(|edit| !edit.nodes.is_empty());
        state.gesture_open = editor.gesture_open();
        state.can_undo = editor.can_undo();
        state.undo_label = editor.undo_label().map(str::to_owned);
        state.can_redo = editor.can_redo();
        state.redo_label = editor.redo_label().map(str::to_owned);
        state.has_selection = !editor.selection().is_empty();
        state.board_selected = editor.selected_board().is_some();
        state.multiple_boards = editor.map().boards().len() > 1;
        state.can_paste = self.app.clipboard.is_some() || editor.has_clipboard();
        state.can_select_all = !editor.active_group_objects().is_empty();
        state.can_select_same_asset = editor.can_select_same_asset();
        state.has_active_group = editor
            .active_group()
            .is_some_and(|id| editor.map().contains(id));
        state.can_combine = editor.can_combine();
        state.can_split = editor.can_split();
        state.can_shuffle = editor.can_shuffle();
        state.can_arrange = ARRANGE_COMMANDS.map(|(_, how)| editor.can_arrange(how));
        let toggle = |toggle| {
            let targets = crate::layer_tree::toggle_state(editor.map(), editor.selection(), toggle);
            targets.enabled.then_some(targets.on)
        };
        state.lock_selection = toggle(crate::layer_tree::Toggle::Lock);
        state.hide_selection = toggle(crate::layer_tree::Toggle::Hide);
        state.can_align = editor.can_align();
        state.can_distribute = editor.can_distribute();
        state.can_revert = tab.document.path().is_some() && tab.has_unsaved_changes();
        state.can_re_export = self.re_export_target().is_some() && !self.win.export.is_running();
        state.has_file = tab.document.path().is_some();
        state
    }

    /// The menu bar, drawn from [`menu::menus`].
    pub(super) fn menu_bar(&mut self, ui: &mut egui::Ui) {
        let menus = menu::menus(&self.menu_state());
        let mut chosen = None;
        egui::MenuBar::new().ui(ui, |ui| {
            for menu in &menus {
                ui.menu_button(menu.title, |ui| {
                    for entry in &menu.entries {
                        match entry {
                            menu::Entry::Separator => {
                                ui.separator();
                            }
                            menu::Entry::OpenRecent => {
                                ui.menu_button("Open Recent", |ui| {
                                    if let Some(path) = self.app.recent.menu(ui) {
                                        ui.close();
                                        self.open_recent(&path);
                                    }
                                });
                            }
                            menu::Entry::Item(item) => {
                                if menu_item(ui, item) {
                                    chosen = Some(item.command);
                                    ui.close();
                                }
                            }
                        }
                    }
                });
            }
        });
        if let Some(command) = chosen {
            self.run_command(command);
        }
    }

    /// Whether the native menu bar stands in for the egui one.
    pub(super) fn native_menu_shown(&self) -> bool {
        #[cfg(target_os = "macos")]
        return self.app.native_menu.is_some();
        #[cfg(not(target_os = "macos"))]
        false
    }

    /// Runs the native menu items chosen since the last frame.
    #[cfg(target_os = "macos")]
    pub(super) fn native_menu_actions(&mut self, ctx: &egui::Context) {
        use native_menu::mac::Action;
        let Some(mut native) = self.app.native_menu.take() else {
            return;
        };
        if native_menu::dock::take_click() {
            self.reopen_window(ctx);
        }
        let dialog_open = self.dialog_open();
        for action in native.take_actions() {
            match action {
                Action::Quit => self.request_quit(),
                // A dialog has the keyboard, as it does for the shortcuts.
                _ if dialog_open => {}
                Action::Command(command) => self.run_command(command),
                Action::OpenRecent(path) => self.open_recent(&path),
            }
        }
        self.app.native_menu = Some(native);
    }

    /// Brings the native menu bar up to date with the active tab.
    #[cfg(target_os = "macos")]
    pub(super) fn native_menu_sync(&mut self, ctx: &egui::Context) {
        let Some(mut native) = self.app.native_menu.take() else {
            return;
        };
        let state = self.menu_state();
        let text_focus = ctx.egui_wants_keyboard_input()
            || self
                .win
                .tabs
                .get(self.win.active)
                .is_some_and(|tab| tab.canvas_view.editing_text());
        native.sync(native_menu::mac::Spec {
            app: native_menu::app_items(&state),
            menus: native_menu::menus(&state, text_focus),
            recent: self.app.recent.paths().to_vec(),
        });
        self.app.native_menu = Some(native);
    }

    fn open_recent(&mut self, path: &Path) {
        if path.is_file() {
            self.open_path(path);
        } else {
            self.app.recent.remove(path);
            self.win.home.forget(path);
            self.notify_error(format!("“{}” no longer exists", path.display()));
        }
    }
}

/// Whether to show ⌘ in shortcut labels rather than Ctrl.
const MAC: bool = cfg!(target_os = "macos");

/// Draws one menu item; returns whether it was chosen.
fn menu_item(ui: &mut egui::Ui, item: &menu::Item) -> bool {
    match item.checked {
        Some(on) => {
            let mut value = on;
            ui.add_enabled(item.enabled, egui::Checkbox::new(&mut value, &item.title))
                .changed()
        }
        None => {
            let mut button = egui::Button::new(&item.title);
            if let Some(shortcut) = item.shortcut {
                button = button.shortcut_text(shortcut.label(MAC));
            }
            let response = ui.add_enabled(item.enabled, button);
            match item.disabled_hint {
                Some(hint) => response.on_disabled_hover_text(hint).clicked(),
                None => response.clicked(),
            }
        }
    }
}

/// The area of the board `id`, for framing it.
pub(super) fn board_bounds(
    editor: &Editor,
    id: starscript_core::Id,
) -> Option<crate::handles::Bounds> {
    let canvas = &editor.map().board(id)?.canvas;
    Some(crate::handles::Bounds {
        min: canvas.origin,
        max: canvas.rect().max,
    })
}
