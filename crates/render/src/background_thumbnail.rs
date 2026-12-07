//! Background thumbnails (issue 929): a small render of a template's Background on a Canvas of
//! its own, for the template row in the Map's Properties. As with the Fill and Shore
//! thumbnails, the sample is a Map built through Commands and drawn by the same renderer as the
//! Canvas, so a thumbnail shows the texture the template draws.

use starscript_core::{
    Background, BackgroundStyle, Canvas, Command, DistanceUnit, ExecuteError, History,
    HistoryError, Map, RoughnessCache, Scale,
};
use thiserror::Error;

use crate::{
    CanvasRenderer, CanvasScene, Fonts, GpuCapabilities, MapScene, ReadbackError, RgbaImage,
    SpriteStore, View,
};

/// A thumbnail's pixels, the shape of a Fill thumbnail.
pub const BACKGROUND_THUMBNAIL_PIXELS: [u32; 2] = [224, 144];

/// About how many of the texture's widest features fit across a thumbnail.
const FEATURES: f64 = 3.0;

/// The fewest and most Canvas units a thumbnail pixel stands for. Nearer than the fewest, the
/// grain is all there is to see; farther than the most, it smooths to nothing.
const ZOOM_OUT: (f64, f64) = (4.0, 10.0);

/// How many pixels long a wave mark is drawn at the least: shorter, and the marks blur into a
/// pattern of dots.
const WAVE_PIXELS: f64 = 10.0;

/// The width of the texture's widest feature at scale 1, in Canvas units, by style: the stain
/// field of the mottled style, the washes of the paper style and the clouds, as `ocean.wgsl`
/// draws them.
fn feature_width(style: BackgroundStyle) -> f64 {
    match style {
        BackgroundStyle::Mottled => 700.0,
        BackgroundStyle::Paper => 650.0,
        BackgroundStyle::Clouds => 666.0,
    }
}

/// The sample Canvas for `background`, in Canvas units, a whole multiple of
/// [`BACKGROUND_THUMBNAIL_PIXELS`]. It is seen from far enough that a few of the texture's
/// widest features (stains, washes or clouds) fit across, and the paper grain shows at least
/// as a tone; closer, and one wash fills the thumbnail and reads as a flat colour. Wave marks
/// keep it close enough that a mark is still a mark. The vignette is a share of the Canvas, so
/// it frames the thumbnail as it frames a Map.
pub fn background_sample_size(background: &Background) -> [u32; 2] {
    let texture = &background.texture;
    let [width, _] = BACKGROUND_THUMBNAIL_PIXELS;
    let wide =
        feature_width(texture.style) * f64::from(texture.scale) * FEATURES / f64::from(width);
    let (fewest, most) = ZOOM_OUT;
    let most = background.waves.as_ref().map_or(most, |waves| {
        most.min(f64::from(waves.length) / WAVE_PIXELS)
    });
    // `min` passes over a NaN, so a scale that is not a number gives the most.
    let zoom_out = wide.min(most).max(fewest).ceil() as u32;
    BACKGROUND_THUMBNAIL_PIXELS.map(|n| n * zoom_out)
}

/// Why a thumbnail could not be made.
#[derive(Debug, Error)]
pub enum BackgroundThumbnailError {
    /// The sample Map refused the Background, such as one that is out of range.
    #[error("the sample Canvas could not be built")]
    Sample(#[from] ExecuteError),
    /// The sample Map's Undo step could not be opened or closed.
    #[error("the sample Canvas could not be built")]
    History(#[from] HistoryError),
    /// The pixels could not be read back.
    #[error(transparent)]
    Readback(#[from] ReadbackError),
}

/// The sample Map for `background`: an empty Canvas of [`background_sample_size`] with it.
pub fn background_sample_map(background: &Background) -> Result<Map, BackgroundThumbnailError> {
    let [width, height] = background_sample_size(background);
    let mut map = Map::new(Canvas::new(
        width,
        height,
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    // A Map changes only through Commands (ADR 0004), so the sample is built as one Undo step.
    let mut history = History::default();
    history.begin("Sample background", Vec::new())?;
    history.execute(
        &mut map,
        &Command::SetBackground {
            background: background.clone(),
        },
    )?;
    history.commit(Vec::new())?;
    Ok(map)
}

/// Draws thumbnails with a Canvas renderer of its own, so the screen's is left alone.
pub struct BackgroundThumbnailer {
    renderer: CanvasRenderer,
    scene: MapScene,
    roughness: RoughnessCache,
}

impl BackgroundThumbnailer {
    /// A thumbnailer on `device`, with images from `sprites`' packs.
    pub fn new(device: &wgpu::Device, capabilities: GpuCapabilities, sprites: SpriteStore) -> Self {
        let mut renderer = CanvasRenderer::new(device, capabilities);
        renderer.set_sprites(sprites);
        Self {
            renderer,
            scene: MapScene::new(Fonts::bundled()),
            roughness: RoughnessCache::new(),
        }
    }

    /// `background` on the sample Canvas: [`BACKGROUND_THUMBNAIL_PIXELS`].
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        background: &Background,
    ) -> Result<RgbaImage, BackgroundThumbnailError> {
        let map = background_sample_map(background)?;
        let content = self.scene.complete_content(&map, &mut self.roughness);
        let scene = CanvasScene::new(map.canvas()).with_content(content);
        let [width, height] = BACKGROUND_THUMBNAIL_PIXELS;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sample_keeps_the_thumbnail_shape_at_a_few_washes() {
        let mut background = Background::default();
        for (style, scale) in [
            (BackgroundStyle::Mottled, 1.0),
            (BackgroundStyle::Mottled, 1.2),
            (BackgroundStyle::Paper, 1.0),
            (BackgroundStyle::Clouds, 3.55),
            (BackgroundStyle::Clouds, f32::NAN),
        ] {
            background.texture.style = style;
            background.texture.scale = scale;
            let [width, height] = background_sample_size(&background);
            let [w, h] = BACKGROUND_THUMBNAIL_PIXELS;
            assert_eq!(width % w, 0, "{style:?} at {scale}");
            assert_eq!(width * h, height * w, "{style:?} at {scale}");
            let zoom_out = f64::from(width / w);
            assert!((ZOOM_OUT.0..=ZOOM_OUT.1).contains(&zoom_out));
        }
    }
}
