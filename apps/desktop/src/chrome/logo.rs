//! The StarScript logo (`packaging/StarScript_Logo.svg`), shown on Home, the Credits screen and
//! the top of the sidebar rail,
//! and the window icon, which is the app icon tile (`packaging/StarScript_AppIcon.svg`). Rasterised with resvg on first use, like the UI icons.

use eframe::egui;
use starscript_render::raster::{Art, Raster};

const SVG: &[u8] = include_bytes!("../../packaging/StarScript_Logo.svg");

/// Side of the window icon in pixels; the OS scales it for title bars and taskbars.
const WINDOW_ICON_SIDE: u32 = 256;

/// The app icon (`packaging/StarScript_AppIcon.svg`): the logo on a rounded-square tile.
const APP_ICON_SVG: &[u8] = include_bytes!("../../packaging/StarScript_AppIcon.svg");

/// The logo rasterised `height` pixels tall, as premultiplied RGBA8.
fn raster(height: u32) -> Option<Raster> {
    let art = Art::from_svg(SVG).ok()?;
    let [width, art_height] = art.size();
    Some(art.rasterise((height as f32 * width / art_height).round() as u32))
}

/// The window icon: the app icon tile, the same art as the packaged icons.
pub(crate) fn window_icon() -> Option<egui::IconData> {
    let tile = Art::from_svg(APP_ICON_SVG)
        .ok()?
        .rasterise(WINDOW_ICON_SIDE);
    Some(egui::IconData {
        rgba: tile.unpremultiplied(),
        width: tile.width,
        height: tile.height,
    })
}

/// Draws the logo `height` points tall, at the current pixel density.
pub(crate) fn show(ui: &mut egui::Ui, height: f32) -> egui::Response {
    let texture = texture(ui.ctx(), height);
    let size = texture.size_vec2() / ui.ctx().pixels_per_point();
    ui.add(egui::Image::new((texture.id(), size)))
}

/// Paints the logo centered in `rect`, as tall as `rect` is high, without taking layout space.
pub(crate) fn paint(ui: &egui::Ui, rect: egui::Rect) {
    let texture = texture(ui.ctx(), rect.height());
    let size = texture.size_vec2() / ui.ctx().pixels_per_point();
    let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    ui.painter().image(
        texture.id(),
        egui::Rect::from_center_size(rect.center(), size),
        uv,
        egui::Color32::WHITE,
    );
}

/// The logo's texture, `height` points tall at the current pixel density. Kept per size, so the
/// Home logo and the rail logo don't rasterise each other's size every frame.
fn texture(ctx: &egui::Context, height: f32) -> egui::TextureHandle {
    let ppp = ctx.pixels_per_point();
    let pixels = (height * ppp).round().max(1.0) as u32;
    let id = egui::Id::unique("starscript-logo").with(pixels);
    if let Some(texture) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return texture;
    }
    let image = raster(pixels).map_or_else(
        || egui::ColorImage::filled([1, 1], egui::Color32::TRANSPARENT),
        |r| {
            egui::ColorImage::from_rgba_premultiplied(
                [r.width as usize, r.height as usize],
                &r.pixels,
            )
        },
    );
    let texture = ctx.load_texture("logo", image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_icon_is_the_tile() {
        let icon = window_icon().unwrap();
        assert_eq!(
            (icon.width, icon.height),
            (WINDOW_ICON_SIDE, WINDOW_ICON_SIDE)
        );
        assert_eq!(icon.rgba.len(), (icon.width * icon.height * 4) as usize);
        let alpha = |x: u32, y: u32| icon.rgba[((y * icon.width + x) * 4 + 3) as usize];
        // Outside the tile's rounded corner is transparent; the tile and the mark are opaque.
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(icon.width - 1, icon.height - 1), 0);
        assert_eq!(alpha(icon.width / 2, icon.height / 2), 255);
        assert_eq!(alpha(icon.width / 4, icon.height / 4), 255);
    }

    #[test]
    fn logo_raster_is_as_tall_as_asked_and_square() {
        let r = raster(64).unwrap();
        assert_eq!(r.height, 64);
        assert_eq!(r.width, r.height);
    }

    /// The logo's purple comes from `<style>` classes and gradients that inherit their stops
    /// through `xlink:href`, which resvg has to follow (#791).
    #[test]
    fn logo_draws_its_purple_gradient() {
        let r = raster(128).unwrap();
        let purple = r.pixels.chunks_exact(4).filter(|p| {
            let [red, green, blue, alpha] = [p[0], p[1], p[2], p[3]];
            alpha == 255 && blue > green + 30 && red > green
        });
        assert!(
            purple.count() > 500,
            "the mark is drawn in its purple gradient"
        );
    }
}
