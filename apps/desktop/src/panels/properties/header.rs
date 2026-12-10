//! The header of a selected Object: "Group › Name" with the lock at the right end, or only the
//! name for an Object at the top level (ADR 0018). The name appears here once, so no section
//! under it repeats it. Under it, only while a selected Object is off the boards, a warning
//! that Export leaves it out. The Land Brush and a selected Label have the Selected Layer
//! section instead: the name row, then the Layers panel's Layer actions.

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
                for (text, color) in [
                    (node_name(map, group), palette.text_tertiary),
                    ("›".to_owned(), palette.text_tertiary),
                ] {
                    ui.label(egui::RichText::new(text).size(theme::CAPTION).color(color));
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

impl PropertiesPanel {
    /// The Land or Water Brush's Selected Layer section (docs/design/design-system.md,
    /// Selected Layer): the name row of the Layer the brush works on ([`super::brush_layer`]),
    /// or with none yet what a click does, then the Layers panel's Layer actions for it, and a
    /// rule.
    pub(super) fn selected_layer(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        show_bounds: &mut bool,
    ) {
        let super::BrushLayer { target, empty, .. } = super::brush_layer(editor);
        self.layer_section(ui, editor, target, empty, show_bounds);
    }

    /// The Selected Layer section of `target` (a brush's Layer, a selected Label): its name
    /// row, or with none `empty`, the off-the-boards warning when it applies, then the Layers
    /// panel's Layer actions, and a full-width rule.
    pub(super) fn layer_section(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        target: Option<Id>,
        empty: &str,
        show_bounds: &mut bool,
    ) {
        crate::prop_widgets::panel_section(ui, true, |ui| {
            match target {
                Some(id) => {
                    name_row(ui, editor.map(), id);
                    let off = matches!(
                        editor.map().node(id),
                        Some(Node::Object(object)) if object.membership == Membership::OffCanvas
                    );
                    if off {
                        off_the_boards(ui, 1, 1);
                    }
                }
                None => no_layer_row(ui, empty),
            }
            let ids: Vec<Id> = target.into_iter().collect();
            crate::layer_tree::layer_actions(
                ui,
                editor,
                &ids,
                show_bounds,
                &mut self.live,
                true,
                |_| {},
            );
        });
    }
}

/// What the name row says when there is no Layer yet.
pub(super) const NO_LAYER: &str = "Click the Canvas to create a Layer.";

/// The height of the Selected Layer's name row.
const NAME_ROW: f32 = 20.0;

/// The widths the name row gives the Group's and the Object's names when the row is `rest`
/// wide after its icon and separators, and the names want `group` and `object`. The Group
/// gives up its room first, down to `group_min` (about 4 letters); then the Object's name
/// truncates. The Object keeps up to about 72% of the row while the Group needs room.
fn name_widths(rest: f32, group: f32, group_min: f32, object: f32) -> (f32, f32) {
    let rest = rest.max(0.0);
    if group + object <= rest {
        return (group, object);
    }
    let group_floor = group.min(group_min);
    let object_width = object
        .min((rest - group).max(rest * 0.72))
        .min((rest - group_floor).max(0.0));
    ((rest - object_width).max(0.0), object_width)
}

/// "Group › Object" for `id`, as the Layers panel names them: the parent Group's icon and name
/// in `text_tertiary`, the Object's in `text_secondary`, and "… ›" before the Group when there
/// are Groups above it. An Object at the top level shows only its own name. The row never runs
/// past the panel's inset; the full path is its tooltip.
fn name_row(ui: &mut egui::Ui, map: &starscript_core::Map, id: Id) {
    let palette = theme::palette(ui.ctx());
    let gap = theme::SPACING[1];
    let font = egui::FontId::proportional(theme::CAPTION);
    let mut path = vec![node_name(map, id)];
    let mut above = map.parent(id);
    while let Some(group) = above {
        path.push(node_name(map, group));
        above = map.parent(group);
    }
    path.reverse();
    let full = path.join(" › ");
    let parent = map.parent(id);
    let nested = parent.is_some_and(|group| map.parent(group).is_some());
    let object = node_name(map, id);
    let shown = match parent {
        Some(group) if nested => format!("… › {} › {object}", node_name(map, group)),
        Some(group) => format!("{} › {object}", node_name(map, group)),
        None => object.clone(),
    };
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), NAME_ROW),
        egui::Sense::hover(),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &shown));
    let width_of = |text: &str| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font.clone(), palette.text_tertiary)
            .size()
            .x
    };
    let paint = |left: f32, text: &str, width: f32, color: egui::Color32| {
        let mut job =
            egui::text::LayoutJob::simple_singleline(text.to_owned(), font.clone(), color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(0.0));
        let galley = ui.painter().layout_job(job);
        let at = egui::pos2(left, rect.center().y - galley.size().y / 2.0);
        let right = at.x + galley.size().x;
        ui.painter().galley(at, galley, color);
        right
    };
    let Some(group) = parent else {
        paint(rect.left(), &object, rect.width(), palette.text_secondary);
        response.on_hover_text(full);
        return;
    };
    let separator = width_of("›");
    let mut fixed = icons::GRID + gap + 2.0 * gap + separator;
    if nested {
        fixed += width_of("…") + 2.0 * gap + separator;
    }
    let group_name = node_name(map, group);
    let short: String = group_name.chars().take(4).collect();
    let group_min = width_of(&format!("{short}…"));
    let (group_width, object_width) = name_widths(
        rect.width() - fixed,
        width_of(&group_name),
        group_min,
        width_of(&object),
    );
    let icon = egui::Rect::from_min_size(
        egui::pos2(rect.left(), rect.center().y - icons::GRID / 2.0),
        egui::Vec2::splat(icons::GRID),
    );
    if let Some(node) = map.node(group) {
        icons::paint(
            ui,
            icon,
            kind_icon(node),
            icons::GRID,
            palette.text_tertiary,
        );
    }
    let mut left = icon.right() + gap;
    if nested {
        left = paint(left, "…", f32::INFINITY, palette.text_tertiary) + gap;
        left = paint(left, "›", f32::INFINITY, palette.text_tertiary) + gap;
    }
    left = paint(left, &group_name, group_width, palette.text_tertiary) + gap;
    left = paint(left, "›", f32::INFINITY, palette.text_tertiary) + gap;
    paint(left, &object, object_width, palette.text_secondary);
    response.on_hover_text(full);
}

/// The name row with no Layer yet: the info icon and how to make one.
fn no_layer_row(ui: &mut egui::Ui, text: &str) {
    let palette = theme::palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), NAME_ROW),
        egui::Sense::hover(),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    let icon = egui::Rect::from_min_size(
        egui::pos2(rect.left(), rect.center().y - icons::GRID / 2.0),
        egui::Vec2::splat(icons::GRID),
    );
    icons::paint(ui, icon, Icon::Info, icons::GRID, palette.text_tertiary);
    let mut job = egui::text::LayoutJob::simple_singleline(
        text.to_owned(),
        egui::FontId::proportional(theme::CAPTION),
        palette.text_tertiary,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(
        (rect.right() - icon.right() - theme::SPACING[2]).max(0.0),
    );
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(
        egui::pos2(
            icon.right() + theme::SPACING[2],
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        palette.text_tertiary,
    );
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
/// what is off the boards, in the warning color. Export draws the Canvas only, so an Object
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
