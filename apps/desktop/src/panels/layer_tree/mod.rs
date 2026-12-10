//! The layer tree: the Map's tree shown top of the Stacking order first, with selection,
//! rename, hide, lock, collapse and drag-and-drop. Every change goes through a Command.
//! Rows are virtualised, so a Group holding 100k Objects only lays out what is on screen.

use std::cell::Cell;
use std::collections::HashSet;

use eframe::egui;
use starscript_core::{Command, Group, Id, Map, Node};

use crate::editor::Editor;
use crate::icons::{self, Icon};
use crate::prop_widgets::{Edit, LiveEdit};
use crate::theme::{self, Palette, metrics};

const ROW_HEIGHT: f32 = metrics::LAYER_ROW;
const INDENT: f32 = 14.0;
/// Side of the chevron, eye and lock buttons in a row.
const ROW_BUTTON: f32 = 18.0;
/// Glyph size inside a row.
const ROW_GLYPH: f32 = 14.0;

/// Why a Depth-sorted Group's Stamps can't be reordered by hand.
pub(crate) const DEPTH_SORT_HINT: &str = "Depth sort is on for this Group: Stamps are listed in the order they draw, by Anchor height. Move a Stamp to re-sort it.";

mod model;
mod row;
mod settings_row;
pub(crate) use model::kind_icon;
pub(crate) use model::{
    DropTarget, Row, RowState, counts, filtered_rows, footer_text, is_depth_sorted_stamp,
    move_command, node_name, rows,
};
pub(crate) use settings_row::{Toggle, apply_toggle, layer_actions, toggle_state};
#[cfg(test)]
mod tests;

#[derive(Default)]
pub(crate) struct LayerTree {
    collapsed: HashSet<Id>,
    /// The row being renamed and its text so far.
    renaming: Option<(Id, String)>,
    /// A row to scroll to on the next frame.
    scroll_to: Option<Id>,
    /// Rows cached by Map revision, collapse state and search, so huge trees aren't walked every
    /// frame.
    cache: Option<(u64, u64, String, Vec<Row>)>,
    /// What the search field holds (issue 771). While it has text, only matching rows show.
    query: String,
    /// Object and Group counts by Map revision, for the same reason.
    counts: Cell<Option<(u64, (usize, usize))>>,
    collapse_generation: u64,
    /// Turns the Opacity slider into one Undo step per drag.
    live: LiveEdit,
    /// A delete waiting on the confirmation: the Group it names and how many nodes are inside.
    confirm_delete: Option<(Id, usize)>,
    /// The row a Shift-click range grows from: the last row clicked without Shift.
    anchor: Option<Id>,
    /// Set by the menu's Paste; the shell pastes, since it knows where the Canvas is looking.
    pub paste_requested: bool,
    /// The last Show Only: the Group it showed and the Groups it hid, for Show Others.
    show_only: Option<(Id, Vec<Id>)>,
}

impl LayerTree {
    /// Show Only on Group `id` (`only`), remembering what it hid; or Show Others, showing again
    /// what the last Show Only on `id` hid.
    fn show_only(&mut self, editor: &mut Editor, id: Id, only: bool) {
        if only {
            if let Some(hidden) = settings_row::show_only(editor, id) {
                self.show_only = Some((id, hidden));
            }
        } else if let Some((_, hidden)) = self.show_only.take_if(|(shown, _)| *shown == id) {
            settings_row::show_others(editor, &hidden);
        }
    }
}

/// How a click on a row changes the Selection.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Pick {
    /// Selects only this row.
    Only,
    /// ⌘-click: adds the row, or removes it if it was selected.
    Toggle,
    /// Shift-click: every visible row from the anchor to this one, across Groups.
    Range,
}

/// The ids of the visible `rows` from `from` to `to`, whichever comes first.
fn range(rows: &[Row], from: Id, to: Id) -> Vec<Id> {
    let position = |id| rows.iter().position(|row| row.id == id);
    match (position(from), position(to)) {
        (Some(a), Some(b)) => rows[a.min(b)..=a.max(b)].iter().map(|r| r.id).collect(),
        _ => vec![to],
    }
}

enum Action {
    Select(Id, Pick),
    /// Pastes what Copy or Cut took.
    Paste,
    /// Boxed, since a Command is far larger than the other actions.
    Run(Box<Command>),
    Toggle(Id),
    StartRename(Id),
    /// Duplicates the row, or the whole selection if the row is part of it.
    Duplicate(Id),
    /// Copies the row, or the whole selection if the row is part of it.
    Copy(Id),
    /// Cuts the row, or the whole selection if the row is part of it.
    Cut(Id),
    /// Deletes the row, or the whole selection if the row is part of it.
    Delete(Id),
    /// Hides, locks or pins the selection (the row first, if it is not part of it) in one
    /// Undo step.
    Flip(Id, settings_row::Toggle),
    /// Shows the Group and hides the other Groups beside it.
    ShowOnly(Id),
    /// Shows again the Groups the last Show Only on this Group hid.
    ShowOthers(Id),
    /// Restacks the selection (the row first, if it is not part of it).
    Arrange(Id, crate::editor::Arrange),
    /// Wraps the selection in a Group.
    Group,
    /// Dissolves the selected Groups.
    Ungroup,
    /// Links the selection so it moves and transforms together.
    Link,
    /// Takes the selection out of its Link sets.
    Unlink,
    /// Makes an empty Group above the active one, from the empty list area's menu.
    NewGroup,
    FinishRename,
    CancelRename,
}

/// The right-click menu of the list below the last row (all of it when there are no rows):
/// New Group. A row keeps its own menu.
fn empty_area_menu(
    ui: &egui::Ui,
    output: &egui::scroll_area::ScrollAreaOutput<()>,
    actions: &mut Vec<Action>,
) {
    let list = output.inner_rect;
    let rows_bottom = list.top() + output.content_size.y - output.state.clamped_offset().y;
    let empty = egui::Rect::from_min_max(
        egui::pos2(list.left(), rows_bottom.max(list.top())),
        list.max,
    );
    if empty.height() <= 0.0 {
        return;
    }
    let response = ui.interact(
        empty,
        ui.scope_id().with("layer tree empty area"),
        egui::Sense::click(),
    );
    response.context_menu(|ui| {
        let mut button = egui::Button::new("New Group");
        if let Some(shortcut) = crate::menu::shortcut(crate::menu::Command::NewGroup) {
            button = button.shortcut_text(shortcut.label(cfg!(target_os = "macos")));
        }
        if ui.add(button).clicked() {
            actions.push(Action::NewGroup);
            ui.close();
        }
    });
}

/// The first selected Group that holds something, if any: deleting it takes its contents too.
fn filled_group(map: &Map, selection: &[Id]) -> Option<Id> {
    selection
        .iter()
        .copied()
        .find(|&id| map.node(id).is_some_and(Node::is_group) && !map.children(Some(id)).is_empty())
}

/// How many nodes sit inside the selected Groups, at any depth.
fn contents(map: &Map, selection: &[Id]) -> usize {
    let mut pending: Vec<Id> = selection.to_vec();
    let mut count = 0;
    while let Some(id) = pending.pop() {
        let children = map.children(Some(id));
        count += children.len();
        pending.extend(children);
    }
    count
}

/// The confirmation text for deleting the Group `name` and the `inside` nodes it holds.
pub(crate) fn delete_message(name: &str, inside: usize) -> String {
    let items = if inside == 1 { "item" } else { "items" };
    format!("Delete the Group \"{name}\"? Its {inside} {items} will be deleted too.")
}

impl LayerTree {
    /// The Object and Group counts for the sidebar's bottom bar. They follow the Map whichever
    /// panel is open, and are only recounted when the Map's revision changes.
    pub(crate) fn counts_text(&self, map: &Map) -> String {
        let revision = map.revision();
        let (objects, groups) = match self.counts.get() {
            Some((r, counts)) if r == revision => counts,
            _ => {
                let fresh = counts(map);
                self.counts.set(Some((revision, fresh)));
                fresh
            }
        };
        footer_text(objects, groups)
    }

    /// Shows the tree. The sidebar's bottom bar sits under it, so it is not drawn here.
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, editor: &mut Editor, show_bounds: &mut bool) {
        let revision = editor.map().revision();
        if let Some(id) = editor.take_rename_request()
            && editor.map().contains(id)
        {
            self.start_rename_revealed(editor, id);
        }
        // The generation the rows are built for; a Toggle later this frame bumps the live one.
        let rows_generation = self.collapse_generation;
        self.search_field(ui);
        let filtering = !self.query.trim().is_empty();
        let rows = self.visible_rows(ui, editor.map(), rows_generation);

        let mut actions = Vec::new();
        ui.spacing_mut().item_spacing.y = 0.0;
        // A change ends when the pointer is released, or when Escape canceled it.
        self.live.apply(editor, Edit::default(), "", || {
            unreachable!("nothing changed")
        });
        self.settings_row(ui, editor, show_bounds);
        let list_height = ui.available_height().max(ROW_HEIGHT);
        let mut scroll = egui::ScrollArea::vertical()
            .auto_shrink(false)
            .max_height(list_height);
        if let Some(index) = self
            .scroll_to
            .take()
            .and_then(|id| rows.iter().position(|row| row.id == id))
        {
            scroll = scroll.vertical_scroll_offset(index as f32 * ROW_HEIGHT);
        }
        let output = scroll.show_rows(ui, ROW_HEIGHT, rows.len(), |ui, range| {
            for row in &rows[range] {
                self.row(ui, editor, *row, filtering, &mut actions);
            }
        });
        empty_area_menu(ui, &output, &mut actions);

        for action in actions {
            match action {
                Action::Select(id, pick) => {
                    let selection = match pick {
                        Pick::Only => {
                            self.anchor = Some(id);
                            vec![id]
                        }
                        Pick::Toggle => {
                            self.anchor = Some(id);
                            let mut selection = editor.selection().to_vec();
                            if selection.contains(&id) {
                                selection.retain(|&s| s != id);
                            } else {
                                selection.push(id);
                            }
                            selection
                        }
                        Pick::Range => {
                            let from = self.anchor.filter(|&a| editor.map().contains(a));
                            self.anchor.get_or_insert(id);
                            range(&rows, from.unwrap_or(id), id)
                        }
                    };
                    editor.pick_selection(selection);
                }
                Action::Paste => self.paste_requested = true,
                Action::Run(command) => {
                    let _ = editor.run(*command);
                }
                // While filtering every Group shows open; the tree's own state waits for the
                // search to be cleared.
                Action::Toggle(_) if filtering => {}
                Action::Toggle(id) => {
                    if !self.collapsed.remove(&id) {
                        self.collapsed.insert(id);
                    }
                    self.collapse_generation += 1;
                }
                Action::Duplicate(id) => {
                    if !editor.is_selected(id) {
                        editor.select(vec![id]);
                    }
                    editor.duplicate_selection();
                }
                Action::Copy(id) => {
                    if !editor.is_selected(id) {
                        editor.select(vec![id]);
                    }
                    editor.copy_selection();
                }
                Action::Cut(id) => {
                    if !editor.is_selected(id) {
                        editor.select(vec![id]);
                    }
                    editor.cut_selection();
                }
                Action::Delete(id) => {
                    if !editor.is_selected(id) {
                        editor.select(vec![id]);
                    }
                    match filled_group(editor.map(), editor.selection()) {
                        Some(group) => {
                            let inside = contents(editor.map(), editor.selection());
                            self.confirm_delete = Some((group, inside));
                        }
                        None => editor.delete_selection(),
                    }
                }
                Action::ShowOnly(id) => self.show_only(editor, id, true),
                Action::ShowOthers(id) => self.show_only(editor, id, false),
                Action::Flip(id, toggle) => {
                    if !editor.is_selected(id) {
                        editor.select(vec![id]);
                    }
                    let ids = editor.selection().to_vec();
                    settings_row::apply_toggle(editor, &ids, toggle);
                }
                Action::Arrange(id, how) => {
                    if !editor.is_selected(id) {
                        editor.select(vec![id]);
                    }
                    editor.arrange_selection(how);
                }
                Action::Group => {
                    editor.group_selection();
                }
                Action::Ungroup => {
                    editor.ungroup_selection();
                }
                Action::Link => {
                    editor.link_selection();
                }
                Action::Unlink => {
                    editor.unlink_selection();
                }
                Action::NewGroup => {
                    editor.new_group();
                }
                Action::StartRename(id) => {
                    self.renaming = Some((id, node_name(editor.map(), id)));
                }
                Action::FinishRename => {
                    if let Some((id, name)) = self.renaming.take()
                        && name != node_name(editor.map(), id)
                    {
                        let command = match editor.map().node(id) {
                            Some(Node::Object(_)) => Command::RenameObject { id, name },
                            _ => Command::RenameGroup { id, name },
                        };
                        let _ = editor.run(command);
                    }
                }
                Action::CancelRename => self.renaming = None,
            }
        }
        self.cache = Some((revision, rows_generation, self.query.clone(), rows));
        self.confirm_delete_dialog(ui.ctx(), editor);
    }

    /// The rows to show, from the cache when the Map, the collapse state and the search are as
    /// they were, and a word in their place when there are none.
    fn visible_rows(&mut self, ui: &mut egui::Ui, map: &Map, generation: u64) -> Vec<Row> {
        let filtering = !self.query.trim().is_empty();
        let rows = match self.cache.take() {
            Some((r, g, q, rows)) if r == map.revision() && g == generation && q == self.query => {
                rows
            }
            _ if filtering => filtered_rows(map, &self.query),
            _ => rows(map, &self.collapsed),
        };
        if rows.is_empty() {
            ui.weak(if filtering {
                "No Layers match."
            } else {
                "No Layers yet. Draw on the Map, or right-click here to add a Group."
            });
        }
        rows
    }

    /// The search field above the tree. Escape, or its clear button, empties it.
    fn search_field(&mut self, ui: &mut egui::Ui) {
        let field = crate::search_box::SearchBox::new(
            &mut self.query,
            "Search Layers",
            f32::INFINITY,
            "layers",
        )
        .show(ui);
        let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if escape && (field.has_focus() || field.lost_focus()) {
            self.query.clear();
            field.surrender_focus();
        }
        ui.add_space(theme::SPACING[2]);
    }

    /// Opens the rename box on `id`, expanding the Groups around it and scrolling to its row.
    fn start_rename_revealed(&mut self, editor: &Editor, id: Id) {
        let mut parent = editor.map().parent(id);
        while let Some(group) = parent {
            if self.collapsed.remove(&group) {
                self.collapse_generation += 1;
            }
            parent = editor.map().parent(group);
        }
        self.scroll_to = Some(id);
        self.renaming = Some((id, node_name(editor.map(), id)));
    }

    /// The confirmation before deleting a Group that holds something: it names the Group and
    /// says the contents go too.
    fn confirm_delete_dialog(&mut self, ctx: &egui::Context, editor: &mut Editor) {
        let Some((group, inside)) = self.confirm_delete else {
            return;
        };
        let mut choice = None;
        egui::Window::new("Delete Group")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(delete_message(&node_name(editor.map(), group), inside));
                ui.horizontal(|ui| {
                    if ui.button("Delete").clicked() {
                        choice = Some(true);
                    }
                    if ui.button("Cancel").clicked() {
                        choice = Some(false);
                    }
                });
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            choice = Some(false);
        }
        match choice {
            Some(true) => {
                self.confirm_delete = None;
                if editor.map().contains(group) {
                    editor.delete_selection();
                }
            }
            Some(false) => self.confirm_delete = None,
            None => {}
        }
    }
}
