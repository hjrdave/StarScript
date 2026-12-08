//! The Roughness preset row of the Map panel (issue 926): Smooth, Gentle and Rugged, each a
//! thumbnail of a small island on water, roughened as the preset roughens a coast. The
//! thumbnails are drawn with the egui painter, so they show without a GPU too. The same row,
//! with its "Customise <preset>" row, is on a Landmass's or Lake's Shape tab.

use eframe::egui;
use starscript_core::{Color, Command, MultiPolygon, Polygon, Roughness, roughen};

use super::shore_presets::{thumbnail_button_with, thumbnail_grid, thumbnail_size};
use super::{Inherit, PropertiesPanel};
use crate::editor::Editor;
use crate::prop_widgets::{self, Edit};

/// A Roughness preset: its name, Amount and Scale. Picking one keeps the Seed.
pub(super) struct RoughnessPreset {
    pub(super) name: &'static str,
    pub(super) amount: f64,
    pub(super) scale: f64,
}

/// The presets, in the order of the row.
pub(super) const PRESETS: [RoughnessPreset; 3] = [
    RoughnessPreset {
        name: "Smooth",
        amount: 0.0,
        scale: 32.0,
    },
    RoughnessPreset {
        name: "Gentle",
        amount: 4.0,
        scale: 32.0,
    },
    RoughnessPreset {
        name: "Rugged",
        amount: 12.0,
        scale: 18.0,
    },
];

impl RoughnessPreset {
    /// `roughness` with this preset's Amount and Scale, and its own Seed.
    pub(super) fn applied_to(&self, roughness: &Roughness) -> Roughness {
        Roughness {
            amount: self.amount,
            scale: self.scale,
            ..roughness.clone()
        }
    }

    /// Whether `roughness` has this preset's Amount and Scale, whatever its Seed.
    pub(super) fn matches(&self, roughness: &Roughness) -> bool {
        roughness.amount == self.amount && roughness.scale == self.scale
    }
}

/// The preset `roughness` matches, if any.
pub(super) fn preset_of(roughness: &Roughness) -> Option<usize> {
    PRESETS.iter().position(|p| p.matches(roughness))
}

/// The preset nearest to `roughness`, by Amount first and then Scale.
pub(super) fn closest(roughness: &Roughness) -> usize {
    let distance = |p: &RoughnessPreset| {
        (p.amount - roughness.amount).abs() * 4.0 + (p.scale - roughness.scale).abs()
    };
    PRESETS
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| distance(a).total_cmp(&distance(b)))
        .map_or(0, |(index, _)| index)
}

/// The size of the sample the thumbnails show, in Canvas units.
const SAMPLE: [f64; 2] = [150.0, 100.0];

/// The sample island: an ellipse in the middle of the sample.
fn island() -> MultiPolygon {
    const POINTS: usize = 40;
    let [w, h] = SAMPLE;
    let exterior = (0..POINTS)
        .map(|i| {
            let angle = std::f64::consts::TAU * i as f64 / POINTS as f64;
            [w / 2.0 + 52.0 * angle.cos(), h / 2.0 + 32.0 * angle.sin()]
        })
        .collect();
    MultiPolygon(vec![Polygon {
        exterior,
        holes: Vec::new(),
    }])
}

fn colour(c: Color) -> egui::Color32 {
    egui::Color32::from_rgb(c.r, c.g, c.b)
}

/// Draws the sample island roughened by `roughness` on `water`, in `land`, into `rect`.
fn paint_island(ui: &egui::Ui, rect: egui::Rect, roughness: &Roughness, water: Color, land: Color) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, crate::theme::RADIUS_FIELD, colour(water));
    let scale = (rect.width() as f64 / SAMPLE[0]).min(rect.height() as f64 / SAMPLE[1]);
    let offset = rect.center().to_vec2()
        - egui::vec2((SAMPLE[0] * scale) as f32, (SAMPLE[1] * scale) as f32) / 2.0;
    let roughened = roughen(&island(), roughness);
    let Some(polygon) = roughened.0.first() else {
        return;
    };
    let points: Vec<egui::Pos2> = polygon
        .exterior
        .iter()
        .map(|[x, y]| egui::pos2((x * scale) as f32, (y * scale) as f32) + offset)
        .collect();
    // The island is star-shaped from its middle, so a fan from there fills it.
    let fill = colour(land);
    let centre = rect.center();
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(centre, fill);
    for &point in &points {
        mesh.colored_vertex(point, fill);
    }
    let count = points.len() as u32;
    for i in 0..count {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % count);
    }
    painter.add(mesh);
    let shore = egui::Color32::from_rgb(
        land.r.saturating_sub(90),
        land.g.saturating_sub(90),
        land.b.saturating_sub(90),
    );
    painter.add(egui::Shape::closed_line(
        points,
        egui::Stroke::new(1.0, shore),
    ));
}

/// A thumbnail button for each of [`PRESETS`], drawn with `roughness`'s Seed on `water` and
/// in `land`, with `current` ringed, and with the pencil when `modified`. Returns the
/// preset clicked.
pub(super) fn preset_row(
    ui: &mut egui::Ui,
    current: usize,
    modified: bool,
    roughness: &Roughness,
    water: Color,
    land: Color,
) -> Option<usize> {
    let size = thumbnail_size(ui, [3, 2]);
    let mut picked = None;
    thumbnail_grid(ui, |ui| {
        for (index, preset) in PRESETS.iter().enumerate() {
            let on = current == index;
            let shown = preset.applied_to(roughness);
            let paint = |ui: &egui::Ui, rect| paint_island(ui, rect, &shown, water, land);
            if thumbnail_button_with(ui, preset.name, size, on, on && modified, paint) {
                picked = Some(index);
            }
        }
    });
    picked
}

/// What a Roughness preset row shows and how it writes: the Map default's, or a Landmass's
/// or Lake's own.
pub(super) struct RoughnessRow<'a> {
    /// The Roughness the fields under Customise edit. Its first member is the one shown, its
    /// label names every Undo step.
    pub(super) group: Inherit<'a, Roughness>,
    /// Where the preset the values came from is remembered for the session.
    pub(super) base_id: egui::Id,
    /// Where whether the "Customise <preset>" row is open is remembered for the session.
    pub(super) customise: egui::Id,
    /// The Command that sets the whole Roughness, for a picked or reset preset.
    pub(super) apply: &'a dyn Fn(Roughness) -> Command,
}

impl PropertiesPanel {
    /// The Roughness section: the Smooth, Gentle and Rugged thumbnails, then the "Customise
    /// <preset>" row and, while it is open, the fields, under `fields_salt`. The preset the
    /// values came from is the one they match, else the one they last matched or was last
    /// picked this session, else the nearest; once they no longer match it, its thumbnail has
    /// the pencil and the Customise row a reset (docs/design/presets.md). Its fields have no
    /// groups, so there are no section resets.
    pub(super) fn roughness_row(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        row: &RoughnessRow<'_>,
        fields_salt: impl egui::AsIdSalt,
    ) {
        let roughness = row.group.current().clone();
        let matched = preset_of(&roughness);
        if let Some(index) = matched {
            // The preset the values match is the one they came from once they are edited.
            ui.ctx().data_mut(|d| d.insert_temp(row.base_id, index));
        }
        let base = matched
            .or_else(|| ui.ctx().data(|d| d.get_temp::<usize>(row.base_id)))
            .filter(|&i| i < PRESETS.len())
            .unwrap_or_else(|| closest(&roughness));
        let modified = matched.is_none();
        let name = PRESETS[base].name;
        let water = editor.map().canvas().background.water;
        let land = editor.map().defaults().land_fill;
        let mut picked = None;
        let mut reset = false;
        prop_widgets::divider_section(
            ui,
            "Roughness",
            |_| {},
            |ui| {
                match preset_row(ui, base, modified, &roughness, water, land) {
                    Some(index) if index == base && !modified => {
                        prop_widgets::toggle_disclosure(ui, row.customise);
                    }
                    Some(index) => picked = Some(index),
                    None => {}
                }
                let customise = prop_widgets::customise_row(ui, row.customise, name, modified);
                reset = customise.reset;
                if customise.open {
                    ui.push_id(fields_salt, |ui| {
                        self.roughness_fields(ui, editor, &row.group);
                    });
                }
            },
        );
        if let Some(index) = picked.or(reset.then_some(base)) {
            ui.ctx().data_mut(|d| d.insert_temp(row.base_id, index));
            let roughness = PRESETS[index].applied_to(&roughness);
            self.live
                .apply(editor, Edit::instant(), row.group.label, || {
                    (row.apply)(roughness)
                });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preset_keeps_the_seed_and_matches_whatever_the_seed() {
        let mine = Roughness::new(7.0, 50.0, 1234);
        for preset in &PRESETS {
            let next = preset.applied_to(&mine);
            assert_eq!(
                (next.amount, next.scale, next.seed),
                (preset.amount, preset.scale, 1234)
            );
            assert!(preset.matches(&next));
        }
    }

    #[test]
    fn a_new_map_is_smooth_and_others_find_their_nearest() {
        assert_eq!(preset_of(&Roughness::default()), Some(0));
        assert_eq!(preset_of(&Roughness::new(5.0, 32.0, 0)), None);
        assert_eq!(closest(&Roughness::new(5.0, 32.0, 0)), 1);
        assert_eq!(closest(&Roughness::new(30.0, 10.0, 0)), 2);
    }
}
