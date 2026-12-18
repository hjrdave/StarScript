//! Paths built from outlines, rings and lines.

use lyon::math::point;
use lyon::path::Path;
use starscript_core::{MultiPolygon, Polygon};

/// Every ring of a region as closed subpaths of one path.
pub(super) fn region_path(region: &MultiPolygon) -> Path {
    rings_path(region.0.iter().flat_map(Polygon::rings))
}

/// A coast as paths to stroke: the exteriors, then the holes if it has any. An eraser stroke
/// inside land changes only the holes, so the coast's stroke keeps its mesh (#696).
pub(super) fn coast_paths(region: &MultiPolygon) -> Vec<Path> {
    let exteriors = rings_path(region.0.iter().map(|polygon| polygon.exterior.as_slice()));
    let mut holes = region
        .0
        .iter()
        .flat_map(|polygon| polygon.holes.iter().map(Vec::as_slice))
        .peekable();
    if holes.peek().is_none() {
        return vec![exteriors];
    }
    vec![exteriors, rings_path(holes)]
}

/// The rings as closed subpaths of one path.
pub(super) fn rings_path<'a>(rings: impl IntoIterator<Item = &'a [[f64; 2]]>) -> Path {
    let mut builder = Path::builder();
    for ring in rings {
        let mut points = ring.iter().map(|&[x, y]| point(x as f32, y as f32));
        let Some(first) = points.next() else {
            continue;
        };
        builder.begin(first);
        for p in points {
            builder.line_to(p);
        }
        builder.close();
    }
    builder.build()
}

/// Straight segments as open subpaths of one path.
pub(super) fn segments_path(segments: &[[[f64; 2]; 2]]) -> Path {
    let mut builder = Path::builder();
    for [[ax, ay], [bx, by]] in segments {
        builder.begin(point(*ax as f32, *ay as f32));
        builder.line_to(point(*bx as f32, *by as f32));
        builder.end(false);
    }
    builder.build()
}

/// Open lines, each drawn from its first point to its last.
pub(super) fn lines_path(lines: &[Vec<[f64; 2]>]) -> Path {
    let mut builder = Path::builder();
    for line in lines {
        let mut points = line.iter().map(|&[x, y]| point(x as f32, y as f32));
        let Some(first) = points.next() else {
            continue;
        };
        builder.begin(first);
        for p in points {
            builder.line_to(p);
        }
        builder.end(false);
    }
    builder.build()
}

pub(super) fn polygon_path(polygon: &Polygon) -> Path {
    let mut builder = Path::builder();
    for ring in polygon.rings() {
        let mut points = ring.iter().map(|&[x, y]| point(x as f32, y as f32));
        let Some(first) = points.next() else {
            continue;
        };
        builder.begin(first);
        for p in points {
            builder.line_to(p);
        }
        builder.close();
    }
    builder.build()
}
