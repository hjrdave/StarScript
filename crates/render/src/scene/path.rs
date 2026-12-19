//! Paths (ADR 0033): each stroke of the Path style along core's smoothed line, cut into the
//! style's dashes or dots.

use std::sync::Arc;

use lyon::math::point;
use starscript_core::{FillStyle, PathPattern, Point};

use crate::color::ColorExt as _;
use crate::vector::{Paint, VectorGroup, VectorShape};

/// How far a corner of a Double Path's stroke may reach from the line, as a multiple of its
/// offset, so a sharp turn never throws it far out.
const MITER_LIMIT: f64 = 4.0;

/// What a Path draws, faded by `opacity` (its own and its Groups'): one group with a shape per
/// stroke (two for Double), so a faded Path shows no seams where its strokes or dashes meet.
/// `None` when the Path has no line to draw.
pub(super) fn group(path: &starscript_core::Path, opacity: f32) -> Option<VectorGroup> {
    // Without repeated points, so every segment has a direction. The length is measured here
    // rather than with `Path::length`, which would smooth the line again; it is the same sum.
    let mut line = path.line();
    line.dedup();
    let distance_along = distances(&line);
    let length = *distance_along.last()?;
    let style = &path.style;
    let spans = style.spans(length);
    if spans.is_empty() {
        return None;
    }
    // Dashes and dots are cut short by half the width at both ends, so their round caps
    // reach the ends of core's spans; a dot becomes one point, which a round cap draws as a
    // dot as wide as the Path. An unbroken closed line joins its ends instead of capping them.
    let (inset, joins_up) = match style.pattern {
        PathPattern::Dashed | PathPattern::Dotted => (style.width / 2.0, false),
        PathPattern::Solid | PathPattern::Double => (0.0, path.closed),
    };
    let color = style.color.faded(opacity);
    let shapes = style
        .strokes()
        .into_iter()
        .map(|stroke| {
            let offset = offset_line(&line, stroke.offset, path.closed);
            let mut builder = lyon::path::Path::builder();
            for &[start, end] in &spans {
                let (start, end) = inset_span(start, end, inset, length);
                let piece = cut(&offset, &distance_along, start, end);
                let mut points = piece.iter().map(|&[x, y]| point(x as f32, y as f32));
                let Some(first) = points.next() else {
                    continue;
                };
                builder.begin(first);
                if piece.len() == 1 {
                    // Lyon caps a lone point only when it is a segment of no length.
                    builder.line_to(first);
                }
                if joins_up {
                    // The line ends where it starts: leave the repeated end to the close.
                    let _ = points.next_back();
                }
                for p in points {
                    builder.line_to(p);
                }
                builder.end(joins_up);
            }
            VectorShape {
                path: Arc::new(builder.build()),
                color,
                paint: Paint::Stroke {
                    width: stroke.width as f32,
                },
                style: FillStyle::FLAT,
            }
        })
        .collect();
    Some(VectorGroup {
        shapes,
        ..VectorGroup::default()
    })
}

/// `[start, end]` made `inset` shorter at both ends, or one point if that leaves nothing: its
/// middle, kept `inset` inside a line `length` long so its cap does not pass the line's ends
/// (the last span, which core cuts short, can be shorter than a dot).
fn inset_span(start: f64, end: f64, inset: f64, length: f64) -> (f64, f64) {
    if end - start > 2.0 * inset {
        (start + inset, end - inset)
    } else {
        let middle = ((start + end) / 2.0)
            .min(length - inset)
            .max(inset.min(length / 2.0));
        (middle, middle)
    }
}

/// How far along the line each point is.
fn distances(line: &[Point]) -> Vec<f64> {
    let mut total = 0.0;
    let mut out = Vec::with_capacity(line.len());
    let mut last = line.first().copied();
    for &p in line {
        if let Some(prev) = last {
            total += distance(prev, p);
        }
        out.push(total);
        last = Some(p);
    }
    out
}

fn distance(a: Point, b: Point) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// The unit vector to the right of the way from `a` to `b` (y runs down the Canvas).
fn right_of(a: Point, b: Point) -> Point {
    let length = distance(a, b);
    [-(b[1] - a[1]) / length, (b[0] - a[0]) / length]
}

/// The line moved `offset` to its right, point by point, so its points stay matched with the
/// line's: each corner moves along the bisector of its two sides, as far as keeps both sides
/// `offset` away, up to [`MITER_LIMIT`] times that. A closed line's first and last points are
/// the same corner.
fn offset_line(line: &[Point], offset: f64, closed: bool) -> Vec<Point> {
    if offset == 0.0 || line.len() < 2 {
        return line.to_vec();
    }
    let last = line.len() - 1;
    // A closed line's last point repeats its first, so its sides around the start are the
    // last side and the first.
    let closed = closed && line[0] == line[last];
    let side = |i: usize| right_of(line[i], line[i + 1]);
    (0..line.len())
        .map(|i| {
            let before = match i {
                0 if closed => Some(side(last - 1)),
                0 => None,
                _ => Some(side(i - 1)),
            };
            let after = match i {
                i if i == last && closed => Some(side(0)),
                i if i == last => None,
                _ => Some(side(i)),
            };
            let normal = match (before, after) {
                (Some(a), Some(b)) => {
                    let sum = [a[0] + b[0], a[1] + b[1]];
                    let length = sum[0].hypot(sum[1]);
                    if length < 1e-9 {
                        // The line turns straight back: keep the side it arrives on.
                        a
                    } else {
                        let bisector = [sum[0] / length, sum[1] / length];
                        let cos = bisector[0] * a[0] + bisector[1] * a[1];
                        let scale = (1.0 / cos).min(MITER_LIMIT);
                        [bisector[0] * scale, bisector[1] * scale]
                    }
                }
                (Some(n), None) | (None, Some(n)) => n,
                (None, None) => [0.0, 0.0],
            };
            [
                line[i][0] + normal[0] * offset,
                line[i][1] + normal[1] * offset,
            ]
        })
        .collect()
}

/// The part of `line` from `start` to `end` along it, where `along` gives how far along each
/// point is (measured on the Path's own line, which a Double stroke's offset line follows).
fn cut(line: &[Point], along: &[f64], start: f64, end: f64) -> Vec<Point> {
    let at = |d: f64| -> Point {
        // The first point at or past `d`, and the one before it.
        let i = along.partition_point(|&a| a < d).clamp(1, along.len() - 1);
        let (a, b) = (along[i - 1], along[i]);
        let t = if b > a {
            ((d - a) / (b - a)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (p, q) = (line[i - 1], line[i]);
        [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]
    };
    let first = at(start);
    if end <= start {
        return vec![first];
    }
    let inside = along.partition_point(|&a| a <= start)..along.partition_point(|&a| a < end);
    let mut piece = Vec::with_capacity(inside.len() + 2);
    piece.push(first);
    piece.extend_from_slice(&line[inside]);
    piece.push(at(end));
    piece.dedup();
    piece
}
