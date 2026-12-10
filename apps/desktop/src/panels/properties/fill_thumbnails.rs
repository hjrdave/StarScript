//! The Fill finish row (issues 740, 915): one button per finish (Flat, Aged), each a
//! thumbnail of it on a sample patch of land in the Landmass's fill color. Thumbnails are
//! rendered by `starscript_render` on first use and kept as textures, one for each style and fill
//! color. Without a GPU (UI tests) the buttons show the names alone.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui;
use eframe::egui_wgpu::RenderState;
use starscript_core::{Color, FillStyle};
use starscript_render::{
    FILL_THUMBNAIL_PIXELS, FillThumbnailer, GpuCapabilities, SpriteStore, Suitability,
};

use super::shore_presets::{thumbnail_button, thumbnail_grid, thumbnail_size};
use crate::theme;

/// The finishes of a Landmass's fill, in the order of the row.
pub(super) const FINISHES: [&str; 2] = ["Flat", "Aged"];

/// Where the thumbnails are kept in egui's memory.
fn store_id() -> egui::Id {
    egui::Id::unique("fill style thumbnails")
}

/// The rendered thumbnails, and what renders more.
struct FillThumbnails {
    render_state: RenderState,
    sprites: SpriteStore,
    /// Made on the first thumbnail asked for.
    thumbnailer: Option<FillThumbnailer>,
    /// By [`key`]. `None` where rendering failed, so it is not tried again every frame.
    made: HashMap<String, Option<egui::TextureHandle>>,
}

type Shared = Arc<Mutex<FillThumbnails>>;

/// Lets the finish row render thumbnails on `render_state`'s device, with textures from
/// `sprites`' packs.
pub(crate) fn install(ctx: &egui::Context, render_state: &RenderState, sprites: SpriteStore) {
    let shared: Shared = Arc::new(Mutex::new(FillThumbnails {
        render_state: render_state.clone(),
        sprites,
        thumbnailer: None,
        made: HashMap::new(),
    }));
    ctx.data_mut(|d| d.insert_temp(store_id(), shared));
}

/// What a thumbnail depends on: the style and the fill color.
fn key(style: &FillStyle, land: Color) -> String {
    format!("{style:?}/{land:?}")
}

/// The thumbnail of `style` on land of color `land`, rendered now if it is the first time.
/// `None` without a GPU or when it could not be rendered.
fn thumbnail(ctx: &egui::Context, style: &FillStyle, land: Color) -> Option<egui::TextureHandle> {
    let shared: Shared = ctx.data(|d| d.get_temp(store_id()))?;
    let mut store = shared.lock().unwrap_or_else(PoisonError::into_inner);
    let key = key(style, land);
    if let Some(made) = store.made.get(&key) {
        return made.clone();
    }
    let made = render(&mut store, ctx, style, land, &key);
    store.made.insert(key, made.clone());
    made
}

fn render(
    store: &mut FillThumbnails,
    ctx: &egui::Context,
    style: &FillStyle,
    land: Color,
    key: &str,
) -> Option<egui::TextureHandle> {
    let FillThumbnails {
        render_state,
        sprites,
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
            thumbnailer.insert(FillThumbnailer::new(
                &render_state.device,
                capabilities,
                sprites.clone(),
            ))
        }
    };
    let image = thumbnailer
        .render(&render_state.device, &render_state.queue, style, land)
        .ok()?;
    let size = [image.width as usize, image.height as usize];
    let pixels = egui::ColorImage::from_rgba_unmultiplied(size, &image.pixels);
    Some(ctx.load_texture(key, pixels, egui::TextureOptions::LINEAR))
}

/// The finish `style` shows as picked: Aged if it has a mottle, otherwise Flat. A style
/// from before issue 915 with grain or a texture but no mottle shows Flat, and a mottle
/// saved before Aged replaced Mottled shows Aged.
pub(super) fn finish_of(style: &FillStyle) -> usize {
    usize::from(style.mottle.is_some())
}

/// What finish `index` of [`FINISHES`] looks like at its defaults: Flat is the plain color,
/// Aged its cloudy mottle and grain.
pub(super) fn finish_sample(index: usize) -> FillStyle {
    if index == 1 {
        FillStyle::AGED
    } else {
        FillStyle::FLAT
    }
}

/// Whether `style` was changed since its finish was picked: it no longer equals that
/// finish's [`finish_sample`].
pub(super) fn fill_modified(style: &FillStyle) -> bool {
    *style != finish_sample(finish_of(style))
}

/// A caption over a row of thumbnails.
fn caption(ui: &mut egui::Ui, text: &str) {
    let palette = theme::palette(ui.ctx());
    ui.label(
        egui::RichText::new(text)
            .size(theme::CAPTION)
            .color(palette.text_secondary),
    );
}

/// With `captioned` the "Finish" caption, then a thumbnail button for each of [`FINISHES`] on
/// land of color `land`, with `current` ringed, and with the pencil when `modified`. A Fill
/// tab's "Finish" heading already names the row, so it has no caption. Returns the finish
/// clicked.
pub(super) fn finish_row(
    ui: &mut egui::Ui,
    current: usize,
    land: Color,
    modified: bool,
    captioned: bool,
) -> Option<usize> {
    if captioned {
        caption(ui, "Finish");
    }
    let size = thumbnail_size(ui, FILL_THUMBNAIL_PIXELS);
    let mut picked = None;
    thumbnail_grid(ui, |ui| {
        for (index, name) in FINISHES.iter().enumerate() {
            let texture = thumbnail(ui.ctx(), &finish_sample(index), land);
            let on = current == index;
            if thumbnail_button(ui, name, texture.as_ref(), size, on, on && modified) {
                picked = Some(index);
            }
        }
    });
    picked
}

#[cfg(test)]
mod tests {
    use super::*;
    use starscript_core::Mottle;

    #[test]
    fn a_mottle_shows_aged() {
        use starscript_core::{FillTexture, Grain};
        let both = FillStyle {
            grain: Some(Grain::DEFAULT),
            mottle: Some(Mottle::DEFAULT),
            texture: None,
        };
        assert_eq!(FINISHES[finish_of(&both)], "Aged");
        assert_eq!(FINISHES[finish_of(&FillStyle::FLAT)], "Flat");
        assert_eq!(FINISHES[finish_of(&FillStyle::LANDMASS_DEFAULT)], "Aged");
        // A mottle alone, saved when the finish was Mottled, shows Aged.
        let mottle = FillStyle {
            mottle: Some(Mottle::DEFAULT),
            ..FillStyle::FLAT
        };
        assert_eq!(FINISHES[finish_of(&mottle)], "Aged");
        // Grain or a texture without a mottle, from before the row lost them, shows Flat.
        let grain = FillStyle {
            grain: Some(Grain::DEFAULT),
            ..FillStyle::FLAT
        };
        let texture = FillStyle {
            texture: Some(FillTexture::new("pack/sand".parse().unwrap())),
            ..FillStyle::FLAT
        };
        assert_eq!(FINISHES[finish_of(&grain)], "Flat");
        assert_eq!(FINISHES[finish_of(&texture)], "Flat");
    }

    #[test]
    fn each_finish_sample_is_that_finish() {
        for index in 0..FINISHES.len() {
            assert_eq!(finish_of(&finish_sample(index)), index);
        }
        assert_eq!(finish_sample(0), FillStyle::FLAT);
        assert_eq!(finish_sample(1), FillStyle::AGED);
    }
}
