//! The header of a selected Object: "Group › Name" with the lock at the right end, or only the
//! name for an Object at the top level (ADR 0018). The name appears here once, so no section
//! under it repeats it. Under it, only while a selected Object is off the boards, a warning
//! that Export leaves it out.

use eframe::egui;
use starscript_core::{Command, Id, Membership, Node};

use super::PropertiesPanel;
use crate::editor::Editor;
use crate::icons::{self, Icon};
use crate::layer_tree::{kind_icon, node_name};
use crate::prop_widgets::Edit;
use crate::theme;

impl PropertiesPanel {
    /// The breadcrumb of the selected Objects `ids` with the lock button, which locks or unlocks
    /// all of them as one Undo step. `title` names them (the Object's own name for one, "3
    /// Stamps" for several) and `noun` is what the lock button says it locks. `actions` adds
    /// buttons to the left of the pin.
    pub(super) fn object_header(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        ids: &[Id],
        title: &str,
        noun: &str,
        actions: impl FnOnce(&mut egui::Ui),
    ) {
        let palette = theme::palette(ui.ctx());
        let map = editor.map();
        let group = ids
            .first()
            .and_then(|&id| map.parent(id))
            .filter(|&group| ids.iter().all(|&id| map.parent(id) == Some(group)));
        let locked = ids
            .iter()
            .all(|&id| matches!(map.node(id), Some(Node::Object(object)) if object.locked));
        let lock_label = format!("{} {noun}", if locked { "Unlock" } else { "Lock" });
        // Several Objects with mixed pins are all pinned by one click.
        let pinned = ids
            .iter()
            .all(|&id| matches!(map.node(id), Some(Node::Object(o)) if o.move_locked));
        let any_locked = ids.iter().any(|&id| map.is_locked(id));
        let pin_label = if pinned {
            "Unpin from Canvas"
        } else {
            "Pin to Canvas"
        };
        let off = ids
            .iter()
            .filter(|&&id| {
                matches!(
                    map.node(id),
                    Some(Node::Object(object)) if object.membership == Membership::OffCanvas
                )
            })
            .count();
        let mut toggled = false;
        let mut pin_toggled = false;
        ui.horizontal(|ui| {
            ui.add_space(theme::SPACING[3]);
            ui.spacing_mut().item_spacing.x = theme::SPACING[1];
            if let Some((group, node)) = group.and_then(|id| Some((id, map.node(id)?))) {
                // The icon of the Group's row in the Layers panel says the first part is the
                // Group the Objects are in.
                let (rect, hover) =
                    ui.allocate_exact_size(egui::Vec2::splat(16.0), egui::Sense::hover());
                hover.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), "Group")
                });
                icons::paint(
                    ui,
                    rect,
                    kind_icon(node),
                    icons::GRID,
                    palette.text_tertiary,
                );
                hover.on_hover_text("Group");
                for (text, colour) in [
                    (node_name(map, group), palette.text_tertiary),
                    ("›".to_owned(), palette.text_tertiary),
                ] {
                    ui.label(egui::RichText::new(text).size(theme::CAPTION).color(colour));
                }
            }
            ui.label(
                egui::RichText::new(title)
                    .size(theme::CAPTION)
                    .color(palette.text_secondary),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let icon = if locked { Icon::LockFilled } else { Icon::Lock };
                toggled = icons::icon_button(ui, icon, &lock_label).clicked();
                // A locked Object refuses every Command, the pin included.
                ui.add_enabled_ui(!any_locked, |ui| {
                    let icon = if pinned { Icon::PinFilled } else { Icon::Pin };
                    pin_toggled = icons::icon_button(ui, icon, pin_label)
                        .on_disabled_hover_text("Unlock it first to change the pin")
                        .clicked();
                });
                actions(ui);
            });
        });
        if off > 0 {
            off_the_boards(ui, off, ids.len());
        }
        if toggled {
            let commands = ids
                .iter()
                .map(|&id| Command::SetLocked {
                    id,
                    locked: !locked,
                })
                .collect();
            let label = if locked { "Unlock" } else { "Lock" };
            self.live
                .apply_all(editor, Edit::instant(), label, || commands);
        }
        if pin_toggled {
            let commands = ids
                .iter()
                .map(|&id| Command::SetMoveLocked {
                    id,
                    locked: !pinned,
                })
                .collect();
            self.live
                .apply_all(editor, Edit::instant(), pin_label, || commands);
        }
    }
}

/// What the warning says when `off` of the `total` selected Objects are off the boards.
fn off_the_boards_text(off: usize, total: usize) -> String {
    if total <= 1 {
        "Off the boards · Not exported".to_owned()
    } else {
        format!("{off} of {total} off the boards · Not exported")
    }
}

/// The 32 pt warning line under the breadcrumb, on a faint warning tint: a dashed square, then
/// what is off the boards, in the warning colour. Export draws the Canvas only, so an Object
/// off the boards is not exported; the tooltip says how to include it.
fn off_the_boards(ui: &mut egui::Ui, off: usize, total: usize) {
    const HEIGHT: f32 = 32.0;
    let palette = theme::palette(ui.ctx());
    let text = off_the_boards_text(off, total);
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), HEIGHT),
        egui::Sense::hover(),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &text));
    ui.painter()
        .rect_filled(rect, 0, palette.warn.gamma_multiply(0.12));
    let icon = egui::Rect::from_min_size(
        egui::pos2(
            rect.left() + theme::SPACING[3],
            rect.center().y - icons::GRID / 2.0,
        ),
        egui::Vec2::splat(icons::GRID),
    );
    icons::paint(ui, icon, Icon::SquareDashed, icons::GRID, palette.warn);
    ui.painter().text(
        egui::pos2(icon.right() + theme::SPACING[2], rect.center().y),
        egui::Align2::LEFT_CENTER,
        &text,
        egui::FontId::proportional(theme::CAPTION),
        palette.warn,
    );
    response.on_hover_text("Export draws the Canvas only. Drag it onto the Canvas to include it.");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_warning_counts_objects_off_the_boards_when_several_are_selected() {
        assert_eq!(off_the_boards_text(1, 1), "Off the boards · Not exported");
        assert_eq!(
            off_the_boards_text(2, 3),
            "2 of 3 off the boards · Not exported"
        );
    }
}
