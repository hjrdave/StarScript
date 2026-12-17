//! The shapes render draws for a Frame, generated from its settings and the Canvas.
//!
//! Each style is laid out along one side of the band and turned to the other three. `s` runs
//! along a side from its corner and `t` goes inward from the band's outer edge. Sizes are in
//! shares of the band's width, so a pattern keeps its proportions at every width, and each side
//! holds a whole number of its tiles.

use std::f64::consts::{FRAC_PI_2, TAU};

use crate::color::Color;
use crate::geometry::{Point, Rect};
use crate::map::Canvas;

use super::{Frame, FrameStyle};

/// How far a flattened curve may stray from the true one, in Canvas units.
const TOLERANCE: f64 = 0.05;

/// Closed rings filled in one color by the nonzero rule: rings that overlap are one shape, and
/// a ring that runs the other way cuts a hole.
#[derive(Clone, PartialEq, Debug)]
pub struct FramePiece {
    /// Its color, with the Frame's opacity in its alpha.
    pub color: Color,
    /// Its rings, in workspace units.
    pub rings: Vec<Vec<Point>>,
}

/// What render draws for a Frame: the margin, then the pieces of the band over it. No two
/// pieces of the band overlap, so it fades evenly at any opacity.
#[derive(Clone, PartialEq, Debug)]
pub struct FrameGeometry {
    /// The fill from the Canvas's edge to the band's inner edge, unless the margin is `None`.
    pub margin: Option<FramePiece>,
    /// The band.
    pub band: Vec<FramePiece>,
}

impl Frame {
    /// The Frame's shapes around `canvas`. `None` when the band doesn't fit inside it.
    pub fn geometry(&self, canvas: &Canvas) -> Option<FrameGeometry> {
        let board = canvas.rect();
        let outer = inset(board, self.inset);
        let corner = corner_size(self.style) * self.width;
        if !(outer.width() > 2.0 * corner && outer.height() > 2.0 * corner) {
            return None;
        }
        let mut band = Band {
            outer,
            width: self.width,
            ink: Vec::new(),
            second: Vec::new(),
        };
        let mut shades = Vec::new();
        match self.style {
            FrameStyle::Line => band.line(0.0, 1.0),
            FrameStyle::DoubleLine => {
                band.line(0.0, 0.5);
                band.line(0.84, 1.0);
            }
            FrameStyle::Checkered => band.checkered(),
            FrameStyle::SteppedCorners | FrameStyle::ScoopedCorners => band.cut(self.style),
            FrameStyle::Diamonds => band.diamonds(),
            FrameStyle::GreekKey => band.greek_key(),
            FrameStyle::Rope => band.rope(),
            FrameStyle::Waves => band.waves(),
            FrameStyle::GildedMolding => shades = band.molding(self.color),
        }
        let faded = |color: Color| Color {
            a: (f32::from(color.a) * self.opacity).round() as u8,
            ..color
        };
        let margin = self.margin.color_on(canvas).map(|color| FramePiece {
            color,
            rings: vec![
                rect_ring(board),
                reversed(match self.style {
                    FrameStyle::SteppedCorners | FrameStyle::ScoopedCorners => {
                        band.cut_path(self.style, CUT_LINES[1].0, 0.0)
                    }
                    _ => rect_ring(inset(outer, self.width)),
                }),
            ],
        });
        let band = [(self.color, band.ink), (self.second_color, band.second)]
            .into_iter()
            .chain(shades)
            .filter(|(_, rings)| !rings.is_empty())
            .map(|(color, rings)| FramePiece {
                color: faded(color),
                rings,
            })
            .collect();
        Some(FrameGeometry { margin, band })
    }
}

/// How far along each side a style's corner reaches, in band widths.
fn corner_size(style: FrameStyle) -> f64 {
    match style {
        FrameStyle::SteppedCorners | FrameStyle::ScoopedCorners => CUT_LINES[1].0 + CUT + 0.1,
        FrameStyle::Rope => ROPE_CORNER,
        _ => 1.0,
    }
}

/// How far the stepped and scooped corners cut in, in band widths.
const CUT: f64 = 2.47;
/// The two lines of those styles: the middle and half the thickness of each, in band widths.
const CUT_LINES: [(f64, f64); 2] = [(0.185, 0.185), (0.926, 0.074)];
/// Where a Rope's corner ring is centered, and the radius of its disc, in band widths.
const ROPE_RING: (f64, f64) = (0.55, 0.83);
/// Where a Rope's cord starts, clear of the corner ring.
const ROPE_CORNER: f64 = ROPE_RING.0 + ROPE_RING.1;

/// The band being drawn: the rings in the Frame's color and those in its second color.
struct Band {
    outer: Rect,
    width: f64,
    ink: Vec<Vec<Point>>,
    second: Vec<Vec<Point>>,
}

impl Band {
    /// The length of side `side`: 0 is the top, then clockwise.
    fn length(&self, side: usize) -> f64 {
        if side.is_multiple_of(2) {
            self.outer.width()
        } else {
            self.outer.height()
        }
    }

    /// A point on `side`, `s` along it and `t` in from the outer edge, in Canvas units.
    fn at(&self, side: usize, [s, t]: Point) -> Point {
        let Rect { min, max } = self.outer;
        match side {
            0 => [min[0] + s, min[1] + t],
            1 => [max[0] - t, min[1] + s],
            2 => [max[0] - s, max[1] - t],
            _ => [min[0] + t, max[1] - s],
        }
    }

    /// `ring`, in Canvas units along `side`, where it goes around the Canvas.
    fn turned(&self, side: usize, ring: &[Point]) -> Vec<Point> {
        ring.iter().map(|&point| self.at(side, point)).collect()
    }

    /// A line around the whole band, from `a` to `b` in from its outer edge, in band widths.
    fn line(&mut self, a: f64, b: f64) {
        let w = self.width;
        self.ink.push(rect_ring(inset(self.outer, a * w)));
        self.ink.push(reversed(rect_ring(inset(self.outer, b * w))));
    }

    /// Calls `draw` for every tile of every side between corners `corner` band widths long:
    /// with the band, the side, where the tile starts, its length and its number. Each side
    /// has the whole number of tiles (the odd one if `odd`) nearest `size` band widths long.
    fn tiles(
        &mut self,
        corner: f64,
        size: f64,
        odd: bool,
        mut draw: impl FnMut(&mut Self, usize, f64, f64, usize),
    ) {
        let corner = corner * self.width;
        for side in 0..4 {
            let length = self.length(side) - 2.0 * corner;
            let fit = length / (size * self.width);
            let count = if odd {
                odd_count(fit)
            } else {
                fit.round().max(1.0) as usize
            };
            let tile = length / count as f64;
            for i in 0..count {
                draw(self, side, corner + tile * i as f64, tile, i);
            }
        }
    }

    /// Blocks that start and end in the second color, so the corner squares carry on the
    /// alternation around the Canvas.
    fn checkered(&mut self) {
        let w = self.width;
        self.line(0.0, 0.1);
        self.line(0.9, 1.0);
        self.tiles(1.0, 2.4, true, |band, side, s, tile, i| {
            let ring = band.turned(side, &block([s, 0.1 * w], [s + tile, 0.9 * w]));
            if i.is_multiple_of(2) {
                band.second.push(ring);
            } else {
                band.ink.push(ring);
            }
        });
        for side in 0..4 {
            let ring = self.turned(side, &block([0.0, 0.0], [w, w]));
            self.ink.push(ring);
        }
    }

    /// The two lines of the stepped and scooped styles, and the scooped corners' dots.
    fn cut(&mut self, style: FrameStyle) {
        for (middle, half) in CUT_LINES {
            let outside = self.cut_path(style, middle, -half);
            let inside = reversed(self.cut_path(style, middle, half));
            self.ink.extend([outside, inside]);
        }
        if style == FrameStyle::ScoopedCorners {
            let w = self.width;
            for side in 0..4 {
                let dot = self.turned(side, &circle([0.926 * w, 0.926 * w], 0.432 * w));
                self.ink.push(dot);
            }
        }
    }

    /// The path around the band whose corners are cut in, `middle` in from the outer edge and
    /// then moved `offset` further in all along it, in band widths.
    fn cut_path(&self, style: FrameStyle, middle: f64, offset: f64) -> Vec<Point> {
        let w = self.width;
        let (m, d, c) = (middle * w, offset * w, CUT * w);
        let edge = m + d;
        let corner = if style == FrameStyle::SteppedCorners {
            let half = edge + c / 2.0;
            vec![
                [edge, edge + c],
                [half, edge + c],
                [half, half],
                [edge + c, half],
                [edge + c, edge],
            ]
        } else {
            // A quarter circle around the corner of the middle path, so the line keeps its
            // thickness around it.
            let radius = c + d;
            let start = (d / radius).asin();
            let steps = segments(radius).div_ceil(4);
            let sweep = FRAC_PI_2 - 2.0 * start;
            (0..=steps)
                .map(|i| FRAC_PI_2 - start - sweep * i as f64 / steps as f64)
                .map(|angle| [m + radius * angle.cos(), m + radius * angle.sin()])
                .collect()
        };
        (0..4).flat_map(|side| self.turned(side, &corner)).collect()
    }

    fn diamonds(&mut self) {
        let w = self.width;
        self.line(0.0, 1.0);
        self.tiles(1.0, 1.43, false, |band, side, s, tile, _| {
            let diamond = [
                [s, 0.5 * w],
                [s + tile / 2.0, 0.14 * w],
                [s + tile, 0.5 * w],
                [s + tile / 2.0, 0.86 * w],
            ];
            band.inlay(side, &diamond);
        });
        for side in 0..4 {
            self.inlay(side, &circle([0.5 * w, 0.5 * w], 0.29 * w));
        }
    }

    /// Cuts `ring` out of the band's color and fills it with the second color.
    fn inlay(&mut self, side: usize, ring: &[Point]) {
        let ring = self.turned(side, ring);
        self.ink.push(reversed(ring.clone()));
        self.second.push(ring);
    }

    fn greek_key(&mut self) {
        let w = self.width;
        self.line(0.0, 0.08);
        self.line(0.92, 1.0);
        let half = 0.046 * w;
        // The rows the key's strokes run along, from the outermost to the base line.
        let [top, middle, low, base] = [0.216, 0.441, 0.638, 0.778].map(|t| t * w);
        self.tiles(0.973, 0.973, false, |band, side, s, tile, _| {
            let x = |sixths: f64| s + tile * sixths / 6.0;
            let strokes = [
                ([x(0.0), base], [x(6.0), base]),
                ([x(1.0), top], [x(1.0), base]),
                ([x(1.0), top], [x(5.0), top]),
                ([x(5.0), top], [x(5.0), low]),
                ([x(3.0), low], [x(5.0), low]),
                ([x(3.0), middle], [x(3.0), low]),
            ];
            for (i, (a, b)) in strokes.into_iter().enumerate() {
                // The base line meets the next tile's; the others turn a corner at their ends.
                let end = if i == 0 { 0.0 } else { half };
                let ring = if a[1] == b[1] {
                    block([a[0] - end, a[1] - half], [b[0] + end, b[1] + half])
                } else {
                    block([a[0] - half, a[1] - half], [b[0] + half, b[1] + half])
                };
                let ring = band.turned(side, &ring);
                band.ink.push(ring);
            }
        });
        for side in 0..4 {
            let square = |a: f64, b: f64| block([a * w, a * w], [b * w, b * w]);
            let rings = [
                self.turned(side, &square(0.17, 0.824)),
                reversed(self.turned(side, &square(0.262, 0.732))),
                self.turned(side, &square(0.41, 0.584)),
            ];
            self.ink.extend(rings);
        }
    }

    /// The cord is the Frame's color with the strands cut out of it. The corner rings are a
    /// little wider than the cord.
    fn rope(&mut self) {
        let w = self.width;
        let (center, radius) = ROPE_RING;
        let hole = 0.68;
        for side in 0..4 {
            // From inside one corner's disc to inside the next, clear of the holes in them.
            let start = (center + (hole + radius) / 2.0) * w;
            let end = self.length(side) - start;
            let cord = self.turned(side, &block([start, 0.0], [end, w]));
            let disc = |r: f64| circle([center * w, center * w], r * w);
            let rings = [
                cord,
                self.turned(side, &disc(radius)),
                reversed(self.turned(side, &disc(hole))),
                self.turned(side, &disc(0.39)),
                reversed(self.turned(side, &disc(0.26))),
            ];
            self.ink.extend(rings);
            let rings = [
                self.turned(side, &disc(hole)),
                reversed(self.turned(side, &disc(0.39))),
                self.turned(side, &disc(0.26)),
            ];
            self.second.extend(rings);
        }
        self.tiles(ROPE_CORNER, 0.87, false, |band, side, s, tile, i| {
            let last = band.length(side) - ROPE_CORNER * w;
            // Strands lean by one tile, so half of one shows before the first.
            let leans = if i == 0 { vec![s - tile, s] } else { vec![s] };
            for from in leans {
                band.strand(side, from, tile, last);
            }
        });
    }

    /// One strand of the cord: the space between two S-shaped lines a tile apart, kept between
    /// the cord's ends.
    fn strand(&mut self, side: usize, from: f64, tile: f64, last: f64) {
        let w = self.width;
        let gap = 0.09 * w;
        let first = ROPE_CORNER * w;
        let (inner, outer) = (0.9 * w, 0.1 * w);
        let line = |shift: f64| {
            (0..=12).map(move |i| {
                let [x, t] = cubic(
                    [0.0, inner],
                    [0.2 * tile, (inner + outer) / 2.0],
                    [0.8 * tile, (inner + outer) / 2.0],
                    [tile, outer],
                    f64::from(i) / 12.0,
                );
                [(from + shift + x).clamp(first, last), t]
            })
        };
        let ring: Vec<Point> = line(gap).chain(line(tile - gap).rev()).collect();
        // A strand past either end has nothing left of it.
        if ring.iter().any(|p| (p[0] - ring[0][0]).abs() > 1e-9) {
            let ring = self.turned(side, &solid(ring));
            self.ink.push(reversed(ring.clone()));
            self.second.push(ring);
        }
    }

    fn waves(&mut self) {
        let w = self.width;
        self.line(0.0, 0.133);
        self.line(0.933, 1.0);
        let half = 0.053 * w;
        let (base, crest, tip) = (0.733 * w, 0.3 * w, 0.5 * w);
        self.tiles(1.0, 1.333, false, |band, side, s, tile, _| {
            let x = |share: f64| s + tile * share;
            let rise = (0..24).map(|i| {
                cubic(
                    [x(0.0), base],
                    [x(0.45), base],
                    [x(0.35), 0.233 * w],
                    [x(0.7), crest],
                    f64::from(i) / 24.0,
                )
            });
            let curl = (0..=24).map(|i| {
                cubic(
                    [x(0.7), crest],
                    [x(0.95), 0.367 * w],
                    [x(0.8), 0.633 * w],
                    [x(0.62), tip],
                    f64::from(i) / 24.0,
                )
            });
            let line: Vec<Point> = rise.chain(curl).collect();
            let rings = [
                stroke(&line, half),
                circle([x(0.62), tip], half),
                block([x(0.5), base - half], [x(1.0), base + half]),
                circle([x(0.5), base], half),
            ];
            for ring in rings {
                let ring = band.turned(side, &ring);
                band.ink.push(ring);
            }
        });
        for side in 0..4 {
            let dot = self.turned(side, &circle([0.533 * w, 0.533 * w], 0.2 * w));
            self.ink.push(dot);
        }
    }

    /// The molding's shaded bands, mitered at the corners by a dark line.
    fn molding(&self, color: Color) -> Vec<(Color, Vec<Vec<Point>>)> {
        // Where each band ends, in band widths, and how far its shade is from the color:
        // towards black below 0, towards white above.
        const BANDS: [(f64, f32); 7] = [
            (0.143, -0.55),
            (0.333, -0.08),
            (0.429, 0.5),
            (0.714, 0.0),
            (0.857, -0.32),
            (0.929, 0.35),
            (1.0, -0.65),
        ];
        let w = self.width;
        let miter = 0.024 * w;
        let mut from = 0.0;
        let mut shades = Vec::new();
        for (to, shade) in BANDS {
            let (a, b) = (from * w, to * w);
            let sides = (0..4)
                .map(|side| {
                    let length = self.length(side);
                    let ring = [
                        [a + miter, a],
                        [length - a - miter, a],
                        [length - b - miter, b],
                        [b + miter, b],
                    ];
                    self.turned(side, &ring)
                })
                .collect();
            shades.push((shaded(color, shade), sides));
            from = to;
        }
        let miters = (0..4).map(|side| {
            let ring = [
                [0.0, 0.0],
                [miter, 0.0],
                [w + miter, w],
                [w, w],
                [w, w + miter],
                [0.0, miter],
            ];
            self.turned(side, &ring)
        });
        shades.push((shaded(color, -0.65), miters.collect()));
        shades
    }
}

/// `color` mixed towards black by `-by` when it is below 0, or towards white by `by`.
fn shaded(color: Color, by: f32) -> Color {
    let to = if by < 0.0 { 0.0 } else { 255.0 };
    let mix = |v: u8| (f32::from(v) + (to - f32::from(v)) * by.abs()).round() as u8;
    Color {
        r: mix(color.r),
        g: mix(color.g),
        b: mix(color.b),
        a: color.a,
    }
}

/// The odd number at least 1 nearest `fit`.
fn odd_count(fit: f64) -> usize {
    let half = ((fit - 1.0) / 2.0).round().max(0.0);
    2 * half as usize + 1
}

/// `rect` with every edge moved `by` inward.
fn inset(rect: Rect, by: f64) -> Rect {
    Rect {
        min: [rect.min[0] + by, rect.min[1] + by],
        max: [rect.max[0] - by, rect.max[1] - by],
    }
}

fn block(min: Point, max: Point) -> Vec<Point> {
    rect_ring(Rect { min, max })
}

/// The corners of `rect`, clockwise on screen, as every solid ring here runs.
fn rect_ring(Rect { min, max }: Rect) -> Vec<Point> {
    vec![min, [max[0], min[1]], max, [min[0], max[1]]]
}

fn reversed(mut ring: Vec<Point>) -> Vec<Point> {
    ring.reverse();
    ring
}

/// `ring` running clockwise on screen.
fn solid(ring: Vec<Point>) -> Vec<Point> {
    let area: f64 = (0..ring.len())
        .map(|i| (ring[i], ring[(i + 1) % ring.len()]))
        .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
        .sum();
    if area < 0.0 { reversed(ring) } else { ring }
}

/// How many straight segments a circle of `radius` is flattened to.
fn segments(radius: f64) -> usize {
    let angle = (1.0 - (TOLERANCE / radius.max(TOLERANCE)).min(1.0)).acos();
    ((TAU / (2.0 * angle)).ceil() as usize).clamp(12, 256)
}

fn circle(center: Point, radius: f64) -> Vec<Point> {
    let count = segments(radius);
    (0..count)
        .map(|i| TAU * i as f64 / count as f64)
        .map(|angle| {
            [
                center[0] + radius * angle.cos(),
                center[1] + radius * angle.sin(),
            ]
        })
        .collect()
}

/// The point at `at`, from 0 to 1, of the cubic Bézier through `a` and `d`.
fn cubic(a: Point, b: Point, c: Point, d: Point, at: f64) -> Point {
    let u = 1.0 - at;
    [0, 1].map(|axis| {
        u * u * u * a[axis]
            + 3.0 * u * u * at * b[axis]
            + 3.0 * u * at * at * c[axis]
            + at * at * at * d[axis]
    })
}

/// The outline of a smooth `line` drawn `2 * half` thick, with flat ends.
fn stroke(line: &[Point], half: f64) -> Vec<Point> {
    let edge = |sign: f64| {
        (0..line.len()).map(move |i| {
            let before = line[i.saturating_sub(1)];
            let after = line[(i + 1).min(line.len() - 1)];
            let [x, y] = [after[0] - before[0], after[1] - before[1]];
            let length = x.hypot(y).max(f64::MIN_POSITIVE);
            [
                line[i][0] + sign * half * y / length,
                line[i][1] - sign * half * x / length,
            ]
        })
    };
    // The left edge forward and the right edge back run clockwise on screen.
    edge(1.0).chain(edge(-1.0).rev()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odd_counts_round_to_the_nearest_odd_number() {
        assert_eq!(odd_count(0.2), 1);
        assert_eq!(odd_count(2.9), 3);
        assert_eq!(odd_count(4.1), 5);
        assert_eq!(odd_count(5.9), 5);
    }

    #[test]
    fn a_stroke_runs_the_same_way_round_as_a_block() {
        let right = stroke(&[[0.0, 0.0], [5.0, 0.0], [10.0, 0.0]], 1.0);
        assert_eq!(solid(right.clone()), right);
        let back = stroke(&[[10.0, 3.0], [5.0, 3.0], [0.0, 3.0]], 1.0);
        assert_eq!(solid(back.clone()), back);
    }
}
