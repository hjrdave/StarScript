//! Land thumbnails (issue 756): the Landmass the Land Brush paints into, drawn on the Shore
//! sample coast with its own fill colour, Fill style and Shore style, so the panel shows what
//! the land looks like while it is edited.

use starscript_core::{
    Background, Canvas, Color, Command, DistanceUnit, FillStyle, History, Id, Map, MultiPolygon,
    RoughnessCache, Scale, ShoreStyle,
};

use crate::shore_thumbnail::coast;
use crate::{
    CanvasRenderer, CanvasScene, Fonts, GpuCapabilities, MapScene, RgbaImage,
    SHORE_THUMBNAIL_SCALE, SHORE_THUMBNAIL_SIZE, ShoreThumbnailError, SpriteStore, View,
};

/// How a Landmass looks: what a land thumbnail depends on, with the ocean beside it.
#[derive(Clone, PartialEq, Debug)]
pub struct LandLook {
    /// The fill colour.
    pub fill: Color,
    /// The grain, mottle and texture over the fill.
    pub fill_style: FillStyle,
    /// The Shore style.
    pub shore: ShoreStyle,
    /// The Map's ocean.
    pub background: Background,
}

impl LandLook {
    /// How Landmass `id` of `map` looks, with its own settings or the Map defaults it follows.
    /// `None` if `id` is not a Landmass.
    pub fn of(map: &Map, id: Id) -> Option<Self> {
        let starscript_core::Node::Object(object) = map.node(id)? else {
            return None;
        };
        let starscript_core::ObjectKind::Landmass(landmass) = &object.kind else {
            return None;
        };
        Some(Self {
            fill: landmass.fill,
            fill_style: map.fill_style(id),
            shore: map.shore(id)?.clone(),
            background: map.canvas().background.clone(),
        })
    }
}

/// The sample Map for `look`: the Shore sample coast, with land on the left in `look`'s fill,
/// Fill style and Shore style, and the ocean on the right.
pub fn land_sample_map(look: &LandLook) -> Result<Map, ShoreThumbnailError> {
    let [width, height] = SHORE_THUMBNAIL_SIZE;
    let mut canvas = Canvas::new(width, height, Scale::new(1.0, DistanceUnit::Miles));
    canvas.background = look.background.clone();
    let mut map = Map::new(canvas);
    let group = Id::new();
    let land = Id::new();
    let commands = [
        Command::CreateEmptyGroup {
            id: group,
            parent: None,
            index: None,
            name: "Sample".into(),
        },
        Command::CreateLandmass {
            id: land,
            parent: Some(group),
            index: None,
            geometry: MultiPolygon(vec![coast()]),
            fill: Some(look.fill),
        },
        Command::SetFillStyle {
            ids: vec![land],
            style: Some(look.fill_style.clone()),
        },
        Command::SetShore {
            ids: vec![land],
            shore: Some(look.shore.clone()),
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

/// Draws land thumbnails with a Canvas renderer of its own, so the screen's is left alone.
pub struct LandThumbnailer {
    renderer: CanvasRenderer,
    scene: MapScene,
    roughness: RoughnessCache,
}

impl LandThumbnailer {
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

    /// `look` on the sample coast: [`SHORE_THUMBNAIL_SIZE`] times [`SHORE_THUMBNAIL_SCALE`]
    /// pixels.
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        look: &LandLook,
    ) -> Result<RgbaImage, ShoreThumbnailError> {
        let map = land_sample_map(look)?;
        // Each look is a new sample, so the last one's rings are not kept.
        self.roughness = RoughnessCache::new();
        let content = self.scene.complete_content(&map, &mut self.roughness);
        let scene = CanvasScene::new(map.canvas()).with_content(content);
        let [width, height] = SHORE_THUMBNAIL_SIZE;
        let longest = width.max(height) * SHORE_THUMBNAIL_SCALE;
        let view = View::whole_canvas(scene.canvas_size, longest);
        Ok(crate::render_to_image(
            device,
            queue,
            &mut self.renderer,
            &scene,
            &view,
        )?)
    }
}
