//! Collapsible and always-open sections and their remembered open state.

use super::*;

/// What a section header offers.
pub struct SectionHeader<'a> {
    /// Names the section kind. It keeps the section's widgets apart from another's.
    pub kind: &'a str,
    pub title: &'a str,
    /// For example "1 override".
    pub badge: Option<&'a str>,
    /// An action at the right edge, as an icon button with its accessible name.
    pub action: Option<(Icon, &'a str)>,
}

/// A section: a divider line (none above the first), the heading with an optional badge and
/// trailing action, then `body`. Sections do not collapse. Returns whether the trailing action
/// was clicked.
pub fn section(
    ui: &mut egui::Ui,
    header: SectionHeader<'_>,
    body: impl FnOnce(&mut egui::Ui),
) -> bool {
    let palette = theme::palette(ui.ctx());
    let width = ui.available_width();
    let first = ui.min_rect().height() < 1.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::hover());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), header.title)
    });
    if !first {
        theme::panel_rule(ui, rect.top());
    }
    let mut clicked_action = false;
    let mut right = rect.right();
    // The action takes one id when it is there; the fields below must keep theirs when it
    // comes or goes in the middle of a drag.
    if header.action.is_none() {
        ui.skip_ahead_auto_ids(1);
    }
    if let Some((icon, label)) = header.action {
        let button = egui::Rect::from_min_size(
            egui::pos2(right - 24.0, rect.center().y - 12.0),
            Vec2::splat(24.0),
        );
        clicked_action = ui
            .put(button, |ui: &mut egui::Ui| {
                icons::icon_button(ui, icon, label)
            })
            .clicked();
        right -= 28.0;
    }
    let title = ui.painter().text(
        egui::pos2(rect.left(), rect.center().y),
        egui::Align2::LEFT_CENTER,
        header.title,
        egui::FontId::proportional(theme::HEADING),
        palette.text_primary,
    );
    if let Some(badge) = header.badge {
        let galley = ui.painter().layout_no_wrap(
            badge.to_owned(),
            egui::FontId::proportional(theme::CAPTION),
            palette.gold_text,
        );
        let size = galley.size() + Vec2::new(8.0, 2.0);
        let chip = egui::Rect::from_min_size(
            egui::pos2(title.right() + 8.0, rect.center().y - size.y / 2.0),
            size,
        );
        if chip.right() <= right {
            ui.painter()
                .rect_filled(chip, theme::RADIUS_CHIP, palette.gold_subtle);
            ui.painter()
                .galley(chip.min + Vec2::new(4.0, 1.0), galley, palette.gold_text);
        }
    }
    body(ui);
    clicked_action
}

/// A section that is always open: its title, whatever `trailing` puts at the right edge, and a
/// divider line, then `body`. The panels of a tabbed page use these in place of [`section`].
pub fn divider_section(
    ui: &mut egui::Ui,
    title: &str,
    trailing: impl FnOnce(&mut egui::Ui),
    body: impl FnOnce(&mut egui::Ui),
) {
    let palette = theme::palette(ui.ctx());
    ui.add_space(theme::SPACING[2]);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(title)
                .size(theme::HEADING)
                .strong()
                .color(palette.text_primary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), trailing);
    });
    let rect = ui.available_rect_before_wrap();
    theme::panel_rule(ui, rect.top());
    ui.add_space(theme::SPACING[2]);
    body(ui);
}

/// A group inside a section, headed by `title` as a plain label with no rule: the label is the
/// divider, and the 12 pt above it separates it from the row before
/// (docs/design/design-system.md, A tab's page).
pub fn plain_section(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    let palette = theme::palette(ui.ctx());
    // The row before already left `item_spacing.y` under it.
    ui.add_space((theme::SPACING[4] - ui.spacing().item_spacing.y).max(0.0));
    ui.label(
        egui::RichText::new(title)
            .size(theme::HEADING)
            .strong()
            .color(palette.text_primary),
    );
    body(ui);
}

/// One section of a Panel (docs/design/design-system.md, Panels): 12 pt above its first row and
/// below its last, its rows 8 pt apart, then, with `rule_below`, a full-width rule. The `ui` it
/// is added to should space its items 0 pt apart, so the section's own padding is all there is.
pub fn panel_section<R>(
    ui: &mut egui::Ui,
    rule_below: bool,
    body: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.add_space(theme::SPACING[4]);
    let inner = ui
        .scope(|ui| {
            ui.spacing_mut().item_spacing.y = theme::SPACING[3];
            body(ui)
        })
        .inner;
    ui.add_space(theme::SPACING[4]);
    if rule_below {
        theme::panel_rule(ui, ui.cursor().top());
    }
    inner
}

/// Whether the section remembered under `id` shows its fields: closed until the user opens
/// it, then as they left it for the rest of the session (egui temp data).
pub fn disclosure_open(ui: &egui::Ui, id: egui::Id) -> bool {
    ui.ctx().data(|d| d.get_temp::<bool>(id)) == Some(true)
}

/// Opens the section remembered under `id` if it is closed, or closes it.
pub fn toggle_disclosure(ui: &egui::Ui, id: egui::Id) {
    let open = disclosure_open(ui, id);
    ui.ctx().data_mut(|d| d.insert_temp(id, !open));
}
