//! Where a Label's glyphs land on the Canvas, its bounds and finding it by position. Each
//! glyph's box is placed along the Label's baseline, so a curved Label is picked along its
//! curve, not by its straight text box. Core doesn't shape text: the caller measures the lines.

use crate::baseline::{Baseline, GlyphPlacement};
use crate::geometry::{Point, Rect, ring_contains};
use crate::label::ResolvedLabel;

/// One shaped line of a Label's text, measured in the Label's frame (y down, the origin at
/// its position, before rotation), as render's text layout lays it out.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct TextLine {
    /// Each glyph's advance along the line, letter spacing included.
    pub advances: Vec<f64>,
    /// The line's baseline: how far below the reference line it lies.
    pub baseline: f64,
    /// The top of the line's box.
    pub top: f64,
    /// The bottom of the line's box.
    pub bottom: f64,
}

/// A placed Label's glyph boxes on the Canvas.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct LabelShape {
    /// One quad per glyph, clockwise from its top-left.
    pub quads: Vec<[Point; 4]>,
}

impl LabelShape {
    /// The box around every glyph, or `None` for no glyphs.
    pub fn bounds(&self) -> Option<Rect> {
        let mut corners = self.quads.iter().flatten();
        let first = *corners.next()?;
        let mut rect = Rect {
            min: first,
            max: first,
        };
        for &[x, y] in corners {
            rect.min = [rect.min[0].min(x), rect.min[1].min(y)];
            rect.max = [rect.max[0].max(x), rect.max[1].max(y)];
        }
        Some(rect)
    }

    /// Whether `point` falls in any glyph's box.
    pub fn contains(&self, point: Point) -> bool {
        self.quads.iter().any(|quad| ring_contains(quad, point))
    }
}

impl ResolvedLabel {
    /// The baseline the text follows: the curve if there is one, else the arch if it bends,
    /// else a straight line.
    pub fn baseline(&self) -> Baseline {
        match &self.curve {
            Some(points) => Baseline::Curve {
                points: points.clone(),
            },
            None if self.arch != 0.0 => Baseline::Arc { bend: self.arch },
            None => Baseline::Straight,
        }
    }

    /// Where each glyph of `line` goes on the Canvas.
    pub fn place_line(&self, line: &TextLine) -> Vec<GlyphPlacement> {
        self.baseline()
            .place(&line.advances, self.align, line.baseline)
            .into_iter()
            .map(|glyph| GlyphPlacement {
                position: self.to_canvas(glyph.position),
                rotation: glyph.rotation + self.rotation,
            })
            .collect()
    }

    /// The glyph boxes of `lines` placed along the baseline, on the Canvas.
    pub fn shape(&self, lines: &[TextLine]) -> LabelShape {
        let mut quads = Vec::new();
        for line in lines {
            let placed = self
                .baseline()
                .place(&line.advances, self.align, line.baseline);
            for (glyph, advance) in placed.iter().zip(&line.advances) {
                let half = advance / 2.0;
                let (sin, cos) = glyph.rotation.to_radians().sin_cos();
                let (top, bottom) = (line.top - line.baseline, line.bottom - line.baseline);
                let quad =
                    [(-half, top), (half, top), (half, bottom), (-half, bottom)].map(|(x, y)| {
                        self.to_canvas([
                            glyph.position[0] + x * cos - y * sin,
                            glyph.position[1] + x * sin + y * cos,
                        ])
                    });
                quads.push(quad);
            }
        }
        LabelShape { quads }
    }

    /// A point in the Label's frame, on the Canvas: turned clockwise about the position.
    fn to_canvas(&self, [x, y]: Point) -> Point {
        let (sin, cos) = self.rotation.to_radians().sin_cos();
        [
            self.position[0] + x * cos - y * sin,
            self.position[1] + x * sin + y * cos,
        ]
    }
}
