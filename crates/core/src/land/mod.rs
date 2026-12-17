//! Land edits as polygon operations (ADR 0002): brush strokes become regions, and regions are
//! united with or cut out of stored outlines. geo does the work, on i_overlay underneath.
//!
//! Everything this module returns is a valid stored outline: parts never overlap, exteriors
//! are counter-clockwise and holes clockwise (positive and negative shoelace area).

use geo::orient::Direction;
use geo::{BooleanOps, Buffer, Intersects, LineString, Orient, Simplify, buffer::BufferStyle};

use crate::geometry::{MultiPolygon, Point, Polygon};

mod brush;
mod contour;
mod heightmap;
mod hugging_lines;
mod keep_coast;
mod lake;
mod local_cut;
mod nodes;
mod sculpt;
mod shore_lines;
#[cfg(test)]
mod tests;
mod wave_marks;
mod wizard;

pub use brush::{
    BrushStroke, MAX_IRREGULARITY, brush_command, brush_region, irregular_region, lasso_region,
    preview_area, simplify_tolerance, stroke_region, water_command, water_preview,
};
pub use heightmap::{
    Heightmap, HeightmapError, HeightmapLand, HeightmapSettings, MAX_GRID, heightmap_command,
};
pub use hugging_lines::{InkLine, InkPoint, MAX_INK_POINTS, hugging_lines};
pub use lake::{LakeShape, MAX_LAKE_DETAIL, MAX_LAKE_IRREGULARITY, MIN_LAKE_DETAIL, lake_region};
pub use nodes::{NodeEditError, delete_nodes, insert_node, move_nodes, signed_area};
pub use sculpt::{Sculpt, SculptBrush, sculpt_command};
pub use shore_lines::{DrawnLine, MAX_LINE_ROWS, ShoreLine, hand_drawn, shore_lines};
pub use wave_marks::{MAX_WAVE_MARKS, WaveMark, wave_marks};
pub use wizard::{LandForm, LandmassWizard, wizard_command};

/// `outline` with `region` added. The coast away from `region` keeps its vertices exactly, so
/// its rough detail stays as it was (#729).
pub fn union(outline: &MultiPolygon, region: &MultiPolygon) -> MultiPolygon {
    let joined = normalised(to_geo(outline).union(&to_geo(region)));
    keep_coast::kept(outline, region, joined)
}

/// [`union`], and which vertex of `outline` each vertex of the result is.
pub(crate) fn union_with_origins(
    outline: &MultiPolygon,
    region: &MultiPolygon,
) -> (MultiPolygon, keep_coast::Origins) {
    let joined = normalised(to_geo(outline).union(&to_geo(region)));
    keep_coast::kept_with_origins(outline, region, joined)
}

/// [`difference`], and which vertex of `outline` each vertex of the result is.
pub(crate) fn difference_with_origins(
    outline: &MultiPolygon,
    region: &MultiPolygon,
) -> (MultiPolygon, keep_coast::Origins) {
    let cut = difference(outline, region);
    keep_coast::kept_with_origins(outline, region, cut)
}

/// `outline` with `region` cut out. Parts it splits stay parts of one outline.
///
/// A part whose coast stays clear of `region` is cut without its coast (#696), so an eraser
/// stroke inside a big Landmass costs about as much as the holes near it.
pub fn difference(outline: &MultiPolygon, region: &MultiPolygon) -> MultiPolygon {
    let Some(bounds) = region.bounds() else {
        let cut = normalised(to_geo(outline).difference(&to_geo(region)));
        return keep_coast::kept(outline, region, cut);
    };
    // Parts never overlap, so each is cut on its own and they stay in order.
    let mut parts = Vec::new();
    for polygon in &outline.0 {
        match local_cut::cut_inside(polygon, region, bounds) {
            Some(left) => parts.extend(left),
            None => {
                let whole = MultiPolygon(vec![polygon.clone()]);
                let cut = normalised(to_geo(&whole).difference(&to_geo(region)));
                parts.extend(keep_coast::kept(&whole, region, cut).0);
            }
        }
    }
    MultiPolygon(parts)
}

/// How far [`offset`] may move a ring, as a share of the offset distance.
const OFFSET_TOLERANCE: f64 = 0.02;

/// The least [`offset`] may move a ring, in Canvas units: well under the width of a shore line.
const MIN_OFFSET_TOLERANCE: f64 = 0.25;

/// `outline` grown outward by `distance` Canvas units, or shrunk inward if `distance` is
/// negative: the rings that ripples and shading follow. Parts that shrink to nothing vanish.
///
/// Only drawing uses these rings, so they are approximate: `outline` is simplified first, by a
/// small share of `distance` (but at least [`MIN_OFFSET_TOLERANCE`]). Offsetting already rounds
/// away detail much finer than `distance`, and a rough coastline has so many vertices that
/// offsetting it exactly is far too slow to follow a slider.
pub fn offset(outline: &MultiPolygon, distance: f64) -> MultiPolygon {
    if !distance.is_finite() || distance == 0.0 {
        return outline.clone();
    }
    let tolerance = (distance.abs() * OFFSET_TOLERANCE).max(MIN_OFFSET_TOLERANCE);
    let simplified = to_geo(outline).simplify(tolerance);
    normalised(simplified.buffer_with_style(BufferStyle::new(distance)))
}

/// Whether the two regions share any point.
pub fn intersects(a: &MultiPolygon, b: &MultiPolygon) -> bool {
    match (a.bounds(), b.bounds()) {
        (Some(a_box), Some(b_box))
            if a_box.min[0] <= b_box.max[0]
                && b_box.min[0] <= a_box.max[0]
                && a_box.min[1] <= b_box.max[1]
                && b_box.min[1] <= a_box.max[1] =>
        {
            to_geo(a).intersects(&to_geo(b))
        }
        _ => false,
    }
}

/// Exteriors counter-clockwise and holes clockwise, as stored outlines keep them.
pub(crate) fn normalised(region: geo::MultiPolygon<f64>) -> MultiPolygon {
    from_geo(&region.orient(Direction::Default))
}

fn to_geo(region: &MultiPolygon) -> geo::MultiPolygon<f64> {
    let ring = |points: &[Point]| LineString::from(points.to_vec());
    geo::MultiPolygon::new(
        region
            .0
            .iter()
            .map(|polygon| {
                geo::Polygon::new(
                    ring(&polygon.exterior),
                    polygon.holes.iter().map(|hole| ring(hole)).collect(),
                )
            })
            .collect(),
    )
}

/// Back to stored rings, which are implicitly closed: geo repeats the first point at the end.
pub(crate) fn from_geo(region: &geo::MultiPolygon<f64>) -> MultiPolygon {
    let ring = |line: &LineString<f64>| {
        let mut points: Vec<Point> = line.coords().map(|c| [c.x, c.y]).collect();
        if points.len() > 1 && points.first() == points.last() {
            points.pop();
        }
        points
    };
    MultiPolygon(
        region
            .iter()
            .map(|polygon| Polygon {
                exterior: ring(polygon.exterior()),
                holes: polygon.interiors().iter().map(ring).collect(),
            })
            .filter(|polygon| polygon.exterior.len() >= 3)
            .collect(),
    )
}
