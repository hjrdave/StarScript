//! The Fill finish and texture rows (issue 740): one button per finish (Flat, Grain, Mottled)
//! and per texture, each a thumbnail of it on a sample patch of land in the Landmass's fill
//! colour. Thumbnails are rendered by `starscript_render` on first use and kept as textures, one for
//! each style, fill colour and set of installed packs. Without a GPU (UI tests) the buttons
//! show the names alone.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui;
use eframe::egui_wgpu::RenderState;
use starscript_core::{AssetRef, Color, FillStyle, FillTexture, Grain, Mottle};
use starscript_render::{
    FILL_THUMBNAIL_PIXELS, FillThumbnailer, GpuCapabilities, SpriteStore, Suitability,
};

use super::shore_presets::{thumbnail_button, thumbnail_grid, thumbnail_size};
use crate::theme;

/// The finishes of a Landmass's fill, in the order of the row.
pub(super) const FINISHES: [&str; 3] = ["Flat", "Grain", "Mottled"];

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

/// Lets the finish and texture rows render thumbnails on `render_state`'s device, with
/// textures from `sprites`' packs.
pub(crate) fn install(ctx: &egui::Context, render_state: &RenderState, sprites: SpriteStore) {
    let shared: Shared = Arc::new(Mutex::new(FillThumbnails {
        render_state: render_state.clone(),
        sprites,
        thumbnailer: None,
        made: HashMap::new(),
    }));
    ctx.data_mut(|d| d.insert_temp(store_id(), shared));
}

/// What a thumbnail depends on: the style, the fill colour and, for a texture, the installed
/// packs, so a pack that is installed again is drawn again.
fn key(style: &FillStyle, land: Color, generation: u64) -> String {
    format!("{style:?}/{land:?}/{generation}")
}

/// The thumbnail of `style` on land of colour `land`, rendered now if it is the first time.
/// `None` without a GPU or when it could not be rendered.
fn thumbnail(ctx: &egui::Context, style: &FillStyle, land: Color) -> Option<egui::TextureHandle> {
    let shared: Shared = ctx.data(|d| d.get_temp(store_id()))?;
    let mut store = shared.lock().unwrap_or_else(PoisonError::into_inner);
    let generation = if style.texture.is_some() {
        store.sprites.generation()
    } else {
        0
    };
    let key = key(style, land, generation);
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

/// The finish `style` shows as picked: Mottled if it has a mottle (a style with both, made
/// before the row, shows Mottled), Grain if it has grain, otherwise Flat.
pub(super) fn finish_of(style: &FillStyle) -> usize {
    match (&style.grain, &style.mottle) {
        (_, Some(_)) => 2,
        (Some(_), None) => 1,
        (None, None) => 0,
    }
}

/// What finish `index` of [`FINISHES`] looks like at its defaults, with no texture.
fn finish_sample(index: usize) -> FillStyle {
    FillStyle {
        grain: (index == 1).then_some(Grain::DEFAULT),
        mottle: (index == 2).then_some(Mottle::DEFAULT),
        texture: None,
    }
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

/// The "Finish" caption, then a thumbnail button for each of [`FINISHES`] on land of colour
/// `land`, with `current` ringed. Returns the finish clicked.
pub(super) fn finish_row(ui: &mut egui::Ui, current: usize, land: Color) -> Option<usize> {
    caption(ui, "Finish");
    let size = thumbnail_size(ui, FILL_THUMBNAIL_PIXELS);
    let mut picked = None;
    thumbnail_grid(ui, |ui| {
        for (index, name) in FINISHES.iter().enumerate() {
            let texture = thumbnail(ui.ctx(), &finish_sample(index), land);
            if thumbnail_button(ui, name, texture.as_ref(), size, current == index) {
                picked = Some(index);
            }
        }
    });
    picked
}

/// One choice on the texture row: no texture, or a texture Asset under its name.
pub(super) struct TextureChoice {
    /// The texture, or `None` for none.
    pub(super) asset: Option<AssetRef>,
    /// What the button says.
    pub(super) name: String,
}

/// The "Texture" caption, then a thumbnail button for each of `choices` on land of colour
/// `land`, wrapping onto more rows when there are more than three, with the one whose asset is
/// `current` ringed. A texture's thumbnail is it at the default Amount and Scale over a flat
/// fill. Returns the choice clicked.
pub(super) fn texture_row<'a>(
    ui: &mut egui::Ui,
    choices: &'a [TextureChoice],
    current: Option<&AssetRef>,
    land: Color,
) -> Option<&'a TextureChoice> {
    caption(ui, "Texture");
    let size = thumbnail_size(ui, FILL_THUMBNAIL_PIXELS);
    let mut picked = None;
    thumbnail_grid(ui, |ui| {
        for choice in choices {
            let sample = FillStyle {
                texture: choice.asset.clone().map(FillTexture::new),
                ..FillStyle::FLAT
            };
            let texture = thumbnail(ui.ctx(), &sample, land);
            let on = choice.asset.as_ref() == current;
            if thumbnail_button(ui, &choice.name, texture.as_ref(), size, on) {
                picked = Some(choice);
            }
        }
    });
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_style_with_grain_and_mottle_shows_mottled() {
        let both = FillStyle {
            grain: Some(Grain::DEFAULT),
            mottle: Some(Mottle::DEFAULT),
            texture: None,
        };
        assert_eq!(FINISHES[finish_of(&both)], "Mottled");
        assert_eq!(FINISHES[finish_of(&FillStyle::FLAT)], "Flat");
        assert_eq!(FINISHES[finish_of(&finish_sample(1))], "Grain");
    }

    #[test]
    fn each_finish_sample_is_that_finish_alone() {
        for index in 0..FINISHES.len() {
            let sample = finish_sample(index);
            assert_eq!(finish_of(&sample), index);
            assert!(sample.texture.is_none());
        }
    }
}
