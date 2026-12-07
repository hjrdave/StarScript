//! The Shore preset row (issue 651): one button per preset, each a thumbnail of that preset on
//! a sample coast. Thumbnails are rendered by `starscript_render` on first use and kept as textures,
//! one for each kind, preset and set of Map colours. Without a GPU (UI tests) the buttons show
//! the preset names alone.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui;
use eframe::egui_wgpu::RenderState;
use starscript_core::{ShoreKind, ShoreStyle};
use starscript_render::{
    GpuCapabilities, SHORE_THUMBNAIL_SIZE, ShoreSample, ShoreThumbnailer, Suitability,
};

use crate::prop_widgets;
use crate::theme;

/// Where the thumbnails are kept in egui's memory.
fn store_id() -> egui::Id {
    egui::Id::unique("shore preset thumbnails")
}

/// The rendered thumbnails, and what renders more.
struct ShoreThumbnails {
    render_state: RenderState,
    /// Made on the first thumbnail asked for.
    thumbnailer: Option<ShoreThumbnailer>,
    /// By [`key`]. `None` where rendering failed, so it is not tried again every frame.
    made: HashMap<String, Option<egui::TextureHandle>>,
}

type Shared = Arc<Mutex<ShoreThumbnails>>;

/// Lets the preset row render thumbnails on `render_state`'s device.
pub(crate) fn install(ctx: &egui::Context, render_state: &RenderState) {
    let shared: Shared = Arc::new(Mutex::new(ShoreThumbnails {
        render_state: render_state.clone(),
        thumbnailer: None,
        made: HashMap::new(),
    }));
    ctx.data_mut(|d| d.insert_temp(store_id(), shared));
}

/// What a thumbnail depends on: the kind, the preset and the Map's colours.
fn key(kind: ShoreKind, name: &str, sample: &ShoreSample) -> String {
    format!("{kind:?}/{name}/{sample:?}")
}

/// The thumbnail of preset `name` for `kind` on a Map with `sample`'s colours, rendered now if
/// it is the first time. `None` without a GPU or when it could not be rendered.
fn thumbnail(
    ctx: &egui::Context,
    kind: ShoreKind,
    name: &str,
    style: &ShoreStyle,
    sample: &ShoreSample,
) -> Option<egui::TextureHandle> {
    let shared: Shared = ctx.data(|d| d.get_temp(store_id()))?;
    let mut store = shared.lock().unwrap_or_else(PoisonError::into_inner);
    let key = key(kind, name, sample);
    if let Some(made) = store.made.get(&key) {
        return made.clone();
    }
    let made = render(&mut store, ctx, kind, style, sample, &key);
    store.made.insert(key, made.clone());
    made
}

fn render(
    store: &mut ShoreThumbnails,
    ctx: &egui::Context,
    kind: ShoreKind,
    style: &ShoreStyle,
    sample: &ShoreSample,
    key: &str,
) -> Option<egui::TextureHandle> {
    let ShoreThumbnails {
        render_state,
        thumbnailer,
        ..
    } = store;
    let thumbnailer = match thumbnailer {
        Some(made) => made,
        None => {
            let capabilities = GpuCapabilities::query(&render_state.adapter, &render_state.device);
            if matches!(capabilities.suitability(), Suitability::BelowFloor(_)) {
                return None;
            }
            thumbnailer.insert(ShoreThumbnailer::new(&render_state.device, capabilities))
        }
    };
    let image = thumbnailer
        .render(
            &render_state.device,
            &render_state.queue,
            kind,
            style,
            sample,
        )
        .ok()?;
    let size = [image.width as usize, image.height as usize];
    let pixels = egui::ColorImage::from_rgba_unmultiplied(size, &image.pixels);
    Some(ctx.load_texture(key, pixels, egui::TextureOptions::LINEAR))
}

/// The preset every member matches, if they all match the same one.
pub(super) fn shared_preset(kind: ShoreKind, members: &[ShoreStyle]) -> Option<&'static str> {
    let mut names = members.iter().map(|s| s.preset_name(kind));
    names
        .next()
        .flatten()
        .filter(|first| names.all(|n| n == Some(*first)))
}

/// The preset the members were last given, by its current name, if they all were given the
/// same one.
fn last_picked(kind: ShoreKind, members: &[ShoreStyle]) -> Option<&str> {
    let first = members.first()?.last_preset(kind)?;
    members
        .iter()
        .all(|s| s.last_preset(kind) == Some(first))
        .then_some(first)
}

/// How the Map panel marks its preset row (issue 927), in place of the "Custom" caption: the
/// preset the style came from, ringed, and whether it was changed since, which puts the accent
/// dot on its thumbnail and a Reset button at the right of the caption.
pub(super) struct Marked<'a> {
    /// The preset the style came from, if it is one still offered.
    pub(super) name: Option<&'a str>,
    pub(super) modified: bool,
}

/// What was clicked in the preset row.
pub(super) enum PresetClick {
    /// A preset's thumbnail.
    Picked(&'static str),
    /// The Reset button of a [`Marked`] row.
    Reset,
}

/// The "Preset" caption, then a row of thumbnail buttons, one per preset for `kind`. The one
/// every member matches is ringed in gold. With none, the caption says "Custom", and which
/// preset they were last given when that is known. With `marked`, the row is marked as it
/// says instead. Returns what was clicked.
pub(super) fn preset_row(
    ui: &mut egui::Ui,
    kind: ShoreKind,
    members: &[ShoreStyle],
    sample: &ShoreSample,
    marked: Option<&Marked<'_>>,
) -> Option<PresetClick> {
    let palette = theme::palette(ui.ctx());
    let current = match marked {
        Some(marked) => marked.name,
        None => shared_preset(kind, members),
    };
    let modified = marked.is_some_and(|m| m.modified);
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Preset")
                .size(theme::CAPTION)
                .color(palette.text_secondary),
        );
        match (marked, current) {
            (Some(_), Some(name)) if modified => {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if prop_widgets::reset_button(ui, name) {
                        clicked = Some(PresetClick::Reset);
                    }
                });
            }
            (None, None) => {
                let custom = match last_picked(kind, members) {
                    Some(name) => format!("Custom, from {name}"),
                    None => "Custom".to_owned(),
                };
                ui.label(
                    egui::RichText::new(custom)
                        .size(theme::CAPTION)
                        .color(palette.gold_text),
                );
            }
            _ => {}
        }
    });
    let presets = ShoreStyle::presets(kind);
    let size = thumbnail_size(ui, SHORE_THUMBNAIL_SIZE);
    thumbnail_grid(ui, |ui| {
        for (name, style) in presets {
            let texture = thumbnail(ui.ctx(), kind, name, &style, sample);
            let on = current == Some(name);
            if thumbnail_button(ui, name, texture.as_ref(), size, on, on && modified) {
                clicked = Some(PresetClick::Picked(name));
            }
        }
    });
    clicked
}

/// The size of a thumbnail button of `shape` (any width and height), three to a row across
/// the width of the panel.
pub(super) fn thumbnail_size(ui: &egui::Ui, shape: [u32; 2]) -> egui::Vec2 {
    let gap = theme::SPACING[1];
    let width = ((ui.available_width() - 2.0 * gap) / 3.0).max(24.0);
    let [w, h] = shape.map(|n| n as f32);
    egui::vec2(width, width * h / w)
}

/// Lays out thumbnail buttons in rows, wrapping to the next when one is full.
pub(super) fn thumbnail_grid(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let gap = theme::SPACING[1];
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
        add(ui);
    });
}

/// One choice: its thumbnail with its name under it, ringed in gold when `on`, with the
/// accent dot in its corner when `modified` (the values were changed since it was picked).
pub(super) fn thumbnail_button(
    ui: &mut egui::Ui,
    name: &str,
    texture: Option<&egui::TextureHandle>,
    size: egui::Vec2,
    on: bool,
    modified: bool,
) -> bool {
    let radius = theme::RADIUS_FIELD;
    thumbnail_button_with(ui, name, size, on, modified, |ui, image| match texture {
        Some(texture) => {
            egui::Image::new((texture.id(), size))
                .corner_radius(radius)
                .paint_at(ui, image);
        }
        None => {
            let palette = theme::palette(ui.ctx());
            ui.painter().rect_filled(image, radius, palette.bg_field);
        }
    })
}

/// [`thumbnail_button`] with the picture drawn by `paint` into the rect it is given.
pub(super) fn thumbnail_button_with(
    ui: &mut egui::Ui,
    name: &str,
    size: egui::Vec2,
    on: bool,
    modified: bool,
    paint: impl FnOnce(&egui::Ui, egui::Rect),
) -> bool {
    thumbnail_button_labelled(ui, name, name, size, on, modified, paint)
}

/// [`thumbnail_button_with`], named `label` for assistive tools instead of `name`.
pub(super) fn thumbnail_button_labelled(
    ui: &mut egui::Ui,
    name: &str,
    label: &str,
    size: egui::Vec2,
    on: bool,
    modified: bool,
    paint: impl FnOnce(&egui::Ui, egui::Rect),
) -> bool {
    let palette = theme::palette(ui.ctx());
    let caption = theme::CAPTION + 6.0;
    let (rect, response) =
        ui.allocate_exact_size(size + egui::vec2(0.0, caption), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::RadioButton, ui.is_enabled(), on, label)
    });
    let image = egui::Rect::from_min_size(rect.min, size);
    let radius = theme::RADIUS_FIELD;
    paint(ui, image);
    let ring = if on {
        egui::Stroke::new(2.0, palette.gold)
    } else if response.hovered() {
        egui::Stroke::new(1.0, palette.border_strong)
    } else {
        egui::Stroke::new(1.0, palette.border_subtle)
    };
    ui.painter()
        .rect_stroke(image, radius, ring, egui::StrokeKind::Inside);
    if modified {
        prop_widgets::modified_dot(ui, image);
    }
    let text = if on {
        palette.gold_text
    } else {
        palette.text_secondary
    };
    ui.painter().text(
        egui::pos2(image.center().x, image.bottom() + caption / 2.0),
        egui::Align2::CENTER_CENTER,
        name,
        egui::FontId::proportional(theme::CAPTION),
        text,
    );
    response.on_hover_text(name).clicked()
}
