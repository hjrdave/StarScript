//! A cut that stays away from the coast, done without the coast (#696).
//!
//! An eraser stroke inside land only ever touches the holes near it, yet a boolean on the whole
//! outline sweeps every vertex of the coastline, which can be tens of thousands the stroke never
//! reaches. When the coast stays clear of the stroke, the stroke is united with the holes it
//! comes near instead, and the result goes back into the untouched coast as holes.

use geo::BooleanOps;

use super::{normalised, signed_area, to_geo};
use crate::geometry::{MultiPolygon, Point, Polygon, Rect, ring_contains};

/// How far past the region's bounds a ring counts as near, as a share of their larger side.
const MARGIN_SHARE: f64 = 0.01;

/// The least that margin may be, in Canvas units.
const MIN_MARGIN: f64 = 1.0;

/// `polygon` with `region` cut out, if `polygon`'s exterior stays clear of `region`'s bounds
/// (`bounds`): the parts that are left, the first of them keeping the exterior as it was.
/// `None` when the exterior comes near, or `polygon` isn't oriented as stored outlines are; the
/// caller then cuts the whole outline.
pub(super) fn cut_inside(
    polygon: &Polygon,
    region: &MultiPolygon,
    bounds: Rect,
) -> Option<Vec<Polygon>> {
    let window = grown(bounds);
    let margin = window.max[0] - bounds.max[0];
    if near_region(&polygon.exterior, region, bounds, margin) || !stored_orientation(polygon) {
        return None;
    }
    // The exterior stays clear of every part of the region, so each part is wholly inside it
    // or wholly out, as a point of the part shows.
    let starts: Vec<Point> = region
        .0
        .iter()
        .filter_map(|p| p.exterior.first().copied())
        .collect();
    let inside = starts
        .iter()
        .filter(|&&p| ring_contains(&polygon.exterior, p))
        .count();
    if inside == 0 {
        return Some(vec![polygon.clone()]);
    }
    if inside < starts.len() {
        return None;
    }
    let (near, far): (Vec<&Vec<Point>>, Vec<&Vec<Point>>) = polygon
        .holes
        .iter()
        .partition(|hole| comes_near(hole, window));
    // A far hole crosses no part of the region either: it holds a whole part or none of it.
    let in_far = |p: &Point| far.iter().any(|hole| ring_contains(hole, *p));
    match starts.iter().filter(|p| in_far(p)).count() {
        0 => {}
        n if n == starts.len() => return Some(vec![polygon.clone()]),
        _ => return None,
    }

    // What is water afterwards, near the stroke: the stroke and the holes it comes near.
    let water = near.iter().map(|hole| Polygon {
        exterior: hole.iter().rev().copied().collect(),
        holes: Vec::new(),
    });
    let water = to_geo(&MultiPolygon(water.collect())).union(&to_geo(region));
    let water = normalised(water);

    // Each piece of water is a hole, and land it surrounds is a new part. A hole goes in the
    // innermost part around it: a piece of water can sit on land another piece surrounds.
    let mut holes: Vec<Vec<Point>> = Vec::new();
    let mut islands: Vec<Polygon> = Vec::new();
    for piece in water.0 {
        holes.push(piece.exterior.into_iter().rev().collect());
        islands.extend(piece.holes.into_iter().map(|ring| Polygon {
            exterior: ring.into_iter().rev().collect(),
            holes: Vec::new(),
        }));
    }
    holes.extend(far.into_iter().cloned());
    let areas: Vec<f64> = islands.iter().map(|i| signed_area(&i.exterior)).collect();
    let mut kept = Vec::new();
    for hole in holes {
        let around = hole.first().and_then(|&point| {
            (0..islands.len())
                .filter(|&i| ring_contains(&islands[i].exterior, point))
                .min_by(|&a, &b| areas[a].total_cmp(&areas[b]))
        });
        match around {
            Some(i) => islands[i].holes.push(hole),
            None => kept.push(hole),
        }
    }
    let mut parts = vec![Polygon {
        exterior: polygon.exterior.clone(),
        holes: kept,
    }];
    parts.extend(islands);
    Some(parts)
}

/// Whether no edge of `ring` comes within `distance` of `region` (whose bounds are `bounds`),
/// with the usual margin to spare.
pub(super) fn stays_clear(
    ring: &[Point],
    region: &MultiPolygon,
    bounds: Rect,
    distance: f64,
) -> bool {
    let margin = grown(bounds).max[0] - bounds.max[0];
    !near_region(ring, region, bounds, distance + margin)
}

/// Whether some edge of `ring` comes within `distance` of `region`'s boundary or lies inside
/// it. Only the edges inside `region`'s `bounds`, grown by `distance`, are measured, so a long
/// coast costs one pass over its points and a few distance tests.
fn near_region(ring: &[Point], region: &MultiPolygon, bounds: Rect, distance: f64) -> bool {
    let window = Rect {
        min: [bounds.min[0] - distance, bounds.min[1] - distance],
        max: [bounds.max[0] + distance, bounds.max[1] + distance],
    };
    let Some(&last) = ring.last() else {
        return false;
    };
    let edges: Vec<(Point, Point)> = region
        .0
        .iter()
        .flat_map(Polygon::rings)
        .flat_map(|r| r.iter().copied().zip(r.iter().copied().cycle().skip(1)))
        .collect();
    let mut previous = last;
    ring.iter().any(|&point| {
        let (a, b) = (previous, point);
        previous = point;
        if !overlaps(a, b, window) {
            return false;
        }
        region.contains(a)
            || edges.iter().any(|&(c, d)| {
                overlaps(c, d, grown_by(a, b, distance)) && segment_distance(a, b, c, d) <= distance
            })
    })
}

/// Whether the bounds of segment `a`–`b` overlap `window`.
fn overlaps(a: Point, b: Point, window: Rect) -> bool {
    a[0].min(b[0]) <= window.max[0]
        && a[0].max(b[0]) >= window.min[0]
        && a[1].min(b[1]) <= window.max[1]
        && a[1].max(b[1]) >= window.min[1]
}

/// The bounds of segment `a`–`b`, grown by `distance`.
fn grown_by(a: Point, b: Point, distance: f64) -> Rect {
    Rect {
        min: [a[0].min(b[0]) - distance, a[1].min(b[1]) - distance],
        max: [a[0].max(b[0]) + distance, a[1].max(b[1]) + distance],
    }
}

/// The least distance between segments `a`–`b` and `c`–`d`.
fn segment_distance(a: Point, b: Point, c: Point, d: Point) -> f64 {
    let cross = |o: Point, p: Point, q: Point| {
        (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0])
    };
    let (d1, d2) = (cross(a, b, c), cross(a, b, d));
    let (d3, d4) = (cross(c, d, a), cross(c, d, b));
    if (d1 > 0.0) != (d2 > 0.0) && (d3 > 0.0) != (d4 > 0.0) {
        return 0.0;
    }
    point_segment(a, c, d)
        .min(point_segment(b, c, d))
        .min(point_segment(c, a, b))
        .min(point_segment(d, a, b))
}

/// The distance from `p` to segment `a`–`b`.
fn point_segment(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx * dx + dy * dy;
    let t = if length > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (x, y) = (a[0] + t * dx - p[0], a[1] + t * dy - p[1]);
    (x * x + y * y).sqrt()
}

/// Whether the exterior is counter-clockwise and every hole clockwise.
fn stored_orientation(polygon: &Polygon) -> bool {
    signed_area(&polygon.exterior) > 0.0 && polygon.holes.iter().all(|h| signed_area(h) < 0.0)
}

/// `rect` with a margin all round.
fn grown(rect: Rect) -> Rect {
    let margin = (rect.width().max(rect.height()) * MARGIN_SHARE).max(MIN_MARGIN);
    Rect {
        min: [rect.min[0] - margin, rect.min[1] - margin],
        max: [rect.max[0] + margin, rect.max[1] + margin],
    }
}

/// Whether any edge of `ring` might cross `window`: its bounds overlap the window's. Erring
/// toward yes only sends more work to the boolean.
fn comes_near(ring: &[Point], window: Rect) -> bool {
    let Some(&last) = ring.last() else {
        return false;
    };
    let mut previous = last;
    ring.iter().any(|&point| {
        let ([x0, y0], [x1, y1]) = (previous, point);
        previous = point;
        x0.min(x1) <= window.max[0]
            && x0.max(x1) >= window.min[0]
            && y0.min(y1) <= window.max[1]
            && y0.max(y1) >= window.min[1]
    })
}
