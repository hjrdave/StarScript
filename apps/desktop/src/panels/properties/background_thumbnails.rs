//! The Background template row (issue 929): one button per template, each a thumbnail of its
//! Background on a Canvas of its own. Thumbnails are rendered by `starscript_render` on first
//! use and kept as textures, one for each Background. Without a GPU (UI tests) the buttons are
//! swatches of the water colour instead.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui;
use eframe::egui_wgpu::RenderState;
use starscript_core::Background;
use starscript_render::{BackgroundThumbnailer, GpuCapabilities, SpriteStore, Suitability};

/// Where the thumbnails are kept in egui's memory.
fn store_id() -> egui::Id {
    egui::Id::unique("background thumbnails")
}

/// The rendered thumbnails, and what renders more.
struct BackgroundThumbnails {
    render_state: RenderState,
    sprites: SpriteStore,
    /// Made on the first thumbnail asked for.
    thumbnailer: Option<BackgroundThumbnailer>,
    /// By [`key`]. `None` where rendering failed, so it is not tried again every frame.
    made: HashMap<String, Option<egui::TextureHandle>>,
}

type Shared = Arc<Mutex<BackgroundThumbnails>>;

/// Lets the template row render thumbnails on `render_state`'s device, with images from
/// `sprites`' packs.
pub(crate) fn install(ctx: &egui::Context, render_state: &RenderState, sprites: SpriteStore) {
    let shared: Shared = Arc::new(Mutex::new(BackgroundThumbnails {
        render_state: render_state.clone(),
        sprites,
        thumbnailer: None,
        made: HashMap::new(),
    }));
    ctx.data_mut(|d| d.insert_temp(store_id(), shared));
}

/// What a thumbnail depends on: the whole Background, its texture seed included.
fn key(background: &Background) -> String {
    format!("{background:?}")
}

/// The thumbnail of `background`, rendered now if it is the first time. `None` without a GPU
/// or when it could not be rendered.
pub(super) fn thumbnail(
    ctx: &egui::Context,
    background: &Background,
) -> Option<egui::TextureHandle> {
    let shared: Shared = ctx.data(|d| d.get_temp(store_id()))?;
    let mut store = shared.lock().unwrap_or_else(PoisonError::into_inner);
    let key = key(background);
    if let Some(made) = store.made.get(&key) {
        return made.clone();
    }
    let made = render(&mut store, ctx, background, &key);
    store.made.insert(key, made.clone());
    made
}

fn render(
    store: &mut BackgroundThumbnails,
    ctx: &egui::Context,
    background: &Background,
    key: &str,
) -> Option<egui::TextureHandle> {
    let BackgroundThumbnails {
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
            thumbnailer.insert(BackgroundThumbnailer::new(
                &render_state.device,
                capabilities,
                sprites.clone(),
            ))
        }
    };
    let image = thumbnailer
        .render(&render_state.device, &render_state.queue, background)
        .ok()?;
    let size = [image.width as usize, image.height as usize];
    let pixels = egui::ColorImage::from_rgba_unmultiplied(size, &image.pixels);
    Some(ctx.load_texture(key, pixels, egui::TextureOptions::LINEAR))
}
