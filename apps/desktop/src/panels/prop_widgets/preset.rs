//! The preset rows' shared widgets (docs/design/presets.md): the Customize row, the reset
//! icon, section headings and the preset pencil.

use super::*;

/// What the user did with a [`customize_row`].
#[derive(Clone, Copy, Default, Debug)]
pub struct Customize {
    /// Whether the section's fields show now.
    pub open: bool,
    /// Whether the reset icon at the right end was clicked: put every value back to the preset.
    pub reset: bool,
}

/// The row under a section's preset thumbnails that shows or hides the preset's fields: a
/// chevron, a sliders icon and "Customize <name>", with the reset icon at its right end while
/// `modified`, the values no longer matching the preset (docs/design/presets.md). Clicking the
/// row opens or closes the section remembered under `id`.
pub fn customize_row(ui: &mut egui::Ui, id: egui::Id, name: &str, modified: bool) -> Customize {
    let palette = theme::palette(ui.ctx());
    let label = format!("Customize {name}");
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::click());
    let open = disclosure_open(ui, id);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), open, &label)
    });
    // Added after the row, so it is on top and takes its own clicks.
    let reset = modified && {
        let icon = egui::Rect::from_center_size(
            egui::pos2(rect.right() - RESET_ICON / 2.0, rect.center().y),
            Vec2::splat(RESET_ICON),
        );
        reset_icon_at(ui, icon, name, &format!("Reset all of {name}"))
    };
    if response.hovered() {
        ui.painter().rect_filled(
            rect,
            theme::RADIUS_BUTTON,
            palette.hover_fill.gamma_multiply(0.5),
        );
    }
    let tint = if response.hovered() {
        palette.text_primary
    } else {
        palette.text_secondary
    };
    let icon_at = |left: f32| {
        egui::Rect::from_min_size(
            egui::pos2(left, rect.center().y - icons::GRID / 2.0),
            Vec2::splat(icons::GRID),
        )
    };
    let chevron = if open {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    // The chevron lines up with the thumbnails and heading above it, at the inset.
    let left = rect.left();
    icons::paint(ui, icon_at(left), chevron, icons::GRID, tint);
    let sliders = left + icons::GRID + theme::SPACING[1];
    icons::paint(ui, icon_at(sliders), Icon::Sliders, icons::GRID, tint);
    ui.painter().text(
        egui::pos2(sliders + icons::GRID + theme::SPACING[2], rect.center().y),
        egui::Align2::LEFT_CENTER,
        &label,
        egui::FontId::proportional(theme::BODY),
        tint,
    );
    if response.clicked() {
        toggle_disclosure(ui, id);
    }
    Customize {
        open: disclosure_open(ui, id),
        reset,
    }
}

/// The side of a reset icon's hit area, in points.
const RESET_ICON: f32 = 20.0;

/// The reset icon that puts what is beside it back to its preset (docs/design/presets.md): a
/// 20 pt button with [`Icon::Reset`], named "Reset <name>" for assistive tools, with `tooltip`
/// as its hover text. Laid out at the cursor. Returns whether it was clicked.
pub fn reset_icon(ui: &mut egui::Ui, name: &str, tooltip: &str) -> bool {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(RESET_ICON), Sense::hover());
    reset_icon_at(ui, rect, name, tooltip)
}

/// [`reset_icon`] at `rect`.
fn reset_icon_at(ui: &mut egui::Ui, rect: egui::Rect, name: &str, tooltip: &str) -> bool {
    let palette = theme::palette(ui.ctx());
    let label = format!("Reset {name}");
    let response = ui.interact(
        rect,
        ui.scope_id().with(("reset icon", &label)),
        Sense::click(),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &label));
    let tint = if response.hovered() {
        ui.painter()
            .rect_filled(rect, theme::RADIUS_BUTTON, palette.hover_fill);
        palette.text_primary
    } else {
        palette.text_secondary
    };
    icons::paint(ui, rect, Icon::Reset, icons::GRID, tint);
    response.on_hover_text(tooltip).clicked()
}

/// A section's heading row inside Customize: `heading` at the left, then, while `differs`, the
/// reset icon at the right end that puts back only this section of the preset `preset`.
/// Returns what `heading` returned and whether the reset was clicked.
pub fn section_heading<R>(
    ui: &mut egui::Ui,
    section: &str,
    preset: &str,
    differs: bool,
    heading: impl FnOnce(&mut egui::Ui) -> R,
) -> (R, bool) {
    ui.horizontal(|ui| {
        let inner = heading(ui);
        let reset = differs
            && ui
                .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    reset_icon(ui, section, &format!("Reset {section} to {preset}"))
                })
                .inner;
        (inner, reset)
    })
    .inner
}

/// The pencil that marks a preset thumbnail whose values were changed since it was picked
/// (docs/design/presets.md): the gold line icon alone, 14 pt in a 16 pt box inset 3 pt from
/// the top-right corner of the thumbnail's `image`. A marker, not a button: it only reports
/// hover, and is named "Customized" for assistive tools.
pub fn preset_pencil(ui: &egui::Ui, image: egui::Rect) {
    const BOX: f32 = 16.0;
    const INSET: f32 = 3.0;
    const SIZE: f32 = 14.0;
    let palette = theme::palette(ui.ctx());
    let at = egui::Rect::from_min_size(
        egui::pos2(image.right() - INSET - BOX, image.top() + INSET),
        Vec2::splat(BOX),
    );
    let icon = egui::Rect::from_center_size(at.center(), Vec2::splat(SIZE));
    icons::paint(ui, icon, Icon::Pencil, SIZE, palette.gold);
    let id = ui.scope_id().with((
        "preset pencil",
        image.min.x.to_bits(),
        image.min.y.to_bits(),
    ));
    let response = ui.interact(at, id, Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, "Customized"));
}
