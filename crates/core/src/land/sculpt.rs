//! Raise and Lower (ADR 0024): Land Brush modes that build land up or wear it down a little
//! with each pass. A stroke samples a temporary signed-distance field around the Coastlines
//! near it, adds soft dabs to the field, and traces its zero contour back to polygons. Nothing
//! raster is stored (ADR 0002): the stroke commits a region through the Paint and Erase rules
//! of [`brush_command`], as one Command.

use std::collections::HashMap;

use geo::bool_ops::{FillRule, OpType};
use geo::{BooleanOps, Simplify};

use crate::command::Command;
use crate::geometry::{MultiPolygon, Point, Polygon, Rect};
use crate::id::Id;
use crate::map::Map;
use crate::node::{Node, ObjectKind};
use crate::roughness::RoughnessCache;

use super::brush::{BrushStroke, brush_command, group_on, paint_target, simplify_tolerance};
use super::{difference, normalised, signed_area, to_geo};

/// Field samples along each side of a tile. Tiles are sampled when a dab first reaches them, so
/// a stroke only ever samples the area it has touched.
const TILE: usize = 32;

/// How far one click at full Strength moves a coast at the brush's center, in brush radii. A
/// click at Strength s moves it by s times this, less and less towards the radius, so repeated
/// clicks grow land quickly at first and then slower, stopping inside the footprint where a
/// dab no longer clears the contour's level shift (issue #975).
const CLICK_REACH: f64 = 0.2;

/// How much further Lower reaches than Raise, as Wonderdraft's Lower wears land down faster
/// than its Raise builds it.
const LOWER_REACH: f64 = 1.3;

/// The radius of the speck one click makes on open water (or of the pond it makes deep inside
/// land, for Lower), in brush radii, at any Strength. It sets how deep the field goes: open sea
/// and land further than that from a coast count as that far, which is just less than one dab
/// reaches at its center. Each later click samples the coast the last one left, so it moves
/// that coast by up to its whole reach (ADR 0024, issue #975). Zoomed far out, where the grid
/// is coarse, the speck is never under [`SPECK_CELLS`] grid cells, so it outlasts [`MIN_CELLS`].
const SPECK_RADIUS: f64 = 0.12;

/// The least radius of a click's speck, in grid cells: big enough that its area clears
/// [`MIN_CELLS`] at any zoom.
const SPECK_CELLS: f64 = 1.5;

/// The most radius of a click's speck, in brush radii, however coarse the grid is.
const SPECK_MAX: f64 = 0.5;

/// The field's grid spacing, in brush radii (but never under a screen pixel).
const GRID_SPACING: f64 = 1.0 / 16.0;

/// How far apart dabs are laid along a stroke, in brush radii. Each dab is a click's worth, so
/// one pass adds about two clicks' worth along its center line.
const DAB_SPACING: f64 = 0.5;

/// The Irregularity noise's octaves: (wavelength in brush radii, amplitude).
const NOISE_OCTAVES: [(f64, f64); 3] = [(0.9, 1.0), (0.45, 0.5), (0.22, 0.25)];

/// How far the Irregularity noise may push a dab's falloff in or out, at most: a share of the
/// distance from the center, scaled by how far it is from the radius. Under one, so the
/// falloff still falls all the way out.
const NOISE_WARP: f64 = 0.9;

/// The scatter mask's wavelength, in brush radii: about the size of the islets one drag pass
/// leaves (issue #975).
const SCATTER_WAVELENGTH: f64 = 0.2;

/// The scatter mask's mean, spread and floor: each dab after a stroke's first is scaled by
/// `mean + spread × noise`, never under the floor, so a pass leaves islets where the mask is
/// high and gaps where it is low. The floor keeps later passes growing into the gaps.
const SCATTER: (f64, f64, f64) = (0.2, 1.4, 0.1);

/// How far the Coastlines the field measures from may be simplified, in grid cells. The
/// contour's level shift allows for it.
const FIELD_SIMPLIFY: f64 = 0.25;

/// Regions smaller than this many grid cells are dropped: they are left over from sampling,
/// not shapes anyone sculpted.
const MIN_CELLS: f64 = 4.0;

/// One tile of a stroke's field.
#[derive(Clone, Debug)]
struct Tile {
    /// The field at each sample, row by row.
    field: Vec<f64>,
    /// Whether a dab has reached each sample.
    touched: Vec<bool>,
}

/// One Raise or Lower stroke's settings.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SculptBrush {
    /// The brush radius, in Canvas units.
    pub radius: f64,
    /// How much one click (one dab) moves the coast at the brush's center, from 0 to 1: a
    /// share of [`CLICK_REACH`] radii.
    pub strength: f64,
    /// How much the noise varies each dab, from 0 (smooth) to 1.
    pub irregularity: f64,
    /// Lower (wear land down) rather than Raise.
    pub lower: bool,
    /// The noise's seed. The noise is fixed in Canvas space, so passes in later strokes with
    /// the same seed deepen the same bays.
    pub seed: u32,
}

/// A Raise or Lower stroke in progress: the field it has sampled and the dabs it has laid.
/// Build one with [`Sculpt::new`], feed it the pointer's path with [`Sculpt::extend`], and turn
/// it into a Command with [`Sculpt::command`]. The Map must not change in between.
#[derive(Clone, Debug)]
pub struct Sculpt {
    brush: SculptBrush,
    /// Grid spacing, in Canvas units.
    spacing: f64,
    /// How far simplification may move the traced outline.
    tolerance: f64,
    /// How far the traced contour's level is shifted, so the coast a stroke leaves alone stays
    /// inside the old one. Each dab adds this on top of its reach, so it moves a coast by its
    /// reach at its center.
    shift: f64,
    /// How far one dab moves a coast at its center, in Canvas units.
    reach: f64,
    /// The field's cap, in Canvas units: just under a dab's peak, so a click on open water
    /// makes a speck of [`SPECK_RADIUS`] (or of [`SPECK_CELLS`] grid cells, zoomed far out).
    depth: f64,
    /// The Landmasses whose Coastlines make the field.
    scope: Vec<Id>,
    /// Field samples by tile: positive on land, negative on water, capped at ± `depth` before
    /// the dabs.
    tiles: HashMap<(i64, i64), Tile>,
    /// Each scope Landmass's edges, gathered the first time a tile needs them.
    edges: HashMap<Id, Vec<(Point, Point)>>,
    /// For each scope Landmass and row of tiles, its edges that come within the radius of the
    /// row, as indexes into `edges`: all a tile in that row needs, on a coast of many edges.
    bands: HashMap<(Id, i64), Vec<usize>>,
    /// Where each dab went.
    dabs: Vec<Point>,
    /// The seed of the scatter a drag's dabs are scaled by, set by the stroke's first dab.
    scatter_seed: u32,
    /// The last point of the path.
    last: Option<Point>,
    /// How far the path has gone since the last dab.
    since_dab: f64,
}

impl Sculpt {
    /// A stroke with `brush`, on the Landmasses selected (or with none selected, every
    /// Landmass directly in the active Group, or at the top level). `canvas_units_per_pixel`
    /// sets how finely it samples and simplifies, as [`simplify_tolerance`] does.
    pub fn new(
        map: &Map,
        selection: &[Id],
        active_group: Option<Id>,
        brush: SculptBrush,
        canvas_units_per_pixel: f64,
    ) -> Self {
        let selected: Vec<Id> = selection
            .iter()
            .copied()
            .filter(|&id| {
                matches!(map.node(id), Some(Node::Object(o)) if matches!(o.kind, ObjectKind::Landmass(_)))
            })
            .collect();
        let scope = if selected.is_empty() {
            map.landmasses_in(group_on(map, active_group))
        } else {
            selected
        };
        let radius = brush.radius.max(f64::MIN_POSITIVE);
        let upp = canvas_units_per_pixel.max(0.0);
        let spacing = (radius * GRID_SPACING).max(upp);
        let tolerance = simplify_tolerance(radius, upp);
        let gain = if brush.lower { LOWER_REACH } else { 1.0 };
        let reach = brush.strength.clamp(0.0, 1.0) * CLICK_REACH * gain * radius;
        // A little more than simplification and sampling can move the outline.
        let shift = tolerance * 0.5 + spacing * (0.25 + FIELD_SIMPLIFY);
        // The dab's peak, less the shift, is where the field must start for the dab to just
        // clear the level at the speck's edge.
        let speck = SPECK_RADIUS
            .max(SPECK_CELLS * spacing / radius)
            .min(SPECK_MAX);
        let depth = ((shift + reach) * falloff(speck * speck) - shift).max(0.0);
        Self {
            brush: SculptBrush { radius, ..brush },
            spacing,
            tolerance,
            shift,
            reach,
            depth,
            scope,
            tiles: HashMap::new(),
            edges: HashMap::new(),
            bands: HashMap::new(),
            dabs: Vec::new(),
            scatter_seed: brush.seed,
            last: None,
            since_dab: 0.0,
        }
    }

    /// Where the stroke began, once it has.
    pub fn start(&self) -> Option<Point> {
        self.dabs.first().copied()
    }

    /// Whether this stroke lowers land.
    pub fn lowers(&self) -> bool {
        self.brush.lower
    }

    /// Continues the stroke along `points`, laying a dab about every half radius. The first
    /// point of a stroke is a dab of its own, so a click is one dab: on open water (or deep
    /// inside land for Lower) it makes a speck, and each click after it grows that by up to the
    /// brush's reach.
    pub fn extend(&mut self, map: &Map, points: &[Point]) {
        let step = self.brush.radius * DAB_SPACING;
        for &point in points {
            if !(point[0].is_finite() && point[1].is_finite()) {
                continue;
            }
            let Some(last) = self.last else {
                self.dab(map, point);
                self.last = Some(point);
                continue;
            };
            let length = distance(last, point);
            let mut along = step - self.since_dab;
            while along <= length {
                let t = along / length;
                self.dab(
                    map,
                    [
                        last[0] + (point[0] - last[0]) * t,
                        last[1] + (point[1] - last[1]) * t,
                    ],
                );
                along += step;
            }
            self.since_dab = length - (along - step);
            self.last = Some(point);
        }
    }

    /// What the stroke so far changes, given the editor's Selection: for Raise the land it
    /// adds, which overlaps the Landmass it adds to (as a Paint stroke does, so the coast
    /// beside it keeps its vertices) but no other; for Lower the water it makes, which may
    /// also cover water that was there already.
    pub fn region(
        &self,
        map: &Map,
        roughness: &mut RoughnessCache,
        selection: &[Id],
    ) -> MultiPolygon {
        let Some(start) = self.start() else {
            return MultiPolygon::default();
        };
        // Shifting the level keeps the coast the stroke left alone inside the old one, so the
        // new region only meets the old land where the stroke really moved it.
        let traced = self.trace(self.shift);
        let simplified = to_geo(&traced).simplify(self.tolerance * 0.5);
        let cleaned = simplified.union(&geo::MultiPolygon::<f64>::new(Vec::new()));
        let mut region = normalised(cleaned);
        if !self.brush.lower {
            let target = paint_target(map, roughness, selection, start);
            let bounds = region.bounds();
            for &id in self.scope.iter().filter(|&&id| Some(id) != target) {
                if let Some(outline) = geometry(map, id)
                    && overlaps(outline.bounds(), bounds)
                {
                    region = difference(&region, outline);
                }
            }
        }
        let least = MIN_CELLS * self.spacing * self.spacing;
        region
            .0
            .retain(|part| signed_area(&part.exterior).abs() >= least);
        for part in &mut region.0 {
            part.holes.retain(|hole| signed_area(hole).abs() >= least);
        }
        region
    }

    /// The Command that finishing the stroke now would run: the region it changes, through the
    /// rules of [`brush_command`]. Raise adds to the selected Landmass, or the one under the
    /// stroke's start, or creates one with `new_id` on open water; Lower cuts from the selected
    /// Landmasses, or every Landmass in the active Group that it touches. `None` when the
    /// stroke changes nothing.
    pub fn command(
        &self,
        map: &Map,
        roughness: &mut RoughnessCache,
        selection: &[Id],
        active_group: Option<Id>,
        new_id: Id,
    ) -> Option<Command> {
        let start = self.start()?;
        let region = self.region(map, roughness, selection);
        if region.is_empty() {
            return None;
        }
        brush_command(
            map,
            roughness,
            selection,
            active_group,
            BrushStroke {
                region,
                start,
                erase: self.brush.lower,
            },
            new_id,
        )
    }

    /// Adds one dab at `center`: `(shift + reach) × falloff(t')`, raising the field (or
    /// lowering it), most at the center and nothing at the radius. `t` is the distance from the
    /// center in radii, and the noise pushes it in or out, `t' = t × (1 + w × (1 − t))` with
    /// `w = irregularity × NOISE_WARP × noise`: most halfway out, where a grown coast stops,
    /// and not at all at the center, so every click reaches the point clicked, or at the radius.
    fn dab(&mut self, map: &Map, center: Point) {
        let SculptBrush {
            radius,
            irregularity,
            lower,
            seed,
            ..
        } = self.brush;
        let h = self.spacing;
        let (i0, i1) = (
            ((center[0] - radius) / h).floor() as i64,
            ((center[0] + radius) / h).ceil() as i64,
        );
        let (j0, j1) = (
            ((center[1] - radius) / h).floor() as i64,
            ((center[1] + radius) / h).ceil() as i64,
        );
        self.sample_tiles(map, (i0, i1), (j0, j1));
        // A click is one round dab; the dabs a drag lays after it scatter, and reach as far
        // for Lower as for Raise, so a Lower drag mirrors a Raise one.
        let scatters = !self.dabs.is_empty();
        if !scatters {
            self.scatter_seed = self.scatter_seed_at(seed, center, (i0, i1), (j0, j1));
        }
        let scatter_seed = self.scatter_seed;
        let size = if scatters && lower {
            self.shift + self.reach / LOWER_REACH
        } else {
            self.shift + self.reach
        };
        let size = if lower { -size } else { size };
        let irregularity = irregularity.clamp(0.0, 1.0);
        for j in j0..=j1 {
            for i in i0..=i1 {
                let p = [i as f64 * h, j as f64 * h];
                let t2 =
                    ((p[0] - center[0]).powi(2) + (p[1] - center[1]).powi(2)) / (radius * radius);
                if t2 >= 1.0 {
                    continue;
                }
                let falloff = if irregularity > 0.0 {
                    let t = t2.sqrt();
                    let warp = irregularity * NOISE_WARP * noise(seed, p, radius);
                    let t = (t * (1.0 + warp * (1.0 - t))).min(1.0);
                    falloff(t * t)
                } else {
                    falloff(t2)
                };
                let falloff = if scatters {
                    falloff * scatter(scatter_seed, p, radius)
                } else {
                    falloff
                };
                if let Some(tile) = self.tiles.get_mut(&(tile_of(i), tile_of(j))) {
                    let k = index_in(i, j);
                    tile.field[k] += size * falloff;
                    tile.touched[k] = true;
                }
            }
        }
        self.dabs.push(center);
    }

    /// Samples every tile the samples from `i0` to `i1` and `j0` to `j1` fall in that isn't yet,
    /// with one sample more on each side, so the samples around the edge of what the stroke
    /// touched are always ones it left alone.
    fn sample_tiles(&mut self, map: &Map, (i0, i1): (i64, i64), (j0, j1): (i64, i64)) {
        for ty in tile_of(j0 - 1)..=tile_of(j1 + 1) {
            for tx in tile_of(i0 - 1)..=tile_of(i1 + 1) {
                if !self.tiles.contains_key(&(tx, ty)) {
                    let field = self.sample_tile(map, tx, ty);
                    let touched = vec![false; field.len()];
                    self.tiles.insert((tx, ty), Tile { field, touched });
                }
            }
        }
    }

    /// The seed of this stroke's scatter: `seed` mixed with where the stroke starts (its first
    /// dab's `center`, to the nearest sample), the field it starts on (samples `i0` to `i1` and
    /// `j0` to `j1`) and the Coastlines near it that the field measures from. The same stroke on
    /// the same Map scatters the same way, and a pass that starts somewhere else, or after an
    /// earlier pass changed the coast near it, scatters anew, so passes fill in one another's
    /// gaps even where they start on open water or deep land, where the field is flat.
    fn scatter_seed_at(
        &self,
        seed: u32,
        center: Point,
        (i0, i1): (i64, i64),
        (j0, j1): (i64, i64),
    ) -> u32 {
        let h = self.spacing;
        let mut hash = mix(u64::from(seed));
        for c in center {
            hash = mix(hash ^ ((c / h).round() as i64 as u64));
        }
        for j in j0..=j1 {
            for i in i0..=i1 {
                if let Some(tile) = self.tiles.get(&(tile_of(i), tile_of(j))) {
                    hash = mix(hash ^ tile.field[index_in(i, j)].to_bits());
                }
            }
        }
        // In scope order, not the map's, so the hash is the same every time.
        for id in &self.scope {
            for &(a, b) in self.edges.get(id).into_iter().flatten() {
                for c in [a[0], a[1], b[0], b[1]] {
                    hash = mix(hash ^ c.to_bits());
                }
            }
        }
        (hash >> 32) as u32
    }

    /// The signed distance to the scope's Coastlines at every sample of tile `(tx, ty)`, capped
    /// at ± `depth`. Where Landmasses overlap the larger value wins: their union.
    fn sample_tile(&mut self, map: &Map, tx: i64, ty: i64) -> Vec<f64> {
        let (h, cap) = (self.spacing, self.depth);
        let first = [(tx * TILE as i64) as f64 * h, (ty * TILE as i64) as f64 * h];
        let last = [
            first[0] + (TILE - 1) as f64 * h,
            first[1] + (TILE - 1) as f64 * h,
        ];
        let mut samples = vec![-cap; TILE * TILE];
        let reach = Rect {
            min: [first[0] - cap, first[1] - cap],
            max: [last[0] + cap, last[1] + cap],
        };
        for k in 0..self.scope.len() {
            let id = self.scope[k];
            let Some(outline) = geometry(map, id) else {
                continue;
            };
            if !overlaps(outline.bounds(), Some(reach)) {
                continue;
            }
            // The field doesn't need detail finer than its grid, and a coast drawn with a
            // point every fraction of a unit would make each sample check thousands of edges.
            let edges = self.edges.entry(id).or_insert_with(|| {
                let coarse = super::from_geo(&to_geo(outline).simplify(h * FIELD_SIMPLIFY));
                coarse
                    .0
                    .iter()
                    .flat_map(Polygon::rings)
                    .flat_map(ring_edges)
                    .collect()
            });
            // Every edge within the radius of this row of tiles, above or below: those crossing
            // a sample row, and those near enough to be the nearest.
            let band = self.bands.entry((id, ty)).or_insert_with(|| {
                (0..edges.len())
                    .filter(|&e| {
                        let (a, b) = edges[e];
                        a[1].min(b[1]) <= reach.max[1] && a[1].max(b[1]) >= reach.min[1]
                    })
                    .collect()
            });
            let near: Vec<(Point, Point)> = band
                .iter()
                .map(|&e| edges[e])
                .filter(|&(a, b)| a[0].min(b[0]) <= reach.max[0] && a[0].max(b[0]) >= reach.min[0])
                .collect();
            let mut crossings: Vec<f64> = Vec::new();
            for row in 0..TILE {
                let y = first[1] + row as f64 * h;
                // Inside or out, by the even-odd rule along the row.
                crossings.clear();
                crossings.extend(
                    band.iter()
                        .map(|&e| edges[e])
                        .filter(|&(a, b)| (a[1] > y) != (b[1] > y))
                        .map(|(a, b)| a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1])),
                );
                crossings.sort_by(f64::total_cmp);
                let mut passed = 0;
                for column in 0..TILE {
                    let p = [first[0] + column as f64 * h, y];
                    while passed < crossings.len() && crossings[passed] < p[0] {
                        passed += 1;
                    }
                    let inside = !passed.is_multiple_of(2);
                    let mut nearest = cap * cap;
                    for &(a, b) in &near {
                        nearest = nearest.min(segment_distance2(p, a, b));
                    }
                    let d = nearest.sqrt().min(cap);
                    let value = if inside { d } else { -d };
                    let sample = &mut samples[row * TILE + column];
                    *sample = sample.max(value);
                }
            }
        }
        samples
    }

    /// The zero contour of the field less `shift`, as closed rings in Canvas units: land
    /// (Raise) or water (Lower), where the dabs reached. Samples no dab reached, and a border
    /// around them all, count as outside, so every ring closes. For Raise the edges that makes
    /// lie inside the old land, which [`Sculpt::region`] takes away; for Lower they lie in
    /// water, which cutting from land ignores.
    fn trace(&self, shift: f64) -> MultiPolygon {
        let keys = self.tiles.keys();
        let (mut kx0, mut kx1, mut ky0, mut ky1) = (i64::MAX, i64::MIN, i64::MAX, i64::MIN);
        for &(tx, ty) in keys {
            kx0 = kx0.min(tx);
            kx1 = kx1.max(tx);
            ky0 = ky0.min(ty);
            ky1 = ky1.max(ty);
        }
        if kx0 > kx1 {
            return MultiPolygon::default();
        }
        let w = (kx1 - kx0 + 1) as usize * TILE + 2;
        let rows = (ky1 - ky0 + 1) as usize * TILE + 2;
        let outside = -2.0 * self.brush.radius;
        let mut grid = vec![outside; w * rows];
        for (&(tx, ty), tile) in &self.tiles {
            let u0 = (tx - kx0) as usize * TILE + 1;
            let v0 = (ty - ky0) as usize * TILE + 1;
            for row in 0..TILE {
                for column in 0..TILE {
                    let k = row * TILE + column;
                    if !tile.touched[k] {
                        continue;
                    }
                    let value = tile.field[k];
                    let level = if self.brush.lower { -value } else { value } - shift;
                    grid[(v0 + row) * w + u0 + column] = level;
                }
            }
        }
        let (i0, j0) = (kx0 * TILE as i64 - 1, ky0 * TILE as i64 - 1);
        let h = self.spacing;
        let rings = marching_squares(&grid, w, rows)
            .into_iter()
            .map(|ring| {
                ring.into_iter()
                    .map(|[u, v]| [(i0 as f64 + u) * h, (j0 as f64 + v) * h])
                    .collect::<Vec<Point>>()
            })
            .filter(|ring| ring.len() >= 3)
            .map(|exterior| Polygon {
                exterior,
                holes: Vec::new(),
            })
            .collect();
        // Contour rings never cross, so even-odd sorts out which are holes.
        normalised(to_geo(&MultiPolygon(rings)).boolean_op_with_fill_rule(
            &geo::MultiPolygon::new(Vec::new()),
            OpType::Union,
            FillRule::EvenOdd,
        ))
    }
}

/// The Command one whole Raise or Lower stroke along `points` runs, as [`Sculpt::command`]
/// gives it. `None` when the stroke changes nothing.
#[allow(
    clippy::too_many_arguments,
    reason = "the brush rules' inputs, as brush_command takes them, and the brush"
)]
pub fn sculpt_command(
    map: &Map,
    roughness: &mut RoughnessCache,
    selection: &[Id],
    active_group: Option<Id>,
    brush: SculptBrush,
    canvas_units_per_pixel: f64,
    points: &[Point],
    new_id: Id,
) -> Option<Command> {
    let mut sculpt = Sculpt::new(map, selection, active_group, brush, canvas_units_per_pixel);
    sculpt.extend(map, points);
    sculpt.command(map, roughness, selection, active_group, new_id)
}

/// The stored outline of Landmass `id`.
fn geometry(map: &Map, id: Id) -> Option<&MultiPolygon> {
    match map.node(id)? {
        Node::Object(o) => o.kind.geometry(),
        _ => None,
    }
}

fn overlaps(a: Option<Rect>, b: Option<Rect>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => {
            a.min[0] <= b.max[0]
                && b.min[0] <= a.max[0]
                && a.min[1] <= b.max[1]
                && b.min[1] <= a.max[1]
        }
        _ => false,
    }
}

fn ring_edges(ring: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    (0..ring.len()).map(move |k| (ring[k], ring[(k + 1) % ring.len()]))
}

/// The tile a sample index falls in.
fn tile_of(i: i64) -> i64 {
    i.div_euclid(TILE as i64)
}

/// Where sample `(i, j)` sits in its tile's samples.
fn index_in(i: i64, j: i64) -> usize {
    j.rem_euclid(TILE as i64) as usize * TILE + i.rem_euclid(TILE as i64) as usize
}

/// The squared distance from `p` to the segment from `a` to `b`.
pub(super) fn segment_distance2(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length2 = dx * dx + dy * dy;
    let t = if length2 > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (ex, ey) = (a[0] + t * dx - p[0], a[1] + t * dy - p[1]);
    ex * ex + ey * ey
}

/// A dab's falloff at `t2`, the squared distance from its center in radii: 1 at the center
/// and 0 at the radius.
fn falloff(t2: f64) -> f64 {
    (1.0 - t2) * (1.0 - t2)
}

fn distance(a: Point, b: Point) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// Fractal value noise at `p`, from -1 to 1, fixed in Canvas space for a `seed` and brush
/// `radius`: lobes about a brush wide, with finer ones on them.
fn noise(seed: u32, p: Point, radius: f64) -> f64 {
    let mut sum = 0.0;
    let mut total = 0.0;
    for (octave, &(wavelength, amplitude)) in NOISE_OCTAVES.iter().enumerate() {
        let scale = wavelength * radius;
        sum += amplitude * value_noise(seed, octave as u64, p[0] / scale, p[1] / scale);
        total += amplitude;
    }
    sum / total
}

/// The scatter mask at `p`: fine noise, fixed in Canvas space for a `seed` and brush `radius`,
/// that a drag's dabs are scaled by, from the floor of [`SCATTER`] up.
fn scatter(seed: u32, p: Point, radius: f64) -> f64 {
    let (mean, spread, floor) = SCATTER;
    let scale = SCATTER_WAVELENGTH * radius;
    let fine = value_noise(seed, 8, p[0] / scale, p[1] / scale);
    let finer = value_noise(seed, 9, 2.0 * p[0] / scale, 2.0 * p[1] / scale);
    (mean + spread * (fine + 0.4 * finer) / 1.4).max(floor)
}

/// Smoothly interpolated random values on the whole-number lattice, from -1 to 1.
fn value_noise(seed: u32, octave: u64, u: f64, v: f64) -> f64 {
    let (fu, fv) = (u.floor(), v.floor());
    let (iu, iv) = (fu as i64, fv as i64);
    let smooth = |t: f64| t * t * (3.0 - 2.0 * t);
    let (su, sv) = (smooth(u - fu), smooth(v - fv));
    let at = |i: i64, j: i64| lattice(seed, octave, i, j);
    let bottom = at(iu, iv) + (at(iu + 1, iv) - at(iu, iv)) * su;
    let top = at(iu, iv + 1) + (at(iu + 1, iv + 1) - at(iu, iv + 1)) * su;
    bottom + (top - bottom) * sv
}

/// A random value from -1 to 1 for one lattice point (splitmix64 of its coordinates).
fn lattice(seed: u32, octave: u64, i: i64, j: i64) -> f64 {
    let z = u64::from(seed)
        ^ octave.wrapping_mul(0xD6E8_FEB8_6659_FD93)
        ^ (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (j as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    (mix(z) >> 11) as f64 / (1_u64 << 53) as f64 * 2.0 - 1.0
}

/// splitmix64's finaliser: every bit of `z` stirred into every bit of the result.
fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The closed rings around every cell value above zero, in grid coordinates (sample `(u, v)`
/// at `[u, v]`), with the inside on the left. `grid` is `w` samples wide, row by row, and its
/// border must be outside, so every ring closes. A saddle cell joins its inside corners when
/// the cell's center is inside.
pub(super) fn marching_squares(grid: &[f64], w: usize, rows: usize) -> Vec<Vec<Point>> {
    if w < 2 || rows < 2 {
        return Vec::new();
    }
    // Each crossing is keyed by its grid edge: 2 × sample for the edge to the right, and one
    // more for the edge upward (to the next row).
    let none = usize::MAX;
    let mut next = vec![none; 2 * w * rows];
    let inside = |k: usize| grid[k] > 0.0;
    for v in 0..rows - 1 {
        for u in 0..w - 1 {
            // The corners counter-clockwise, and the edge after each: bottom, right, top, left.
            let corners = [
                v * w + u,
                v * w + u + 1,
                (v + 1) * w + u + 1,
                (v + 1) * w + u,
            ];
            let edges = [
                2 * corners[0],
                2 * corners[1] + 1,
                2 * corners[3],
                2 * corners[0] + 1,
            ];
            let state: [bool; 4] = corners.map(inside);
            let count = (0..4).filter(|&k| state[k] != state[(k + 1) % 4]).count();
            if count == 0 {
                continue;
            }
            let center_inside = corners.iter().map(|&k| grid[k]).sum::<f64>() > 0.0;
            for k in 0..4 {
                // A crossing from inside to out, walking counter-clockwise, starts a segment.
                if !(state[k] && !state[(k + 1) % 4]) {
                    continue;
                }
                let end = if count == 2 || center_inside {
                    (1..4)
                        .map(|step| (k + step) % 4)
                        .find(|&e| !state[e] && state[(e + 1) % 4])
                } else {
                    (1..4)
                        .map(|step| (k + 4 - step) % 4)
                        .find(|&e| !state[e] && state[(e + 1) % 4])
                };
                if let Some(end) = end {
                    next[edges[k]] = edges[end];
                }
            }
        }
    }
    let position = |key: usize| -> Point {
        let sample = key / 2;
        let (u, v) = (sample % w, sample / w);
        let other = if key.is_multiple_of(2) {
            sample + 1
        } else {
            sample + w
        };
        let (a, b) = (grid[sample], grid[other]);
        let t = if a == b { 0.5 } else { a / (a - b) };
        if key.is_multiple_of(2) {
            [u as f64 + t, v as f64]
        } else {
            [u as f64, v as f64 + t]
        }
    };
    let mut rings = Vec::new();
    for begin in 0..next.len() {
        if next[begin] == none {
            continue;
        }
        let mut ring = Vec::new();
        let mut key = begin;
        while next[key] != none {
            ring.push(position(key));
            let after = next[key];
            next[key] = none;
            key = after;
        }
        if ring.len() >= 3 {
            rings.push(ring);
        }
    }
    rings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marching_squares_rings_a_blob_with_the_inside_on_the_left() {
        // A 4 x 4 grid with the middle four samples inside.
        let mut grid = vec![-1.0; 16];
        for k in [5, 6, 9, 10] {
            grid[k] = 1.0;
        }
        let rings = marching_squares(&grid, 4, 4);
        assert_eq!(rings.len(), 1);
        assert!(signed_area(&rings[0]) > 0.0, "{:?}", rings[0]);
    }

    #[test]
    fn marching_squares_leaves_a_hole_as_a_ring_the_other_way() {
        let mut grid = vec![-1.0; 25];
        for v in 1..4 {
            for u in 1..4 {
                grid[v * 5 + u] = 1.0;
            }
        }
        grid[12] = -1.0;
        let rings = marching_squares(&grid, 5, 5);
        assert_eq!(rings.len(), 2);
        let mut areas: Vec<f64> = rings.iter().map(|r| signed_area(r)).collect();
        areas.sort_by(f64::total_cmp);
        assert!(areas[0] < 0.0 && areas[1] > 0.0, "{areas:?}");
    }

    #[test]
    fn noise_is_deterministic_and_within_one() {
        for k in 0..200 {
            let p = [k as f64 * 7.3, k as f64 * -3.1];
            let n = noise(9, p, 40.0);
            assert_eq!(n, noise(9, p, 40.0));
            assert!((-1.0..=1.0).contains(&n));
        }
        assert_ne!(noise(1, [5.0, 5.0], 40.0), noise(2, [5.0, 5.0], 40.0));
    }

    #[test]
    fn one_click_raises_the_center_by_the_reach_and_the_shift() {
        // On open water, which starts `depth` below the coast, a click's center rises by the
        // shift and the reach: just above the shifted level, so it makes a speck whose edge is
        // SPECK_RADIUS radii out.
        let map = Map::new(crate::Canvas::new(
            1000,
            1000,
            crate::Scale::new(1.0, crate::DistanceUnit::Miles),
        ));
        let brush = SculptBrush {
            radius: 40.0,
            strength: 0.5,
            irregularity: 0.0,
            lower: false,
            seed: 0,
        };
        let mut sculpt = Sculpt::new(&map, &[], None, brush, 1.0);
        sculpt.extend(&map, &[[0.0, 0.0]]);
        let sample = sculpt.tiles[&(0, 0)].field[index_in(0, 0)];
        let reach = 0.5 * CLICK_REACH * 40.0;
        assert!((sculpt.reach - reach).abs() < 1e-9);
        assert!(
            (sample - (-sculpt.depth + sculpt.shift + reach)).abs() < 1e-9,
            "{sample}"
        );
        let edge = (sculpt.shift + reach) * falloff(SPECK_RADIUS * SPECK_RADIUS) - sculpt.depth;
        assert!((edge - sculpt.shift).abs() < 1e-9, "{edge}");
    }
}
