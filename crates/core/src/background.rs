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
    }
}

impl Background {
    /// Whether this is the default look, which files leave out.
    pub(crate) fn is_default(&self) -> bool {
        *self == Self::default()
    }
}
