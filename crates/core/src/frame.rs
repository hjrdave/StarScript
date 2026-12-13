//! Frames: a decorative border around a board, the Canvas or an Artboard (ADR 0034).
//!
//! A Frame stores only its settings. The board it frames is the Object's membership, so its
//! geometry is generated from that board's current rectangle and follows the board when it
//! is resized. The band runs around the board `inset` in from its edge and is `width` wide.
//! Every piece of the geometry is in Canvas units, and no two pieces overlap, so render can
//! draw them all at the Frame's opacity.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::color::Color;
use crate::extra::Extra;
use crate::geometry::{Point, Rect};
use crate::id::Id;
use crate::map::Map;
use crate::node::{Membership, Node, ObjectKind};

/// The widest a Frame's band, and its largest inset, can be, in Canvas units.
pub const MAX_FRAME_WIDTH: f64 = 100_000.0;

/// The shortest a checker block can be, in Canvas units.
pub const MIN_FRAME_BLOCK_LENGTH: f64 = 1.0;

/// How a Frame's band is drawn. Tagged by `kind`, so styles drawn from Assets can be added
/// later beside these generated ones.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FrameStyle {
    /// One line as wide as the band.
    #[default]
    Line,
    /// A thick line along the outer side of the band and a thin one along its inner side.
    DoubleLine,
    /// Blocks alternating between the two colors along the band.
    Checkered {
        /// About how long each block is, in Canvas units. Each side fits a whole, odd number
        /// of equal blocks, so the blocks may be a little longer or shorter than this.
        block_length: f64,
    },
}

/// What a Frame has at its four corners.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FrameCorners {
    /// The band turns the corner.
    #[default]
    None,
    /// A square as wide as the band, where the band stops.
    Square,
    /// A quarter circle as wide as the band, where the band stops, rounding the corner.
    QuarterCircle,
}

/// A decorative border around the board the Object belongs to.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Frame {
    /// How far in from the board's edge the band's outer edge is, in Canvas units.
    pub inset: f64,
    /// How wide the band is, in Canvas units.
    pub width: f64,
    /// How the band is drawn.
    pub style: FrameStyle,
    /// What the corners have.
    pub corners: FrameCorners,
    /// The color of the lines, the corner pieces and every other checker block.
    pub color: Color,
    /// The color of the checker blocks between those in `color`.
    pub second_color: Color,
    /// From 0 (transparent) to 1 (opaque).
    pub opacity: f32,
    /// Fields from a newer file format that this version keeps without reading.
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for Frame {
    /// A black line 8 units wide, 16 units in from the board's edge, with plain corners.
    fn default() -> Self {
        Self {
            inset: 16.0,
            width: 8.0,
            style: FrameStyle::Line,
            corners: FrameCorners::None,
            color: Color::BLACK,
            second_color: Color::WHITE,
            opacity: 1.0,
            extra: Extra::new(),
        }
    }
}

/// One filled rectangle of a Frame.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FrameRect {
    /// Where it is, in Canvas units.
    pub rect: Rect,
    /// Its color.
    pub color: Color,
}

/// One filled quarter of a circle: a rounded Frame corner.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FrameQuarterCircle {
    /// The circle's center, in Canvas units.
    pub center: Point,
    /// The circle's radius, in Canvas units.
    pub radius: f64,
    /// Which quarter of the circle, which is also the corner of the board it rounds.
    pub quarter: Quadrant,
    /// Its color.
    pub color: Color,
}

/// One quarter of a circle, named by its direction from the center (y points down).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quadrant {
    /// Up and to the left.
    TopLeft,
    /// Up and to the right.
    TopRight,
    /// Down and to the right.
    BottomRight,
    /// Down and to the left.
    BottomLeft,
}

/// What render draws for a Frame: rectangles (lines are thin rectangles) and quarter circles.
/// No two pieces overlap.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct FrameGeometry {
    /// The band's lines and checker blocks, and square corner pieces.
    pub rects: Vec<FrameRect>,
    /// Rounded corner pieces.
    pub quarter_circles: Vec<FrameQuarterCircle>,
}

/// Where a double line's thick line ends and its thin line starts, as fractions of the band
/// width from its outer edge.
const DOUBLE_LINE_THICK: f64 = 0.5;
const DOUBLE_LINE_THIN_START: f64 = 0.75;

impl Frame {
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
        if let FrameStyle::Checkered { block_length } = self.style
            && !(MIN_FRAME_BLOCK_LENGTH..=MAX_FRAME_WIDTH).contains(&block_length)
        {
            return Some(format!(
                "the block length must be from {MIN_FRAME_BLOCK_LENGTH} to {MAX_FRAME_WIDTH}, \
                 not {block_length}"
            ));
        }
        None
    }

    /// The Frame's pieces around `board`. Empty when the band does not fit inside it.
    pub fn geometry(&self, board: Rect) -> FrameGeometry {
        let mut out = FrameGeometry::default();
        let w = self.width;
        let outer = Rect {
            min: [board.min[0] + self.inset, board.min[1] + self.inset],
            max: [board.max[0] - self.inset, board.max[1] - self.inset],
        };
        if !(outer.width() > 2.0 * w && outer.height() > 2.0 * w) {
            return out;
        }
        let stops = self.corners != FrameCorners::None;
        match self.style {
            FrameStyle::Line => strip(&mut out, outer, w, 0.0, w, stops, self.color),
            FrameStyle::DoubleLine => {
                strip(
                    &mut out,
                    outer,
                    w,
                    0.0,
                    w * DOUBLE_LINE_THICK,
                    stops,
                    self.color,
                );
                let thin = w * DOUBLE_LINE_THIN_START;
                strip(&mut out, outer, w, thin, w, stops, self.color);
            }
            FrameStyle::Checkered { block_length } => {
                self.checkers(&mut out, outer, block_length);
            }
        }
        self.corner_pieces(&mut out, outer);
        out
    }

    /// The checker blocks: each side between the corner squares holds an odd number of equal
    /// blocks, starting and ending in `second_color`, so the corner squares (in `color`, or
    /// the corner pieces) continue the alternation around the board.
    fn checkers(&self, out: &mut FrameGeometry, outer: Rect, block_length: f64) {
        let w = self.width;
        let (x0, y0, x1, y1) = (outer.min[0], outer.min[1], outer.max[0], outer.max[1]);
        let color = |i: usize| {
            if i.is_multiple_of(2) {
                self.second_color
            } else {
                self.color
            }
        };
        let mut side = |start: f64, end: f64, place: &dyn Fn(f64, f64) -> Rect| {
            let n = odd_count((end - start) / block_length);
            let step = (end - start) / n as f64;
            for i in 0..n {
                // The last block ends exactly at `end`, whatever rounding the steps gather.
                let to = if i + 1 == n {
                    end
                } else {
                    start + step * (i + 1) as f64
                };
                out.rects.push(FrameRect {
                    rect: place(start + step * i as f64, to),
                    color: color(i),
                });
            }
        };
        side(x0 + w, x1 - w, &|a, b| rect([a, y0], [b, y0 + w]));
        side(y0 + w, y1 - w, &|a, b| rect([x1 - w, a], [x1, b]));
        side(x0 + w, x1 - w, &|a, b| rect([a, y1 - w], [b, y1]));
        side(y0 + w, y1 - w, &|a, b| rect([x0, a], [x0 + w, b]));
        if self.corners == FrameCorners::None {
            for corner in corner_squares(outer, w) {
                out.rects.push(FrameRect {
                    rect: corner,
                    color: self.color,
                });
            }
        }
    }

    fn corner_pieces(&self, out: &mut FrameGeometry, outer: Rect) {
        let w = self.width;
        match self.corners {
            FrameCorners::None => {}
            FrameCorners::Square => {
                out.rects
                    .extend(corner_squares(outer, w).map(|rect| FrameRect {
                        rect,
                        color: self.color,
                    }));
            }
            FrameCorners::QuarterCircle => {
                let (x0, y0, x1, y1) = (outer.min[0], outer.min[1], outer.max[0], outer.max[1]);
                let pieces = [
                    ([x0 + w, y0 + w], Quadrant::TopLeft),
                    ([x1 - w, y0 + w], Quadrant::TopRight),
                    ([x1 - w, y1 - w], Quadrant::BottomRight),
                    ([x0 + w, y1 - w], Quadrant::BottomLeft),
                ];
                out.quarter_circles
                    .extend(pieces.map(|(center, quarter)| FrameQuarterCircle {
                        center,
                        radius: w,
                        quarter,
                        color: self.color,
                    }));
            }
        }
    }
}

/// The smallest odd number at least 1 nearest `fit`.
fn odd_count(fit: f64) -> usize {
    let half = ((fit - 1.0) / 2.0).round().max(0.0);
    // `fit` is at most a board side over the shortest block, far inside `usize`.
    2 * half as usize + 1
}

fn rect(min: Point, max: Point) -> Rect {
    Rect { min, max }
}

/// The `w`-wide squares in the corners of `outer`, clockwise from the top left.
fn corner_squares(outer: Rect, w: f64) -> [Rect; 4] {
    let (x0, y0, x1, y1) = (outer.min[0], outer.min[1], outer.max[0], outer.max[1]);
    [
        rect([x0, y0], [x0 + w, y0 + w]),
        rect([x1 - w, y0], [x1, y0 + w]),
        rect([x1 - w, y1 - w], [x1, y1]),
        rect([x0, y1 - w], [x0 + w, y1]),
    ]
}

/// One line of the band, from `a` to `b` in from `outer`'s edge (`a < b <= w`), as four
/// rectangles: top, right, bottom, left. The top and bottom run the full width and the
/// sides fit between them, unless the band `stops` at `w`-wide corner pieces.
fn strip(out: &mut FrameGeometry, outer: Rect, w: f64, a: f64, b: f64, stops: bool, color: Color) {
    let (x0, y0, x1, y1) = (outer.min[0], outer.min[1], outer.max[0], outer.max[1]);
    let (across, down) = if stops { (w, w) } else { (a, b) };
    let rects = [
        rect([x0 + across, y0 + a], [x1 - across, y0 + b]),
        rect([x1 - b, y0 + down], [x1 - a, y1 - down]),
        rect([x0 + across, y1 - b], [x1 - across, y1 - a]),
        rect([x0 + a, y0 + down], [x0 + b, y1 - down]),
    ];
    out.rects
        .extend(rects.map(|rect| FrameRect { rect, color }));
}

impl Map {
    /// The rectangle of the board a Frame with `membership` frames: the Canvas, an Artboard,
    /// or `None` off the boards.
    fn framed_board(&self, membership: Membership) -> Option<Rect> {
        match membership {
            Membership::Canvas => Some(self.canvas().rect()),
            Membership::Board(id) => self.board(id).map(|board| board.canvas.rect()),
            Membership::OffCanvas => None,
        }
    }

    /// The geometry of Frame `id` around the board it belongs to, as that board is now.
    /// `None` when `id` is not a Frame or the Frame is on no board.
    pub fn frame_geometry(&self, id: Id) -> Option<FrameGeometry> {
        let Some(Node::Object(object)) = self.node(id) else {
            return None;
        };
        let ObjectKind::Frame(frame) = &object.kind else {
            return None;
        };
        Some(frame.geometry(self.framed_board(object.membership)?))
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
    fn styles_are_stored_by_kind() {
        let style = FrameStyle::Checkered { block_length: 5.0 };
        let json = serde_json::to_string(&style).unwrap();
        assert_eq!(json, r#"{"kind":"checkered","block_length":5.0}"#);
    }

    #[test]
    fn odd_counts_round_to_the_nearest_odd_number() {
        assert_eq!(odd_count(0.2), 1);
        assert_eq!(odd_count(2.9), 3);
        assert_eq!(odd_count(4.1), 5);
        assert_eq!(odd_count(5.9), 5);
    }

    #[test]
    fn out_of_range_settings_are_problems() {
        assert!(Frame::default().problem().is_none());
        let bad = [
            Frame {
                width: 0.0,
                ..Frame::default()
            },
            Frame {
                inset: -1.0,
                ..Frame::default()
            },
            Frame {
                opacity: f32::NAN,
                ..Frame::default()
            },
            Frame {
                style: FrameStyle::Checkered { block_length: 0.5 },
                ..Frame::default()
            },
        ];
        for frame in bad {
            assert!(frame.problem().is_some(), "{frame:?}");
        }
    }
}
