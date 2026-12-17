//! How the New Map dialog is laid out (#1174): the preview on the left at the dialog's full
//! height, the templates and the settings on the right. The body has one size, made for the
//! smallest window with every row showing, so nothing in it but the template cards scrolls and
//! the dialog never resizes under the pointer.

use eframe::egui;
use starscript_core::DistanceUnit;

use super::preview::{self, CARD};
use super::{NewMapDialog, Orientation, SIDE_RANGE, SIZE_PRESETS, land};
use crate::prop_widgets::{self, Provenance};
use crate::{landmass_wizard, theme};

/// The size of everything between the dialog's title and its buttons.
pub(super) const BODY: egui::Vec2 = egui::vec2(888.0, 480.0);
/// The width of the preview's column; the settings get the rest, less the gap.
const PREVIEW_WIDTH: f32 = 520.0;
const COLUMN_GAP: f32 = theme::SPACING[7];
/// What is under the preview: a gap, its caption, and the line with the size and memory, which
/// is 15 pt.
const CAPTIONS_HEIGHT: f32 = theme::SPACING[1] + CAPTION_ROW + 15.0;
/// The caption's row is as tall as its Delete… button, whether or not that shows.
const CAPTION_ROW: f32 = prop_widgets::ICON_BUTTON.y;
/// The room the caption leaves for Delete…, however long the template's name is.
const DELETE_WIDTH: f32 = 80.0;

const CARD_GAP: f32 = theme::SPACING[3];
const CARDS_PER_ROW: usize = 3;
/// How tall the template cards are: two rows, and more scroll.
const CARDS_HEIGHT: f32 = 2.0 * CARD.y + CARD_GAP;
const ROW_GAP: f32 = theme::SPACING[3];

impl NewMapDialog {
    /// Everything between the dialog's title and its buttons.
    pub(super) fn body(&mut self, ui: &mut egui::Ui) {
        let (body, _) = ui.allocate_exact_size(BODY, egui::Sense::hover());
        let (mut left, mut right) = (body, body);
        left.set_width(PREVIEW_WIDTH);
        right.min.x = left.max.x + COLUMN_GAP;
        self.preview_column(&mut ui.new_child(egui::UiBuilder::new().max_rect(left)));
        self.settings_column(&mut ui.new_child(egui::UiBuilder::new().max_rect(right)));
    }

    /// The template cards, and every setting under them.
    fn settings_column(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.y = ROW_GAP;
        ui.scope(|ui| self.templates_area(ui));
        ui.add_space(theme::SPACING[4] - ROW_GAP);
        // The menus and number boxes are as tall as the other fields, so every row fits.
        ui.spacing_mut().button_padding.y = theme::SPACING[0];
        self.size_rows(ui);
        self.scale_row(ui);
        self.land.rows(ui);
    }

    /// The live preview of the Map, its caption, and the Canvas's size and memory, or why the
    /// settings make no Canvas.
    fn preview_column(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.y = 0.0;
        let p = theme::palette(ui.ctx());
        let made = self.preview(ui);
        ui.add_space(theme::SPACING[1]);
        let caption = match (self.selected_name(), made) {
            (Some(name), Some(made)) => {
                format!("Preview: {name}, {}", landmass_wizard::count_text(made))
            }
            (Some(name), None) => format!("Preview: {name}"),
            (None, _) => String::new(),
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = CAPTION_ROW;
            ui.spacing_mut().button_padding.y = theme::SPACING[0];
            ui.scope(|ui| {
                ui.set_max_width(PREVIEW_WIDTH - DELETE_WIDTH);
                let caption = egui::RichText::new(caption).color(p.text_secondary);
                ui.add(egui::Label::new(caption).truncate());
            });
            let user = self
                .templates
                .get(self.selected)
                .is_some_and(|t| !t.is_built_in());
            if user && ui.button("Delete…").clicked() {
                self.delete_prompt = Some(self.selected);
            }
        });
        match self.problem() {
            Some(problem) => ui.colored_label(p.danger, problem),
            None => ui.label(
                egui::RichText::new(format!("{} · {}", self.coverage(), self.memory()))
                    .color(p.text_secondary),
            ),
        };
    }

    /// The Map the settings make, fitted in the preview's column: the template's water, with
    /// the random land on it if there is any. Returns how many Landmasses that is.
    fn preview(&mut self, ui: &mut egui::Ui) -> Option<usize> {
        let p = theme::palette(ui.ctx());
        let size = egui::vec2(PREVIEW_WIDTH, BODY.y - CAPTIONS_HEIGHT);
        let (area, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let radius = egui::CornerRadius::same(theme::RADIUS_FIELD);
        ui.painter().rect(
            area,
            radius,
            p.bg_canvas,
            egui::Stroke::new(1.0, p.border_subtle),
            egui::StrokeKind::Inside,
        );
        let canvas = self.canvas();
        let outlines = canvas.as_ref().and_then(|c| self.land.outlines(c));
        let made = outlines.map(<[_]>::len);
        let template = self.templates.get(self.selected)?;
        let fitted = preview::fit(area.shrink(1.0), self.width as f32 / self.height as f32);
        preview::paint_water(ui.painter(), fitted, template);
        if let (Some(canvas), Some(outlines)) = (&canvas, outlines) {
            land::paint_land(ui.painter(), fitted, canvas, outlines, template);
        }
        ui.painter().rect_stroke(
            fitted,
            radius,
            egui::Stroke::new(1.0, p.border_strong),
            egui::StrokeKind::Outside,
        );
        made
    }

    /// The template cards, and under them what went wrong with the template files that
    /// couldn't be read. The messages take the second row's place, and scroll if they need
    /// more, so the settings under them always fit.
    fn templates_area(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing = egui::Vec2::splat(CARD_GAP);
        if self.problems.is_empty() {
            self.template_cards(ui, CARDS_HEIGHT);
            return;
        }
        if !self.templates.is_empty() {
            self.template_cards(ui, CARD.y);
        }
        let danger = theme::palette(ui.ctx()).danger;
        egui::ScrollArea::vertical()
            .id_salt("template problems")
            .max_height(CARD.y)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                for problem in &self.problems {
                    ui.colored_label(danger, problem);
                }
            });
    }

    /// A card for each template; those that don't fit in `height` scroll.
    fn template_cards(&mut self, ui: &mut egui::Ui, height: f32) {
        let mut chosen = self.selected;
        egui::ScrollArea::vertical()
            .id_salt("template cards")
            .max_height(height)
            .show(ui, |ui| {
                for (row, templates) in self.templates.chunks(CARDS_PER_ROW).enumerate() {
                    ui.horizontal(|ui| {
                        for (i, template) in templates.iter().enumerate() {
                            let index = row * CARDS_PER_ROW + i;
                            if preview::template_card(ui, template, index == self.selected)
                                .clicked()
                            {
                                chosen = index;
                            }
                        }
                    });
                }
            });
        self.selected = chosen;
    }

    /// The Preset menu, the Orientation switch, and Width and Height on one line.
    fn size_rows(&mut self, ui: &mut egui::Ui) {
        let mut chosen = None;
        let shown = match self.preset() {
            Some(preset) => {
                let (width, height) = self.size();
                preset_text(preset.name, width, height)
            }
            None => "Custom".to_owned(),
        };
        prop_widgets::field_row(ui, "Preset", Provenance::Plain, |ui| {
            egui::ComboBox::from_id_salt("new map preset")
                .selected_text(shown)
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    for preset in SIZE_PRESETS {
                        let text = preset_text(preset.name, preset.width, preset.height);
                        if ui
                            .selectable_label(self.preset() == Some(preset), text)
                            .clicked()
                        {
                            chosen = Some(preset);
                        }
                    }
                })
                .response
                .accessible_name("Preset");
        });
        if let Some(preset) = chosen {
            self.choose_preset(preset);
        }

        prop_widgets::field_row(ui, "Orientation", Provenance::Plain, |ui| {
            let mut selected = Orientation::ALL
                .iter()
                .position(|&o| o == self.orientation())
                .unwrap_or(0);
            if prop_widgets::segmented(ui, &Orientation::LABELS, &mut selected)
                && let Some(&orientation) = Orientation::ALL.get(selected)
            {
                self.set_orientation(orientation);
            }
        });

        prop_widgets::field_row(ui, "Width", Provenance::Plain, |ui| {
            // Wide enough for the largest side, so Height doesn't move while this is dragged.
            let side = egui::vec2(78.0, ui.spacing().interact_size.y);
            ui.add_sized(side, side_field(&mut self.width))
                .accessible_name("Width");
            let label = ui.label("Height");
            ui.add_sized(side, side_field(&mut self.height))
                .labelled_by(label.id);
        });
    }

    /// What a pixel is in the real world.
    fn scale_row(&mut self, ui: &mut egui::Ui) {
        prop_widgets::field_row(ui, "One pixel is", Provenance::Plain, |ui| {
            ui.add(
                egui::DragValue::new(&mut self.distance)
                    .speed(0.01)
                    .range(0.0001..=100_000.0),
            )
            .accessible_name("One pixel is");
            egui::ComboBox::from_id_salt("new map unit")
                .selected_text(unit_name(self.unit))
                .show_ui(ui, |ui| {
                    for unit in [
                        DistanceUnit::Miles,
                        DistanceUnit::Kilometres,
                        DistanceUnit::Leagues,
                    ] {
                        ui.selectable_value(&mut self.unit, unit, unit_name(unit));
                    }
                })
                .response
                .accessible_name("Unit");
        });
    }
}

/// A preset in the Preset menu, like "Standard · 4096 × 3072".
fn preset_text(name: &str, width: u32, height: u32) -> String {
    format!("{name} · {width} × {height}")
}

/// The number box of one side of the Canvas.
fn side_field(side: &mut u32) -> egui::DragValue<'_> {
    egui::DragValue::new(side).range(SIDE_RANGE).suffix(" px")
}

fn unit_name(unit: DistanceUnit) -> &'static str {
    match unit {
        DistanceUnit::Miles => "miles",
        DistanceUnit::Kilometres => "kilometres",
        DistanceUnit::Leagues => "leagues",
    }
}
