//! Field rows and layouts: a labelled control, a checkbox row, a pair of fields and a name
//! above a control.

use super::*;

/// A label with the provenance dot, a control after it (a dropdown, say) and the trailing
/// glyph or reset arrow. Returns whether reset was clicked.
pub fn field_row(
    ui: &mut egui::Ui,
    label: &str,
    provenance: Provenance,
    body: impl FnOnce(&mut egui::Ui),
) -> bool {
    ui.horizontal(|ui| {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(LABEL_COLUMN, metrics::FIELD[0]), Sense::hover());
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), label));
        paint_label(ui, rect, label, provenance);
        ui.scope(|ui| {
            let room = (ui.available_width() - gap_before_trailing(ui, provenance)).max(40.0);
            ui.set_max_width(room);
            body(ui);
        });
        trailing(ui, label, provenance)
    })
    .inner
}

/// A checkbox with its label, at the field height. Returns whether it changed.
pub fn checkbox_row(ui: &mut egui::Ui, label: &str, checked: &mut bool) -> bool {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = metrics::FIELD[0];
        ui.checkbox(checked, label).changed()
    })
    .inner
}

/// Two fields side by side, each half the row (X / Y, Scale / Rotation).
pub fn pair<A, B>(
    ui: &mut egui::Ui,
    left: impl FnOnce(&mut egui::Ui) -> A,
    right: impl FnOnce(&mut egui::Ui) -> B,
) -> (A, B) {
    ui.columns(2, |columns| {
        let (first, second) = columns.split_at_mut(1);
        (left(&mut first[0]), right(&mut second[0]))
    })
}

/// `body` with `name` above it, small and muted, in the field's provenance style (a gold dot
/// when overridden). The name is painted, not a widget, so the field keeps its own accessible
/// name.
pub fn named_above<R>(
    ui: &mut egui::Ui,
    name: &str,
    provenance: Provenance,
    body: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), theme::CAPTION + 4.0),
            Sense::hover(),
        );
        paint_label(ui, rect, name, provenance);
        body(ui)
    })
    .inner
}
