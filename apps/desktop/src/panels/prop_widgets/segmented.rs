//! Tab bars and segmented controls.

use super::*;

/// A bar of tabs under a panel header. The selected tab is a filled pill; the others are plain, dimmer text. Returns whether
/// the selection changed. Each tab is a button named for its label.
pub fn tab_bar(ui: &mut egui::Ui, tabs: &[&str], selected: &mut usize) -> bool {
    let palette = theme::palette(ui.ctx());
    let mut changed = false;
    let width = ui.available_width();
    let (bar, _) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::hover());
    let each = width / tabs.len().max(1) as f32;
    for (index, &name) in tabs.iter().enumerate() {
        let rect = egui::Rect::from_min_size(
            egui::pos2(bar.left() + each * index as f32, bar.top()),
            Vec2::new(each, bar.height()),
        );
        let on = *selected == index;
        let response = ui.interact(rect, ui.scope_id().with(("tab", name)), Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), on, name)
        });
        let color = if on {
            palette.text_primary
        } else if response.hovered() {
            palette.text_secondary
        } else {
            palette.text_tertiary
        };
        let pill = rect.shrink2(Vec2::new(theme::SPACING[1], theme::SPACING[0] + 1.0));
        if on {
            ui.painter()
                .rect_filled(pill, theme::RADIUS_BUTTON, palette.hover_fill);
        } else if response.hovered() {
            ui.painter().rect_filled(
                pill,
                theme::RADIUS_BUTTON,
                palette.hover_fill.gamma_multiply(0.5),
            );
        }
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            name,
            egui::FontId::proportional(theme::HEADING),
            color,
        );
        if response.clicked() && !on {
            *selected = index;
            changed = true;
        }
    }
    theme::panel_rule(ui, bar.bottom());
    changed
}

/// The space above and below a [`segmented_tabs`] track that has a rule under it. Tabs without
/// one sit in a [`panel_section`], which pads them.
const SEGMENTED_PAD_Y: f32 = theme::SPACING[4];
/// The height of a [`segmented_tabs`] track, its border included.
const SEGMENTED_TRACK: f32 = 36.0;
/// The gap between a [`segmented_tabs`] track's edge and its thumb.
const SEGMENTED_INSET: f32 = 3.0;
/// How long the thumb takes to slide to a clicked tab, in seconds.
const SEGMENTED_SLIDE: f32 = 0.2;

/// A sliding segmented control at the top of a panel, with an icon on each tab: a track the
/// content's width (the panel less its 12 pt insets), and a raised thumb behind the selected tab that slides to
/// a clicked one. With `rule_below`, a panel rule runs under the row; tabs that share a section
/// with their contents have none (docs/design/design-system.md, Sections). Each tab is a button named for its
/// label that reports whether it is selected. Returns whether the selection changed.
pub fn segmented_tabs(
    ui: &mut egui::Ui,
    tabs: &[(Icon, &str)],
    selected: &mut usize,
    rule_below: bool,
) -> bool {
    let palette = theme::palette(ui.ctx());
    let mut changed = false;
    let width = ui.available_width();
    let pad = if rule_below { SEGMENTED_PAD_Y } else { 0.0 };
    let height = SEGMENTED_TRACK + 2.0 * pad;
    let (row, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    // The track spans the content width, between the panel's insets.
    let track = row.shrink2(Vec2::new(0.0, pad));
    ui.painter().rect(
        track,
        theme::RADIUS_POPOVER,
        palette.bg_field,
        Stroke::new(1.0, palette.border_subtle),
        StrokeKind::Inside,
    );
    let inner = track.shrink(SEGMENTED_INSET);
    let count = tabs.len().max(1);
    let each = inner.width() / count as f32;
    let half = |index: f32| {
        egui::Rect::from_min_size(
            egui::pos2(inner.left() + each * index, inner.top()),
            Vec2::new(each, inner.height()),
        )
    };

    let mut target = (*selected).min(count - 1);
    let mut responses = Vec::with_capacity(tabs.len());
    for (index, &(_, name)) in tabs.iter().enumerate() {
        let rect = half(index as f32);
        let response = ui.interact(rect, ui.scope_id().with(("segment", name)), Sense::click());
        if response.clicked() && index != target {
            *selected = index;
            target = index;
            changed = true;
        }
        responses.push(response);
    }

    let thumb = half(slide_position(ui, target));
    ui.painter().rect(
        thumb,
        theme::RADIUS_BUTTON,
        palette.bg_raised,
        Stroke::new(1.0, palette.border_strong),
        StrokeKind::Inside,
    );

    for (index, (&(icon, name), response)) in tabs.iter().zip(&responses).enumerate() {
        let on = index == target;
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), on, name)
        });
        let (text, tint) = if on {
            (palette.text_primary, palette.gold)
        } else if response.hovered() {
            (palette.text_primary, palette.text_primary)
        } else {
            (palette.text_secondary, palette.text_secondary)
        };
        let galley = ui.painter().layout_no_wrap(
            name.to_owned(),
            egui::FontId::proportional(theme::HEADING),
            text,
        );
        let icon_size = 14.0;
        let gap = theme::SPACING[2];
        let content = icon_size + gap + galley.size().x;
        let rect = response.rect;
        let left = rect.center().x - content / 2.0;
        let glyph = egui::Rect::from_center_size(
            egui::pos2(left + icon_size / 2.0, rect.center().y),
            Vec2::splat(icon_size),
        );
        icons::paint(ui, glyph, icon, icon_size, tint);
        let label = egui::pos2(
            left + icon_size + gap,
            rect.center().y - galley.size().y / 2.0,
        );
        ui.painter().galley(label, galley, text);
    }
    if rule_below {
        theme::panel_rule(ui, row.bottom());
    }
    changed
}

/// Where a [`segmented_tabs`] thumb is drawn, in tabs from the left: it slides to `target` over
/// [`SEGMENTED_SLIDE`] seconds and eases out.
fn slide_position(ui: &egui::Ui, target: usize) -> f32 {
    let id = ui.scope_id().with("segment slide");
    // The tab the slide started from, and the one it is going to.
    let from_id = id.with("from");
    let stored = ui.ctx().data(|d| d.get_temp::<(f32, usize)>(from_id));
    let linear = ui
        .ctx()
        .animate_value_with_time(id, target as f32, SEGMENTED_SLIDE);
    let from = match stored {
        Some((from, to)) if to == target => from,
        // First shown, or a new target: start from where the thumb is now.
        _ => {
            ui.ctx()
                .data_mut(|d| d.insert_temp(from_id, (linear, target)));
            linear
        }
    };
    let span = target as f32 - from;
    if span.abs() < f32::EPSILON {
        return target as f32;
    }
    let progress = ((linear - from) / span).clamp(0.0, 1.0);
    from + span * egui::emath::easing::cubic_out(progress)
}

/// A row of mutually exclusive options (Paint / Erase, Land / Water / Any). Returns whether
/// the selection changed.
pub fn segmented(ui: &mut egui::Ui, options: &[&str], selected: &mut usize) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let width = (ui.available_width() / options.len() as f32).max(48.0);
        for (i, option) in options.iter().enumerate() {
            changed |= segment(ui, width, option, i, selected);
        }
    });
    changed
}

/// [`segmented`] with the options one under another, each the full width: for choices too
/// long to sit side by side (the Grid's Draws, issue 1184).
pub fn segmented_stack(ui: &mut egui::Ui, options: &[&str], selected: &mut usize) -> bool {
    let mut changed = false;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = theme::SPACING[0];
        let width = ui.available_width();
        for (i, option) in options.iter().enumerate() {
            changed |= segment(ui, width, option, i, selected);
        }
    });
    changed
}

/// One option of a segmented control, `width` wide: the `index`th. Returns whether a click
/// chose it.
fn segment(
    ui: &mut egui::Ui,
    width: f32,
    option: &str,
    index: usize,
    selected: &mut usize,
) -> bool {
    let palette = theme::palette(ui.ctx());
    let enabled = ui.is_enabled();
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(width, metrics::FIELD[0]),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let is_selected = *selected == index;
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::RadioButton, enabled, is_selected, option)
    });
    let (fill, text) = if !enabled {
        (palette.bg_field, palette.text_tertiary)
    } else if is_selected {
        (palette.bg_raised, palette.text_primary)
    } else if response.hovered() {
        (palette.hover_fill, palette.text_primary)
    } else {
        (palette.bg_field, palette.text_secondary)
    };
    let outline = if is_selected && enabled {
        palette.gold
    } else {
        palette.border_subtle
    };
    ui.painter().rect(
        rect,
        theme::RADIUS_FIELD,
        fill,
        Stroke::new(1.0, outline),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        option,
        egui::FontId::proportional(theme::BODY),
        text,
    );
    if response.clicked() && !is_selected {
        *selected = index;
        return true;
    }
    false
}
