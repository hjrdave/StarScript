//! Lakes from the Lake Brush (#947): a soft round brush plus seeded noise, cut at zero.
//!
//! Each point near a stroke gets a value: one on the centerline, falling to zero a brush radius
//! away, plus fractal noise that `seed` picks. Water is where the value is above zero. Noise
//! peaks past the rim become droplets, extra parts of the same Lake; noise valleys carve the
//! necks and arms. The zero contour is traced on a grid (marching squares) and stored as an
//! ordinary outline, so every node stays editable and the Lake keeps no seed.

use geo::{BooleanOps, Simplify};

use crate::geometry::{MultiPolygon, Point, Polygon, ring_contains};

use super::{brush_region, normalised, signed_area, to_geo};

/// The fewest noise octaves above the first that Detail can ask for.
pub const MIN_LAKE_DETAIL: u32 = 1;

/// The most noise octaves above the first that Detail can ask for.
pub const MAX_LAKE_DETAIL: u32 = 3;

/// The largest Irregularity of a Lake: full noise.
pub const MAX_LAKE_IRREGULARITY: f64 = 1.0;

/// How a Lake Brush stroke's shoreline wanders.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LakeShape {
    /// How much noise shapes the shore, from 0 (a round stroke) to [`MAX_LAKE_IRREGULARITY`].
    pub irregularity: f64,
    /// How fine the noise goes, from [`MIN_LAKE_DETAIL`] to [`MAX_LAKE_DETAIL`].
    pub detail: u32,
    /// Picks the noise, so the same seed always gives the same Lake.
    pub seed: u32,
}

/// The noise's wavelength, in brush radii: one noise unit is half a radius.
const NOISE_SCALE: f64 = 0.5;

/// How far the noise may move the value at full Irregularity.
const NOISE_AMPLITUDE: f64 = 1.7;

/// The share of the noise kept on the centerline. It grows to all of it toward the rim, so the
/// noise shapes the shore but never holes the middle of a stroke.
const CENTER_NOISE: f64 = 0.3;

/// How far from the centerline water can reach, in brush radii. Past it the value is below
/// zero whatever the noise.
const REACH: f64 = 2.0;

/// Grid cells per brush radius, before [`MAX_GRID_NODES`] makes them bigger.
const CELLS_PER_RADIUS: f64 = 32.0;

/// The most grid nodes one stroke samples, so a long drag stays quick.
const MAX_GRID_NODES: usize = 250_000;

/// The most node visits, summed over the centerline's segments, that one stroke's nearness
/// takes. Each segment visits every node within reach of it, so a stroke scribbling over a
/// small area would otherwise cost its length times the area's nodes, at every preview.
const MAX_VISITS: f64 = 3_000_000.0;

/// The fewest grid cells per brush radius that [`MAX_VISITS`] coarsens the grid to; past it
/// the centerline is thinned instead.
const MIN_CELLS_PER_RADIUS: f64 = 8.0;

/// Parts smaller than this share of the brush's disc are dropped: specks, not droplets.
const MIN_PART_SHARE: f64 = 0.004;

/// The closest centerline points are kept, in brush radii (or the tolerance, if larger).
const SPACING: f64 = 0.25;

/// The value given to grid nodes out of reach of the stroke.
const OUTSIDE: f64 = -1.0;

/// The region a finished Lake Brush stroke paints: the stroke's value field cut at zero,
/// traced to within `tolerance`. Droplets are extra parts; holes are dropped, so the Lake is
/// all water. The noise is anchored at the first point, so the same stroke and seed give the
/// same shape anywhere on the Canvas. `irregularity` zero (or anything not positive) gives
/// exactly [`brush_region`].
pub fn lake_region(
    points: &[Point],
    radius: f64,
    tolerance: f64,
    shape: LakeShape,
) -> MultiPolygon {
    if shape.irregularity.is_nan() || shape.irregularity <= 0.0 {
        return brush_region(points, radius, tolerance);
    }
    let Some(&press) = points.first() else {
        return MultiPolygon::default();
    };
    if !(radius.is_finite() && radius > 0.0)
        || points
            .iter()
            .any(|p| !(p[0].is_finite() && p[1].is_finite()))
    {
        return MultiPolygon::default();
    }
    let tolerance = tolerance.max(0.0);
    let (centerline, grid) = sampling(points, press, radius, tolerance);
    let values = field(&grid, &centerline, radius, shape);
    outline(contours(&grid, &values), radius, tolerance)
}

/// The centerline of `points` and the grid to sample its field on, within [`MAX_VISITS`]: a
/// stroke over that grows the cells, down to [`MIN_CELLS_PER_RADIUS`], and past that also
/// spaces the centerline wider. A click, and any stroke under it, is sampled as before.
fn sampling(points: &[Point], press: Point, radius: f64, tolerance: f64) -> (Vec<Point>, Grid) {
    let reach = radius * REACH;
    let mut spacing = (radius * SPACING).max(tolerance);
    let mut centerline = spaced(points, spacing);
    let coarsest = radius / MIN_CELLS_PER_RADIUS;
    // Each doubling at least halves the segments of a scribble; a few dozen reach one segment.
    for _ in 0..64 {
        if centerline.len() <= 2
            || visits(&centerline_segments(&centerline), reach, coarsest) <= MAX_VISITS
        {
            break;
        }
        spacing *= 2.0;
        centerline = spaced(points, spacing);
    }
    let mut cell = radius / CELLS_PER_RADIUS;
    let all = centerline_segments(&centerline);
    let work = visits(&all, reach, cell);
    if work > MAX_VISITS {
        cell *= (work / MAX_VISITS).sqrt();
        // A few steps at most: the nodes each segment's range rounds out to are all that is
        // left to fit.
        for _ in 0..64 {
            if visits(&all, reach, cell) <= MAX_VISITS {
                break;
            }
            cell *= 1.05;
        }
    }
    let grid = Grid::around(&centerline, press, radius, cell);
    (centerline, grid)
}

/// The segments of `centerline`. A click has no segment, so its one point stands in for one.
fn centerline_segments(centerline: &[Point]) -> Vec<(Point, Point)> {
    match centerline {
        [only] => vec![(*only, *only)],
        _ => centerline
            .windows(2)
            .map(|pair| (pair[0], pair[1]))
            .collect(),
    }
}

/// At most how many nodes [`nearness`] visits for `segments` with cells of `cell`: each
/// segment's box grown by `reach`, plus the node its range rounds out to on each side and the
/// one it ends on. It depends only on the segments' shapes, not where they are.
fn visits(segments: &[(Point, Point)], reach: f64, cell: f64) -> f64 {
    let along = |a: f64, b: f64| ((a - b).abs() + 2.0 * reach) / cell + 3.0;
    segments
        .iter()
        .map(|(a, b)| along(a[0], b[0]) * along(a[1], b[1]))
        .sum()
}

/// `points` without those closer than `spacing` to the last one kept. The last point always
/// stays, so the stroke ends where it ended.
fn spaced(points: &[Point], spacing: f64) -> Vec<Point> {
    let mut kept: Vec<Point> = Vec::with_capacity(points.len());
    for &point in points {
        if kept
            .last()
            .is_none_or(|&last| (point[0] - last[0]).hypot(point[1] - last[1]) >= spacing)
        {
            kept.push(point);
        }
    }
    if kept.len() > 1
        && let (Some(&last), Some(end)) = (points.last(), kept.last_mut())
    {
        *end = last;
    }
    kept
}

/// The grid the value field is sampled on. Its nodes sit a whole number of cells from the
/// press point, so a stroke samples the same field wherever it is painted.
#[derive(Debug)]
struct Grid {
    press: Point,
    /// The first node's index along each axis, counted in cells from the press point.
    start: [f64; 2],
    cell: f64,
    nx: usize,
    ny: usize,
}

impl Grid {
    /// The grid over `centerline` grown by [`REACH`] radii, with a spare node on each side
    /// that is always outside, so every contour closes. Its cells are at least `min_cell`.
    fn around(centerline: &[Point], press: Point, radius: f64, min_cell: f64) -> Self {
        let (mut lo, mut hi) = (press, press);
        for p in centerline {
            lo = [lo[0].min(p[0]), lo[1].min(p[1])];
            hi = [hi[0].max(p[0]), hi[1].max(p[1])];
        }
        let reach = radius * REACH;
        let (width, height) = (hi[0] - lo[0] + 2.0 * reach, hi[1] - lo[1] + 2.0 * reach);
        let cell = cell_size(width, height, radius).max(min_cell);
        let first = |low: f64, at: f64| ((low - reach - at) / cell).floor() - 1.0;
        let last = |high: f64, at: f64| ((high + reach - at) / cell).ceil() + 1.0;
        let start = [first(lo[0], press[0]), first(lo[1], press[1])];
        let end = [last(hi[0], press[0]), last(hi[1], press[1])];
        Self {
            press,
            start,
            cell,
            nx: (end[0] - start[0]) as usize + 1,
            ny: (end[1] - start[1]) as usize + 1,
        }
    }

    /// The Canvas position of a point given in node indices (fractions between nodes).
    fn at(&self, x: f64, y: f64) -> Point {
        [
            self.press[0] + (self.start[0] + x) * self.cell,
            self.press[1] + (self.start[1] + y) * self.cell,
        ]
    }

    /// The first and last node, along each axis, within `reach` of the box of `a` and `b`.
    fn within(&self, a: Point, b: Point, reach: f64) -> ((usize, usize), (usize, usize)) {
        let range = |axis: usize, count: usize| {
            let low = self
                .index(axis, a[axis].min(b[axis]) - reach)
                .floor()
                .max(0.0);
            let high = self.index(axis, a[axis].max(b[axis]) + reach).ceil();
            (
                low as usize,
                (high.max(0.0) as usize).min(count.saturating_sub(1)),
            )
        };
        (range(0, self.nx), range(1, self.ny))
    }

    /// A Canvas position along one axis, in node indices.
    fn index(&self, axis: usize, at: f64) -> f64 {
        (at - self.press[axis]) / self.cell - self.start[axis]
    }
}

/// The cell size for a `width` by `height` area: [`CELLS_PER_RADIUS`] to a radius, or bigger
/// if that would take more than [`MAX_GRID_NODES`] nodes.
fn cell_size(width: f64, height: f64, radius: f64) -> f64 {
    let nodes = |cell: f64| ((width / cell).ceil() + 5.0) * ((height / cell).ceil() + 5.0);
    let limit = MAX_GRID_NODES as f64;
    let mut cell = radius / CELLS_PER_RADIUS;
    if nodes(cell) <= limit {
        return cell;
    }
    cell = (width * height / limit).sqrt();
    // A few steps at most: the spare nodes on each side are all that is left to fit.
    for _ in 0..64 {
        if nodes(cell) <= limit {
            break;
        }
        cell *= 1.05;
    }
    cell
}

/// The value at every grid node, row by row.
fn field(grid: &Grid, centerline: &[Point], radius: f64, shape: LakeShape) -> Vec<f64> {
    let near = nearness(grid, centerline, radius);
    let amplitude = shape.irregularity.min(MAX_LAKE_IRREGULARITY) * NOISE_AMPLITUDE;
    let octaves = shape.detail.clamp(MIN_LAKE_DETAIL, MAX_LAKE_DETAIL) + 1;
    let scale = grid.cell / (NOISE_SCALE * radius);
    let mut values = vec![OUTSIDE; grid.nx * grid.ny];
    for j in 1..grid.ny.saturating_sub(1) {
        for i in 1..grid.nx.saturating_sub(1) {
            let k = j * grid.nx + i;
            let q = near[k];
            if !q.is_finite() {
                continue;
            }
            let x = (grid.start[0] + i as f64) * scale;
            let y = (grid.start[1] + j as f64) * scale;
            let noise = fbm(x, y, shape.seed, octaves);
            values[k] = 1.0 - q + amplitude * noise * (CENTER_NOISE + q).min(1.0);
        }
    }
    values
}

/// Each node's squared distance from the centerline, in squared radii, or infinity past
/// [`REACH`]. Each segment only visits the nodes within reach of it, [`MAX_VISITS`] in all.
fn nearness(grid: &Grid, centerline: &[Point], radius: f64) -> Vec<f64> {
    let mut near = vec![f64::INFINITY; grid.nx * grid.ny];
    let reach = radius * REACH;
    for (a, b) in centerline_segments(centerline) {
        let ((i0, i1), (j0, j1)) = grid.within(a, b, reach);
        for j in j0..=j1 {
            for i in i0..=i1 {
                let k = j * grid.nx + i;
                let d = segment_distance_squared(grid.at(i as f64, j as f64), a, b);
                near[k] = near[k].min(d / (radius * radius));
            }
        }
    }
    near
}

/// The squared distance from `p` to the segment from `a` to `b` (a point, if they are equal).
fn segment_distance_squared(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx * dx + dy * dy;
    let t = if length > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (ex, ey) = (p[0] - a[0] - t * dx, p[1] - a[1] - t * dy);
    ex * ex + ey * ey
}

/// One side of a grid cell: bottom, right, top, left.
#[derive(Clone, Copy)]
enum Side {
    S,
    E,
    N,
    W,
}

/// The contour segments through a cell, by which corners are inside (bit 1 the bottom-left,
/// 2 bottom-right, 4 top-right, 8 top-left), each from one side to another with the water on
/// its left. The two saddles (5 and 10) are decided by the cell's middle, in [`segments`].
const SEGMENTS: [&[(Side, Side)]; 16] = [
    &[],
    &[(Side::S, Side::W)],
    &[(Side::E, Side::S)],
    &[(Side::E, Side::W)],
    &[(Side::N, Side::E)],
    &[],
    &[(Side::N, Side::S)],
    &[(Side::N, Side::W)],
    &[(Side::W, Side::N)],
    &[(Side::S, Side::N)],
    &[],
    &[(Side::E, Side::N)],
    &[(Side::W, Side::E)],
    &[(Side::S, Side::E)],
    &[(Side::W, Side::S)],
    &[],
];

/// The contour segments through a cell whose corner bits are `case`. `joined` says whether the
/// middle of a saddle cell is water, joining its two water corners.
fn segments(case: usize, joined: bool) -> &'static [(Side, Side)] {
    match (case, joined) {
        (5, true) => &[(Side::S, Side::E), (Side::N, Side::W)],
        (5, false) => &[(Side::S, Side::W), (Side::N, Side::E)],
        (10, true) => &[(Side::W, Side::S), (Side::E, Side::N)],
        (10, false) => &[(Side::E, Side::S), (Side::W, Side::N)],
        _ => SEGMENTS.get(case).copied().unwrap_or(&[]),
    }
}

/// The key of a cell side's grid edge: even for horizontal edges, odd for vertical ones, so a
/// side shared by two cells has one key.
fn edge_key(nx: usize, i: usize, j: usize, side: Side) -> usize {
    match side {
        Side::S => 2 * (j * nx + i),
        Side::N => 2 * ((j + 1) * nx + i),
        Side::W => 2 * (j * nx + i) + 1,
        Side::E => 2 * (j * nx + i + 1) + 1,
    }
}

/// The closed zero contours of `values`, as rings in Canvas units: water on the left, so
/// shores of water are counter-clockwise (positive area) and shores of land inside it
/// clockwise.
fn contours(grid: &Grid, values: &[f64]) -> Vec<Vec<Point>> {
    let nx = grid.nx;
    let mut next = vec![usize::MAX; 2 * nx * grid.ny];
    for j in 0..grid.ny.saturating_sub(1) {
        for i in 0..nx.saturating_sub(1) {
            let corners = [
                values[j * nx + i],
                values[j * nx + i + 1],
                values[(j + 1) * nx + i + 1],
                values[(j + 1) * nx + i],
            ];
            let case = corners
                .iter()
                .enumerate()
                .filter(|(_, v)| **v > 0.0)
                .fold(0, |case, (bit, _)| case | (1 << bit));
            let joined = corners.iter().sum::<f64>() > 0.0;
            for &(from, to) in segments(case, joined) {
                next[edge_key(nx, i, j, from)] = edge_key(nx, i, j, to);
            }
        }
    }
    rings(grid, values, &mut next)
}

/// The rings that `next` links, followed from each edge in turn. Each edge is taken once.
fn rings(grid: &Grid, values: &[f64], next: &mut [usize]) -> Vec<Vec<Point>> {
    let mut found = Vec::new();
    for start in 0..next.len() {
        let mut ring = Vec::new();
        let mut key = start;
        while let Some(&to) = next.get(key).filter(|&&to| to != usize::MAX) {
            next[key] = usize::MAX;
            ring.push(crossing(grid, values, key));
            key = to;
        }
        // Only a ring that came back to its start is a shore; anything else is a broken chain.
        if key == start && ring.len() >= 3 {
            found.push(ring);
        }
    }
    found
}

/// Where the contour crosses the grid edge `key`, by linear interpolation along it.
fn crossing(grid: &Grid, values: &[f64], key: usize) -> Point {
    let node = key / 2;
    let (i, j) = (node % grid.nx, node / grid.nx);
    let horizontal = key.is_multiple_of(2);
    let other = if horizontal { node + 1 } else { node + grid.nx };
    let (a, b) = (values[node], values.get(other).copied().unwrap_or(OUTSIDE));
    let t = if a == b {
        0.5
    } else {
        (a / (a - b)).clamp(0.0, 1.0)
    };
    if horizontal {
        grid.at(i as f64 + t, j as f64)
    } else {
        grid.at(i as f64, j as f64 + t)
    }
}

/// The stored outline from traced `rings`: the shores of water only (holes and any water
/// inside them dropped), without specks, simplified to within `tolerance`.
fn outline(rings: Vec<Vec<Point>>, radius: f64, tolerance: f64) -> MultiPolygon {
    let min_area = MIN_PART_SHARE * std::f64::consts::PI * radius * radius;
    let shores: Vec<Vec<Point>> = rings
        .into_iter()
        .filter(|ring| signed_area(ring) >= min_area)
        .collect();
    let parts: Vec<Polygon> = shores
        .iter()
        .enumerate()
        .filter(|&(k, ring)| {
            !shores
                .iter()
                .enumerate()
                .any(|(m, other)| m != k && ring_contains(other, ring[0]))
        })
        .map(|(_, ring)| Polygon {
            exterior: ring.clone(),
            holes: Vec::new(),
        })
        .collect();
    let simplified = to_geo(&MultiPolygon(parts)).simplify(tolerance);
    // Simplifying can make a ring cross itself; uniting it with nothing cleans that up.
    let mut cleaned = normalised(simplified.union(&geo::MultiPolygon::<f64>::new(Vec::new())));
    for polygon in &mut cleaned.0 {
        polygon.holes.clear();
    }
    cleaned
        .0
        .retain(|polygon| signed_area(&polygon.exterior) >= min_area);
    cleaned
}

/// A hash of a noise lattice point to `[0, 1]`.
fn hash(x: u32, y: u32, seed: u32) -> f64 {
    let mut h = x
        .wrapping_mul(374_761_393)
        .wrapping_add(y.wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(1_442_695_041));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    f64::from(h ^ (h >> 16)) / f64::from(u32::MAX)
}

/// Value noise in `[0, 1]`, smoothed between lattice points with a quintic fade.
fn value_noise(x: f64, y: f64, seed: u32) -> f64 {
    let (xf, yf) = (x.floor(), y.floor());
    let (fx, fy) = (x - xf, y - yf);
    let fade = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let (sx, sy) = (fade(fx), fade(fy));
    // Lattice coordinates wrap, which only repeats the noise unimaginably far away.
    let (xi, yi) = (xf as i64 as u32, yf as i64 as u32);
    let a = hash(xi, yi, seed);
    let b = hash(xi.wrapping_add(1), yi, seed);
    let c = hash(xi, yi.wrapping_add(1), seed);
    let d = hash(xi.wrapping_add(1), yi.wrapping_add(1), seed);
    a + (b - a) * sx + (c - a) * sy + (a - b - c + d) * sx * sy
}

/// Fractal noise of `octaves` octaves, about `[-1, 1]`: each octave twice as fine and a little
/// under half as strong, offset so the octaves don't line up. Divided by the square root of the
/// total strength, so more octaves keep their contrast.
pub(super) fn fbm(x: f64, y: f64, seed: u32, octaves: u32) -> f64 {
    let (mut sum, mut amplitude, mut frequency, mut total) = (0.0, 1.0, 1.0, 0.0);
    for octave in 0..octaves {
        let o = f64::from(octave);
        let n = value_noise(
            x * frequency + o * 13.1,
            y * frequency - o * 7.7,
            seed.wrapping_add(octave.wrapping_mul(101)),
        );
        sum += amplitude * (n * 2.0 - 1.0);
        total += amplitude;
        frequency *= 2.0;
        amplitude *= 0.48;
    }
    if total > 0.0 { sum / total.sqrt() } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RADIUS: f64 = 40.0;
    const TOLERANCE: f64 = 1.0;

    fn shape(irregularity: f64, detail: u32, seed: u32) -> LakeShape {
        LakeShape {
            irregularity,
            detail,
            seed,
        }
    }

    fn perimeter(region: &MultiPolygon) -> f64 {
        region
            .0
            .iter()
            .map(|polygon| {
                let ring = &polygon.exterior;
                (0..ring.len())
                    .map(|i| {
                        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                        (b[0] - a[0]).hypot(b[1] - a[1])
                    })
                    .sum::<f64>()
            })
            .sum()
    }

    fn drag() -> Vec<Point> {
        (0..20)
            .map(|i| [f64::from(i) * 10.0, 50.0 + f64::from(i % 5) * 6.0])
            .collect()
    }

    #[test]
    fn no_irregularity_is_the_round_brush() {
        for points in [vec![[10.0, 20.0]], drag()] {
            let round = brush_region(&points, RADIUS, TOLERANCE);
            for irregularity in [0.0, -0.5, f64::NAN] {
                let lake = lake_region(&points, RADIUS, TOLERANCE, shape(irregularity, 2, 7));
                assert_eq!(lake, round);
            }
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_lake_and_another_seed_another() {
        let a = lake_region(&drag(), RADIUS, TOLERANCE, shape(1.0, 2, 11));
        let b = lake_region(&drag(), RADIUS, TOLERANCE, shape(1.0, 2, 11));
        let c = lake_region(&drag(), RADIUS, TOLERANCE, shape(1.0, 2, 12));
        assert!(!a.is_empty());
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    #[test]
    fn lakes_have_no_holes_and_counter_clockwise_shores() {
        for seed in 0..32 {
            for points in [vec![[0.0, 0.0]], drag()] {
                let lake = lake_region(&points, RADIUS, TOLERANCE, shape(1.0, 3, seed));
                assert!(!lake.is_empty(), "seed {seed}");
                for polygon in &lake.0 {
                    assert!(polygon.holes.is_empty(), "seed {seed}");
                    assert!(signed_area(&polygon.exterior) > 0.0, "seed {seed}");
                }
            }
        }
    }

    #[test]
    fn the_centerline_is_water_and_nothing_is_past_twice_the_radius() {
        let points = drag();
        for seed in 0..32 {
            let lake = lake_region(&points, RADIUS, TOLERANCE, shape(1.0, 2, seed));
            for pair in points.windows(2) {
                let middle = [
                    (pair[0][0] + pair[1][0]) / 2.0,
                    (pair[0][1] + pair[1][1]) / 2.0,
                ];
                assert!(lake.contains(pair[0]), "seed {seed}: {:?}", pair[0]);
                assert!(lake.contains(middle), "seed {seed}: {middle:?}");
            }
            for polygon in &lake.0 {
                for &p in &polygon.exterior {
                    let nearest = points
                        .windows(2)
                        .map(|pair| segment_distance_squared(p, pair[0], pair[1]).sqrt())
                        .fold(f64::INFINITY, f64::min);
                    assert!(
                        nearest <= 2.0 * RADIUS,
                        "seed {seed}: {p:?} is {nearest} away"
                    );
                }
            }
        }
    }

    #[test]
    fn some_clicks_drop_droplets() {
        let parts = (0..64)
            .map(|seed| {
                lake_region(&[[0.0, 0.0]], RADIUS, TOLERANCE, shape(1.0, 2, seed))
                    .0
                    .len()
            })
            .max();
        assert!(parts.is_some_and(|parts| parts > 1), "{parts:?}");
    }

    #[test]
    fn a_click_is_the_same_lake_wherever_it_is() {
        let at = [1234.5, -678.25];
        for seed in 0..8 {
            let here = lake_region(&[[0.0, 0.0]], RADIUS, TOLERANCE, shape(1.0, 2, seed));
            let there = lake_region(&[at], RADIUS, TOLERANCE, shape(1.0, 2, seed));
            assert_eq!(here.0.len(), there.0.len(), "seed {seed}");
            for (a, b) in here.0.iter().zip(&there.0) {
                assert_eq!(a.exterior.len(), b.exterior.len(), "seed {seed}");
                for (p, q) in a.exterior.iter().zip(&b.exterior) {
                    assert!(
                        (p[0] + at[0] - q[0]).abs() < 1e-6 && (p[1] + at[1] - q[1]).abs() < 1e-6,
                        "seed {seed}: {p:?} moved to {q:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn more_detail_makes_a_longer_shore() {
        let average = |detail: u32| {
            (0..16)
                .map(|seed| {
                    perimeter(&lake_region(
                        &[[0.0, 0.0]],
                        RADIUS,
                        0.2,
                        shape(1.0, detail, seed),
                    ))
                })
                .sum::<f64>()
                / 16.0
        };
        let (coarse, fine) = (average(1), average(3));
        assert!(fine > coarse, "detail 3: {fine}, detail 1: {coarse}");
    }

    #[test]
    fn a_long_drag_stays_under_the_grid_limit() {
        let points: Vec<Point> = (0..2000)
            .map(|i| {
                let t = f64::from(i);
                [t * 5.0, (t * 0.05).sin() * 300.0]
            })
            .collect();
        let (_, grid) = sampling(&points, points[0], RADIUS, TOLERANCE);
        assert!(grid.nx * grid.ny <= MAX_GRID_NODES, "{grid:?}");
        let lake = lake_region(&points, RADIUS, TOLERANCE, shape(1.0, 2, 3));
        assert!(lake.contains(points[0]));
        assert!(lake.contains(points[1999]));
    }

    #[test]
    fn a_click_samples_the_full_grid() {
        let (_, grid) = sampling(&[[0.0, 0.0]], [0.0, 0.0], RADIUS, TOLERANCE);
        assert!(grid.cell == RADIUS / CELLS_PER_RADIUS, "{grid:?}");
    }

    /// How many nodes [`nearness`] visits for `points`, as [`lake_region`] samples them.
    fn visited(points: &[Point]) -> usize {
        let (centerline, grid) = sampling(points, points[0], RADIUS, TOLERANCE);
        centerline_segments(&centerline)
            .into_iter()
            .map(|(a, b)| {
                let ((i0, i1), (j0, j1)) = grid.within(a, b, RADIUS * REACH);
                (i1 + 1 - i0) * (j1 + 1 - j0)
            })
            .sum()
    }

    #[test]
    fn a_scribble_over_a_small_area_stays_under_the_work_limit() {
        // Back and forth across two radii, thousands of times.
        let points: Vec<Point> = (0..20_000)
            .map(|i| {
                let t = f64::from(i);
                [(t * 0.9).sin() * RADIUS, (t * 0.013).sin() * RADIUS]
            })
            .collect();
        let visits = visited(&points);
        assert!(visits as f64 <= MAX_VISITS, "{visits}");
        let lake = lake_region(&points, RADIUS, TOLERANCE, shape(1.0, 2, 5));
        assert!(lake.contains([0.0, 0.0]));
        // An ordinary drag is sampled as finely as a click.
        let (_, grid) = sampling(&drag(), drag()[0], RADIUS, TOLERANCE);
        assert!(grid.cell == RADIUS / CELLS_PER_RADIUS, "{grid:?}");
    }

    #[test]
    fn nothing_paints_nothing() {
        let shape = shape(1.0, 2, 0);
        assert!(lake_region(&[], RADIUS, TOLERANCE, shape).is_empty());
        assert!(lake_region(&[[0.0, 0.0]], 0.0, TOLERANCE, shape).is_empty());
        assert!(lake_region(&[[f64::NAN, 0.0]], RADIUS, TOLERANCE, shape).is_empty());
    }

    #[test]
    fn fbm_stays_about_unit_range() {
        for octaves in 1..=4 {
            for i in 0..2000 {
                let t = f64::from(i) * 0.173;
                let n = fbm(t, t * 0.61 - 40.0, 9, octaves);
                assert!(n.abs() <= 1.5, "{n}");
            }
        }
    }
}
