//! Keeps a boolean's result on the vertices it started from (#729).
//!
//! Roughening seeds every edge from its end points, rounded to a millionth, relative to the
//! outline's first vertex. i_overlay hands back every vertex of the outline moved by a rounding
//! error, and often starts the ring somewhere else, so without this every edit would re-roll the
//! whole coast, not just the part near the edit.

use std::collections::HashMap;

use crate::geometry::{MultiPolygon, Point};

/// How far a result vertex may be from an original one and still count as it: well past
/// i_overlay's rounding, far below anything a user can draw.
const SNAP: f64 = 1e-5;

type Cell = (i64, i64);

fn cell_of(p: Point) -> Cell {
    ((p[0] / SNAP).floor() as i64, (p[1] / SNAP).floor() as i64)
}

/// `result` with each vertex that sits on a vertex of `original` moved onto it exactly, and, if
/// `original`'s first vertex survives, the part that holds it first and starting with it.
pub(super) fn anchor(result: MultiPolygon, original: &MultiPolygon) -> MultiPolygon {
    let mut grid: HashMap<Cell, Vec<Point>> = HashMap::new();
    for polygon in &original.0 {
        for &p in polygon
            .exterior
            .iter()
            .chain(polygon.holes.iter().flatten())
        {
            grid.entry(cell_of(p)).or_default().push(p);
        }
    }
    let snap = |p: Point| -> Point {
        let (cx, cy) = cell_of(p);
        let mut best: Option<(f64, Point)> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for &q in grid.get(&(cx + dx, cy + dy)).into_iter().flatten() {
                    let d = (q[0] - p[0]).hypot(q[1] - p[1]);
                    if d <= SNAP && best.is_none_or(|(b, _)| d < b) {
                        best = Some((d, q));
                    }
                }
            }
        }
        best.map_or(p, |(_, q)| q)
    };
    let snap_ring = |ring: &mut Vec<Point>| {
        for p in ring.iter_mut() {
            *p = snap(*p);
        }
        ring.dedup();
        while ring.len() > 1 && ring.first() == ring.last() {
            ring.pop();
        }
    };

    let mut result = result;
    for polygon in &mut result.0 {
        snap_ring(&mut polygon.exterior);
        polygon.holes.iter_mut().for_each(snap_ring);
        polygon.holes.retain(|hole| hole.len() >= 3);
    }
    result.0.retain(|polygon| polygon.exterior.len() >= 3);

    let origin = original
        .0
        .first()
        .and_then(|polygon| polygon.exterior.first());
    if let Some(&origin) = origin {
        let found = result.0.iter().enumerate().find_map(|(i, polygon)| {
            polygon
                .exterior
                .iter()
                .position(|&p| p == origin)
                .map(|at| (i, at))
        });
        if let Some((i, at)) = found {
            result.0[i].exterior.rotate_left(at);
            result.0[..=i].rotate_right(1);
        }
    }
    result
}
