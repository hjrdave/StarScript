//! Icon groups, mode buttons, switches, the chain button, icon toggles and chips.

use super::*;

/// A group of icon buttons on one track, the height of a field (Align, Format): a `bg_field`
/// track with a subtle border and 28 pt buttons with 16 pt icons. A selected button has the
/// toggle button's on look (gold ring, tinted fill, gold icon) and a hovered one its hover look. `options` are the icon, the name (tooltip and
/// accessible label) and whether it is selected; each reads as `role` (a radio button for one
/// choice, a checkbox for independent toggles). Returns the index clicked, if any.
pub fn icon_group(
    ui: &mut egui::Ui,
    options: &[(Icon, &str, bool)],
    role: egui::Role,
) -> Option<usize> {
    const BUTTON: f32 = 28.0;
    const PAD: f32 = 2.0;
    let palette = theme::palette(ui.ctx());
    let height = metrics::FIELD[0];
    let size = Vec2::new(BUTTON * options.len() as f32 + 2.0 * PAD, height);
    let (track, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect(
        track,
        theme::RADIUS_BUTTON,
        palette.bg_field,
        Stroke::new(1.0, palette.border_subtle),
        StrokeKind::Inside,
    );
    let mut clicked = None;
    for (index, &(icon, name, on)) in options.iter().enumerate() {
        let rect = egui::Rect::from_min_size(
            egui::pos2(
                track.left() + PAD + BUTTON * index as f32,
                track.top() + PAD,
            ),
            Vec2::new(BUTTON, height - 2.0 * PAD),
        );
        let response = ui.interact(
            rect,
            ui.scope_id().with(("icon group", name)),
            Sense::click(),
        );
        response.widget_info(|| egui::WidgetInfo::selected(role, ui.is_enabled(), on, name));
        let hovered = response.hovered();
        let (fill, ring, tint) = toggle_colors(palette, on, hovered, palette.gold);
        // An off button is the track itself; only on and hover draw a button.
        if on || hovered {
            ui.painter().rect(
                rect,
                theme::RADIUS_FIELD,
                fill,
                Stroke::new(1.0, ring),
                StrokeKind::Inside,
            );
        }
        icons::paint(ui, rect, icon, icons::GRID, tint);
        if response.on_hover_text(name).clicked() {
            clicked = Some(index);
        }
    }
    clicked
}

/// A mode control of icon-only buttons side by side, evenly spaced (Paint, Paint Lasso, Erase).
/// `options` are the icon, the name (tooltip and accessible label) and whether the option is the
/// erasing one, which is drawn in the danger color when selected. The selected button has the gold fill and
/// ring of the tool dock's active button. Returns the index clicked, if any.
pub fn mode_buttons(
    ui: &mut egui::Ui,
    options: &[(Icon, &str, bool)],
    selected: usize,
) -> Option<usize> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (index, &(icon, name, danger)) in options.iter().enumerate() {
            let on = selected == index;
            let kind = egui::Role::RadioButton;
            if mode_button(ui, icon, name, on, danger, kind) && !on {
                clicked = Some(index);
            }
        }
    });
    clicked
}

/// [`mode_buttons`] for settings that are on or off independently (Italic, All caps): each of
/// `options` (icon, name, whether it is on) is its own checkbox, drawn like a mode button, and
/// a click on any one is reported. Returns the index clicked, if any.
pub fn mode_toggles(ui: &mut egui::Ui, options: &[(Icon, &str, bool)]) -> Option<usize> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (index, &(icon, name, on)) in options.iter().enumerate() {
            let kind = egui::Role::CheckBox;
            if mode_button(ui, icon, name, on, false, kind) {
                clicked = Some(index);
            }
        }
    });
    clicked
}

/// The fill, ring and icon color of a toggle button (`design-system.md`, Toggle buttons): on is
/// `accent` with its 18% tint on the fill, hover is `hover_fill` with a strong ring, and off is
/// a `bg_raised` square whose subtle ring barely shows. Every on/off button paints with these.
pub(crate) fn toggle_colors(
    palette: &theme::Palette,
    on: bool,
    hovered: bool,
    accent: Color32,
) -> (Color32, Color32, Color32) {
    if on {
        (accent.gamma_multiply(0.18), accent, accent)
    } else if hovered {
        (
            palette.hover_fill,
            palette.border_strong,
            palette.text_primary,
        )
    } else {
        (
            palette.bg_raised,
            palette.border_subtle,
            palette.text_secondary,
        )
    }
}

/// One 40 x 32 mode button, gold (or `danger`) while `on`. Returns whether it was clicked.
fn mode_button(
    ui: &mut egui::Ui,
    icon: Icon,
    name: &str,
    on: bool,
    danger: bool,
    kind: egui::Role,
) -> bool {
    let palette = theme::palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(Vec2::new(40.0, 32.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(kind, ui.is_enabled(), on, name));
    let accent = if danger { palette.danger } else { palette.gold };
    let (fill, ring, glyph) = toggle_colors(palette, on, response.hovered(), accent);
    ui.painter().rect(
        rect,
        theme::RADIUS_FIELD,
        fill,
        Stroke::new(1.0, ring),
        StrokeKind::Inside,
    );
    icons::paint(ui, rect, icon, 18.0, glyph);
    response.on_hover_text(name).clicked()
}

/// A row that turns a setting on or off (a Label's Halo): its name at the left in `BODY`,
/// `text_secondary`, and a 28 × 16 pt switch at the right end, its knob at the right while on.
/// It paints with [`toggle_colors`], gold while on, and reads as a switch named `name`. A click
/// anywhere on the row flips it. Returns whether it was clicked.
pub fn switch_row(ui: &mut egui::Ui, name: &str, on: bool) -> bool {
    const TRACK: Vec2 = Vec2::new(28.0, 16.0);
    const KNOB: f32 = 10.0;
    let palette = theme::palette(ui.ctx());
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, ui.is_enabled(), on, name));
    ui.painter().text(
        rect.left_center(),
        egui::Align2::LEFT_CENTER,
        name,
        egui::FontId::proportional(theme::BODY),
        palette.text_secondary,
    );
    let track = egui::Rect::from_min_size(
        egui::pos2(rect.right() - TRACK.x, rect.center().y - TRACK.y / 2.0),
        TRACK,
    );
    let (fill, ring, knob) = toggle_colors(palette, on, response.hovered(), palette.gold);
    let radius = TRACK.y / 2.0;
    ui.painter().rect(
        track,
        radius,
        fill,
        Stroke::new(1.0, ring),
        StrokeKind::Inside,
    );
    let inset = (TRACK.y - KNOB) / 2.0;
    let x = if on {
        track.right() - inset - KNOB / 2.0
    } else {
        track.left() + inset + KNOB / 2.0
    };
    ui.painter()
        .circle_filled(egui::pos2(x, track.center().y), KNOB / 2.0, knob);
    response.clicked()
}

/// The chain between two linked fields: a broken chain when off and a gold linked chain when on.
/// Flips `linked` and returns whether it was clicked.
pub fn chain_button(ui: &mut egui::Ui, linked: &mut bool) -> bool {
    let palette = theme::palette(ui.ctx());
    let label = if *linked {
        "Unlink width and height"
    } else {
        "Keep aspect ratio"
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *linked, label)
    });
    let (icon, tint) = if *linked {
        (Icon::Link, palette.gold)
    } else if response.hovered() {
        (Icon::Unlink, palette.text_primary)
    } else {
        (Icon::Unlink, palette.text_tertiary)
    };
    icons::paint(ui, rect, icon, icons::GRID, tint);
    let clicked = response.on_hover_text(label).clicked();
    if clicked {
        *linked = !*linked;
    }
    clicked
}

/// The side of an icon toggle or icon action: 26 × 24.
pub(crate) const ICON_BUTTON: Vec2 = Vec2::new(26.0, 24.0);

/// An icon button that stays pressed while `on` (Flip horizontal), in the toggle button's
/// colors ([`toggle_colors`]). Its accessible
/// name is `label` and it reads as checked or not. Returns whether it was clicked.
pub fn icon_toggle(ui: &mut egui::Ui, icon: Icon, label: &str, on: bool) -> bool {
    outlined_icon(ui, icon, label, Some(on), label, false).clicked()
}

/// [`icon_toggle`] `width` wide, for a row of buttons that share its width.
pub fn icon_toggle_wide(ui: &mut egui::Ui, icon: Icon, label: &str, on: bool, width: f32) -> bool {
    let size = Vec2::new(width.max(ICON_BUTTON.x), ICON_BUTTON.y);
    outlined_icon_sized(ui, icon, label, Some(on), label, false, size).clicked()
}

/// [`icon_toggle`] for a state that can hold across only some of a selection. `Mixed` looks
/// like on with a dashed outline; its accessible name and tooltip end in "(Mixed)".
pub fn icon_tristate(ui: &mut egui::Ui, icon: Icon, label: &str, state: ToggleState) -> bool {
    icon_tristate_wide(ui, icon, label, state, ICON_BUTTON.x)
}

/// [`icon_tristate`] `width` wide, for a row of buttons that share its width.
pub fn icon_tristate_wide(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    state: ToggleState,
    width: f32,
) -> bool {
    let mixed = state == ToggleState::Mixed;
    let name = if mixed {
        format!("{label} (Mixed)")
    } else {
        label.to_owned()
    };
    let on = state != ToggleState::Off;
    let size = Vec2::new(width.max(ICON_BUTTON.x), ICON_BUTTON.y);
    outlined_icon_sized(ui, icon, &name, Some(on), &name, mixed, size).clicked()
}

/// How much of a selection has a state on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleState {
    /// None of it.
    Off,
    /// All of it.
    On,
    /// Some of it.
    Mixed,
}

impl ToggleState {
    /// The state of a selection from how many of its `total` items have it on.
    pub fn of(on: usize, total: usize) -> Self {
        if on == 0 {
            Self::Off
        } else if on == total {
            Self::On
        } else {
            Self::Mixed
        }
    }
}

/// An outlined icon button for a one-off action next to icon toggles (Flip vertical).
pub fn icon_action(ui: &mut egui::Ui, icon: Icon, label: &str) -> bool {
    outlined_icon(ui, icon, label, None, label, false).clicked()
}

/// [`icon_action`] that can be disabled and says what it does on hover. Returns whether it
/// was clicked.
pub fn icon_action_enabled(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    enabled: bool,
    hint: &str,
) -> bool {
    ui.add_enabled_ui(enabled, |ui| {
        outlined_icon(ui, icon, label, None, hint, false)
    })
    .inner
    .clicked()
}

fn outlined_icon(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    on: Option<bool>,
    hint: &str,
    mixed: bool,
) -> egui::Response {
    outlined_icon_sized(ui, icon, label, on, hint, mixed, ICON_BUTTON)
}

/// [`outlined_icon`] at `size`.
fn outlined_icon_sized(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    on: Option<bool>,
    hint: &str,
    mixed: bool,
    size: Vec2,
) -> egui::Response {
    let palette = theme::palette(ui.ctx());
    let enabled = ui.is_enabled();
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| match on {
        Some(on) => egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, on, label),
        None => egui::WidgetInfo::labeled(egui::Role::Button, enabled, label),
    });
    let pressed = on == Some(true);
    let (fill, stroke, glyph) = if !enabled {
        (
            palette.bg_field,
            palette.border_subtle,
            palette.text_tertiary,
        )
    } else {
        toggle_colors(palette, pressed, response.hovered(), palette.gold)
    };
    ui.painter().rect(
        rect,
        theme::RADIUS_FIELD,
        fill,
        Stroke::new(1.0, stroke),
        StrokeKind::Inside,
    );
    if mixed && enabled {
        let outline = rect.shrink(0.5);
        let corners = [
            outline.left_top(),
            outline.right_top(),
            outline.right_bottom(),
            outline.left_bottom(),
            outline.left_top(),
        ];
        // The solid outline is covered in the fill color, so the dashes show as gaps.
        ui.painter()
            .add(egui::Shape::line(corners.to_vec(), Stroke::new(1.5, fill)));
        ui.painter().extend(egui::Shape::dashed_line(
            &corners,
            Stroke::new(1.0, stroke),
            3.0,
            2.0,
        ));
    }
    icons::paint(ui, rect, icon, 14.0, glyph);
    response.on_hover_text(hint)
}

/// A rounded chip that is on or off ("Randomise: Flip · Variant"). It keeps its pill shape, for
/// a text label, with the toggle button's colors ([`toggle_colors`]). Flips `on` and returns
/// whether it was clicked.
pub fn chip_toggle(ui: &mut egui::Ui, label: &str, on: &mut bool) -> bool {
    let palette = theme::palette(ui.ctx());
    let enabled = ui.is_enabled();
    let font = egui::FontId::proportional(theme::BODY);
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE)
        .size()
        .x;
    let height = metrics::FIELD[0];
    let (rect, response) = ui.allocate_exact_size(Vec2::new(text_w + 20.0, height), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, *on, label));
    let (fill, stroke, text) = if !enabled {
        (
            Color32::TRANSPARENT,
            palette.border_subtle,
            palette.text_tertiary,
        )
    } else {
        toggle_colors(palette, *on, response.hovered(), palette.gold)
    };
    ui.painter().rect(
        rect,
        height / 2.0,
        fill,
        Stroke::new(1.0, stroke),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        font,
        text,
    );
    let clicked = enabled && response.clicked();
    if clicked {
        *on = !*on;
    }
    clicked
}
