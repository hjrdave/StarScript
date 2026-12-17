//! The New Map dialog's Land row (#1166): None, or random land from the Landmass Wizard, with
//! its Type, Amount, Feature size and Seed. The land fills the new Canvas, shows in the dialog's
//! preview, and is in the Map it makes, in a "Generated land" Group, with no Undo step.

use eframe::egui;
use serde::{Deserialize, Serialize};
use starscript_core::land::{LandForm, LandmassWizard};
use starscript_core::{Canvas, DefaultGroups, Map, MapTemplate, MultiPolygon, TemplateError};
use starscript_session::Session;

use super::start_map_from;
use crate::editor::{WizardSettings, random_wizard_seed};
use crate::landmass_wizard;

/// The random land "Use these settings next time" keeps. The seed is not kept, so each Map gets
/// land of its own.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub(super) struct RememberedLand {
    /// An Island; otherwise a Continent.
    pub(super) island: bool,
    pub(super) amount: f64,
    pub(super) feature_size: f64,
}

/// The Land row's choice and the Wizard's settings, with the land last made for the preview.
#[derive(Default)]
pub(super) struct LandChoice {
    /// Random land; otherwise None.
    random: bool,
    settings: WizardSettings,
    /// The land the preview drew last, and what it was made from.
    preview: Option<(LandmassWizard, Vec<MultiPolygon>)>,
}

impl LandChoice {
    /// Random land of the kind `remembered`, with a new seed.
    pub(super) fn random(remembered: RememberedLand) -> Self {
        Self {
            random: true,
            settings: WizardSettings {
                form: if remembered.island {
                    LandForm::Island
                } else {
                    LandForm::Continent
                },
                land: remembered.amount,
                scale: remembered.feature_size,
                ..WizardSettings::default()
            },
            preview: None,
        }
    }

    /// What to remember of the land: `None` for none.
    pub(super) fn remembered(&self) -> Option<RememberedLand> {
        self.wizard().map(|settings| RememberedLand {
            island: settings.form == LandForm::Island,
            amount: settings.land,
            feature_size: settings.scale,
        })
    }

    /// Picks a new seed, so the next Map gets other land.
    pub(super) fn new_seed(&mut self) {
        self.settings.seed = random_wizard_seed();
    }

    /// The Wizard's settings when the Land row is Random.
    pub(super) fn wizard(&self) -> Option<WizardSettings> {
        self.random.then_some(self.settings)
    }

    /// The land `canvas` gets, made again only when something changed.
    pub(super) fn outlines(&mut self, canvas: &Canvas) -> Option<&[MultiPolygon]> {
        let wizard = self.wizard()?.wizard_over(canvas.rect());
        if self
            .preview
            .as_ref()
            .is_none_or(|(made, _)| *made != wizard)
        {
            self.preview = Some((wizard, wizard.generate()));
        }
        self.preview
            .as_ref()
            .map(|(_, outlines)| outlines.as_slice())
    }

    /// The Land row of the dialog's settings grid.
    pub(super) fn row(&mut self, ui: &mut egui::Ui) {
        ui.label("Land");
        let mut chosen = usize::from(self.random);
        if crate::prop_widgets::segmented(ui, &["None", "Random"], &mut chosen) {
            self.random = chosen == 1;
        }
        ui.end_row();
    }

    /// With Random, the Type, Amount, Feature size and Seed rows, under the grid.
    pub(super) fn setting_rows(&mut self, ui: &mut egui::Ui) {
        if self.random {
            landmass_wizard::setting_rows(ui, "Amount", &mut self.settings);
        }
    }
}

/// Like [`start_map_from`], with the Landmass Wizard's land on the Canvas when `land` is
/// given: in a "Generated land" Group where new land goes, and with no Undo step, as the Map
/// opens with an empty History.
pub(crate) fn start_map_with_land(
    template: Result<MapTemplate, TemplateError>,
    canvas: Canvas,
    land: Option<WizardSettings>,
) -> (Map, DefaultGroups, Option<String>) {
    let (map, groups, problem) = start_map_from(template, canvas);
    let Some(settings) = land else {
        return (map, groups, problem);
    };
    let outlines = settings.wizard(&map).generate();
    let mut session = Session::new(map);
    session.default_groups = groups;
    let problem = match session.replace_land(&outlines) {
        Ok(_) => problem,
        Err(err) => Some(format!("Couldn’t make the land: {err}")),
    };
    (session.into_map(), groups, problem)
}

/// Paints `outlines`, Landmasses on `canvas`, into `rect`: the land fill, the shore's
/// shading around it and its outline, as the template draws them.
pub(super) fn paint_land(
    painter: &egui::Painter,
    rect: egui::Rect,
    canvas: &Canvas,
    outlines: &[MultiPolygon],
    template: &MapTemplate,
) {
    let painter = painter.with_clip_rect(rect);
    let defaults = template.defaults();
    let shore = &defaults.shore;
    let scale = rect.width() / canvas.width.max(1) as f32;
    let to_screen = |[x, y]: [f64; 2]| rect.min + egui::vec2(x as f32, y as f32) * scale;
    let color = super::color;
    let shading = egui::Stroke::new(6.0, color(shore.shading.color));
    let outline = egui::Stroke::new(
        (shore.outline.width as f32).clamp(0.5, 1.5),
        color(shore.outline.color),
    );
    for region in outlines {
        for ring in region.0.iter().map(|polygon| &polygon.exterior) {
            let points: Vec<egui::Pos2> = ring.iter().map(|&p| to_screen(p)).collect();
            painter.add(egui::Shape::closed_line(points, shading));
        }
    }
    for region in outlines {
        painter.add(egui::Shape::mesh(crate::tools::region_mesh(
            region,
            color(defaults.land_fill),
            to_screen,
        )));
        for ring in region.0.iter().map(|polygon| &polygon.exterior) {
            let points: Vec<egui::Pos2> = ring.iter().map(|&p| to_screen(p)).collect();
            painter.add(egui::Shape::closed_line(points, outline));
        }
    }
}
