//! Fill style thumbnails (issue 740): a small render of a Fill style on a sample patch of land,
//! for the finish and texture rows in Properties. As with the Shore thumbnails, the sample is a
//! Map of its own, built through Commands and drawn by the same renderer as the Canvas.

use starscript_core::{
    Canvas, Color, Command, DistanceUnit, ExecuteError, FillStyle, History, HistoryError, Id, Map,
    MultiPolygon, Polygon, RoughnessCache, Scale,
};
use thiserror::Error;

use crate::{
    CanvasRenderer, CanvasScene, Fonts, GpuCapabilities, MapScene, ReadbackError, RgbaImage,
    SpriteStore, View,
};

/// A thumbnail's pixels, the shape of a Shore thumbnail.
pub const FILL_THUMBNAIL_PIXELS: [u32; 2] = [224, 144];

/// The sample Canvas for `style`, in Canvas units. One pixel a unit, so a default grain speck
/// (2 units) is two pixels; finer, and the renderer smooths it away. A style with a mottle is
/// seen from twice as far, so about three default patches (150 units) fit across; closer, and
/// one patch fills the thumbnail and reads as a flat fill.
pub fn fill_sample_size(style: &FillStyle) -> [u32; 2] {
    let zoom_out = if style.mottle.is_some() { 2 } else { 1 };
    FILL_THUMBNAIL_PIXELS.map(|n| n * zoom_out)
}

/// How far the sample land goes past each edge of the Canvas, so its coast, Shore and Roughness
/// are out of sight and only the fill shows.
const MARGIN: f64 = 400.0;

/// Why a thumbnail could not be made.
#[derive(Debug, Error)]
pub enum FillThumbnailError {
    /// The sample Map refused a Command, such as a Fill style that is out of range.
    #[error("the sample land could not be built")]
    Sample(#[from] ExecuteError),
    /// The sample Map's Undo step could not be opened or closed.
    #[error("the sample land could not be built")]
    History(#[from] HistoryError),
    /// The pixels could not be read back.
    #[error(transparent)]
    Readback(#[from] ReadbackError),
}

/// The sample Map for `style`: one Landmass filled with `land`, covering the whole Canvas of
/// [`fill_sample_size`].
pub fn fill_sample_map(style: &FillStyle, land: Color) -> Result<Map, FillThumbnailError> {
    let [width, height] = fill_sample_size(style);
    let mut map = Map::new(Canvas::new(
        width,
        height,
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    let [w, h] = [width, height].map(f64::from);
    let group = Id::new();
    let patch = Id::new();
    let commands = [
        Command::CreateEmptyGroup {
            id: group,
            parent: None,
            index: None,
            name: "Sample".into(),
        },
        Command::CreateLandmass {
            id: patch,
            parent: Some(group),
            index: None,
            geometry: MultiPolygon(vec![Polygon {
                exterior: vec![
                    [-MARGIN, -MARGIN],
                    [w + MARGIN, -MARGIN],
                    [w + MARGIN, h + MARGIN],
                    [-MARGIN, h + MARGIN],
                ],
                holes: vec![],
            }]),
            fill: Some(land),
        },
        Command::SetFillStyle {
            ids: vec![patch],
            style: Some(style.clone()),
        },
    ];
    // A Map changes only through Commands (ADR 0004), so the sample is built as one Undo step.
    let mut history = History::default();
    history.begin("Sample land", Vec::new())?;
    for command in &commands {
        history.execute(&mut map, command)?;
    }
    history.commit(Vec::new())?;
    Ok(map)
}

/// Draws thumbnails with a Canvas renderer of its own, so the screen's is left alone.
pub struct FillThumbnailer {
    renderer: CanvasRenderer,
    scene: MapScene,
    roughness: RoughnessCache,
}

impl FillThumbnailer {
    /// A thumbnailer on `device`, with textures from `sprites`' packs.
    pub fn new(device: &wgpu::Device, capabilities: GpuCapabilities, sprites: SpriteStore) -> Self {
        let mut renderer = CanvasRenderer::new(device, capabilities);
        renderer.set_sprites(sprites);
        Self {
            renderer,
            scene: MapScene::new(Fonts::bundled()),
            roughness: RoughnessCache::new(),
        }
    }

    /// `style` on the sample land, filled with `land`: [`FILL_THUMBNAIL_PIXELS`].
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        style: &FillStyle,
        land: Color,
    ) -> Result<RgbaImage, FillThumbnailError> {
        let map = fill_sample_map(style, land)?;
        // Every ring is computed now: a thumbnail is drawn once and kept.
        let content = self.scene.complete_content(&map, &mut self.roughness);
        let scene = CanvasScene::new(map.canvas()).with_content(content);
        let [width, height] = FILL_THUMBNAIL_PIXELS;
        let view = View::whole_canvas(scene.canvas_size, width.max(height));
        Ok(crate::render_to_image(
            device,
            queue,
            &mut self.renderer,
            &scene,
            &view,
        )?)
    }
}
