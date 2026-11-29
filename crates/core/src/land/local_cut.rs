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
    if comes_near(&polygon.exterior, window) || !stored_orientation(polygon) {
        return None;
    }
    // Nothing of the exterior crosses the window, so the window is wholly inside it or out.
    if !ring_contains(&polygon.exterior, window.min) {
        return Some(vec![polygon.clone()]);
    }
    let (near, far): (Vec<&Vec<Point>>, Vec<&Vec<Point>>) = polygon
        .holes
        .iter()
        .partition(|hole| comes_near(hole, window));
    // Likewise a far hole holds the whole window or none of it.
    if far.iter().any(|hole| ring_contains(hole, window.min)) {
        return Some(vec![polygon.clone()]);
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
