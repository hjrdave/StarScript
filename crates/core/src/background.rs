//! The Map's background: the water colour and the procedural texture drawn over it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::color::Color;
use crate::extra::Extra;

/// The look of the Canvas behind the Objects. The Map keeps its own copy, so changing a
/// template file later never changes an existing Map.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Background {
    /// The flat colour under the texture.
    pub water: Color,
    /// The mottling over the water.
    #[serde(default)]
    pub texture: BackgroundTexture,
    /// Rows of small wave marks drawn over the water and its texture, or none. Files saved
    /// before they existed have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waves: Option<WaveMarks>,
    /// Fields from a newer file format that this version keeps without reading.
    #[serde(flatten)]
    pub extra: Extra,
}

/// How the texture is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundStyle {
    /// Light and dark mottling over the flat water colour, plus the optional grain, stain
    /// lines and vignette.
    #[default]
    Mottled,
    /// Aged paper: every part moves the colour along one ramp, from `light` through the water
    /// colour (the paper) and `vignette_color` (the burnt edge) to `dark`. `strength` and
    /// `scale` set soft cloudy washes, `grain` a clumped sandy tooth with dark specks, `stains`
    /// a few large water stains with tide lines, and the vignette an oval burn that is
    /// strongest in the corners.
    Paper,
    /// Cloudy paper: soft washes of `light` and `dark` over the water colour that fill the
    /// whole sheet (`strength`, `scale`, `cloud_detail`, `cloud_coverage`), the grain and
    /// stains, and a burn towards `vignette_color` along every edge that is heaviest in the
    /// corners (`vignette_corners`) and blotchy where the clouds are dark (`vignette_mottle`).
    Clouds,
}

/// The mottling over the water: noise that lightens and darkens it. Fields left out take
/// their defaults.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct BackgroundTexture {
    /// How the texture is drawn. Files saved before it existed are `mottled`.
    #[serde(skip_serializing_if = "is_mottled")]
    pub style: BackgroundStyle,
    /// How strongly the texture shows, from 0 to 1. At 0 the background is the flat colour.
    pub strength: f32,
    /// Stretches the noise: 1 is the default size, 2 makes the mottling twice as large.
    pub scale: f32,
    /// The colour the noise lightens towards.
    pub light: Color,
    /// The colour the noise darkens towards.
    pub dark: Color,
    /// How strongly a fine speckle, like the tooth of paper, lightens and darkens the water,
    /// from 0 (none) to 1. Files saved before it existed have none.
    #[serde(skip_serializing_if = "is_zero")]
    pub grain: f32,
    /// The width of one speck of the grain, in Canvas units.
    #[serde(skip_serializing_if = "is_default_grain_size")]
    pub grain_size: f32,
    /// How strongly the edges and corners of the Canvas are tinted towards `vignette_color`,
    /// from 0 (none) to 1, like the aged rim of a sheet of parchment. Files saved before it
    /// existed have none.
    #[serde(skip_serializing_if = "is_zero")]
    pub vignette: f32,
    /// The colour the edges are tinted towards.
    #[serde(skip_serializing_if = "is_default_vignette_color")]
    pub vignette_color: Color,
    /// How far in the tint reaches, from 0 to 1: a share of the Canvas's width from its left
    /// and right edges, and of its height from its top and bottom.
    #[serde(skip_serializing_if = "is_default_vignette_width")]
    pub vignette_width: f32,
    /// In the clouds style, how much each finer octave of the clouds keeps, from 0 to 1:
    /// higher lays more small blotches over the large washes.
    #[serde(skip_serializing_if = "is_default_cloud_detail")]
    pub cloud_detail: f32,
    /// In the clouds style, how far the clouds push away from the water colour, from above
    /// 0 to 10: higher leaves less of the sheet plain.
    #[serde(skip_serializing_if = "is_default_cloud_coverage")]
    pub cloud_coverage: f32,
    /// In the clouds style, how much heavier the vignette is in the corners than along the
    /// sides, from 0 (even) to 1.
    #[serde(skip_serializing_if = "is_zero")]
    pub vignette_corners: f32,
    /// In the clouds style, how much the vignette follows the clouds, burning deeper under
    /// dark ones, from 0 (smooth) to 1.
    #[serde(skip_serializing_if = "is_zero")]
    pub vignette_mottle: f32,
    /// How strongly faint, wandering stain lines show, like the tide marks of old parchment,
    /// from 0 (none) to 1. They take the `dark` colour. Files saved before they existed have
    /// none.
    #[serde(skip_serializing_if = "is_zero")]
    pub stains: f32,
    /// Picks one of countless sheets: every random part of the texture (the mottling, grain,
    /// stains and the vignette's ragged edge) differs from one seed to the next, so no two
    /// Maps look alike. A new Map gets a random one. Files saved before it existed have 0.
    #[serde(skip_serializing_if = "is_zero_seed")]
    pub seed: u32,
    /// Fields from a newer file format that this version keeps without reading.
    #[serde(flatten)]
    pub extra: Extra,
}

/// The grain size a switched-on grain starts with, in Canvas units.
const DEFAULT_GRAIN_SIZE: f32 = 1.5;

/// The colour a switched-on vignette starts with: a warm, aged brown.
const DEFAULT_VIGNETTE_COLOR: Color = Color::rgb(0xb0, 0x84, 0x50);

/// How far a switched-on vignette reaches, as a share of the Canvas's width and height.
const DEFAULT_VIGNETTE_WIDTH: f32 = 0.35;

/// The cloud detail of a texture that never set it.
const DEFAULT_CLOUD_DETAIL: f32 = 0.5;

/// The cloud coverage of a texture that never set it.
const DEFAULT_CLOUD_COVERAGE: f32 = 1.0;

fn is_default_cloud_detail(value: &f32) -> bool {
    *value == DEFAULT_CLOUD_DETAIL
}

fn is_default_cloud_coverage(value: &f32) -> bool {
    *value == DEFAULT_CLOUD_COVERAGE
}

fn is_mottled(style: &BackgroundStyle) -> bool {
    *style == BackgroundStyle::Mottled
}

fn is_zero(value: &f32) -> bool {
    *value == 0.0
}

fn is_zero_seed(value: &u32) -> bool {
    *value == 0
}

fn is_default_grain_size(value: &f32) -> bool {
    *value == DEFAULT_GRAIN_SIZE
}

fn is_default_vignette_color(value: &Color) -> bool {
    *value == DEFAULT_VIGNETTE_COLOR
}

fn is_default_vignette_width(value: &f32) -> bool {
    *value == DEFAULT_VIGNETTE_WIDTH
}

impl Default for Background {
    fn default() -> Self {
        Self {
            water: Color::rgb(0x3d, 0x6e, 0x8c),
            texture: BackgroundTexture::default(),
            waves: None,
            extra: Extra::new(),
        }
    }
}

impl Default for BackgroundTexture {
    fn default() -> Self {
        Self {
            style: BackgroundStyle::Mottled,
            strength: 0.3,
            scale: 1.0,
            light: Color::WHITE,
            dark: Color::BLACK,
            grain: 0.0,
            grain_size: DEFAULT_GRAIN_SIZE,
            vignette: 0.0,
            vignette_color: DEFAULT_VIGNETTE_COLOR,
            vignette_width: DEFAULT_VIGNETTE_WIDTH,
            cloud_detail: DEFAULT_CLOUD_DETAIL,
            cloud_coverage: DEFAULT_CLOUD_COVERAGE,
            vignette_corners: 0.0,
            vignette_mottle: 0.0,
            stains: 0.0,
            seed: 0,
            extra: Extra::new(),
        }
    }
}

impl BackgroundTexture {
    /// A fresh seed for a new sheet, never 0 (the seed of files saved before seeds existed).
    /// It takes the random low bits of a new [`Id`](crate::Id), as the Re-roll buttons do.
    pub fn random_seed() -> u32 {
        (crate::Id::new().as_uuid().as_u128() as u32) | 1
    }

    /// Why these settings cannot be used, if they cannot.
    pub fn problem(&self) -> Option<String> {
        let unit = |name: &str, value: f32| {
            (!(value.is_finite() && (0.0..=1.0).contains(&value)))
                .then(|| format!("the {name} must be from 0 to 1, not {value}"))
        };
        unit("texture strength", self.strength)
            .or_else(|| {
                (!(self.scale.is_finite() && self.scale > 0.0))
                    .then(|| format!("the texture scale must be above 0, not {}", self.scale))
            })
            .or_else(|| unit("grain", self.grain))
            .or_else(|| {
                (!(self.grain_size.is_finite() && (0.5..=50.0).contains(&self.grain_size))).then(
                    || {
                        format!(
                            "the grain size must be from 0.5 to 50, not {}",
                            self.grain_size
                        )
                    },
                )
            })
            .or_else(|| unit("vignette", self.vignette))
            .or_else(|| unit("vignette width", self.vignette_width))
            .or_else(|| unit("stain strength", self.stains))
            .or_else(|| unit("cloud detail", self.cloud_detail))
            .or_else(|| {
                (!(self.cloud_coverage.is_finite()
                    && self.cloud_coverage > 0.0
                    && self.cloud_coverage <= 10.0))
                    .then(|| {
                        format!(
                            "the cloud coverage must be above 0 and at most 10, not {}",
                            self.cloud_coverage
                        )
                    })
            })
            .or_else(|| unit("vignette corners", self.vignette_corners))
            .or_else(|| unit("vignette mottle", self.vignette_mottle))
    }
}

/// Rows of small, hand-drawn wave marks scattered over the water, like the sea of an old
/// chart. Each mark is a short wavy stroke; rows are `spacing[1]` apart and marks along a row
/// `spacing[0]` apart, and every mark is placed and shaped a little differently. Sizes are in
/// Canvas units. Fields left out take their defaults.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct WaveMarks {
    /// The colour of the marks. Over the paper and clouds styles it multiplies the paper, as
    /// ink does: white leaves it as it is, and each mark keeps the same contrast on the pale
    /// middle and the burnt edge. Over the mottled style it is laid over the water.
    pub color: Color,
    /// How strongly the marks show, from 0 to 1.
    pub opacity: f32,
    /// The distance between marks along a row, then between rows, in Canvas units.
    pub spacing: [f32; 2],
    /// The length of one mark, in Canvas units.
    pub length: f32,
    /// How far a mark rises and falls, in Canvas units.
    pub height: f32,
    /// How many crests a mark has, from 0.5 to 8.
    pub humps: f32,
    /// The stroke width, in Canvas units.
    pub line_width: f32,
    /// How far each mark strays from its place in the grid, from 0 (a strict grid) to 1.
    pub jitter: f32,
    /// How far every other row is shifted along, as a share of `spacing[0]`, from 0 to 1.
    pub stagger: f32,
    /// The share of marks that get a second mark just above or below, from 0 to 1.
    pub pairs: f32,
    /// Fields from a newer file format that this version keeps without reading.
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for WaveMarks {
    fn default() -> Self {
        Self {
            color: Color::rgb(0xbd, 0xcf, 0xb5),
            opacity: 0.8,
            spacing: [150.0, 50.0],
            length: 70.0,
            height: 4.0,
            humps: 2.0,
            line_width: 4.0,
            jitter: 0.2,
            stagger: 0.5,
            pairs: 0.0,
            extra: Extra::new(),
        }
    }
}

impl WaveMarks {
    /// Why these settings cannot be used, if they cannot.
    pub fn problem(&self) -> Option<String> {
        let unit = |name: &str, value: f32| {
            (!(value.is_finite() && (0.0..=1.0).contains(&value)))
                .then(|| format!("the wave {name} must be from 0 to 1, not {value}"))
        };
        let size = |name: &str, value: f32, min: f32, max: f32| {
            (!(value.is_finite() && (min..=max).contains(&value)))
                .then(|| format!("the wave {name} must be from {min} to {max}, not {value}"))
        };
        unit("opacity", self.opacity)
            .or_else(|| size("spacing", self.spacing[0], 1.0, 5000.0))
            .or_else(|| size("row spacing", self.spacing[1], 1.0, 5000.0))
            .or_else(|| size("length", self.length, 1.0, 1000.0))
            .or_else(|| size("height", self.height, 0.0, 200.0))
            .or_else(|| size("humps", self.humps, 0.5, 8.0))
            .or_else(|| size("line width", self.line_width, 0.1, 100.0))
            .or_else(|| unit("jitter", self.jitter))
            .or_else(|| unit("stagger", self.stagger))
            .or_else(|| unit("pairs", self.pairs))
    }
}

impl Background {
    /// Why this background cannot be used, if it cannot: a problem of its texture or of its
    /// wave marks.
    pub fn problem(&self) -> Option<String> {
        self.texture
            .problem()
            .or_else(|| self.waves.as_ref().and_then(WaveMarks::problem))
    }

    /// Whether this is the default look, which files leave out.
    pub(crate) fn is_default(&self) -> bool {
        *self == Self::default()
    }
}
