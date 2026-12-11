//! The menu bar, menu commands and keyboard shortcuts.

use super::*;
use crate::editor::{Arrange, StampMode, WaterMode};
use crate::{tools, zoom};

/// How much `[` and `]` shrink or grow the land brush.
const BRUSH_SIZE_STEP: f64 = 1.25;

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

    /// Runs a menu command: from a click on the menu bar, or from its key.
    pub fn run_command(&mut self, command: menu::Command) {
        use menu::Command as C;
        match command {
            C::NewMap => self.win.new_map_dialog.open = true,
            C::NewTab => self.new_blank_tab(),
            C::Open => self.show_open_dialog(),
            C::Home => self.show_slot(tab_strip::Slot::Home),
            C::ToggleLayers => self.win.shell.toggle_layers(),
            C::ToggleProperties => self.win.shell.toggle_properties(),
            C::ShowMap => self.win.shell.show_section(shell::SidebarSection::Map),
            C::ShowBoards => self.win.shell.show_section(shell::SidebarSection::Boards),
            C::ShowAssets => self.win.asset_picker = true,
            C::ShowHistory => self.win.shell.show_section(shell::SidebarSection::History),
            C::HidePanels => self.win.shell.toggle_panels(),
            C::Tab(n) => self.show_tab_number(n),
            C::ShowTab(index) => self.focus_tab(index),
            C::Credits => {
                self.app.credits.open = true;
            }
            C::KeyboardShortcuts => {
                self.app.shortcuts.open = true;
            }
            C::CheckForUpdates => {
                self.app.updates.start(true);
            }
            C::ToggleUpdateCheck => {
                let on = self.app.updates.enabled() == Some(true);
                self.app.updates.set_enabled(!on);
            }
            C::CloseTab => {
                if self.current_slot().can_close() {
                    self.close_tab(self.win.active);
                }
            }
            C::ReopenClosedTab => self.reopen_closed_tab(),
            _ => self.run_map_command(command),
        }
    }

    /// The File menu's commands on the Map showing: saving, reverting, revealing, exporting.
    fn run_file_command(&mut self, command: menu::Command) {
        use menu::Command as C;
        match command {
            C::Save => {
                self.save();
            }
            C::SaveAs => self.show_save_dialog(),
            C::RevertToSaved => self.request_revert(),
            C::SaveAsTemplate => self.win.template_prompt = Some(String::new()),
            C::RevealFile => {
                if let Some(path) = self.tab().and_then(|tab| tab.document.path()) {
                    let path = path.to_path_buf();
                    self.reveal_file(&path);
                }
            }
            C::ExportPng => self.open_export_dialog(),
            C::ReExport => self.re_export(),
            _ => {}
        }
    }

    /// The commands that act on the Map showing; they do nothing on Home or a start page.
    fn run_map_command(&mut self, command: menu::Command) {
        use menu::Command as C;
        if !self.map_showing() {
            return;
        }
        // With a board selected, Delete and Duplicate act on the board, not the Selection.
        if matches!(command, C::Delete | C::Duplicate)
            && let Some(board) = self.tab().and_then(|tab| tab.editor.selected_board())
        {
            self.board_command(command, board);
            return;
        }
        self.run_file_command(command);
        let Some(tab) = self.win.tabs.get_mut(self.win.active) else {
            return;
        };
        let editor = &mut tab.editor;
        match command {
            C::LabelStyles => tab.label_styles.open = !tab.label_styles.open,
            C::Undo => editor.undo(),
            C::Redo => editor.redo(),
            C::Delete => editor.delete_selection(),
            C::Copy => {
                editor.copy_selection();
            }
            C::Cut => editor.cut_selection(),
            C::Paste => {
                let pointer = self.app.egui_ctx.input(|i| i.pointer.latest_pos());
                if let Some(at) = tab.canvas_view.paste_point(pointer) {
                    if let Some(clipboard) = self.app.clipboard.clone() {
                        editor.set_clipboard(clipboard);
                    }
                    match editor.paste_gaps() {
                        Some(gaps) if !gaps.is_empty() => {
                            self.win.paste_prompt = Some(PastePrompt { gaps, at });
                        }
                        _ => {
                            editor.paste(at);
                        }
                    }
                }
            }
            C::Duplicate => {
                editor.duplicate_selection();
            }
            C::SelectAll => editor.select_all(),
            C::SelectInverse => editor.select_inverse(),
            C::SelectSameAsset => {
                editor.select_same_asset();
            }
            C::Deselect => editor.deselect(),
            C::LockSelection => toggle_selection(editor, crate::layer_tree::Toggle::Lock),
            C::HideSelection => toggle_selection(editor, crate::layer_tree::Toggle::Hide),
            C::DeleteNodes => editor.delete_selected_nodes(),
            C::FinishNodeEdit => editor.leave_node_edit(),
            C::CancelGesture => {
                editor.cancel_open_gesture();
            }
            C::ZoomIn => tab.canvas_view.request_zoom(zoom::Zoom::In),
            C::ZoomOut => tab.canvas_view.request_zoom(zoom::Zoom::Out),
            C::ZoomFit => tab.canvas_view.request_zoom(zoom::Zoom::Fit),
            C::ZoomSelection => tab.canvas_view.request_zoom(zoom::Zoom::Selection),
            C::ZoomBoard => {
                if let Some(bounds) = editor
                    .selected_board()
                    .and_then(|id| board_bounds(editor, id))
                {
                    tab.canvas_view.request_zoom(zoom::Zoom::Area(bounds));
                }
            }
            C::ZoomAll => {
                let all = editor
                    .map()
                    .boards()
                    .iter()
                    .filter_map(|board| board_bounds(editor, board.id))
                    .reduce(|a, b| crate::handles::Bounds {
                        min: [a.min[0].min(b.min[0]), a.min[1].min(b.min[1])],
                        max: [a.max[0].max(b.max[0]), a.max[1].max(b.max[1])],
                    });
                if let Some(bounds) = all {
                    tab.canvas_view.request_zoom(zoom::Zoom::Area(bounds));
                }
            }
            C::NewArtBoard => {
                if let Some(board) = editor.new_art_board()
                    && let Some(bounds) = board_bounds(editor, board)
                {
                    tab.canvas_view.request_zoom(zoom::Zoom::Area(bounds));
                }
            }
            C::ActualSize => tab.canvas_view.request_zoom(zoom::Zoom::Percent(1.0)),
            C::EmbedAssets => {
                editor.end_open_gesture();
                if !editor.embed_used_assets() {
                    editor.info("Nothing was embedded");
                }
            }
            C::UpdateFromPacks => {
                editor.end_open_gesture();
                if !editor.update_from_packs() {
                    editor.info("Nothing was updated: no installed pack has newer art");
                }
            }
            C::NewGroup => {
                editor.new_group();
            }
            C::Group => {
                editor.group_selection();
            }
            C::Ungroup => {
                editor.ungroup_selection();
            }
            C::DeleteGroup => editor.delete_active_group(),
            C::Union => editor.union_selection(),
            C::Subtract => editor.subtract_selection(),
            C::SplitApart => editor.split_selection(),
            C::ShuffleVariant => {
                editor.shuffle_variants();
            }
            C::BringForward => {
                editor.arrange_selection(Arrange::Forward);
            }
            C::SendBackward => {
                editor.arrange_selection(Arrange::Backward);
            }
            C::BringToFront => {
                editor.arrange_selection(Arrange::Front);
            }
            C::SendToBack => {
                editor.arrange_selection(Arrange::Back);
            }
            C::Align(align) => {
                editor.align_selection(align);
            }
            C::Distribute(distribute) => {
                editor.distribute_selection(distribute);
            }
            _ => {}
        }
    }

    pub(super) fn shortcuts(&mut self, ctx: &egui::Context) {
        // Text fields keep their own undo and keys. The Label text box keeps Escape too,
        // which egui takes its focus away for before this runs.
        if ctx.egui_wants_keyboard_input()
            || self
                .win
                .tabs
                .get(self.win.active)
                .is_some_and(|tab| tab.canvas_view.editing_text())
        {
            return;
        }
        let off = self.app.shortcuts_off.clone();
        if !self.window_shortcuts(ctx, &off) {
            return;
        }
        self.command_shortcuts(ctx, &off);
        let Some(tab) = self.tab_mut() else {
            return;
        };
        // An open popup (the color picker) closes on Escape itself, so leave the key for it.
        let popup_open = egui::Popup::is_any_open(ctx);
        ctx.input_mut(|input| edit_shortcuts(&mut tab.editor, input, &off, popup_open));
        // Enter on one selected Label opens its text on the Canvas (the panel has no text box).
        let enter = |input: &mut egui::InputState| {
            input.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
        };
        if let Some(id) = tab.canvas_view.label_to_edit(&tab.editor)
            && ctx.input_mut(enter)
        {
            tab.canvas_view.edit_label_text(&mut tab.editor, id);
        }
    }

    /// The shortcuts for tabs, files and the panels. Returns whether the rest of the shortcuts
    /// should be read: not after the active tab was closed, or while Home or a start page shows.
    fn window_shortcuts(&mut self, ctx: &egui::Context, off: &HashSet<menu::Command>) -> bool {
        use egui::{Key, KeyboardShortcut, Modifiers};
        let shortcut = |modifiers, key| KeyboardShortcut::new(modifiers, key);
        // The panel shortcuts come first: egui ignores extra Alt, so Cmd+Alt+1 would
        // otherwise also match Cmd+1 (Home) below.
        let panels = ctx.input_mut(|input| {
            [
                menu::Command::ToggleLayers,
                menu::Command::ToggleProperties,
                menu::Command::ShowMap,
                menu::Command::ShowBoards,
                menu::Command::ShowAssets,
                menu::Command::ShowHistory,
                menu::Command::HidePanels,
                menu::Command::KeyboardShortcuts,
            ]
            .into_iter()
            .filter(|&command| consume(input, off, command))
            .collect::<Vec<_>>()
        });
        for command in panels {
            self.run_command(command);
        }
        let (reopen, new_map, number, step) = ctx.input_mut(|input| {
            // Shift first: plain Cmd+T would also match it.
            let reopen = consume(input, off, menu::Command::ReopenClosedTab);
            let new_map = consume(input, off, menu::Command::NewTab);
            let number = (1u8..=9).find(|&n| {
                let command = if n == 1 {
                    menu::Command::Home
                } else {
                    menu::Command::Tab(n)
                };
                consume(input, off, command)
            });
            // Shift first: plain Ctrl+Tab would also match it.
            let step = if input
                .consume_shortcut(&shortcut(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab))
            {
                Some(false)
            } else if input.consume_shortcut(&shortcut(Modifiers::CTRL, Key::Tab)) {
                Some(true)
            } else {
                None
            };
            (reopen, new_map, number, step)
        });
        if reopen {
            self.reopen_closed_tab();
        }
        if new_map {
            self.new_blank_tab();
        }
        if let Some(n) = number {
            self.show_tab_number(n);
        }
        if let Some(forward) = step {
            let slot = tab_strip::cycle(self.current_slot(), self.win.tabs.len(), forward);
            self.show_slot(slot);
        }
        let (new_map, open, save, save_as, close_tab) = ctx.input_mut(|input| {
            // Cmd+Shift+N is New Group, below.
            let new_map = !input.modifiers.shift && consume(input, off, menu::Command::NewMap);
            // Shift+S first: plain Cmd+S would also match it.
            let save_as = consume(input, off, menu::Command::SaveAs);
            let save = consume(input, off, menu::Command::Save);
            let open = consume(input, off, menu::Command::Open);
            let close_tab = consume(input, off, menu::Command::CloseTab);
            (new_map, open, save, save_as, close_tab)
        });
        if new_map {
            self.win.new_map_dialog.open = true;
        }
        if open {
            self.show_open_dialog();
        }
        if close_tab && self.current_slot().can_close() {
            self.close_tab(self.win.active);
            return false;
        }
        // Home and a start page have no Map to save or edit.
        if !self.map_showing() {
            return false;
        }
        if save_as {
            self.show_save_dialog();
        } else if save {
            self.save();
        }
        true
    }

    /// The shortcuts for Zoom, Select All and Inverse, Lock and Hide Selection, Export and the
    /// clipboard, which run as menu Commands.
    fn command_shortcuts(&mut self, ctx: &egui::Context, off: &HashSet<menu::Command>) {
        let commands = ctx.input_mut(|input| {
            // More specific first: egui ignores an extra Shift or Alt, so ⌘A would also read
            // as ⇧⌘A, and ⇧0 as plain 0.
            let mut commands = Vec::new();
            for command in [
                menu::Command::ExportPng,
                menu::Command::LockSelection,
                menu::Command::HideSelection,
                menu::Command::Deselect,
                menu::Command::SelectAll,
                menu::Command::SelectInverse,
                menu::Command::ActualSize,
                menu::Command::ZoomFit,
                menu::Command::ZoomSelection,
                menu::Command::ZoomIn,
                menu::Command::ZoomOut,
            ] {
                if consume(input, off, command) {
                    commands.push(command);
                }
            }
            // ⌘= is the same key as ⌘+ on most keyboards. The native menu only matches ⌘⇧=
            // for Zoom In, so the app takes the bare keys itself, menu or not. When the
            // menu does take a key it never reaches here, so nothing zooms twice.
            commands.extend(canvas_zoom_keys(input));
            commands.extend(clipboard_keys(input, off));
            commands
        });
        for command in commands {
            self.run_command(command);
        }
    }
}

/// The shortcuts that edit the Map or switch tools: undo, grouping, Delete, Escape, the tool
/// keys and the brush size keys.
fn edit_shortcuts(
    editor: &mut Editor,
    input: &mut egui::InputState,
    off: &HashSet<menu::Command>,
    popup_open: bool,
) {
    use egui::{Key, KeyboardShortcut, Modifiers};
    let shortcut = |modifiers, key| KeyboardShortcut::new(modifiers, key);
    if editor.node_edit().is_some() && consume(input, off, menu::Command::FinishNodeEdit) {
        editor.leave_node_edit();
    }
    if consume(input, off, menu::Command::Redo)
        || input.consume_shortcut(&shortcut(Modifiers::COMMAND, Key::Y))
    {
        editor.redo();
    } else if consume(input, off, menu::Command::Undo) {
        editor.undo();
    }
    // Front and Back first: egui ignores an extra Shift, so ⇧⌘] would also read as ⌘].
    for (command, how) in ARRANGE_COMMANDS.into_iter().rev() {
        if consume(input, off, command) || consume_typed(input, off, command) {
            editor.arrange_selection(how);
            break;
        }
    }
    if consume(input, off, menu::Command::Duplicate) {
        editor.duplicate_selection();
    }
    if consume(input, off, menu::Command::NewGroup) {
        editor.new_group();
    }
    if consume(input, off, menu::Command::Ungroup) {
        editor.ungroup_selection();
    } else if consume(input, off, menu::Command::Group) {
        editor.group_selection();
    }
    if consume(input, off, menu::Command::Delete)
        || (!off.contains(&menu::Command::Delete)
            && input.consume_key(Modifiers::NONE, Key::Delete))
    {
        if editor.node_edit().is_some() {
            editor.delete_selected_nodes();
        } else {
            editor.delete_selection();
        }
    }
    if !popup_open
        && consume(input, off, menu::Command::CancelGesture)
        && !editor.cancel_open_gesture()
    {
        if editor.node_edit().is_some() {
            editor.leave_node_edit();
        } else if editor.tool_busy {
            editor.cancel_tool = true;
        } else {
            editor.select(Vec::new());
        }
    }
    if editor.active_tool == ToolId::Select
        && editor.node_edit().is_none()
        && !editor.selection().is_empty()
    {
        nudge_keys(editor, input);
    }
    // Shifted shortcuts first: egui ignores an extra Shift, so ⇧S would also read as S.
    let mut tools = ToolId::ALL;
    tools.sort_by_key(|tool| {
        !tool
            .shortcut()
            .is_some_and(|(modifiers, _)| modifiers.shift)
    });
    for tool in tools {
        let Some((modifiers, key)) = tool.shortcut() else {
            continue;
        };
        if input.consume_key(modifiers, key) {
            editor.choose_tool(tool);
            // B is the Land Brush in the stroke mode it was last used in, not the lasso.
            if tool == ToolId::LandBrush {
                editor.use_stroke_mode();
            }
            // W is the Water Brush painting or erasing Lakes, as last used; R draws Rivers.
            if tool == ToolId::WaterBrush && editor.water_mode() == WaterMode::River {
                let mode = if editor.erase_default {
                    WaterMode::Erase
                } else {
                    WaterMode::Lake
                };
                editor.set_water_mode(mode);
            }
            // S is the Stamp tool placing Stamps; E erases them.
            if tool == ToolId::Stamp {
                editor.set_stamp_mode(StampMode::Stamp);
            }
        }
    }
    // E is the Stamp tool in Erase mode.
    if input.consume_key(Modifiers::NONE, Key::E) {
        editor.choose_tool(ToolId::Stamp);
        editor.set_stamp_mode(StampMode::Erase);
    }
    // L is the Land Brush in Paint Lasso mode.
    if input.consume_key(Modifiers::NONE, Key::L) {
        editor.active_tool = ToolId::LandBrush;
        editor.set_land_mode(crate::editor::LandMode::PaintLasso);
    }
    // R is the Water Brush in River mode.
    if input.consume_key(Modifiers::NONE, Key::R) {
        editor.choose_tool(ToolId::WaterBrush);
        editor.set_water_mode(WaterMode::River);
    }
    let river_points = editor.node_edit().is_some() && editor.edited_is_path();
    if tools::uses_brush_size(editor.active_tool) || river_points {
        let step = if input.consume_key(Modifiers::NONE, Key::OpenBracket) {
            1.0 / BRUSH_SIZE_STEP
        } else if input.consume_key(Modifiers::NONE, Key::CloseBracket) {
            BRUSH_SIZE_STEP
        } else {
            1.0
        };
        if editor.drawing_river() {
            editor.river_width = (editor.river_width * step).clamp(
                starscript_core::MIN_RIVER_WIDTH,
                starscript_core::MAX_RIVER_WIDTH,
            );
        } else if river_points {
            // The selected points of a River being edited widen or narrow.
            if step != 1.0 {
                editor.scale_selected_river_widths(step);
            }
        } else {
            let erase = editor.erase_default;
            let tool = editor.active_tool;
            let size = editor.brush_size_mut(tool, erase);
            *size = (*size * step).clamp(*tools::BRUSH_SIZES.start(), *tools::BRUSH_SIZES.end());
        }
    }
}

/// How far an arrow key nudges the selection, in Canvas units, and how far with Shift (#769).
const NUDGE_STEP: f64 = 1.0;
const NUDGE_SHIFT_STEP: f64 = 10.0;

/// The arrow keys nudge the selection by [`NUDGE_STEP`], or with Shift by
/// [`NUDGE_SHIFT_STEP`]. Holding a key repeats it.
fn nudge_keys(editor: &mut Editor, input: &mut egui::InputState) {
    use egui::{Key, Modifiers};
    let directions = [
        (Key::ArrowLeft, [-1.0, 0.0]),
        (Key::ArrowRight, [1.0, 0.0]),
        (Key::ArrowUp, [0.0, -1.0]),
        (Key::ArrowDown, [0.0, 1.0]),
    ];
    // Shift first: egui ignores an extra Shift, so ⇧← would also read as ←.
    for (modifiers, step) in [
        (Modifiers::SHIFT, NUDGE_SHIFT_STEP),
        (Modifiers::NONE, NUDGE_STEP),
    ] {
        for (key, [x, y]) in directions {
            while input.consume_key(modifiers, key) {
                editor.nudge_selection([x * step, y * step]);
            }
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

/// Whether the key `command`'s shortcut types with Shift was pressed: ⇧] can reach egui as
/// the `}` it types rather than as `]`, so ⇧⌘] is also ⌘ with `}` (and ⇧⌘[ with `{`).
fn consume_typed(
    input: &mut egui::InputState,
    off: &HashSet<menu::Command>,
    command: menu::Command,
) -> bool {
    let Some(shortcut) = menu::shortcut(command).filter(|s| s.shift && !off.contains(&command))
    else {
        return false;
    };
    let typed = match shortcut.key {
        menu::Key::BracketLeft => egui::Key::OpenCurlyBracket,
        menu::Key::BracketRight => egui::Key::CloseCurlyBracket,
        _ => return false,
    };
    let mut modifiers = egui::Modifiers::SHIFT;
    modifiers.command = shortcut.command;
    modifiers.alt = shortcut.alt;
    input.consume_key(modifiers, typed)
}

/// The egui key for a menu key.
fn egui_key(key: menu::Key) -> egui::Key {
    use menu::Key as K;
    match key {
        K::A => egui::Key::A,
        K::C => egui::Key::C,
        K::V => egui::Key::V,
        K::X => egui::Key::X,
        K::E => egui::Key::E,
        K::G => egui::Key::G,
        K::I => egui::Key::I,
        K::J => egui::Key::J,
        K::N => egui::Key::N,
        K::O => egui::Key::O,
        K::S => egui::Key::S,
        K::T => egui::Key::T,
        K::W => egui::Key::W,
        K::H => egui::Key::H,
        K::L => egui::Key::L,
        K::Z => egui::Key::Z,
        K::Plus => egui::Key::Plus,
        K::Minus => egui::Key::Minus,
        K::BracketLeft => egui::Key::OpenBracket,
        K::BracketRight => egui::Key::CloseBracket,
        K::Num(0) => egui::Key::Num0,
        K::Num(1) => egui::Key::Num1,
        K::Num(2) => egui::Key::Num2,
        K::Num(3) => egui::Key::Num3,
        K::Num(4) => egui::Key::Num4,
        K::Num(5) => egui::Key::Num5,
        K::Num(6) => egui::Key::Num6,
        K::Num(7) => egui::Key::Num7,
        K::Num(8) => egui::Key::Num8,
        K::Num(_) => egui::Key::Num9,
        K::Tab => egui::Key::Tab,
        K::Enter => egui::Key::Enter,
        K::Escape => egui::Key::Escape,
        K::Backspace => egui::Key::Backspace,
        K::Slash => egui::Key::Slash,
    }
}

/// The Canvas zoom keys the native menu does not match: ⌘= and ⌘+ in, ⌘− out.
fn canvas_zoom_keys(input: &mut egui::InputState) -> Option<menu::Command> {
    use egui::{Key, Modifiers};
    if input.consume_key(Modifiers::COMMAND, Key::Equals)
        || input.consume_key(Modifiers::COMMAND, Key::Plus)
    {
        Some(menu::Command::ZoomIn)
    } else if input.consume_key(Modifiers::COMMAND, Key::Minus) {
        Some(menu::Command::ZoomOut)
    } else {
        None
    }
}

/// The Copy, Cut and Paste presses. egui also reports ⌘C, ⌘X and ⌘V as events of their own,
/// which are taken here too (unless the native menu owns the key) so one press runs once.
fn clipboard_keys(
    input: &mut egui::InputState,
    off: &HashSet<menu::Command>,
) -> Vec<menu::Command> {
    use egui::Event;
    use menu::Command as C;
    let mut pressed = Vec::new();
    for command in [C::Copy, C::Cut, C::Paste] {
        let mut hit = consume(input, off, command);
        if !off.contains(&command) {
            let before = input.events.len();
            input.events.retain(|event| {
                !matches!(
                    (command, event),
                    (C::Copy, Event::Copy) | (C::Cut, Event::Cut) | (C::Paste, Event::Paste(_))
                )
            });
            hit |= input.events.len() != before;
        }
        if hit {
            pressed.push(command);
        }
    }
    pressed
}

/// Takes the key press that runs `command`, unless its shortcut is switched off. The key is
/// read from the menu model, so the label and the handling are one binding.
fn consume(
    input: &mut egui::InputState,
    off: &HashSet<menu::Command>,
    command: menu::Command,
) -> bool {
    let Some(shortcut) = menu::shortcut(command).filter(|_| !off.contains(&command)) else {
        return false;
    };
    let mut modifiers = egui::Modifiers::NONE;
    modifiers.command = shortcut.command;
    modifiers.shift = shortcut.shift;
    modifiers.alt = shortcut.alt;
    input.consume_shortcut(&egui::KeyboardShortcut::new(
        modifiers,
        egui_key(shortcut.key),
    ))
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

/// Lock or Hide Selection: flips `toggle` on the selection as one Undo step, as the Layers
/// panel's settings row does.
fn toggle_selection(editor: &mut crate::editor::Editor, toggle: crate::layer_tree::Toggle) {
    let ids = editor.selection().to_vec();
    crate::layer_tree::apply_toggle(editor, &ids, toggle);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_equals_minus_and_plus_zoom_the_canvas() {
        let press = |key| {
            let ctx = egui::Context::default();
            let mut raw = egui::RawInput::default();
            raw.events.push(egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            });
            let mut found = None;
            let mut output = ctx.run_ui(raw, |ui| {
                found = ui.ctx().input_mut(canvas_zoom_keys);
            });
            output.textures_delta.clear();
            found
        };
        assert_eq!(press(egui::Key::Equals), Some(menu::Command::ZoomIn));
        assert_eq!(press(egui::Key::Plus), Some(menu::Command::ZoomIn));
        assert_eq!(press(egui::Key::Minus), Some(menu::Command::ZoomOut));
        assert_eq!(press(egui::Key::A), None);
    }

    /// The Stacking order of `editor`'s only Group after `key` with `modifiers`, the tool
    /// being `tool`, with the middle of three Landmasses selected; and the brush size.
    fn after_key(
        tool: ToolId,
        key: egui::Key,
        modifiers: egui::Modifiers,
    ) -> (Vec<starscript_core::Id>, Vec<starscript_core::Id>, f64) {
        use starscript_core::{Canvas, DistanceUnit, Map, MultiPolygon, Polygon, Scale};
        let mut editor = Editor::new(Map::new(Canvas::new(
            100,
            100,
            Scale::new(1.0, DistanceUnit::Miles),
        )));
        let Some(group) = editor.new_empty_group() else {
            panic!("a Group")
        };
        let ids: Vec<starscript_core::Id> = (0..3)
            .map(|i| {
                let id = starscript_core::Id::new();
                let min = f64::from(i) * 20.0;
                let created = editor.run(starscript_core::Command::CreateLandmass {
                    id,
                    parent: Some(group),
                    index: None,
                    geometry: MultiPolygon(vec![Polygon {
                        exterior: vec![[min, 0.0], [min + 10.0, 0.0], [min + 10.0, 10.0]],
                        holes: vec![],
                    }]),
                    fill: None,
                });
                assert!(created.is_ok());
                id
            })
            .collect();
        editor.select(vec![ids[1]]);
        editor.active_tool = tool;
        let ctx = egui::Context::default();
        let mut raw = egui::RawInput::default();
        raw.events.push(egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        });
        let mut output = ctx.run_ui(raw, |ui| {
            ui.ctx()
                .input_mut(|input| edit_shortcuts(&mut editor, input, &HashSet::new(), false));
        });
        output.textures_delta.clear();
        let size = *editor.brush_size_mut(ToolId::LandBrush, false);
        (ids, editor.map().children(Some(group)).to_vec(), size)
    }

    #[test]
    fn command_brackets_arrange_and_bare_brackets_size_the_brush() {
        let command = egui::Modifiers::COMMAND;
        let shifted = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
        let (ids, order, _) = after_key(ToolId::Select, egui::Key::CloseBracket, command);
        assert_eq!(order, [ids[0], ids[2], ids[1]], "⌘] brings forward");
        let (ids, order, _) = after_key(ToolId::Select, egui::Key::OpenBracket, command);
        assert_eq!(order, [ids[1], ids[0], ids[2]], "⌘[ sends backward");
        // ⇧⌘] reaches egui as ] or as the } it types.
        for key in [egui::Key::CloseBracket, egui::Key::CloseCurlyBracket] {
            let (ids, order, _) = after_key(ToolId::Select, key, shifted);
            assert_eq!(order, [ids[0], ids[2], ids[1]], "⇧⌘{key:?} brings to front");
        }
        for key in [egui::Key::OpenBracket, egui::Key::OpenCurlyBracket] {
            let (ids, order, _) = after_key(ToolId::Select, key, shifted);
            assert_eq!(order, [ids[1], ids[0], ids[2]], "⇧⌘{key:?} sends to back");
        }
        // A } without ⌘ does nothing.
        let (ids, order, _) = after_key(
            ToolId::Select,
            egui::Key::CloseCurlyBracket,
            egui::Modifiers::SHIFT,
        );
        assert_eq!(order, ids);
        // With the Land Brush, ⌘] arranges and leaves the size; bare ] grows the brush.
        let (_, _, before) = after_key(ToolId::LandBrush, egui::Key::A, egui::Modifiers::NONE);
        let (ids, order, size) = after_key(ToolId::LandBrush, egui::Key::CloseBracket, command);
        assert_eq!((order, size), (vec![ids[0], ids[2], ids[1]], before));
        let (ids, order, size) = after_key(
            ToolId::LandBrush,
            egui::Key::CloseBracket,
            egui::Modifiers::NONE,
        );
        assert_eq!(order, ids);
        assert!(size > before, "{size} > {before}");
    }
    /// How many Objects are selected after `key` with `tool` active and one Landmass selected.
    fn selection_after_key(tool: ToolId, key: egui::Key) -> usize {
        use starscript_core::{Canvas, DistanceUnit, Map, MultiPolygon, Polygon, Scale};
        let mut editor = Editor::new(Map::new(Canvas::new(
            100,
            100,
            Scale::new(1.0, DistanceUnit::Miles),
        )));
        let id = starscript_core::Id::new();
        let created = editor.run(starscript_core::Command::CreateLandmass {
            id,
            parent: None,
            index: None,
            geometry: MultiPolygon(vec![Polygon {
                exterior: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]],
                holes: vec![],
            }]),
            fill: None,
        });
        assert!(created.is_ok());
        editor.select(vec![id]);
        editor.active_tool = tool;
        let ctx = egui::Context::default();
        let mut raw = egui::RawInput::default();
        raw.events.push(egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        let mut output = ctx.run_ui(raw, |ui| {
            ui.ctx()
                .input_mut(|input| edit_shortcuts(&mut editor, input, &HashSet::new(), false));
        });
        output.textures_delta.clear();
        assert_eq!(editor.active_tool, ToolId::Select);
        editor.selection().len()
    }

    #[test]
    fn v_from_another_tool_clears_the_selection_but_not_from_select() {
        assert_eq!(selection_after_key(ToolId::LandBrush, egui::Key::V), 0);
        assert_eq!(selection_after_key(ToolId::Select, egui::Key::V), 1);
    }
}
