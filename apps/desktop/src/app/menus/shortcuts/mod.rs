//! Keyboard shortcuts.

use super::*;
use crate::editor::{StampMode, WaterMode};
use crate::tools;

/// How much `[` and `]` shrink or grow the land brush.
const BRUSH_SIZE_STEP: f64 = 1.25;

impl DesktopApp {
    pub(in crate::app) fn shortcuts(&mut self, ctx: &egui::Context) {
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
            // P is the Path tool drawing a Path.
            if tool == ToolId::Path {
                editor.set_path_mode(crate::editor::PathMode::Draw);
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
    let river_points = editor.node_edit().is_some() && editor.edited_is_river();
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

#[cfg(test)]
mod tests;
