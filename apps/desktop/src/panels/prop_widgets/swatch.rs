//! The color swatch and its picker.

use super::picker::{paint_chip, percent_text, picker};
use super::*;

/// What the swatch's value became.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SwatchChange {
    Color(Color),
    /// "None" was chosen, for an optional color.
    None,
}

/// The result of [`swatch`].
pub struct SwatchResponse {
    pub edit: Edit,
    pub change: Option<SwatchChange>,
}

/// A color field (swatch and hex in one box) that opens a popover with the picker. With
/// `optional`, the popover also offers "None" and `color` may be `None`. A picker drag is one
/// gesture, finished when the pointer is released.
pub fn swatch(
    ui: &mut egui::Ui,
    label: &str,
    color: &mut Option<Color>,
    optional: bool,
    provenance: Provenance,
) -> SwatchResponse {
    swatch_row(
        ui,
        label,
        label,
        Column::Label,
        color,
        optional,
        provenance,
    )
}

/// [`swatch`] whose label column shows `shown` ("Color") while `label` ("Water color") stays
/// its accessible name, for a row a group caption already gives the context for.
pub fn swatch_shown_as(
    ui: &mut egui::Ui,
    label: &str,
    shown: &str,
    color: &mut Option<Color>,
    optional: bool,
    provenance: Provenance,
) -> SwatchResponse {
    swatch_row(
        ui,
        label,
        shown,
        Column::Label,
        color,
        optional,
        provenance,
    )
}

/// [`swatch`] with no label column, for a field whose name sits above it (or in a half-width
/// column): `label` is only the accessible name. The hex text truncates before it can push the
/// reset arrow out of a narrow column.
pub fn swatch_field(
    ui: &mut egui::Ui,
    label: &str,
    color: &mut Option<Color>,
    optional: bool,
    provenance: Provenance,
) -> SwatchResponse {
    swatch_row(ui, label, label, Column::None, color, optional, provenance)
}

/// [`swatch_field`] with `name` ("Fill") inside the box before the chip, as a compact number
/// field carries its name, in the provenance's color. `label` stays the accessible name.
pub fn swatch_named(
    ui: &mut egui::Ui,
    label: &str,
    name: &str,
    color: &mut Option<Color>,
    optional: bool,
    provenance: Provenance,
) -> SwatchResponse {
    swatch_row(
        ui,
        label,
        name,
        Column::Inside,
        color,
        optional,
        provenance,
    )
}

/// [`swatch_field`] for a color whose opacity has a field of its own beside it: the box shows
/// the hex alone, not the opacity again.
pub fn swatch_beside_opacity(
    ui: &mut egui::Ui,
    label: &str,
    color: &mut Option<Color>,
    provenance: Provenance,
) -> SwatchResponse {
    swatch_row(
        ui,
        label,
        label,
        Column::NoneBesideOpacity,
        color,
        false,
        provenance,
    )
}

/// What the swatch row puts before the chip.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Column {
    /// The label in the label column.
    Label,
    /// An empty label column, to line up under another row.
    Blank,
    /// Nothing: the chip starts at the left edge.
    None,
    /// As `None`, and the box leaves out the opacity, which a field beside it shows.
    NoneBesideOpacity,
    /// No label column: the shown name is painted inside the box, before the chip.
    Inside,
}

/// [`swatch`] under the row that chose it (Color: Tint): the label column stays empty and
/// `label` is only the accessible name.
pub fn swatch_unlabelled(
    ui: &mut egui::Ui,
    label: &str,
    color: &mut Option<Color>,
    optional: bool,
) -> SwatchResponse {
    swatch_row(
        ui,
        label,
        label,
        Column::Blank,
        color,
        optional,
        Provenance::Plain,
    )
}

fn swatch_row(
    ui: &mut egui::Ui,
    label: &str,
    shown: &str,
    column: Column,
    color: &mut Option<Color>,
    optional: bool,
    provenance: Provenance,
) -> SwatchResponse {
    let id = ui.make_persistent_id(("swatch", label));
    let mut edit = Edit::default();
    let enabled = ui.is_enabled();
    let response = ui
        .horizontal(|ui| {
            if !matches!(
                column,
                Column::None | Column::NoneBesideOpacity | Column::Inside
            ) {
                let (label_rect, _) = ui.allocate_exact_size(
                    Vec2::new(LABEL_COLUMN, metrics::FIELD[0]),
                    Sense::hover(),
                );
                if column == Column::Label {
                    paint_label(ui, label_rect, shown, provenance);
                }
            }
            let room = (ui.available_width() - gap_before_trailing(ui, provenance)).max(40.0);
            let (rect, response) = ui.allocate_exact_size(
                Vec2::new(room, metrics::FIELD[0]),
                if enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            response.widget_info(|| {
                let mut info = egui::WidgetInfo::labeled(egui::Role::ColorWell, enabled, label);
                info.current_text_value = Some(color.map_or("None".to_owned(), spoken));
                info
            });
            let alpha = column != Column::NoneBesideOpacity;
            let name = (column == Column::Inside).then(|| {
                let palette = theme::palette(ui.ctx());
                let tint = match (enabled, provenance) {
                    (false, _) => palette.text_tertiary,
                    (_, Provenance::Overridden) => palette.gold_text,
                    _ => palette.text_secondary,
                };
                (shown, tint)
            });
            paint_closed(ui, rect, *color, enabled, response.hovered(), alpha, name);
            if trailing(ui, label, provenance) {
                edit.reset = true;
            }
            response
        })
        .inner;

    let mut pending: Option<SwatchChange> = None;
    if enabled {
        let before_id = id.with("before");
        // Esc closes the popover (egui's popup does that itself).
        let popup = egui::Popup::from_toggle_button_response(&response)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                // What the value was when the popover opened, for the Before swatch.
                let stored: Option<Option<Color>> = ui.data(|d| d.get_temp(before_id));
                let before = stored.unwrap_or_else(|| {
                    ui.data_mut(|d| d.insert_temp(before_id, *color));
                    *color
                });
                pending = picker(ui, id, *color, before, optional);
            });
        if popup.is_none() {
            ui.data_mut(|d| d.remove::<Option<Color>>(before_id));
        }
    }

    let editing_id = id.with("editing");
    let editing = ui.data(|d| d.get_temp::<bool>(editing_id).unwrap_or(false));
    if let Some(next) = pending {
        edit.began = !editing;
        edit.changed = true;
        ui.data_mut(|d| d.insert_temp(editing_id, true));
        *color = match next {
            SwatchChange::Color(c) => Some(c),
            SwatchChange::None => None,
        };
    }
    // A picker edit ends when the pointer is released.
    if (editing || pending.is_some()) && !ui.input(|i| i.pointer.any_down()) {
        edit.finished = true;
        ui.data_mut(|d| d.insert_temp(editing_id, false));
    }
    SwatchResponse {
        edit,
        change: pending,
    }
}

/// What the closed field's accessible value says: the hex, then the opacity when translucent.
fn spoken(color: Color) -> String {
    let hex = hex_text(color);
    if color.a < 255 {
        format!("{hex} {}", percent_text(color.a))
    } else {
        hex
    }
}

/// The closed field: the height, border and corners of the other fields, with the swatch and hex
/// inside and a translucent color's opacity muted at the right edge.
/// The closed field: `name` (painted in its color) when it has one, the chip, the hex and,
/// with `alpha`, the opacity of a translucent color.
fn paint_closed(
    ui: &egui::Ui,
    rect: egui::Rect,
    color: Option<Color>,
    enabled: bool,
    hot: bool,
    alpha: bool,
    name: Option<(&str, Color32)>,
) {
    let palette = theme::palette(ui.ctx());
    let outline = if hot && enabled {
        palette.border_strong
    } else {
        palette.border_subtle
    };
    ui.painter().rect(
        rect,
        theme::RADIUS_FIELD,
        palette.bg_field,
        Stroke::new(1.0, outline),
        StrokeKind::Inside,
    );
    let mut left = rect.left() + 4.0;
    if let Some((name, tint)) = name {
        let word = ui.painter().text(
            egui::pos2(rect.left() + 6.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            name,
            egui::FontId::proportional(theme::BODY),
            tint,
        );
        left = word.right() + 6.0;
    }
    let side = rect.height() - 8.0;
    let chip = egui::Rect::from_min_size(
        egui::pos2(left, rect.center().y - side / 2.0),
        Vec2::splat(side),
    );
    paint_chip(ui, chip, color, palette);
    let mut right = rect.right() - 6.0;
    if let Some(c) = color.filter(|c| alpha && c.a < 255) {
        let percent = ui.painter().text(
            egui::pos2(right, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            percent_text(c.a),
            egui::FontId::proportional(theme::CAPTION),
            palette.text_tertiary,
        );
        right = percent.left() - 6.0;
    }
    let (shown, tint) = match color {
        Some(c) if enabled => (hex_text(c), palette.text_primary),
        Some(c) => (hex_text(c), palette.text_tertiary),
        None => ("None".to_owned(), palette.text_tertiary),
    };
    let mut job = egui::text::LayoutJob::simple_singleline(
        shown,
        egui::FontId::new(theme::MONO, theme::mono_family()),
        tint,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width((right - chip.right() - 6.0).max(0.0));
    let galley = ui.painter().layout_job(job);
    let at = egui::pos2(chip.right() + 6.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, tint);
}
