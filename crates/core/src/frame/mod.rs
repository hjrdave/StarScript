//! The Frame: a decorative border around the Canvas (ADR 0041).
//!
//! It is Map-level state, like the background, not an Object: a Map has one Frame or none. It
//! stores only its settings, and its geometry is generated from the Canvas as it is now. The
//! band runs around the Canvas `inset` in from its edge and is `width` wide.

mod geometry;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::color::Color;
use crate::extra::Extra;
use crate::map::{Canvas, Map};

pub use geometry::{FrameGeometry, FramePiece};

/// The widest a Frame's band, and its largest inset, can be, in Canvas units.
pub const MAX_FRAME_WIDTH: f64 = 100_000.0;

/// The shorter side of the Canvas the presets' sizes are given for. Others scale with theirs.
const PRESET_SIDE: f64 = 2400.0;

/// How a Frame's band is drawn. Every pattern is generated, and its length follows the band's
/// width.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FrameStyle {
    /// One line as wide as the band.
    #[default]
    Line,
    /// A thick line along the outer side of the band and a thin one along its inner side.
    DoubleLine,
    /// Blocks alternating between the two colors, between two thin lines.
    Checkered,
    /// A thick and a thin line that step in at each corner.
    SteppedCorners,
    /// A thick and a thin line whose corners curve inward around a dot.
    ScoopedCorners,
    /// A row of diamonds in the second color.
    Diamonds,
    /// A squared spiral that repeats between two lines.
    GreekKey,
    /// A twisted cord with a ring at each corner.
    Rope,
    /// A row of rolling waves between two lines.
    Waves,
    /// A shaded picture-frame molding. Its shades are worked out from the one color.
    GildedMolding,
}

impl FrameStyle {
    /// Every style, in the order a gallery shows them.
    pub const ALL: [FrameStyle; 10] = [
        FrameStyle::Line,
        FrameStyle::DoubleLine,
        FrameStyle::Checkered,
        FrameStyle::SteppedCorners,
        FrameStyle::ScoopedCorners,
        FrameStyle::Diamonds,
        FrameStyle::GreekKey,
        FrameStyle::Rope,
        FrameStyle::Waves,
        FrameStyle::GildedMolding,
    ];

    /// Whether the style draws with the Frame's second color.
    pub fn uses_second_color(self) -> bool {
        matches!(
            self,
            FrameStyle::Checkered | FrameStyle::Diamonds | FrameStyle::Rope
        )
    }
}

/// What fills the Canvas outside a Frame, from its edge to the band's inner edge. It covers the
/// Objects there, so the Map ends at the Frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FrameMargin {
    /// The Canvas's water color, as it is now.
    #[default]
    Background,
    /// A color of its own.
    Color {
        /// The color.
        color: Color,
    },
    /// Nothing: the Map shows outside the Frame and through the gaps in its pattern.
    None,
}

impl FrameMargin {
    /// The color the margin has on `canvas`, or `None` when it has none.
    pub fn color_on(self, canvas: &Canvas) -> Option<Color> {
        match self {
            FrameMargin::Background => Some(canvas.background.water),
            FrameMargin::Color { color } => Some(color),
            FrameMargin::None => None,
        }
    }
}

/// A decorative border around the Canvas.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Frame {
    /// How far in from the Canvas's edge the band's outer edge is, in Canvas units.
    pub inset: f64,
    /// How wide the band is, in Canvas units.
    pub width: f64,
    /// How the band is drawn.
    pub style: FrameStyle,
    /// The color of the lines and patterns.
    pub color: Color,
    /// The other color, in the styles that have one ([`FrameStyle::uses_second_color`]).
    pub second_color: Color,
    /// From 0 (transparent) to 1 (opaque). The margin doesn't fade with it.
    pub opacity: f32,
    /// What fills the Canvas outside the band.
    pub margin: FrameMargin,
    /// Fields from a newer file format that this version keeps without reading.
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for Frame {
    /// A sepia line 24 units wide, 48 units in from the Canvas's edge.
    fn default() -> Self {
        Self {
            inset: 48.0,
            width: 24.0,
            style: FrameStyle::Line,
            color: Color::rgb(0x3b, 0x24, 0x12),
            second_color: Color::rgb(0xf1, 0xe6, 0xc8),
            opacity: 1.0,
            margin: FrameMargin::Background,
            extra: Extra::new(),
        }
    }
}

impl Frame {
    /// How much larger the presets are on `canvas` than on a Canvas whose shorter side is
    /// 2400 units, so a Frame looks the same on a Map of any size.
    pub fn size_scale(canvas: &Canvas) -> f64 {
        f64::from(canvas.width.min(canvas.height)) / PRESET_SIDE
    }

    /// The Frame `style` starts as on `canvas`: its usual width, inset and colors, sized to
    /// the Canvas.
    pub fn preset(style: FrameStyle, canvas: &Canvas) -> Self {
        let width = match style {
            FrameStyle::Line => 24.0,
            FrameStyle::SteppedCorners | FrameStyle::ScoopedCorners => 48.0,
            FrameStyle::Rope => 56.0,
            FrameStyle::DoubleLine | FrameStyle::Checkered => 60.0,
            FrameStyle::Diamonds | FrameStyle::GreekKey | FrameStyle::Waves => 96.0,
            FrameStyle::GildedMolding => 130.0,
        };
        let scale = Self::size_scale(canvas);
        let sized = |units: f64| (units * scale).round().max(1.0);
        let frame = Self {
            style,
            width: sized(width),
            inset: sized(48.0),
            ..Self::default()
        };
        match style {
            FrameStyle::GildedMolding => Self {
                inset: 0.0,
                color: Color::rgb(0xc9, 0x97, 0x3f),
                ..frame
            },
            _ => frame,
        }
    }

    /// What is wrong with the Frame's settings, if anything.
    pub fn problem(&self) -> Option<String> {
        if !(self.width > 0.0 && self.width <= MAX_FRAME_WIDTH) {
            return Some(format!(
                "the width must be above 0 and at most {MAX_FRAME_WIDTH}, not {}",
                self.width
            ));
        }
        if !(0.0..=MAX_FRAME_WIDTH).contains(&self.inset) {
            return Some(format!(
                "the inset must be from 0 to {MAX_FRAME_WIDTH}, not {}",
                self.inset
            ));
        }
        if !(0.0..=1.0).contains(&self.opacity) {
            return Some(format!(
                "the opacity must be from 0 to 1, not {}",
                self.opacity
            ));
        }
        None
    }
}

impl Map {
    /// The Frame around the Canvas, if there is one (ADR 0041).
    pub fn frame(&self) -> Option<&Frame> {
        self.frame.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_without_settings_reads_as_the_default() {
        let frame: Frame = serde_json::from_str("{}").unwrap();
        assert_eq!(frame, Frame::default());
    }

    #[test]
    fn out_of_range_settings_are_problems() {
        assert!(Frame::default().problem().is_none());
        let bad = |edit: fn(&mut Frame)| {
            let mut frame = Frame::default();
            edit(&mut frame);
            assert!(frame.problem().is_some(), "{frame:?}");
        };
        bad(|f| f.width = 0.0);
        bad(|f| f.width = f64::NAN);
        bad(|f| f.inset = -1.0);
        bad(|f| f.opacity = f32::NAN);
    }
}
