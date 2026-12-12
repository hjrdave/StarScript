//! What the Canvas renderer draws: the boards' backdrops and the Map's Objects.

use std::ops::Range;
use std::sync::Arc;

use crate::color::Color;
use crate::stamp::PlacedStamp;
use crate::vector::VectorGroup;

/// The ocean: a background fill plus a texture over it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Backdrop {
    pub water: Color,
    /// How strongly the ocean texture lightens and darkens the water, from 0 to 1. At 0 the
    /// water is flat.
    pub texture_strength: f32,
    /// Stretches the texture's noise; 1 is the default size.
    pub texture_scale: f32,
    /// The color the texture lightens towards.
    pub texture_light: Color,
    /// The color the texture darkens towards.
    pub texture_dark: Color,
    /// How strongly a fine paper speckle shows, from 0 to 1.
    pub grain: f32,
    /// The width of one speck, in Canvas units.
    pub grain_size: f32,
    /// How strongly the edges are tinted towards `vignette_color`, from 0 to 1.
    pub vignette: f32,
    /// The color the edges are tinted towards.
    pub vignette_color: Color,
    /// How far in the tint reaches, as a share of the board's width and height.
    pub vignette_width: f32,
    /// How strongly faint stain lines show, from 0 to 1.
    pub stains: f32,
    /// Mottled water, or aged or cloudy paper drawn from the same settings.
    pub style: starscript_core::BackgroundStyle,
    /// Picks which sheet of noise the texture draws.
    pub seed: u32,
    /// In the clouds style, how much each finer octave of the clouds keeps.
    pub cloud_detail: f32,
    /// In the clouds style, how far the clouds push away from the water color.
    pub cloud_coverage: f32,
    /// In the clouds style, how much heavier the vignette is in the corners.
    pub vignette_corners: f32,
    /// In the clouds style, how much the vignette follows the clouds.
    pub vignette_mottle: f32,
    /// Rows of small wave marks over the water, if any.
    pub waves: Option<Waves>,
}

/// The wave marks of a [`Backdrop`]: [`starscript_core::WaveMarks`] without the fields this
/// version keeps unread, so a backdrop stays `Copy`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Waves {
    /// The color of the marks.
    pub color: Color,
    /// How strongly the marks show, from 0 to 1.
    pub opacity: f32,
    /// The distance between marks along a row, then between rows, in Canvas units.
    pub spacing: [f32; 2],
    /// The length of one mark, in Canvas units.
    pub length: f32,
    /// How far a mark rises and falls, in Canvas units.
    pub height: f32,
    /// How many crests a mark has.
    pub humps: f32,
    /// The stroke width, in Canvas units.
    pub line_width: f32,
    /// How far each mark strays from its place in the grid, from 0 to 1.
    pub jitter: f32,
    /// How far every other row is shifted along, as a share of the spacing along a row.
    pub stagger: f32,
    /// The share of marks that get a second mark just above or below, from 0 to 1.
    pub pairs: f32,
}

impl From<&starscript_core::WaveMarks> for Waves {
    fn from(waves: &starscript_core::WaveMarks) -> Self {
        Self {
            color: waves.color,
            opacity: waves.opacity,
            spacing: waves.spacing,
            length: waves.length,
            height: waves.height,
            humps: waves.humps,
            line_width: waves.line_width,
            jitter: waves.jitter,
            stagger: waves.stagger,
            pairs: waves.pairs,
        }
    }
}

impl Default for Backdrop {
    fn default() -> Self {
        Self::from(&starscript_core::Background::default())
    }
}

impl From<&starscript_core::Background> for Backdrop {
    fn from(background: &starscript_core::Background) -> Self {
        let texture = &background.texture;
        Self {
            water: background.water,
            texture_strength: texture.strength,
            texture_scale: texture.scale,
            texture_light: texture.light,
            texture_dark: texture.dark,
            grain: texture.grain,
            grain_size: texture.grain_size,
            vignette: texture.vignette,
            vignette_color: texture.vignette_color,
            vignette_width: texture.vignette_width,
            stains: texture.stains,
            style: texture.style,
            seed: texture.seed,
            cloud_detail: texture.cloud_detail,
            cloud_coverage: texture.cloud_coverage,
            vignette_corners: texture.vignette_corners,
            vignette_mottle: texture.vignette_mottle,
            waves: background.waves.as_ref().map(Waves::from),
        }
    }
}

/// A board of the scene besides the Canvas: an Artboard's rectangle and background.
#[derive(Clone, PartialEq, Debug)]
pub struct BoardArea {
    /// Size in Canvas units.
    pub size: [f64; 2],
    /// The top-left corner in workspace coordinates.
    pub origin: [f64; 2],
    pub backdrop: Backdrop,
}

impl From<&starscript_core::Canvas> for BoardArea {
    fn from(board: &starscript_core::Canvas) -> Self {
        Self {
            size: [f64::from(board.width), f64::from(board.height)],
            origin: board.origin,
            backdrop: Backdrop::from(&board.background),
        }
    }
}

/// The Map's Objects: vector groups, first drawn lowest, with Stamps placed among them, as
/// [`MapScene`](crate::MapScene) builds them. Two are equal only if they are the same build
/// (or both empty), so comparing scenes every frame stays cheap.
#[derive(Clone, Debug, Default)]
pub struct Content {
    groups: Arc<[VectorGroup]>,
    stamps: Arc<[PlacedStamp]>,
    clips: Arc<[ClipScope]>,
}

/// A stretch of the content that shows only inside a shape, as a Group clipped to a Landmass
/// does. Scopes are disjoint and in draw order.
#[derive(Clone, Debug, Default)]
pub struct ClipScope {
    /// The vector groups it clips. Stamps join it by their [`PlacedStamp::clip`].
    pub groups: Range<usize>,
    /// Fills of the Landmass the scope is clipped to.
    pub land: Vec<VectorGroup>,
    /// Fills of the Lakes over the Landmass, cut out of it.
    pub holes: Vec<VectorGroup>,
}

impl Content {
    pub fn new(groups: Vec<VectorGroup>) -> Self {
        Self::with_stamps(groups, Vec::new())
    }

    /// `stamps` must be in draw order: their `after` values never decrease, and none exceeds
    /// the number of groups.
    pub fn with_stamps(groups: Vec<VectorGroup>, stamps: Vec<PlacedStamp>) -> Self {
        Self::with_clips(groups, stamps, Vec::new())
    }

    /// `clips` must be disjoint and in order, inside the groups, and each Stamp's `clip` must
    /// index one.
    pub fn with_clips(
        groups: Vec<VectorGroup>,
        stamps: Vec<PlacedStamp>,
        clips: Vec<ClipScope>,
    ) -> Self {
        debug_assert!(stamps.windows(2).all(|pair| pair[0].after <= pair[1].after));
        debug_assert!(stamps.iter().all(|stamp| stamp.after <= groups.len()));
        debug_assert!(
            stamps
                .iter()
                .all(|s| s.clip.is_none_or(|c| c < clips.len()))
        );
        debug_assert!(
            clips
                .windows(2)
                .all(|pair| pair[0].groups.end <= pair[1].groups.start)
        );
        debug_assert!(clips.iter().all(|clip| clip.groups.end <= groups.len()));
        Self {
            groups: groups.into(),
            stamps: stamps.into(),
            clips: clips.into(),
        }
    }

    /// This content with its groups and Stamps replaced by those given, where it shares the
    /// ones left `None` and the clip scopes, which must not depend on what changed.
    pub(crate) fn replaced(
        &self,
        groups: Option<Vec<VectorGroup>>,
        stamps: Option<Vec<PlacedStamp>>,
    ) -> Self {
        let groups: Arc<[VectorGroup]> = groups.map_or_else(|| self.groups.clone(), Into::into);
        let stamps: Arc<[PlacedStamp]> = stamps.map_or_else(|| self.stamps.clone(), Into::into);
        debug_assert!(stamps.windows(2).all(|pair| pair[0].after <= pair[1].after));
        debug_assert!(stamps.iter().all(|stamp| stamp.after <= groups.len()));
        Self {
            groups,
            stamps,
            clips: self.clips.clone(),
        }
    }

    /// The content with its clip scopes holding the groups `ranges`, one per scope.
    pub(crate) fn reclipped(mut self, ranges: Vec<Range<usize>>) -> Self {
        debug_assert_eq!(ranges.len(), self.clips.len());
        let clips: Vec<ClipScope> = self
            .clips
            .iter()
            .zip(ranges)
            .map(|(clip, groups)| ClipScope {
                groups,
                ..clip.clone()
            })
            .collect();
        debug_assert!(
            clips
                .iter()
                .all(|clip| clip.groups.end <= self.groups.len())
        );
        self.clips = clips.into();
        self
    }

    /// The content with each clip scope's `land` and `holes` taken from `masks`, one per
    /// scope, each still holding the groups it held.
    pub(crate) fn remasked(mut self, masks: Vec<ClipScope>) -> Self {
        debug_assert_eq!(masks.len(), self.clips.len());
        let clips: Vec<ClipScope> = self
            .clips
            .iter()
            .zip(masks)
            .map(|(clip, mask)| ClipScope {
                groups: clip.groups.clone(),
                land: mask.land,
                holes: mask.holes,
            })
            .collect();
        self.clips = clips.into();
        self
    }

    pub fn clips(&self) -> &[ClipScope] {
        &self.clips
    }

    pub fn groups(&self) -> &[VectorGroup] {
        &self.groups
    }

    pub fn stamps(&self) -> &[PlacedStamp] {
        &self.stamps
    }

    /// The Stamps, shared, so a renderer can tell which changed since it last saw them.
    pub(crate) fn shared_stamps(&self) -> &Arc<[PlacedStamp]> {
        &self.stamps
    }

    fn is_empty(&self) -> bool {
        self.groups.is_empty() && self.stamps.is_empty()
    }
}

impl PartialEq for Content {
    fn eq(&self, other: &Self) -> bool {
        (Arc::ptr_eq(&self.groups, &other.groups)
            && Arc::ptr_eq(&self.stamps, &other.stamps)
            && Arc::ptr_eq(&self.clips, &other.clips))
            || (self.is_empty() && other.is_empty())
    }
}

/// How much of the Map a frame draws.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Quality {
    /// Everything. Export always uses this.
    #[default]
    Full,
    /// Without Shore effects (ripples and inner shading), for frames drawn while the view is
    /// panning or zooming. The editor redraws at [`Quality::Full`] when the gesture stops.
    Interactive,
}

/// Everything the Canvas renderer draws.
#[derive(Clone, PartialEq, Debug)]
pub struct CanvasScene {
    /// Canvas size in Canvas units.
    pub canvas_size: [f64; 2],
    /// The Canvas's top-left corner in workspace coordinates.
    pub canvas_origin: [f64; 2],
    pub backdrop: Backdrop,
    /// The Artboards, in the Map's order without the Canvas: [`Placement::Board`](crate::vector::Placement::Board) counts
    /// them. Empty for export, which draws the Canvas only.
    pub art_boards: Vec<BoardArea>,
    /// The area around the boards. Editor-only; export never shows it.
    pub off_canvas: Color,
    /// Drawn over the backdrop.
    pub content: Content,
    pub quality: Quality,
    /// Whether Objects off the Canvas are drawn. Export turns it off.
    pub off_canvas_objects: bool,
}

impl CanvasScene {
    pub fn new(canvas: &starscript_core::Canvas) -> Self {
        Self {
            canvas_size: [f64::from(canvas.width), f64::from(canvas.height)],
            canvas_origin: canvas.origin,
            backdrop: Backdrop::from(&canvas.background),
            art_boards: Vec::new(),
            off_canvas: Color::rgb(0x1c, 0x1c, 0x1f),
            content: Content::default(),
            quality: Quality::Full,
            off_canvas_objects: true,
        }
    }

    /// A scene of every board of `map`: the Canvas and its Artboards, each with its own
    /// background. Export uses [`CanvasScene::new`], which has the Canvas only.
    pub fn for_map(map: &starscript_core::Map) -> Self {
        let mut scene = Self::new(map.canvas());
        scene.art_boards = map
            .boards()
            .iter()
            .filter(|board| board.id != map.primary_board())
            .map(|board| BoardArea::from(&board.canvas))
            .collect();
        scene
    }

    /// Sets what shows around the Canvas for an export: the water, or the editor's off-Canvas
    /// color under translucent water, so every pixel is opaque and the Canvas draws as it
    /// does in the editor.
    pub fn for_export(mut self) -> Self {
        if self.backdrop.water.a == u8::MAX {
            self.off_canvas = self.backdrop.water;
        }
        self
    }

    pub fn with_quality(mut self, quality: Quality) -> Self {
        self.quality = quality;
        self
    }

    pub fn with_content(mut self, content: Content) -> Self {
        self.content = content;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene_with_water(water: Color) -> CanvasScene {
        let mut scene = CanvasScene::new(&starscript_core::Canvas::new(
            100,
            100,
            starscript_core::Scale::new(1.0, starscript_core::DistanceUnit::Miles),
        ));
        scene.backdrop.water = water;
        scene
    }

    #[test]
    fn export_around_opaque_water_is_that_water() {
        let water = Color::rgb(10, 20, 30);
        assert_eq!(scene_with_water(water).for_export().off_canvas, water);
    }

    #[test]
    fn export_under_translucent_water_starts_opaque() {
        let scene = scene_with_water(Color::rgba(160, 175, 188, 190));
        let editor = scene.off_canvas;
        let exported = scene.for_export();
        assert_eq!(exported.off_canvas, editor);
        assert_eq!(exported.off_canvas.a, u8::MAX);
    }
}
