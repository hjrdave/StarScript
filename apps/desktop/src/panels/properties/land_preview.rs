//! The land preview of the Land Brush panel (issue 756): the Landmass being painted, drawn on
//! a sample coast with its fill colour, Fill style and Shore style. Rendered by `starscript_render`
//! when the look changes, not every frame, and only the latest is kept. Without a GPU (UI
//! tests) an empty frame stands in for it.

use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui;
use eframe::egui_wgpu::RenderState;
use starscript_render::{
    GpuCapabilities, LandLook, LandThumbnailer, SHORE_THUMBNAIL_SIZE, SpriteStore, Suitability,
};

use crate::theme;

/// Where the preview is kept in egui's memory.
fn store_id() -> egui::Id {
    egui::Id::unique("land preview")
}

/// The latest preview, and what renders the next.
struct LandPreview {
    render_state: RenderState,
    sprites: SpriteStore,
    /// Made on the first preview asked for.
    thumbnailer: Option<LandThumbnailer>,
    /// The look last rendered, and its texture: `None` where rendering failed, so it is not
    /// tried again every frame.
    made: Option<(LandLook, Option<egui::TextureHandle>)>,
}

type Shared = Arc<Mutex<LandPreview>>;

/// Lets the Land Brush panel render previews on `render_state`'s device, with textures from
/// `sprites`' packs.
pub(crate) fn install(ctx: &egui::Context, render_state: &RenderState, sprites: SpriteStore) {
    let shared: Shared = Arc::new(Mutex::new(LandPreview {
        render_state: render_state.clone(),
        sprites,
        thumbnailer: None,
        made: None,
    }));
    ctx.data_mut(|d| d.insert_temp(store_id(), shared));
}

/// The preview of `look`, rendered now if it changed. `None` without a GPU or when it could
/// not be rendered.
fn texture(ctx: &egui::Context, look: &LandLook) -> Option<egui::TextureHandle> {
    let shared: Shared = ctx.data(|d| d.get_temp(store_id()))?;
    let mut store = shared.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((made, texture)) = &store.made
        && made == look
    {
        return texture.clone();
    }
    let texture = render(&mut store, ctx, look);
    store.made = Some((look.clone(), texture.clone()));
    texture
}

fn render(
    store: &mut LandPreview,
    ctx: &egui::Context,
    look: &LandLook,
) -> Option<egui::TextureHandle> {
    let LandPreview {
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
            thumbnailer.insert(LandThumbnailer::new(
                &render_state.device,
                capabilities,
                sprites.clone(),
            ))
        }
    };
    let image = thumbnailer
        .render(&render_state.device, &render_state.queue, look)
        .ok()?;
    let size = [image.width as usize, image.height as usize];
    let pixels = egui::ColorImage::from_rgba_unmultiplied(size, &image.pixels);
    // The same name each time, so the texture is replaced, not added to.
    Some(ctx.load_texture("land preview", pixels, egui::TextureOptions::LINEAR))
}

/// The preview of `look`, the width of the panel.
pub(super) fn show(ui: &mut egui::Ui, look: &LandLook) {
    let palette = theme::palette(ui.ctx());
    let [w, h] = SHORE_THUMBNAIL_SIZE.map(|n| n as f32);
    let width = ui.available_width();
    let size = egui::vec2(width, width * h / w);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Unknown, ui.is_enabled(), "Land preview")
    });
    let radius = theme::RADIUS_FIELD;
    match texture(ui.ctx(), look) {
        Some(texture) => {
            egui::Image::new((texture.id(), size))
                .corner_radius(radius)
                .paint_at(ui, rect);
        }
        None => {
            ui.painter().rect_filled(rect, radius, palette.bg_field);
        }
    }
    ui.painter().rect_stroke(
        rect,
        radius,
        egui::Stroke::new(1.0, palette.border_subtle),
        egui::StrokeKind::Inside,
    );
}
