//! Where a Label's glyphs land on the Canvas, its bounds and finding it by position. Each
//! glyph's box is placed along the Label's baseline, so a curved Label is picked along its
//! curve, not by its straight text box. A Label box counts too, in bounds and picking. Core
//! doesn't shape text: the caller measures the lines.
//!
//! Built but not wired in yet (ADR 0031): render's text layout (`text/layout.rs`) still picks
//! and bounds Labels by their straight text box. The types here are public for render to use
//! when it switches over.

use crate::baseline::{Baseline, GlyphPlacement};
use crate::geometry::{Point, Rect, ring_contains};
use crate::label::ResolvedLabel;
use crate::label_box::LabelBoxGeometry;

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
    /// The Label box behind the text, if it has one.
    pub label_box: Option<LabelBoxGeometry>,
}

impl LabelShape {
    /// The box around every glyph and the Label box, or `None` for neither.
    pub fn bounds(&self) -> Option<Rect> {
        let glyphs = Rect::around(self.quads.iter().flatten().copied());
        let label_box = self.label_box.as_ref().and_then(LabelBoxGeometry::bounds);
        match (glyphs, label_box) {
            (Some(a), Some(b)) => Some(a.union(&b)),
            (a, b) => a.or(b),
        }
    }

    /// Whether `point` falls in any glyph's box or in the Label box.
    pub fn contains(&self, point: Point) -> bool {
        self.quads.iter().any(|quad| ring_contains(quad, point))
            || self
                .label_box
                .as_ref()
                .is_some_and(|label_box| label_box.contains(point))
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

    /// The glyph boxes of `lines` placed along the baseline and the Label box around them,
    /// on the Canvas.
    pub fn shape(&self, lines: &[TextLine]) -> LabelShape {
        let quads = self
            .frame_quads(lines)
            .into_iter()
            .map(|quad| quad.map(|corner| self.to_canvas(corner)))
            .collect();
        LabelShape {
            quads,
            label_box: self.box_geometry(lines),
        }
    }

    /// The Label box around `lines` on the Canvas, or `None` when it has no shape or there is
    /// no text. The box is upright in the Label's frame around every glyph's box, so for an
    /// arched or curved Label it holds the bent text but does not bend with it.
    pub fn box_geometry(&self, lines: &[TextLine]) -> Option<LabelBoxGeometry> {
        let text = Rect::around(self.frame_quads(lines).into_iter().flatten())?;
        let geometry = self.label_box.geometry_around(text)?;
        Some(geometry.mapped(|point| self.to_canvas(point)))
    }

    /// The glyph boxes of `lines` placed along the baseline, in the Label's frame.
    fn frame_quads(&self, lines: &[TextLine]) -> Vec<[Point; 4]> {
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
                        [glyph.position[0] + x, glyph.position[1] + y]
                    });
                quads.push(quad);
            }
        }
        quads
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
