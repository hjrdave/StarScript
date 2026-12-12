//! Path styles: how a Path's line is drawn, and the named presets a picker offers.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::color::Color;
use crate::extra::Extra;

/// The narrowest a Path can be drawn, in Canvas units.
pub const MIN_PATH_WIDTH: f64 = 0.25;

/// The widest a Path can be drawn, in Canvas units.
pub const MAX_PATH_WIDTH: f64 = 500.0;

/// How long a dash is, as a multiple of the width.
const DASH: f64 = 4.0;
/// The gap after a dash, as a multiple of the width.
const DASH_GAP: f64 = 2.0;
/// How long a dot is, as a multiple of the width: as long as it is wide.
const DOT: f64 = 1.0;
/// The gap after a dot, as a multiple of the width.
const DOT_GAP: f64 = 1.5;
/// The most spans a pattern is cut into; a longer Path stretches its pattern to fit.
const MAX_SPANS: usize = 100_000;

const ROAD: &str = "Road";
const TRAIL: &str = "Trail";
const SEA_ROUTE: &str = "Sea Route";
const BORDER: &str = "Border";

/// The pattern a Path's line is drawn in.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PathPattern {
    /// One unbroken line.
    Solid,
    /// Dashes four times as long as the line is wide, with gaps half that.
    #[default]
    Dashed,
    /// Dots as long as the line is wide, with gaps one and a half times that.
    Dotted,
    /// Two unbroken parallel lines, each a third of the width, a third of the width apart.
    Double,
}

/// One line drawn along a Path: a Double Path draws two.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PathStroke {
    /// How far the stroke's middle sits to the right of the Path's line, in Canvas units.
    pub offset: f64,
    /// How wide the stroke is, in Canvas units.
    pub width: f64,
}

/// How a Path is drawn: its pattern, width and color. It is stored with each Path.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct PathStyle {
    /// The pattern of the line.
    #[serde(default)]
    pub pattern: PathPattern,
    /// How wide the line is, in Canvas units, from [`MIN_PATH_WIDTH`] to [`MAX_PATH_WIDTH`].
    pub width: f64,
    /// The line's color.
    pub color: Color,
    /// The name of the preset last picked for this style, so a picker can show it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    /// Fields from a newer file format that this version keeps without reading.
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for PathStyle {
    /// The "Trail" preset, picked.
    fn default() -> Self {
        Self::picked(TRAIL).unwrap_or_else(Self::trail)
    }
}

impl PathStyle {
    fn plain(pattern: PathPattern, width: f64, color: Color) -> Self {
        Self {
            pattern,
            width,
            color,
            preset: None,
            extra: Extra::new(),
        }
    }

    fn trail() -> Self {
        Self::plain(PathPattern::Dashed, 3.0, Color::rgb(0x6b, 0x4a, 0x2b))
    }

    /// The named presets, in the order a picker lists them.
    pub fn presets() -> Vec<(&'static str, Self)> {
        vec![
            (
                ROAD,
                Self::plain(PathPattern::Solid, 4.0, Color::rgb(0x5a, 0x3d, 0x24)),
            ),
            (TRAIL, Self::trail()),
            (
                SEA_ROUTE,
                Self::plain(PathPattern::Dotted, 3.0, Color::rgb(0x2f, 0x4f, 0x6b)),
            ),
            (
                BORDER,
                Self::plain(PathPattern::Double, 6.0, Color::rgb(0x8b, 0x2a, 0x2a)),
            ),
        ]
    }

    /// The preset called `name`, with `preset` set to its name: the style a pick of it gives.
    pub fn picked(name: &str) -> Option<Self> {
        Self::presets()
            .into_iter()
            .find(|(preset, _)| *preset == name)
            .map(|(name, style)| Self {
                preset: Some(name.to_owned()),
                ..style
            })
    }

    /// The name of the preset whose fields equal this style's, if any: the preset last
    /// picked if it still looks like it, or else the first in the list.
    pub fn preset_name(&self) -> Option<&'static str> {
        let presets = Self::presets();
        let looks_like =
            |(name, preset): &(&'static str, Self)| preset.same_look(self).then_some(*name);
        presets
            .iter()
            .filter(|(name, _)| self.preset.as_deref() == Some(*name))
            .find_map(looks_like)
            .or_else(|| presets.iter().find_map(looks_like))
    }

    /// Whether the two styles draw the same: every field but the preset name and fields from
    /// a newer file format.
    pub fn same_look(&self, other: &Self) -> bool {
        let plain = |style: &Self| Self {
            preset: None,
            extra: Extra::new(),
            ..style.clone()
        };
        plain(self) == plain(other)
    }

    /// Why this style cannot be used, if it cannot.
    pub fn problem(&self) -> Option<String> {
        (!(MIN_PATH_WIDTH..=MAX_PATH_WIDTH).contains(&self.width)).then(|| {
            format!(
                "a Path's width must be from {MIN_PATH_WIDTH} to {MAX_PATH_WIDTH}, not {}",
                self.width
            )
        })
    }

    /// The lines drawn along the Path: one for most patterns, two for Double.
    pub fn strokes(&self) -> Vec<PathStroke> {
        let width = self.width;
        match self.pattern {
            PathPattern::Double => vec![
                PathStroke {
                    offset: -width / 3.0,
                    width: width / 3.0,
                },
                PathStroke {
                    offset: width / 3.0,
                    width: width / 3.0,
                },
            ],
            PathPattern::Solid | PathPattern::Dashed | PathPattern::Dotted => {
                vec![PathStroke { offset: 0.0, width }]
            }
        }
    }

    /// The stretches of a line `length` long that are drawn, as `[start, end]` distances along
    /// it from its start. The pattern starts with a dash or dot at 0, and the last one is cut
    /// short at the end. Solid and Double draw the whole length.
    pub fn spans(&self, length: f64) -> Vec<[f64; 2]> {
        if !(length.is_finite() && length > 0.0) {
            return Vec::new();
        }
        let (on, off) = match self.pattern {
            PathPattern::Solid | PathPattern::Double => return vec![[0.0, length]],
            PathPattern::Dashed => (DASH, DASH_GAP),
            PathPattern::Dotted => (DOT, DOT_GAP),
        };
        let width = self.width.clamp(MIN_PATH_WIDTH, MAX_PATH_WIDTH);
        let mut period = (on + off) * width;
        // A very long line stretches its pattern rather than cut it into countless spans.
        if length / period > MAX_SPANS as f64 {
            period = length / MAX_SPANS as f64;
        }
        let drawn = period * on / (on + off);
        let count = (length / period).ceil() as usize;
        (0..count)
            .map(|i| i as f64 * period)
            .filter(|&start| start < length)
            .map(|start| [start, (start + drawn).min(length)])
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(pattern: PathPattern, width: f64) -> PathStyle {
        PathStyle {
            pattern,
            width,
            ..PathStyle::default()
        }
    }

    #[test]
    fn dashes_are_four_widths_with_two_width_gaps() {
        let spans = style(PathPattern::Dashed, 2.0).spans(30.0);
        assert_eq!(spans, vec![[0.0, 8.0], [12.0, 20.0], [24.0, 30.0]]);
    }

    #[test]
    fn dots_are_one_width_with_gaps_of_one_and_a_half() {
        let spans = style(PathPattern::Dotted, 2.0).spans(11.0);
        assert_eq!(spans, vec![[0.0, 2.0], [5.0, 7.0], [10.0, 11.0]]);
    }

    #[test]
    fn solid_and_double_draw_the_whole_length() {
        assert_eq!(style(PathPattern::Solid, 2.0).spans(7.5), vec![[0.0, 7.5]]);
        assert_eq!(style(PathPattern::Double, 2.0).spans(7.5), vec![[0.0, 7.5]]);
        assert!(style(PathPattern::Solid, 2.0).spans(0.0).is_empty());
    }

    #[test]
    fn a_very_long_dashed_line_stays_within_the_span_limit() {
        let spans = style(PathPattern::Dashed, 1.0).spans(1e9);
        assert!(spans.len() <= MAX_SPANS);
        assert_eq!(spans.last().map(|s| s[1] <= 1e9), Some(true));
    }

    #[test]
    fn double_draws_two_thin_lines_either_side() {
        let strokes = style(PathPattern::Double, 6.0).strokes();
        assert_eq!(
            strokes,
            vec![
                PathStroke {
                    offset: -2.0,
                    width: 2.0
                },
                PathStroke {
                    offset: 2.0,
                    width: 2.0
                },
            ]
        );
        assert_eq!(style(PathPattern::Dotted, 6.0).strokes().len(), 1);
    }

    #[test]
    fn presets_are_named_and_picked() {
        let border = PathStyle::picked(BORDER).unwrap();
        assert_eq!(border.pattern, PathPattern::Double);
        assert_eq!(border.preset.as_deref(), Some(BORDER));
        assert_eq!(border.preset_name(), Some(BORDER));
        assert_eq!(PathStyle::default().preset_name(), Some(TRAIL));
        let changed = PathStyle {
            width: 9.0,
            ..border
        };
        assert_eq!(changed.preset_name(), None);
        assert_eq!(PathStyle::picked("Nowhere"), None);
    }

    #[test]
    fn a_width_out_of_range_is_a_problem() {
        assert!(style(PathPattern::Solid, 0.0).problem().is_some());
        assert!(style(PathPattern::Solid, f64::NAN).problem().is_some());
        assert_eq!(style(PathPattern::Solid, 3.0).problem(), None);
    }
}
