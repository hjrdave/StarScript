//! Running menu commands.

use super::*;
use crate::zoom;

impl DesktopApp {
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
            C::LandmassWizard => self.win.shell.show_section(shell::SidebarSection::Wizard),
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
}

/// Lock or Hide Selection: flips `toggle` on the selection as one Undo step, as the Layers
/// panel's settings row does.
fn toggle_selection(editor: &mut crate::editor::Editor, toggle: crate::layer_tree::Toggle) {
    let ids = editor.selection().to_vec();
    crate::layer_tree::apply_toggle(editor, &ids, toggle);
}
