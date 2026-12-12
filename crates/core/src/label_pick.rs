//! Where a Label's glyphs land on the Canvas, its bounds and finding it by position. Each
//! glyph's box is placed along the Label's baseline, so a curved Label is picked along its
//! curve, not by its straight text box. Core doesn't shape text: the caller measures the lines.
//!
//! Built but not wired in yet (ADR 0031): render's text layout (`text/layout.rs`) still picks
//! and bounds Labels by their straight text box. The types here are public for render to use
//! when it switches over.

use crate::baseline::{Baseline, GlyphPlacement};
use crate::geometry::{Point, Rect, ring_contains};
use crate::label::ResolvedLabel;

/// One shaped line of a Label's text, measured in the Label's frame (y down, the origin at
/// its position, before rotation), as render's text layout lays it out. Public for render,
/// which measures the lines.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct TextLine {
    /// Each glyph's advance along the line, letter spacing included.
    pub advances: Vec<f64>,
    /// How far below the reference line the line's baseline lies, as [`Baseline::place`]
    /// takes it. The first line's is 0, so its text sits on the curve.
    pub offset: f64,
    /// The top of the line's box.
    pub top: f64,
    /// The bottom of the line's box.
    pub bottom: f64,
}

/// A placed Label's glyph boxes on the Canvas. Public for render, which will bound and pick
/// Labels with it.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct LabelShape {
    /// One quad per glyph, clockwise from its top-left.
    pub quads: Vec<[Point; 4]>,
}

impl LabelShape {
    /// The box around every glyph, or `None` for no glyphs.
    pub fn bounds(&self) -> Option<Rect> {
        Rect::around(self.quads.iter().flatten().copied())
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
            .place(&line.advances, self.align, line.offset)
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
                .place(&line.advances, self.align, line.offset);
            for (glyph, advance) in placed.iter().zip(&line.advances) {
                let half = advance / 2.0;
                let (top, bottom) = (line.top - line.offset, line.bottom - line.offset);
                let quad =
                    [[-half, top], [half, top], [half, bottom], [-half, bottom]].map(|corner| {
                        let [x, y] = turned(corner, glyph.rotation);
                        self.to_canvas([glyph.position[0] + x, glyph.position[1] + y])
                    });
                quads.push(quad);
            }
        }
        LabelShape { quads }
    }

    /// A point in the Label's frame, on the Canvas: turned clockwise about the position.
    fn to_canvas(&self, point: Point) -> Point {
        let [x, y] = turned(point, self.rotation);
        [self.position[0] + x, self.position[1] + y]
    }
}

/// `point` turned `degrees` clockwise (y down) about the origin.
fn turned([x, y]: Point, degrees: f64) -> Point {
    let (sin, cos) = degrees.to_radians().sin_cos();
    [x * cos - y * sin, x * sin + y * cos]
}
