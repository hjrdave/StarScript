//! Inherited and overridden values: the provenance dot, the label column and the trailing
//! glyph or reset arrow.

use super::*;

/// Where a property's value comes from. Never shown by color alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Provenance {
    /// Set here, with nothing to inherit.
    #[default]
    Plain,
    /// Taken from a default: italic-style value with a link glyph.
    Inherited,
    /// Set here over a default: gold dot, gold label and a reset arrow.
    Overridden,
}

const DOT_WIDTH: f32 = 10.0;
/// The label column: a fixed width, so labels and the fields after them line up across rows,
/// sections and panels. A label that does not fit is cut short with an ellipsis, and shows in
/// full as a tooltip.
pub(super) const LABEL_COLUMN: f32 = 80.0;

/// The label of a field, with the gold dot when overridden. A label wider than `rect` is cut
/// short with an ellipsis, and the whole of it shows when the pointer rests on it.
pub(super) fn paint_label(ui: &egui::Ui, rect: egui::Rect, label: &str, provenance: Provenance) {
    let palette = theme::palette(ui.ctx());
    let color = match (ui.is_enabled(), provenance) {
        (false, _) => palette.text_tertiary,
        (_, Provenance::Overridden) => palette.gold_text,
        _ => palette.text_secondary,
    };
    let mut left = rect.left();
    if provenance == Provenance::Overridden {
        ui.painter()
            .circle_filled(egui::pos2(left + 3.0, rect.center().y), 3.0, palette.gold);
        left += DOT_WIDTH;
    }
    let mut job = egui::text::LayoutJob::simple_singleline(
        label.to_owned(),
        egui::FontId::proportional(theme::BODY),
        color,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width((rect.right() - left).max(0.0));
    let galley = ui.painter().layout_job(job);
    let top_left = egui::pos2(left, rect.center().y - galley.size().y / 2.0);
    let elided = galley.elided;
    ui.painter().galley(top_left, galley, color);
    if elided {
        let id = ui.scope_id().with((
            "label tip",
            label,
            rect.min.x.to_bits(),
            rect.min.y.to_bits(),
        ));
        ui.interact(rect, id, Sense::hover()).on_hover_text(label);
    }
}

/// The width the trailing glyph or reset arrow of a provenance takes.
fn trailing_width(provenance: Provenance) -> f32 {
    match provenance {
        Provenance::Plain => 0.0,
        Provenance::Inherited => 20.0,
        Provenance::Overridden => 28.0,
    }
}

/// What the trailing glyph or reset arrow takes from the row, with the gap before it.
pub(super) fn gap_before_trailing(ui: &egui::Ui, provenance: Provenance) -> f32 {
    match trailing_width(provenance) {
        0.0 => 0.0,
        width => width + ui.spacing().item_spacing.x,
    }
}

/// The trailing part of a row: the link glyph when inherited, the reset arrow when
/// overridden (its accessible name says what it resets). Returns whether reset was clicked.
pub(super) fn trailing(ui: &mut egui::Ui, label: &str, provenance: Provenance) -> bool {
    match provenance {
        Provenance::Plain => false,
        Provenance::Inherited => {
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
            let palette = theme::palette(ui.ctx());
            icons::paint(ui, rect, Icon::Inherited, 14.0, palette.text_tertiary);
            response.on_hover_text("Inherited from the default");
            false
        }
        Provenance::Overridden => {
            icons::icon_button(ui, Icon::Reset, &format!("Reset {label}")).clicked()
        }
    }
}

pub(super) fn paint_value(
    ui: &egui::Ui,
    rect: egui::Rect,
    text: &str,
    provenance: Provenance,
    align: egui::Align2,
) {
    let palette = theme::palette(ui.ctx());
    let color = match (ui.is_enabled(), provenance) {
        (false, _) => palette.text_tertiary,
        (_, Provenance::Inherited) => palette.text_secondary,
        _ => palette.text_primary,
    };
    let pos = if align == egui::Align2::RIGHT_CENTER {
        egui::pos2(rect.right() - 6.0, rect.center().y)
    } else {
        egui::pos2(rect.left() + 6.0, rect.center().y)
    };
    let font = egui::FontId::new(theme::MONO, theme::mono_family());
    let text_rect = ui.painter().text(pos, align, text, font, color);
    if provenance == Provenance::Inherited {
        // The bundled fonts have no italic face, so inherited values get a dotted underline
        // as well as the link glyph.
        let y = text_rect.bottom() + 1.0;
        let mut x = text_rect.left();
        while x < text_rect.right() {
            ui.painter().hline(
                x..=(x + 1.5).min(text_rect.right()),
                y,
                Stroke::new(1.0, color),
            );
            x += 3.0;
        }
    }
}
