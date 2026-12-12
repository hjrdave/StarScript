//! The Landmass Wizard: random Landmasses from a land fraction, a feature scale and a seed. It
//! samples fractal noise over an area, sinks it near the area's edges, picks the sea level that
//! leaves the asked-for share of samples above water, and traces that contour to Landmass
//! outlines (ADR 0002: nothing raster is stored).
//!
//! Holes in the land (inland water) are filled in, and any land inside one is dropped with it,
//! so every outline is one solid part: Lakes are for the user to add.
//!
//! The same settings give the same outlines on every platform. The noise, the sea level and the
//! simplification use only `+ - * /`, `sqrt`, `floor` and comparisons, which IEEE 754 rounds
//! the same everywhere; geo's union, which cleans the simplified rings, works on integer
//! coordinates underneath (i_overlay). A test pins the output for a fixed seed, so drift from a
//! platform or a geo upgrade is caught.
use crate::command::{Command, NewLandmass};
use crate::geometry::{MultiPolygon, Point, Polygon, Rect, ring_contains};
use crate::id::Id;

use super::lake::fbm;
use super::sculpt::{marching_squares, segment_distance2};
use super::{normalised, signed_area, to_geo};

/// Noise samples along the longer side of the area. Sets the finest detail an outline has;
/// Roughness adds the rest when it is drawn.
const RESOLUTION: f64 = 320.0;

/// Octaves of noise: each adds bays and headlands half the size of the last.
const OCTAVES: u32 = 5;

/// The noise's largest wavelength at the smallest and largest feature scale, as a share of the
/// area's shorter side: from many small Landmasses to one or two large ones.
const FEATURE_RANGE: (f64, f64) = (0.06, 0.75);

/// How far in from the area's edges the noise is sunk, as a share of the shorter side, and by
/// how much at the edge itself, so coasts seldom run along the edge.
const EDGE_MARGIN: f64 = 0.08;
const EDGE_DROP: f64 = 1.5;

/// Landmasses smaller than this many noise samples are dropped as specks.
const MIN_LANDMASS_SAMPLES: f64 = 6.0;

/// How far simplifying may move a coast, in noise samples.
const SIMPLIFY_SAMPLES: f64 = 0.35;

/// The Landmass Wizard's settings.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LandmassWizard {
    /// The share of `area` that is land, from 0 to 1.
    pub land: f64,
    /// The size of the land's features, from 0 (many small Landmasses) to 1 (a few large
    /// ones).
    pub scale: f64,
    /// Picks the arrangement of land; each seed gives a different one.
    pub seed: u32,
    /// The area to fill, usually the Canvas.
    pub area: Rect,
}

impl LandmassWizard {
    /// The outlines of the generated Landmasses, one solid part each, inside `area`. Empty for
    /// no land or an empty area. It does not touch the Map, so a preview can call it as often
    /// as the settings change.
    pub fn generate(&self) -> Vec<MultiPolygon> {
        let Some(grid) = Grid::new(self.area) else {
            return Vec::new();
        };
        let land = if self.land.is_nan() {
            0.0
        } else {
            self.land.clamp(0.0, 1.0)
        };
        if land <= 0.0 {
            return Vec::new();
        }
        let heights = self.heights(&grid);
        let sea = sea_level(&heights, land);
        let field = grid.padded(&heights, sea);
        let rings: Vec<Vec<Point>> = marching_squares(&field, grid.nx + 2, grid.ny + 2)
            .into_iter()
            .map(|ring| ring.into_iter().map(|p| grid.at(p)).collect())
            .collect();
        let min_area = MIN_LANDMASS_SAMPLES * grid.cell[0] * grid.cell[1];
        let tolerance = SIMPLIFY_SAMPLES * grid.cell[0].min(grid.cell[1]);
        // Holes run clockwise, so their area is negative and they go with the specks.
        let coasts = rings
            .into_iter()
            .filter(|ring| signed_area(ring) >= min_area)
            .collect();
        let coasts = outermost(coasts)
            .into_iter()
            .filter_map(|ring| simplified(&ring, tolerance))
            .collect();
        cleaned(coasts, min_area, self.area)
    }

    /// Noise heights at each sample, row by row, sunk near the edges.
    fn heights(&self, grid: &Grid) -> Vec<f64> {
        let scale = if self.scale.is_nan() {
            0.5
        } else {
            self.scale.clamp(0.0, 1.0)
        };
        let short = grid.size[0].min(grid.size[1]);
        let wavelength = short * (FEATURE_RANGE.0 + (FEATURE_RANGE.1 - FEATURE_RANGE.0) * scale);
        let margin = EDGE_MARGIN * short;
        let mut heights = Vec::with_capacity(grid.nx * grid.ny);
        for j in 0..grid.ny {
            for i in 0..grid.nx {
                let x = (i as f64 + 0.5) * grid.cell[0];
                let y = (j as f64 + 0.5) * grid.cell[1];
                let mut h = fbm(x / wavelength, y / wavelength, self.seed, OCTAVES);
                let edge = x.min(y).min(grid.size[0] - x).min(grid.size[1] - y);
                if edge < margin {
                    let t = 1.0 - edge / margin;
                    h -= EDGE_DROP * t * t;
                }
                heights.push(h);
            }
        }
        heights
    }
}

/// The Command that adds `outlines` to the Map as Landmasses on top of `parent` (the top level
/// when `None`), as one Undo step. `None` when there is nothing to add.
pub fn wizard_command(
    outlines: &[MultiPolygon],
    parent: Option<Id>,
    mut new_id: impl FnMut() -> Id,
) -> Option<Command> {
    if outlines.is_empty() {
        return None;
    }
    Some(Command::CreateLandmasses {
        parent,
        landmasses: outlines
            .iter()
            .map(|geometry| NewLandmass {
                id: new_id(),
                geometry: geometry.clone(),
            })
            .collect(),
    })
}

/// The noise samples over an area: `nx` by `ny`, each `cell` wide and high, at cell centers.
struct Grid {
    origin: Point,
    size: [f64; 2],
    cell: [f64; 2],
    nx: usize,
    ny: usize,
}

impl Grid {
    fn new(area: Rect) -> Option<Self> {
        let size = [area.max[0] - area.min[0], area.max[1] - area.min[1]];
        if !(size[0] > 0.0 && size[1] > 0.0 && size.iter().all(|s| s.is_finite())) {
            return None;
        }
        let long = size[0].max(size[1]);
        let count = |side: f64| ((RESOLUTION * side / long).round() as usize).max(2);
        let (nx, ny) = (count(size[0]), count(size[1]));
        Some(Self {
            origin: area.min,
            size,
            cell: [size[0] / nx as f64, size[1] / ny as f64],
            nx,
            ny,
        })
    }

    /// `heights` less `sea`, with a border of samples around them that mirror their neighbors
    /// below zero, so every contour closes and land that reaches the area's edge ends on it.
    fn padded(&self, heights: &[f64], sea: f64) -> Vec<f64> {
        let w = self.nx + 2;
        let mut field = vec![-1.0; w * (self.ny + 2)];
        for j in 0..self.ny {
            for i in 0..self.nx {
                field[(j + 1) * w + i + 1] = heights[j * self.nx + i] - sea;
            }
        }
        let mirror = |field: &mut Vec<f64>, border: usize, inner: usize| {
            field[border] = -field[inner].abs().max(f64::EPSILON);
        };
        for i in 1..=self.nx {
            mirror(&mut field, i, w + i);
            mirror(&mut field, (self.ny + 1) * w + i, self.ny * w + i);
        }
        for j in 1..=self.ny {
            mirror(&mut field, j * w, j * w + 1);
            mirror(&mut field, j * w + self.nx + 1, j * w + self.nx);
        }
        field
    }

    /// The point at padded grid position `[u, v]`: sample `(i, j)` sits at `(i + 1, j + 1)`.
    fn at(&self, [u, v]: Point) -> Point {
        [
            self.origin[0] + (u - 0.5) * self.cell[0],
            self.origin[1] + (v - 0.5) * self.cell[1],
        ]
    }
}

/// The height that leaves a share `land` of `heights` above it.
fn sea_level(heights: &[f64], land: f64) -> f64 {
    let mut sorted = heights.to_vec();
    sorted.sort_by(f64::total_cmp);
    let lowest = sorted.first().copied().unwrap_or(0.0);
    if land >= 1.0 {
        return lowest - 1.0;
    }
    let below = ((1.0 - land) * sorted.len() as f64).floor() as usize;
    // Samples at the sea level are water, so the one just under the share is the level.
    sorted
        .get(below.saturating_sub(1))
        .copied()
        .unwrap_or(lowest)
}

/// The `rings` that do not lie inside another: land inside a filled hole goes with the hole.
fn outermost(rings: Vec<Vec<Point>>) -> Vec<Vec<Point>> {
    let boxed: Vec<(Vec<Point>, Rect)> = rings
        .into_iter()
        .filter_map(|ring| Rect::around(ring.iter().copied()).map(|b| (ring, b)))
        .collect();
    boxed
        .iter()
        .enumerate()
        .filter(|&(k, (ring, b))| {
            !boxed.iter().enumerate().any(|(m, (other, ob))| {
                m != k && contains_box(ob, b) && ring_contains(other, ring[0])
            })
        })
        .map(|(_, (ring, _))| ring.clone())
        .collect()
}

fn contains_box(outer: &Rect, inner: &Rect) -> bool {
    outer.min[0] <= inner.min[0]
        && outer.min[1] <= inner.min[1]
        && inner.max[0] <= outer.max[0]
        && inner.max[1] <= outer.max[1]
}

/// `ring` with points dropped while it stays within `tolerance` of the original
/// (Ramer–Douglas–Peucker). `None` if fewer than three points are left.
///
/// Not `geo::Simplify`, as the brushes use: geo measures with `hypot`, which each platform's
/// libm rounds its own way, and the Wizard promises the same outlines everywhere.
fn simplified(ring: &[Point], tolerance: f64) -> Option<Vec<Point>> {
    let n = ring.len();
    if n < 4 {
        return (n == 3).then(|| ring.to_vec());
    }
    let start = ring[0];
    let far = (1..n)
        .max_by(|&a, &b| distance2(start, ring[a]).total_cmp(&distance2(start, ring[b])))
        .unwrap_or(1);
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[far] = true;
    let point = |k: usize| ring[k % n];
    let mut spans = vec![(0, far), (far, n)];
    while let Some((a, b)) = spans.pop() {
        let (pa, pb) = (point(a), point(b));
        let mut worst = (0.0, a);
        for k in a + 1..b {
            let d = segment_distance2(point(k), pa, pb);
            if d > worst.0 {
                worst = (d, k);
            }
        }
        if worst.0 > tolerance * tolerance {
            keep[worst.1] = true;
            spans.push((a, worst.1));
            spans.push((worst.1, b));
        }
    }
    let kept: Vec<Point> = ring
        .iter()
        .zip(&keep)
        .filter(|(_, k)| **k)
        .map(|(p, _)| *p)
        .collect();
    (kept.len() >= 3).then_some(kept)
}

fn distance2(a: Point, b: Point) -> f64 {
    (a[0] - b[0]) * (a[0] - b[0]) + (a[1] - b[1]) * (a[1] - b[1])
}

/// Simplified coasts as valid outlines, one solid part each, inside `area`: simplifying can
/// make a ring cross itself or overlap another, which uniting them sorts out. Rings that meet
/// can enclose a hole; it is filled, and any Landmass inside it dropped.
fn cleaned(rings: Vec<Vec<Point>>, min_area: f64, area: Rect) -> Vec<MultiPolygon> {
    let clamp = |[x, y]: Point| {
        [
            x.clamp(area.min[0], area.max[0]),
            y.clamp(area.min[1], area.max[1]),
        ]
    };
    let parts: Vec<Polygon> = rings
        .into_iter()
        .map(|ring| Polygon {
            exterior: ring.into_iter().map(clamp).collect(),
            holes: Vec::new(),
        })
        .collect();
    // Each ring on its own, so where two overlap is land, not a crossing to cancel out.
    let united = normalised(geo::unary_union(&to_geo(&MultiPolygon(parts)).0));
    let exteriors = united
        .0
        .into_iter()
        .map(|polygon| polygon.exterior)
        .filter(|exterior| signed_area(exterior) >= min_area)
        .collect();
    outermost(exteriors)
        .into_iter()
        .map(|exterior| {
            MultiPolygon(vec![Polygon {
                exterior,
                holes: Vec::new(),
            }])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sea_level_leaves_the_share_of_samples_above_it() {
        let heights: Vec<f64> = (0..100).map(f64::from).collect();
        let sea = sea_level(&heights, 0.3);
        assert_eq!(heights.iter().filter(|&&h| h > sea).count(), 30);
        assert!(heights.iter().all(|&h| h > sea_level(&heights, 1.0)));
    }

    #[test]
    fn simplifying_drops_points_on_a_straight_edge_and_keeps_corners() {
        let mut ring = Vec::new();
        for k in 0..10 {
            ring.push([f64::from(k), 0.0]);
        }
        ring.extend([[10.0, 10.0], [0.0, 10.0]]);
        assert_eq!(
            simplified(&ring, 0.1),
            Some(vec![[0.0, 0.0], [9.0, 0.0], [10.0, 10.0], [0.0, 10.0]])
        );
    }

    #[test]
    fn simplifying_keeps_a_thin_spike_past_the_end_of_a_span() {
        // The spike at (-5, 0.01) lies near the line through (10, 0) and (0, 0), but far from
        // the segment between them.
        let ring = vec![[0.0, 0.0], [20.0, -5.0], [10.0, 0.0], [-5.0, 0.01]];
        assert_eq!(simplified(&ring, 0.1), Some(ring));
    }

    fn square(min: f64, max: f64) -> Vec<Point> {
        vec![[min, min], [max, min], [max, max], [min, max]]
    }

    #[test]
    fn land_inside_another_ring_is_dropped() {
        let kept = outermost(vec![square(0.0, 10.0), square(4.0, 6.0)]);
        assert_eq!(kept, vec![square(0.0, 10.0)]);
    }

    #[test]
    fn a_hole_rings_enclose_is_filled_and_land_inside_it_dropped() {
        // Two U shapes that meet in an O, around a square in the middle.
        let lower = vec![
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, 6.0],
            [8.0, 6.0],
            [8.0, 2.0],
            [2.0, 2.0],
            [2.0, 6.0],
            [0.0, 6.0],
        ];
        let upper = vec![
            [0.0, 4.0],
            [2.0, 4.0],
            [2.0, 8.0],
            [8.0, 8.0],
            [8.0, 4.0],
            [10.0, 4.0],
            [10.0, 10.0],
            [0.0, 10.0],
        ];
        let area = Rect {
            min: [0.0, 0.0],
            max: [10.0, 10.0],
        };
        let outlines = cleaned(vec![lower, upper, square(4.0, 6.0)], 1.0, area);
        assert_eq!(outlines.len(), 1, "{outlines:?}");
        let polygon = &outlines[0].0[0];
        assert!(polygon.holes.is_empty());
        assert_eq!(signed_area(&polygon.exterior), 100.0);
    }
}
