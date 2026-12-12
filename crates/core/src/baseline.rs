//! Label baselines: the line, arc or curve each line of a Label's text follows, and where each
//! glyph goes along it (ADR 0031). Core doesn't shape text, so the caller supplies the glyph
//! advances, as render's text layout measures them.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::geometry::Point;
use crate::node::Align;

/// What a Label's text follows, in the Label's own frame: x along the text, y down, the origin
/// at the Label's position, before its rotation.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Baseline {
    /// A straight line along x.
    Straight,
    /// A circular arc through the line's middle, as the Label's `arch` draws it.
    Arc {
        /// From -1 to 1: positive arches up, negative sags down, and 1 sweeps half a circle.
        bend: f64,
    },
    /// A polyline through the points, in the Label's frame.
    Curve {
        /// At least two points, not all the same.
        points: Vec<Point>,
    },
}

/// Where one glyph goes: the middle of its advance on the baseline, and its turn. Public for
/// render, which will draw and pick Labels from these placements.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct GlyphPlacement {
    /// The middle of the glyph's advance, on its line's baseline.
    pub position: Point,
    /// Degrees clockwise, so the glyph stands across the baseline.
    pub rotation: f64,
}

impl Baseline {
    /// Why the baseline can't be drawn, if it can't.
    pub fn problem(&self) -> Option<&'static str> {
        match self {
            Self::Straight => None,
            Self::Arc { bend } => {
                (!(-1.0..=1.0).contains(bend)).then_some("the arch must be from -1 to 1")
            }
            Self::Curve { points } => curve_problem(points),
        }
    }

    /// Places a line of glyphs with these `advances` along the baseline, in the Label's frame.
    ///
    /// `offset` is how far the line's baseline lies below the reference line, the x axis of a
    /// straight baseline, measured across a curve. On a straight line and an arc, `align`
    /// puts the line's left edge, middle or right edge at x = 0; each line bends along its own
    /// arc, centered on it, as render draws `arch`. On a curve, it starts the text at the curve's first
    /// point, centers it on the curve's length or ends it at the last point.
    ///
    /// Text longer than a curve runs on past its ends in straight lines along the first and
    /// last segments, so no glyph is squeezed or dropped.
    pub fn place(&self, advances: &[f64], align: Align, offset: f64) -> Vec<GlyphPlacement> {
        let width: f64 = advances.iter().sum();
        let start = match align {
            Align::Left => 0.0,
            Align::Center => -width / 2.0,
            Align::Right => -width,
        };
        let mut before = 0.0;
        let middles = advances.iter().map(|advance| {
            let middle = before + advance / 2.0;
            before += advance;
            middle
        });
        match self {
            Self::Arc { bend } if *bend != 0.0 && width > 0.0 => {
                // The radius makes the line's width span `bend` half circles; its sign is the
                // side the circle's center is on (below for an arch up, y down).
                let radius = width / (bend * std::f64::consts::PI);
                let center = start + width / 2.0;
                middles
                    .map(|middle| {
                        let angle = (start + middle - center) / radius;
                        let (sin, cos) = angle.sin_cos();
                        GlyphPlacement {
                            position: [center + radius * sin, offset + radius - radius * cos],
                            rotation: angle.to_degrees(),
                        }
                    })
                    .collect()
            }
            Self::Curve { points } if points.len() >= 2 => {
                let total = length(points);
                let shift = match align {
                    Align::Left => 0.0,
                    Align::Center => (total - width) / 2.0,
                    Align::Right => total - width,
                };
                middles
                    .map(|middle| along(points, shift + middle, offset))
                    .collect()
            }
            _ => middles
                .map(|middle| GlyphPlacement {
                    position: [start + middle, offset],
                    rotation: 0.0,
                })
                .collect(),
        }
    }
}

/// Why a curve through `points` can't be drawn, if it can't: it needs finite points, at least
/// two of them different, and a length that doesn't overflow.
pub(crate) fn curve_problem(points: &[Point]) -> Option<&'static str> {
    if !points.iter().flatten().all(|v| v.is_finite()) {
        return Some("the curve's points must be finite");
    }
    let length = length(points);
    if points.len() < 2 || length <= 0.0 {
        Some("the curve needs at least two different points")
    } else if !length.is_finite() {
        Some("the curve is too long")
    } else {
        None
    }
}

/// The polyline's length.
fn length(points: &[Point]) -> f64 {
    points.windows(2).map(|w| distance(w[0], w[1])).sum()
}

fn distance(a: Point, b: Point) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// The placement `s` along the polyline and `offset` across it. Past either end, the end
/// segment runs on in a straight line.
fn along(points: &[Point], s: f64, offset: f64) -> GlyphPlacement {
    let segments: Vec<(Point, Point, f64)> = points
        .windows(2)
        .map(|w| (w[0], w[1], distance(w[0], w[1])))
        .filter(|(_, _, len)| *len > 0.0)
        .collect();
    let (Some(&first), Some(&last)) = (segments.first(), segments.last()) else {
        return GlyphPlacement {
            position: [s, offset],
            rotation: 0.0,
        };
    };
    let mut from = 0.0;
    let mut found = (first, s);
    if s >= 0.0 {
        found = (last, s - (length(points) - last.2));
        for segment in &segments {
            if s <= from + segment.2 {
                found = (*segment, s - from);
                break;
            }
            from += segment.2;
        }
    }
    let ((a, b, len), t) = found;
    let tangent = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
    // Below the text, y down: the tangent turned a quarter clockwise.
    let normal = [-tangent[1], tangent[0]];
    GlyphPlacement {
        position: [
            a[0] + tangent[0] * t + normal[0] * offset,
            a[1] + tangent[1] * t + normal[1] * offset,
        ],
        rotation: tangent[1].atan2(tangent[0]).to_degrees(),
    }
}
