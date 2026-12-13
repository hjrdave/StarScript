//! Label boxes: a rectangle, rounded rectangle or banner drawn behind a Label's text, set on
//! its Label style or on the Label itself (ADR 0038).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::color::Color;
use crate::extra::Extra;
use crate::geometry::{Point, Rect, ring_contains};

/// The outline of a Label box.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LabelBoxShape {
    /// No box: the text is drawn on its own.
    #[default]
    None,
    /// A rectangle around the text.
    Rectangle,
    /// A rectangle with rounded corners.
    Rounded,
    /// A banner: a ribbon around the text with a folded, notched end on each side.
    Banner,
}

/// A box or banner drawn behind a Label's text, with its own fill and outline. Its size
/// follows the text: the text's bounds, grown by `padding` on every side.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct LabelBox {
    /// The box's outline; [`LabelBoxShape::None`] draws no box.
    pub shape: LabelBoxShape,
    /// The space between the text and the box's edge, in Canvas units.
    pub padding: f64,
    /// The corners' radius for a rounded box, in Canvas units, at most half the box's height
    /// or width.
    pub corner_radius: f64,
    /// How far each end of a banner reaches past the box, in Canvas units.
    pub ends: f64,
    /// The fill color.
    pub fill: Color,
    /// The fill's opacity, from 0 (transparent) to 1 (opaque).
    pub fill_opacity: f32,
    /// The outline color.
    pub outline: Color,
    /// The outline's width in Canvas units, centered on the box's edge. 0 draws none.
    pub outline_width: f64,
    /// Fields from a newer file format that this version keeps without reading.
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for LabelBox {
    /// No box, with settings ready for when a shape is chosen.
    fn default() -> Self {
        Self {
            shape: LabelBoxShape::None,
            padding: 12.0,
            corner_radius: 8.0,
            ends: 24.0,
            fill: Color::rgb(0xf4, 0xec, 0xd8),
            fill_opacity: 1.0,
            outline: Color::rgb(0x2b, 0x21, 0x18),
            outline_width: 2.0,
            extra: Extra::new(),
        }
    }
}

impl LabelBox {
    /// Why the box can't be drawn, if it can't. Checked whatever the shape, so a box keeps
    /// valid settings while it is hidden.
    pub fn problem(&self) -> Option<&'static str> {
        let non_negative = |v: f64| v.is_finite() && v >= 0.0;
        if !non_negative(self.padding) {
            return Some("the box padding must be 0 or more");
        }
        if !non_negative(self.corner_radius) {
            return Some("the box corner radius must be 0 or more");
        }
        if !non_negative(self.ends) {
            return Some("the banner ends must be 0 or more");
        }
        if !(0.0..=1.0).contains(&self.fill_opacity) {
            return Some("the box fill opacity must be from 0 to 1");
        }
        if !non_negative(self.outline_width) {
            return Some("the box outline width must be 0 or more");
        }
        None
    }

    /// The box around `text`, the text's bounds in the Label's frame (y down), in that
    /// frame; `None` when the shape is [`LabelBoxShape::None`].
    pub(crate) fn geometry_around(&self, text: Rect) -> Option<LabelBoxGeometry> {
        let pad = self.padding;
        let body = Rect {
            min: [text.min[0] - pad, text.min[1] - pad],
            max: [text.max[0] + pad, text.max[1] + pad],
        };
        let (body, ends) = match self.shape {
            LabelBoxShape::None => return None,
            LabelBoxShape::Rectangle => (rectangle(body), Vec::new()),
            LabelBoxShape::Rounded => (rounded(body, self.corner_radius), Vec::new()),
            LabelBoxShape::Banner => (rectangle(body), banner_ends(body, self.ends)),
        };
        Some(LabelBoxGeometry {
            body,
            ends,
            outline_width: self.outline_width,
        })
    }
}

/// How many segments each rounded corner is drawn with.
const CORNER_SEGMENTS: usize = 8;

/// Where a Label box lands on the Canvas, for render to draw: the end pieces first, then the
/// body over them. Every ring runs clockwise on the Canvas; each is filled with the box's fill
/// and stroked with its outline.
#[derive(Clone, PartialEq, Debug)]
pub struct LabelBoxGeometry {
    /// The box itself, around the text.
    pub body: Vec<Point>,
    /// A banner's two ends, left then right; empty for the other shapes.
    pub ends: Vec<BannerEnd>,
    /// The outline's width, centered on each ring.
    pub outline_width: f64,
}

/// One end of a banner: the ribbon's tail, dropped below the body and notched at its outer
/// edge, and the fold that joins it to the body.
#[derive(Clone, PartialEq, Debug)]
pub struct BannerEnd {
    /// The tail, which reaches under the body.
    pub tail: Vec<Point>,
    /// The triangle under the body's bottom corner where the ribbon folds back, drawn shaded.
    pub fold: Vec<Point>,
}

impl LabelBoxGeometry {
    /// Every ring in drawing order: each end's tail then fold, then the body.
    pub fn rings(&self) -> impl Iterator<Item = &[Point]> {
        self.ends
            .iter()
            .flat_map(|end| [end.tail.as_slice(), end.fold.as_slice()])
            .chain([self.body.as_slice()])
    }

    /// The box around every ring and half the outline's width past it.
    pub fn bounds(&self) -> Option<Rect> {
        let half = self.outline_width / 2.0;
        Rect::around(self.rings().flatten().copied()).map(|rect| Rect {
            min: [rect.min[0] - half, rect.min[1] - half],
            max: [rect.max[0] + half, rect.max[1] + half],
        })
    }

    /// Whether `point` falls inside the body or an end piece. The outer half of the outline
    /// does not count, so a point there is in [`Self::bounds`] but not picked.
    pub fn contains(&self, point: Point) -> bool {
        self.rings().any(|ring| ring_contains(ring, point))
    }

    /// The geometry with every point mapped by `to_canvas`.
    pub(crate) fn mapped(self, to_canvas: impl Fn(Point) -> Point) -> Self {
        let map = |ring: Vec<Point>| ring.into_iter().map(&to_canvas).collect();
        Self {
            body: map(self.body),
            ends: self
                .ends
                .into_iter()
                .map(|end| BannerEnd {
                    tail: map(end.tail),
                    fold: map(end.fold),
                })
                .collect(),
            outline_width: self.outline_width,
        }
    }
}

/// `rect`'s corners, clockwise from the top-left.
fn rectangle(rect: Rect) -> Vec<Point> {
    let Rect {
        min: [l, t],
        max: [r, b],
    } = rect;
    vec![[l, t], [r, t], [r, b], [l, b]]
}

/// `rect` with corners of `radius`, at most half its height or width, clockwise from the top
/// edge. Where two corners meet, the ring holds their shared point once.
fn rounded(rect: Rect, radius: f64) -> Vec<Point> {
    let Rect {
        min: [l, t],
        max: [r, b],
    } = rect;
    let radius = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    if radius <= 0.0 {
        return rectangle(rect);
    }
    let corners = [
        ([r - radius, t + radius], -90.0_f64),
        ([r - radius, b - radius], 0.0),
        ([l + radius, b - radius], 90.0),
        ([l + radius, t + radius], 180.0),
    ];
    let mut ring: Vec<Point> = Vec::new();
    for ([cx, cy], start) in corners {
        for k in 0..=CORNER_SEGMENTS {
            let angle = (start + 90.0 * k as f64 / CORNER_SEGMENTS as f64).to_radians();
            let point = [cx + radius * angle.cos(), cy + radius * angle.sin()];
            if ring.last().is_none_or(|last| !same(*last, point)) {
                ring.push(point);
            }
        }
    }
    if ring.len() > 1 && same(ring[0], ring[ring.len() - 1]) {
        ring.pop();
    }
    ring
}

/// Whether two points are the same but for rounding.
fn same(a: Point, b: Point) -> bool {
    (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
}

/// A banner's left and right ends for `body`: each tail drops a
/// quarter of the body's height, reaches `ends` past the body and is notched a third of that.
fn banner_ends(body: Rect, ends: f64) -> Vec<BannerEnd> {
    let Rect {
        min: [l, t],
        max: [r, b],
    } = body;
    let drop = (b - t) / 4.0;
    let notch = ends / 3.0;
    let (top, bottom) = (t + drop, b + drop);
    let middle = (top + bottom) / 2.0;
    vec![
        BannerEnd {
            tail: vec![
                [l - ends, top],
                [l + drop, top],
                [l + drop, bottom],
                [l - ends, bottom],
                [l - ends + notch, middle],
            ],
            fold: vec![[l, b], [l + drop, bottom], [l, bottom]],
        },
        BannerEnd {
            tail: vec![
                [r - drop, top],
                [r + ends, top],
                [r + ends - notch, middle],
                [r + ends, bottom],
                [r - drop, bottom],
            ],
            fold: vec![[r, b], [r, bottom], [r - drop, bottom]],
        },
    ]
}
