//! The Background's fields, grouped under captions that each reset their own group.

use eframe::egui;
use starscript_core::{BackgroundStyle, Canvas, Color, Command, WaveMarks};

use crate::icons::{self, Icon};

use super::super::{PropertiesPanel, group_caption, group_caption_with_reset};
use super::merge_edits;
use crate::editor::Editor;
use crate::prop_widgets::{self, Edit, Provenance, ScrubSpec};

impl PropertiesPanel {
    /// The Background's fields, each change made with `set`. Each group's caption has the
    /// reset icon while the group differs from `preset`, the template look it came from.
    pub(super) fn background_fields(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        canvas: &Canvas,
        preset: Option<(&str, &starscript_core::Background)>,
        set: &dyn Fn(starscript_core::Background) -> Command,
    ) {
        let mut restored = None;
        let mut caption = |ui: &mut egui::Ui, section: BackgroundSection| {
            let Some((name, look)) = preset else {
                group_caption(ui, section.name());
                return;
            };
            let current = &canvas.background;
            let mut back = current.clone();
            section.restore(&mut back, look);
            if group_caption_with_reset(ui, section.name(), name, back != *current) {
                restored = Some(back);
            }
        };
        let mut next = canvas.background.clone();
        let mut edit = Edit::default();
        let mut merge = |next_edit: Edit| {
            edit.began |= next_edit.began;
            edit.changed |= next_edit.changed;
            edit.finished |= next_edit.finished;
        };
        caption(ui, BackgroundSection::Water);
        merge(color_row(ui, "Water color", "Color", &mut next.water));
        caption(ui, BackgroundSection::Texture);
        merge(style_row(ui, &mut next.texture.style));
        let mut strength = f64::from(next.texture.strength);
        let mut scale = f64::from(next.texture.scale);
        let (strength_edit, scale_edit) = prop_widgets::pair(
            ui,
            |ui| {
                prop_widgets::scrub_field(
                    ui,
                    &mut strength,
                    &ScrubSpec::new("Texture strength")
                        .prefix("Strength")
                        .range(0.0, 1.0)
                        .step(0.05)
                        .decimals(2),
                )
            },
            |ui| {
                prop_widgets::scrub_field(
                    ui,
                    &mut scale,
                    &ScrubSpec::new("Texture scale")
                        .prefix("Scale")
                        .range(0.1, 20.0)
                        .step(0.1)
                        .decimals(1),
                )
            },
        );
        merge(strength_edit);
        merge(scale_edit);
        next.texture.strength = strength as f32;
        next.texture.scale = scale as f32;
        merge(color_row(
            ui,
            "Texture light",
            "Light",
            &mut next.texture.light,
        ));
        merge(color_row(
            ui,
            "Texture dark",
            "Dark",
            &mut next.texture.dark,
        ));
        if next.texture.style == BackgroundStyle::Clouds {
            merge(cloud_fields(ui, &mut next.texture));
        }
        merge(paper_fields(ui, &mut next.texture, &mut caption));
        merge(wave_fields(ui, &mut next.waves, &mut caption));
        self.live
            .apply(editor, edit, "Change Background", || set(next.clone()));
        if let Some(background) = restored {
            self.live
                .apply(editor, Edit::instant(), "Change Background", || {
                    set(background)
                });
        }
    }
}

/// A color row under a group caption. The caption says "Water" or "Texture", so the row only
/// shows what it is (`shown`); the accessible name (`label`) keeps the whole of it.
fn color_row(ui: &mut egui::Ui, label: &str, shown: &str, color: &mut Color) -> Edit {
    let mut value = Some(*color);
    let edit =
        prop_widgets::swatch_shown_as(ui, label, shown, &mut value, false, Provenance::Plain).edit;
    *color = value.unwrap_or(*color);
    edit
}

/// The texture's style: Mottled water, or aged Paper or cloudy paper (Clouds) drawn from the
/// same settings.
fn style_row(ui: &mut egui::Ui, style: &mut BackgroundStyle) -> Edit {
    const STYLES: [BackgroundStyle; 3] = [
        BackgroundStyle::Mottled,
        BackgroundStyle::Paper,
        BackgroundStyle::Clouds,
    ];
    let mut chosen = STYLES.iter().position(|s| s == style).unwrap_or(0);
    if prop_widgets::segmented(ui, &["Mottled", "Paper", "Clouds"], &mut chosen) {
        *style = STYLES[chosen];
        Edit::instant()
    } else {
        Edit::default()
    }
}

/// A 0 to 1 setting shown as a percentage in a scrub field.
fn percent_field(ui: &mut egui::Ui, value: &mut f32, spec: ScrubSpec<'_>) -> Edit {
    let mut shown = f64::from(*value) * 100.0;
    let edit = prop_widgets::scrub_field(
        ui,
        &mut shown,
        &spec.range(0.0, 100.0).step(1.0).decimals(0).unit("%"),
    );
    *value = (shown / 100.0) as f32;
    edit
}

/// The background's Paper (a fine grain and faint stain lines) and Vignette (a tint towards
/// the edges), each under a quiet caption. All of them are off at 0%.
fn paper_fields(
    ui: &mut egui::Ui,
    texture: &mut starscript_core::BackgroundTexture,
    caption: &mut impl FnMut(&mut egui::Ui, BackgroundSection),
) -> Edit {
    caption(ui, BackgroundSection::Paper);
    let mut grain_size = f64::from(texture.grain_size);
    let (grain, size) = prop_widgets::pair(
        ui,
        |ui| {
            percent_field(
                ui,
                &mut texture.grain,
                ScrubSpec::new("Paper grain").prefix("Grain"),
            )
        },
        |ui| {
            prop_widgets::scrub_field(
                ui,
                &mut grain_size,
                &ScrubSpec::new("Paper grain size")
                    .prefix("Size")
                    .range(0.5, 50.0)
                    .step(0.1)
                    .decimals(1),
            )
        },
    );
    texture.grain_size = grain_size as f32;
    let stains = percent_field(ui, &mut texture.stains, ScrubSpec::new("Stains"));
    let seed = seed_row(ui, &mut texture.seed);

    caption(ui, BackgroundSection::Vignette);
    let (strength, reach) = prop_widgets::pair(
        ui,
        |ui| {
            percent_field(
                ui,
                &mut texture.vignette,
                ScrubSpec::new("Vignette strength").prefix("Strength"),
            )
        },
        |ui| {
            percent_field(
                ui,
                &mut texture.vignette_width,
                ScrubSpec::new("Vignette reach").prefix("Reach"),
            )
        },
    );
    let shape = if texture.style == BackgroundStyle::Clouds {
        let (corners, mottle) = prop_widgets::pair(
            ui,
            |ui| {
                percent_field(
                    ui,
                    &mut texture.vignette_corners,
                    ScrubSpec::new("Vignette corners").prefix("Corners"),
                )
            },
            |ui| {
                percent_field(
                    ui,
                    &mut texture.vignette_mottle,
                    ScrubSpec::new("Vignette mottle").prefix("Mottle"),
                )
            },
        );
        merge_edits(corners, mottle)
    } else {
        Edit::default()
    };
    let color = color_row(ui, "Vignette color", "Color", &mut texture.vignette_color);
    [grain, size, stains, seed, strength, reach, shape, color]
        .into_iter()
        .fold(Edit::default(), merge_edits)
}

/// The clouds style's Detail (small blotches over the large washes) and Coverage (how much of
/// the sheet the clouds fill), under the Texture caption.
fn cloud_fields(ui: &mut egui::Ui, texture: &mut starscript_core::BackgroundTexture) -> Edit {
    let mut coverage = f64::from(texture.cloud_coverage);
    let (detail, coverage_edit) = prop_widgets::pair(
        ui,
        |ui| {
            percent_field(
                ui,
                &mut texture.cloud_detail,
                ScrubSpec::new("Cloud detail").prefix("Detail"),
            )
        },
        |ui| {
            prop_widgets::scrub_field(
                ui,
                &mut coverage,
                &ScrubSpec::new("Cloud coverage")
                    .prefix("Coverage")
                    .range(0.05, 10.0)
                    .step(0.05)
                    .decimals(2),
            )
        },
    );
    texture.cloud_coverage = coverage as f32;
    merge_edits(detail, coverage_edit)
}

/// A scrub field for a size in Canvas units, from `min` to `max`.
fn size_field(ui: &mut egui::Ui, value: &mut f32, spec: ScrubSpec<'_>, min: f64, max: f64) -> Edit {
    let mut shown = f64::from(*value);
    let edit =
        prop_widgets::scrub_field(ui, &mut shown, &spec.range(min, max).step(0.5).decimals(1));
    *value = shown as f32;
    edit
}

/// The background's Wave marks: a checkbox that adds or removes them, then their color,
/// opacity, spacing, size, shape and scatter.
fn wave_fields(
    ui: &mut egui::Ui,
    waves: &mut Option<WaveMarks>,
    caption: &mut impl FnMut(&mut egui::Ui, BackgroundSection),
) -> Edit {
    caption(ui, BackgroundSection::WaveMarks);
    let mut on = waves.is_some();
    if prop_widgets::checkbox_row(ui, "Wave marks", &mut on) {
        *waves = on.then(WaveMarks::default);
        return Edit::instant();
    }
    let Some(marks) = waves.as_mut() else {
        return Edit::default();
    };
    let color = color_row(ui, "Wave color", "Color", &mut marks.color);
    let opacity = percent_field(
        ui,
        &mut marks.opacity,
        ScrubSpec::new("Wave opacity").prefix("Opacity"),
    );
    let [mut across, mut rows] = marks.spacing;
    let (across_edit, rows_edit) = prop_widgets::pair(
        ui,
        |ui| {
            size_field(
                ui,
                &mut across,
                ScrubSpec::new("Wave spacing").prefix("Across"),
                1.0,
                5000.0,
            )
        },
        |ui| {
            size_field(
                ui,
                &mut rows,
                ScrubSpec::new("Wave row spacing").prefix("Rows"),
                1.0,
                5000.0,
            )
        },
    );
    marks.spacing = [across, rows];
    let (length, height) = prop_widgets::pair(
        ui,
        |ui| {
            size_field(
                ui,
                &mut marks.length,
                ScrubSpec::new("Wave length").prefix("Length"),
                1.0,
                1000.0,
            )
        },
        |ui| {
            size_field(
                ui,
                &mut marks.height,
                ScrubSpec::new("Wave height").prefix("Height"),
                0.0,
                200.0,
            )
        },
    );
    let (humps, width) = prop_widgets::pair(
        ui,
        |ui| {
            size_field(
                ui,
                &mut marks.humps,
                ScrubSpec::new("Wave humps").prefix("Humps"),
                0.5,
                8.0,
            )
        },
        |ui| {
            size_field(
                ui,
                &mut marks.line_width,
                ScrubSpec::new("Wave line width").prefix("Width"),
                0.1,
                100.0,
            )
        },
    );
    let (jitter, stagger) = prop_widgets::pair(
        ui,
        |ui| {
            percent_field(
                ui,
                &mut marks.jitter,
                ScrubSpec::new("Wave jitter").prefix("Jitter"),
            )
        },
        |ui| {
            percent_field(
                ui,
                &mut marks.stagger,
                ScrubSpec::new("Wave stagger").prefix("Stagger"),
            )
        },
    );
    let pairs = percent_field(
        ui,
        &mut marks.pairs,
        ScrubSpec::new("Wave pairs").prefix("Pairs"),
    );
    [
        color,
        opacity,
        across_edit,
        rows_edit,
        length,
        height,
        humps,
        width,
        jitter,
        stagger,
        pairs,
    ]
    .into_iter()
    .fold(Edit::default(), merge_edits)
}

/// The sheet the texture is drawn from: a seed field with the dice beside it, which rolls a
/// new sheet, as the Mottle seed of a Landmass does.
fn seed_row(ui: &mut egui::Ui, seed: &mut u32) -> Edit {
    let mut shown = f64::from(*seed);
    let (edit, reroll) = prop_widgets::pair(
        ui,
        |ui| {
            prop_widgets::scrub_field(
                ui,
                &mut shown,
                &ScrubSpec::new("Background seed")
                    .prefix("Seed")
                    .range(0.0, f64::from(u32::MAX)),
            )
        },
        |ui| {
            ui.horizontal(|ui| icons::icon_button(ui, Icon::ReRoll, "Re-roll background").clicked())
                .inner
        },
    );
    if reroll {
        *seed = starscript_core::BackgroundTexture::random_seed();
        return Edit::instant();
    }
    *seed = shown as u32;
    edit
}

/// A group of the Background's fields with a caption of its own: a section that its reset
/// icon puts back on its own (docs/design/presets.md).
#[derive(Clone, Copy)]
enum BackgroundSection {
    Water,
    Texture,
    Paper,
    Vignette,
    WaveMarks,
}

impl BackgroundSection {
    fn name(self) -> &'static str {
        match self {
            BackgroundSection::Water => "Water",
            BackgroundSection::Texture => "Texture",
            BackgroundSection::Paper => "Paper",
            BackgroundSection::Vignette => "Vignette",
            BackgroundSection::WaveMarks => "Wave marks",
        }
    }

    /// Copies this section's values from `preset` into `background`.
    fn restore(
        self,
        background: &mut starscript_core::Background,
        preset: &starscript_core::Background,
    ) {
        let (to, from) = (&mut background.texture, &preset.texture);
        match self {
            BackgroundSection::Water => background.water = preset.water,
            BackgroundSection::Texture => {
                to.style = from.style;
                to.strength = from.strength;
                to.scale = from.scale;
                to.light = from.light;
                to.dark = from.dark;
                to.cloud_detail = from.cloud_detail;
                to.cloud_coverage = from.cloud_coverage;
            }
            BackgroundSection::Paper => {
                to.grain = from.grain;
                to.grain_size = from.grain_size;
                to.stains = from.stains;
                to.seed = from.seed;
            }
            BackgroundSection::Vignette => {
                to.vignette = from.vignette;
                to.vignette_width = from.vignette_width;
                to.vignette_corners = from.vignette_corners;
                to.vignette_mottle = from.vignette_mottle;
                to.vignette_color = from.vignette_color;
            }
            BackgroundSection::WaveMarks => background.waves = preset.waves.clone(),
        }
    }
}
