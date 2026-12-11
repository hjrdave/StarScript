//! The Fills tab's Background section: the template looks as cards and the Customize row.

use eframe::egui;
use starscript_core::{Canvas, Command, Id, MapTemplate};

use starscript_render::BACKGROUND_THUMBNAIL_PIXELS;

use super::super::PropertiesPanel;
use super::super::background_thumbnails;
use super::super::shore_presets::{thumbnail_button_labelled, thumbnail_grid, thumbnail_size};
use crate::editor::Editor;
use crate::prop_widgets;

impl PropertiesPanel {
    /// The Fills tab's Background section: the template looks as cards, then the
    /// "Customize <template>" row and, while it is open, the Water color, the Texture, the
    /// Paper (grain and stains), the Vignette and the Wave marks, each group under a quiet
    /// caption. Picking a card or editing a field changes the background. The card of the
    /// template the background came from has the gold ring, and once a field was edited the
    /// pencil; the Customize row then resets it all, and each group's caption that group
    /// (docs/design/presets.md).
    pub(super) fn background_section(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        board: Id,
        canvas: &Canvas,
    ) {
        let primary = board == editor.map().primary_board();
        let set = move |background: starscript_core::Background| {
            if primary {
                Command::SetBackground { background }
            } else {
                Command::SetBoardBackground {
                    id: board,
                    background,
                }
            }
        };
        let templates = self
            .templates
            .get_or_insert_with(|| MapTemplate::load_all().0);
        // A template's look, on this Map's own sheet: the seed is the Map's, so the card
        // matches whatever the seed, and picking it keeps the Map's sheet.
        let look = |template: &MapTemplate| {
            let mut look = template.background().clone();
            look.texture.seed = canvas.background.texture.seed;
            look
        };
        let looks: Vec<(String, starscript_core::Background)> = templates
            .iter()
            .map(|t| (t.name().to_owned(), look(t)))
            .collect();
        let base_id = egui::Id::unique(("map panel background base", board));
        let base = background_base(ui, base_id, &looks, canvas);
        let modified = base.is_some_and(|i| looks[i].1 != canvas.background);
        if let (Some(index), false) = (base, modified) {
            // The template the background matches is the one it came from once it is edited.
            let name = looks[index].0.clone();
            ui.ctx().data_mut(|d| d.insert_temp(base_id, name));
        }
        let base_name = base.map_or("background", |i| looks[i].0.as_str());
        let customize = egui::Id::unique(("map panel customize background", board));
        let mut picked = None;
        let mut reset = false;
        prop_widgets::plain_section(ui, "Background", |ui| {
            let size = thumbnail_size(ui, BACKGROUND_THUMBNAIL_PIXELS);
            thumbnail_grid(ui, |ui| {
                for (index, (name, look)) in looks.iter().enumerate() {
                    let on = base == Some(index);
                    let clicked = template_look(ui, name, look, size, on, on && modified);
                    if clicked {
                        if on && !modified {
                            prop_widgets::toggle_disclosure(ui, customize);
                        } else {
                            picked = Some(index);
                        }
                    }
                }
            });
            let row = prop_widgets::customize_row(ui, customize, base_name, modified);
            reset = row.reset;
            if row.open {
                let preset = base.map(|i| (base_name, &looks[i].1));
                self.background_fields(ui, editor, canvas, preset, &set);
            }
        });
        if let Some(index) = picked.or(base.filter(|_| reset)) {
            let (name, look) = looks[index].clone();
            ui.ctx().data_mut(|d| d.insert_temp(base_id, name));
            let _ = editor.run(set(look));
        }
    }
}

/// The template the background of `canvas` came from, by its index in `looks`: the one it
/// matches, else the one it last matched or was last picked this session (remembered under
/// `id`), else the one the Map was made from, else the nearest. `None` without templates.
fn background_base(
    ui: &egui::Ui,
    id: egui::Id,
    looks: &[(String, starscript_core::Background)],
    canvas: &Canvas,
) -> Option<usize> {
    let background = &canvas.background;
    let named = |name: &str| looks.iter().position(|(n, _)| n == name);
    let last = ui
        .ctx()
        .data(|d| d.get_temp::<String>(id))
        .and_then(|name| named(&name));
    let matches = |i: &usize| looks[*i].1 == *background;
    last.filter(matches)
        .or_else(|| (0..looks.len()).find(matches))
        .or(last)
        .or_else(|| canvas.template.as_deref().and_then(named))
        .or_else(|| (0..looks.len()).min_by_key(|&i| background_distance(&looks[i].1, background)))
}

/// How many of a background's main settings differ between `a` and `b`: a rough measure of
/// how near a background is to a template's.
fn background_distance(a: &starscript_core::Background, b: &starscript_core::Background) -> usize {
    let (x, y) = (&a.texture, &b.texture);
    [
        a.water != b.water,
        x.style != y.style,
        x.light != y.light,
        x.dark != y.dark,
        x.vignette_color != y.vignette_color,
        x.strength != y.strength,
        x.scale != y.scale,
        x.grain != y.grain,
        x.stains != y.stains,
        x.vignette != y.vignette,
        a.waves.is_some() != b.waves.is_some(),
    ]
    .into_iter()
    .filter(|&differs| differs)
    .count()
}

/// The button for a template's look in the template row: a thumbnail of it (issue 929), with
/// its name under it, ringed when `same` and with the pencil when `modified`. Without a
/// thumbnail (no GPU) it is a [`look_card`]. Named "<name> look" for assistive tools. Returns
/// whether it was clicked.
fn template_look(
    ui: &mut egui::Ui,
    name: &str,
    look: &starscript_core::Background,
    size: egui::Vec2,
    same: bool,
    modified: bool,
) -> bool {
    let Some(texture) = background_thumbnails::thumbnail(ui.ctx(), look) else {
        return look_card(ui, name, look, same, modified).clicked();
    };
    let label = format!("{name} look");
    thumbnail_button_labelled(ui, name, &label, size, same, modified, |ui, image| {
        egui::Image::new((texture.id(), size))
            .corner_radius(crate::theme::RADIUS_FIELD)
            .paint_at(ui, image);
    })
}

/// A swatch card for a template's look, where there is no thumbnail of it (no GPU): its water
/// color with its name on it, ringed when `same`, with the pencil when `modified`. Named
/// "<name> look" for assistive tools.
fn look_card(
    ui: &mut egui::Ui,
    name: &str,
    look: &starscript_core::Background,
    same: bool,
    modified: bool,
) -> egui::Response {
    let palette = crate::theme::palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(egui::vec2(84.0, 48.0), egui::Sense::click());
    let label = format!("{name} look");
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), same, &label)
    });
    let water = look.water;
    let fill = egui::Color32::from_rgb(water.r, water.g, water.b);
    ui.painter()
        .rect_filled(rect, crate::theme::RADIUS_BUTTON, fill);
    let stroke = if same {
        egui::Stroke::new(2.0, palette.gold)
    } else if response.hovered() {
        egui::Stroke::new(1.0, palette.border_strong)
    } else {
        egui::Stroke::new(1.0, palette.border_subtle)
    };
    ui.painter().rect_stroke(
        rect,
        crate::theme::RADIUS_BUTTON,
        stroke,
        egui::StrokeKind::Inside,
    );
    if modified {
        prop_widgets::preset_pencil(ui, rect);
    }
    let luma = 0.299 * f32::from(water.r) + 0.587 * f32::from(water.g) + 0.114 * f32::from(water.b);
    let text = if luma > 140.0 {
        egui::Color32::from_rgb(20, 22, 26)
    } else {
        egui::Color32::WHITE
    };
    ui.painter().text(
        rect.left_bottom() + egui::vec2(6.0, -6.0),
        egui::Align2::LEFT_BOTTOM,
        name,
        egui::FontId::proportional(crate::theme::CAPTION),
        text,
    );
    response.on_hover_text(label)
}
