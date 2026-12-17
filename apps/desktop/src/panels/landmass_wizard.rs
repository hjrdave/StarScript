//! The Landmass Wizard's panel in the sidebar (#1166): Type, Land, Feature size, Seed and Area, what
//! the new land replaces, and the button that replaces it. Opening it changes nothing on the
//! Canvas. Once a setting changes, the Canvas draws the land the settings make in place of the
//! Map's, until it replaces the Map's land or is discarded.

use eframe::egui;
use starscript_core::land::LandForm;

use crate::editor::{Editor, WIZARD_LAND, WizardSettings, WizardSummary, random_wizard_seed};
use crate::icons::{self, Icon};
use crate::prop_widgets::{self, ScrubSpec};
use crate::theme;

/// What the panel asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum WizardAction {
    /// Replace the Map's land with the previewed land.
    Apply,
    /// Drop the preview. The panel stays open.
    Discard,
}

/// The panel's settings, kept for the tab while the panel is closed.
#[derive(Default)]
pub(crate) struct LandmassWizardPanel {
    pub(crate) settings: WizardSettings,
    /// Replace Land was clicked, and a dialog asks whether to go on.
    pub(crate) confirming: bool,
}

/// The hint under the header.
const HINT: &str = "Makes new land for the whole Map from a seed. Change a setting to preview \
                    it on the Canvas.";

/// The note on how the new land looks.
const STYLE_NOTE: &str =
    "The new land uses the Map’s Landmass fill and shore, set in the Map panel.";

/// The warning on a Map that already has land.
pub(crate) fn replace_warning(replaced: usize) -> String {
    let landmasses = if replaced == 1 {
        "the 1 Landmass".to_owned()
    } else {
        format!("the {replaced} Landmasses")
    };
    let lakes = if replaced == 1 {
        "the Lakes in it"
    } else {
        "the Lakes in them"
    };
    format!(
        "Replaces {landmasses} on the Map, and {lakes}. Rivers, Stamps and Labels stay. Undo \
         brings the old land back."
    )
}

/// The warning when the Map's land can't be replaced, such as "“Landmass 001” is locked".
fn blocked_text(why: &str) -> String {
    format!("{why}, so the Map’s land can’t be replaced. Unlock it first.")
}

/// "7 Landmasses": how many the Wizard makes.
pub(crate) fn count_text(made: usize) -> String {
    if made == 1 {
        "1 Landmass".to_owned()
    } else {
        format!("{made} Landmasses")
    }
}

/// The primary button: Replace Land, or Add Land on a Map with no land.
pub(crate) fn button_text(replaced: usize) -> &'static str {
    if replaced == 0 {
        "Add Land"
    } else {
        "Replace Land"
    }
}

/// "Preview: 7 Landmasses, replacing 3": the notice at the top of the Canvas.
pub(crate) fn preview_notice(summary: WizardSummary) -> String {
    if summary.replaced == 0 {
        format!("Preview: {}", count_text(summary.made))
    } else {
        format!(
            "Preview: {}, replacing {}",
            count_text(summary.made),
            summary.replaced
        )
    }
}

impl LandmassWizardPanel {
    /// The panel, below its header. Previews the settings on the Canvas from the first change
    /// to one, or the Preview Land button, on.
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, editor: &mut Editor) -> Option<WizardAction> {
        let mut action = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                prop_widgets::panel_section(ui, false, |ui| {
                    action = self.fields(ui, editor);
                });
            });
        action
    }

    fn fields(&mut self, ui: &mut egui::Ui, editor: &mut Editor) -> Option<WizardAction> {
        let palette = theme::palette(ui.ctx());
        info_hint(ui, HINT);

        self.drop_missing_area(editor);
        let before = self.settings;
        setting_rows(ui, "Land", &mut self.settings);
        area_row(ui, editor, &mut self.settings);

        caption(ui, STYLE_NOTE, palette.text_tertiary);

        // Opening the panel leaves the Canvas alone: land is made only when it is asked for.
        if !editor.wizard_previewing() && self.settings == before {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if crate::dialog::primary_button(ui, true, "Preview Land").clicked() {
                        editor.preview_wizard(&self.settings);
                    }
                });
            });
            return None;
        }

        let summary = editor.preview_wizard(&self.settings);
        let blocked = editor.wizard_blocked().map(blocked_text);
        if let Some(blocked) = &blocked {
            warning(ui, blocked);
        } else if summary.replaced > 0 {
            warning(ui, &replace_warning(summary.replaced));
        }

        let mut action = None;
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(count_text(summary.made))
                    .size(theme::BODY)
                    .color(palette.text_secondary),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = theme::SPACING[1];
                let primary = crate::dialog::primary_button(
                    ui,
                    summary.made > 0 && blocked.is_none(),
                    button_text(summary.replaced),
                )
                .on_disabled_hover_text(
                    blocked
                        .as_deref()
                        .unwrap_or("These settings make no land. Raise Land."),
                );
                if primary.clicked() {
                    // On a Map with no land nothing is overwritten, so there is nothing to ask.
                    if summary.replaced > 0 {
                        self.confirming = true;
                    } else {
                        action = Some(WizardAction::Apply);
                    }
                }
                if ui.button("Discard").clicked() {
                    action = Some(WizardAction::Discard);
                }
            });
        });
        action
    }

    /// An Artboard that was deleted (or became the Canvas) falls back to the Canvas.
    fn drop_missing_area(&mut self, editor: &Editor) {
        let map = editor.map();
        let area = &mut self.settings.area;
        if area.is_some_and(|id| id == map.primary_board() || map.board(id).is_none()) {
            *area = None;
        }
    }
}

/// The rows that shape the land: Continent or Island, how much of it, under the name `amount`, the Feature size, and
/// the Seed with its dice. The New Map dialog's Land row shows them too.
pub(crate) fn setting_rows(ui: &mut egui::Ui, amount: &str, settings: &mut WizardSettings) {
    prop_widgets::field_row(ui, "Type", prop_widgets::Provenance::Plain, |ui| {
        let mut chosen = usize::from(settings.form == LandForm::Island);
        if prop_widgets::segmented(ui, &["Continent", "Island"], &mut chosen) {
            settings.form = [LandForm::Continent, LandForm::Island][chosen.min(1)];
        }
    });

    let mut land = settings.land * 100.0;
    prop_widgets::slider(
        ui,
        &mut land,
        &ScrubSpec::new(amount)
            .range(WIZARD_LAND.start() * 100.0, WIZARD_LAND.end() * 100.0)
            .unit("%")
            .default_value(30.0),
    );
    settings.land = land / 100.0;

    let mut scale = settings.scale * 100.0;
    prop_widgets::slider(
        ui,
        &mut scale,
        &ScrubSpec::new("Feature size")
            .range(0.0, 100.0)
            .default_value(50.0)
            .shown_as(WizardSettings::feature_name(settings.scale)),
    );
    settings.scale = scale / 100.0;

    let mut seed = f64::from(settings.seed);
    let mut reroll = false;
    // The seed field with the dice beside it, as a River's Seed row.
    ui.horizontal(|ui| {
        let room = ui.available_width() - prop_widgets::ICON_BUTTON.x - ui.spacing().item_spacing.x;
        ui.allocate_ui(egui::vec2(room, theme::metrics::FIELD[0]), |ui| {
            prop_widgets::scrub_field(
                ui,
                &mut seed,
                &ScrubSpec::new("Seed").range(0.0, f64::from(u32::MAX)),
            );
        });
        reroll = icons::icon_button(ui, Icon::ReRoll, "Re-roll").clicked();
    });
    settings.seed = if reroll {
        random_wizard_seed()
    } else {
        seed as u32
    };
}

/// Area: the Canvas or one of the Artboards.
fn area_row(ui: &mut egui::Ui, editor: &Editor, settings: &mut WizardSettings) {
    let map = editor.map();
    let primary = map.primary_board();
    let name = |id: Option<starscript_core::Id>| match id {
        None => "Canvas".to_owned(),
        Some(id) => map.board_label(id).unwrap_or_default(),
    };
    let shown = name(settings.area);
    prop_widgets::field_row(ui, "Area", prop_widgets::Provenance::Plain, |ui| {
        egui::ComboBox::from_id_salt("wizard area")
            .selected_text(shown)
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut settings.area, None, name(None));
                for board in map.boards().iter().filter(|board| board.id != primary) {
                    ui.selectable_value(&mut settings.area, Some(board.id), name(Some(board.id)));
                }
            })
            .response
            .accessible_name("Area");
    });
}

/// A hint with the info icon before it, wrapping in the panel's width.
fn info_hint(ui: &mut egui::Ui, text: &str) {
    let palette = theme::palette(ui.ctx());
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = theme::SPACING[2];
        let (icon, _) =
            ui.allocate_exact_size(egui::Vec2::splat(icons::GRID), egui::Sense::hover());
        icons::paint(ui, icon, Icon::Info, icons::GRID, palette.text_tertiary);
        caption(ui, text, palette.text_tertiary);
    });
}

fn caption(ui: &mut egui::Ui, text: &str, color: egui::Color32) {
    ui.add(egui::Label::new(egui::RichText::new(text).size(theme::CAPTION).color(color)).wrap());
}

/// A warning in the `warn` color, on a faint tint of it, with the warning icon.
fn warning(ui: &mut egui::Ui, text: &str) {
    let warn = theme::palette(ui.ctx()).warn;
    egui::Frame::new()
        .fill(warn.gamma_multiply(0.12))
        .stroke(egui::Stroke::new(1.0, warn.gamma_multiply(0.45)))
        .corner_radius(theme::RADIUS_FIELD)
        .inner_margin(theme::SPACING[3])
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = theme::SPACING[2];
                let (icon, _) =
                    ui.allocate_exact_size(egui::Vec2::splat(icons::GRID), egui::Sense::hover());
                icons::paint(ui, icon, Icon::Warning, icons::GRID, warn);
                ui.add(
                    egui::Label::new(egui::RichText::new(text).size(theme::BODY).color(warn))
                        .wrap(),
                );
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_copy_counts_what_the_wizard_makes_and_replaces() {
        assert_eq!(
            replace_warning(3),
            "Replaces the 3 Landmasses on the Map, and the Lakes in them. Rivers, Stamps and \
             Labels stay. Undo brings the old land back."
        );
        assert_eq!(count_text(1), "1 Landmass");
        assert_eq!(count_text(7), "7 Landmasses");
        assert_eq!(button_text(0), "Add Land");
        assert_eq!(button_text(2), "Replace Land");
        let summary = WizardSummary {
            made: 7,
            replaced: 3,
        };
        assert_eq!(
            preview_notice(summary),
            "Preview: 7 Landmasses, replacing 3"
        );
    }
}
