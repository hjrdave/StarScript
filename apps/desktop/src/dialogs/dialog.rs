//! The frame every modal dialog shares: radius 12, e3 elevation, the scrim behind, the title
//! style, a button row with the primary action on the right in gold, and Esc to cancel.

use eframe::egui::{self, Align, Frame, Layout, Margin, RichText, Stroke};

use crate::theme::{self, RADIUS_DIALOG};

/// What a frame of a dialog came to.
pub(crate) struct Shown<R> {
    /// What the contents returned.
    #[allow(
        dead_code,
        reason = "no caller reads it yet; kept with the contents' return value"
    )]
    pub inner: R,
    /// Esc (or a click on the scrim) asked to cancel.
    pub canceled: bool,
}

/// Shows a modal dialog `title`, `width` points wide, with `contents` below the title.
pub(crate) fn show<R>(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    width: f32,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Shown<R> {
    let p = theme::palette(ctx);
    let frame = Frame {
        fill: p.bg_raised,
        stroke: Stroke::new(1.0, p.border_strong),
        corner_radius: egui::CornerRadius::same(RADIUS_DIALOG),
        shadow: theme::shadow_e3(),
        inner_margin: Margin::same(20),
        ..Frame::default()
    };
    let modal = egui::Modal::new(egui::Id::unique(id))
        .backdrop_color(theme::SCRIM)
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.label(
                RichText::new(title)
                    .text_style(theme::title_style())
                    .color(p.text_primary),
            );
            ui.add_space(8.0);
            contents(ui)
        });
    Shown {
        canceled: modal.should_close(),
        inner: modal.inner,
    }
}

/// Whether Enter was pressed with no text field or other widget holding the keyboard, which
/// is when it is safe to take it as "confirm".
pub(crate) fn enter_confirms(ctx: &egui::Context) -> bool {
    !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(egui::Key::Enter))
}

/// The button row: `contents` is laid out right to left, so add the primary button first and
/// the dismissing ones after it. It is one button tall, so a dialog whose contents got shorter
/// shrinks with them.
pub(crate) fn buttons<R>(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.add_space(12.0);
    let row = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), contents)
        .inner
}

/// The dialog's main action: gold, and on the right.
pub(crate) fn primary_button(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    let p = theme::palette(ui.ctx());
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(text).color(p.bg_window).strong()).fill(p.gold),
    )
}

/// The action that deletes or overwrites something, in the primary button's place: the `danger`
/// color. Its text is in the window's color, as the primary button's is: the theme's own text
/// color can't be read on it.
pub(crate) fn danger_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let p = theme::palette(ui.ctx());
    ui.add(egui::Button::new(RichText::new(text).color(p.bg_window).strong()).fill(p.danger))
}

/// The primary button with a shortcut hint beside its label ("Save ⌘S").
pub(crate) fn primary_button_with_shortcut(
    ui: &mut egui::Ui,
    text: &str,
    shortcut: &egui::KeyboardShortcut,
) -> egui::Response {
    let p = theme::palette(ui.ctx());
    let hint = ui.ctx().format_shortcut(shortcut);
    let response = ui.add(
        egui::Button::new(RichText::new(text).color(p.bg_window).strong())
            .fill(p.gold)
            .shortcut_text(RichText::new(hint).color(p.bg_window)),
    );
    // Screen readers (and tests) get the action's name, not the hint.
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), text));
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Palette;

    /// The WCAG contrast ratio of two opaque colors.
    fn contrast(a: egui::Color32, b: egui::Color32) -> f32 {
        let luminance = |color: egui::Color32| {
            let [r, g, b, _] = egui::Rgba::from(color).to_array();
            0.2126 * r + 0.7152 * g + 0.0722 * b
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// The text color `button` paints with the app's `theme`.
    fn text_color(theme: egui::Theme, button: fn(&mut egui::Ui)) -> egui::Color32 {
        fn find(shape: &egui::Shape) -> Option<egui::Color32> {
            match shape {
                egui::Shape::Text(text) => Some(text.galley.job.sections[0].format.color),
                egui::Shape::Vec(shapes) => shapes.iter().find_map(find),
                _ => None,
            }
        }
        let ctx = egui::Context::default();
        ctx.set_theme(theme);
        let mut output = ctx.run_ui(egui::RawInput::default(), button);
        output.textures_delta.clear();
        output
            .shapes
            .iter()
            .find_map(|clipped| find(&clipped.shape))
            .unwrap()
    }

    #[test]
    fn a_danger_buttons_text_can_be_read_in_both_themes() {
        for (theme, palette) in [
            (egui::Theme::Dark, &Palette::DARK),
            (egui::Theme::Light, &Palette::LIGHT),
        ] {
            let text = text_color(theme, |ui| {
                danger_button(ui, "Delete");
            });
            let ratio = contrast(text, palette.danger);
            assert!(ratio >= 4.5, "{theme:?}: {ratio}");
        }
    }
}
