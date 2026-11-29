//! A cut near the region (#696): on a large outline, [`super::difference`] runs the boolean
//! only on the part of the outline inside a box around the region, then splices the result
//! back into the rest of the outline, which keeps every point exactly as it was.
//!
//! The region lies inside the box with a margin to spare, so outside the box nothing changes.
//! Each ring that crosses the box's sides is split there into inside chains and outside paths.
//! Closing the chains along the sides gives the outline's piece inside the box, and the boolean
//! cuts the region out of that piece. Near the sides the result still follows the piece, so it
//! meets the sides at the same crossings. Each stretch of it that runs along a side, from an
//! exit to the next entry, is swapped back for the outside path that leaves the box at that
//! exit, and the crossings themselves are dropped again: they lie on the outline's own edges.
//!
//! Anything unexpected (a point too close to a side, crossings that don't pair up) gives
//! `None`, and the caller cuts the whole outline instead.

use crate::geometry::{MultiPolygon, Point, Polygon, Rect, ring_contains};

use super::{signed_area, whole_difference};

/// Outlines with fewer points than this are cut whole: the boolean is quick on them anyway.
const MIN_POINTS: usize = 2_000;

/// How far the box reaches past the region on each side, as a share of the region's larger
/// side. The later shares are tried when a point of the outline sits too close to a side.
const MARGINS: [f64; 3] = [0.1, 0.137, 0.173];

/// The least margin for the first share, in Canvas units; the later ones scale with it.
const MIN_MARGIN: f64 = 1.0;

/// How close to a side a point of the boolean's result must be to count as on it, as a share
/// of the box's larger side. The boolean rounds to a grid about a hundred times finer.
const ON_SIDE: f64 = 1e-7;

/// How far crossings must stay from each other and from the corners, and the outline's points
/// inside the box from the sides, in multiples of the on-side distance. It keeps every match
/// of a point of the result to a crossing or a corner beyond doubt.
const CLEARANCE: f64 = 100.0;

/// Whether cutting near the region is worth trying: the outline is large and the region's box
/// covers only a small part of the outline's.
pub(super) fn worth_it(outline: &MultiPolygon, region: &MultiPolygon) -> bool {
    let points: usize = outline
        .0
        .iter()
        .flat_map(Polygon::rings)
        .map(<[Point]>::len)
        .sum();
    let (Some(outline_box), Some(region_box)) = (outline.bounds(), region.bounds()) else {
        return false;
    };
    let area = |r: Rect| r.width() * r.height();
    points >= MIN_POINTS && area(region_box) * 4.0 < area(outline_box)
}

/// `outline` with `region` cut out, cutting only near the region, or `None` when that can't be
/// done safely. Both must be valid stored outlines.
pub(super) fn difference(outline: &MultiPolygon, region: &MultiPolygon) -> Option<MultiPolygon> {
    let bounds = region.bounds()?;
    let size = bounds.width().max(bounds.height());
    if !size.is_finite() {
        return None;
    }
    MARGINS.iter().find_map(|&share| {
        let margin = (size * share).max(MIN_MARGIN * share / MARGINS[0]);
        Split::of(outline, Window::around(bounds, margin))?.cut(outline, region)
    })
}

/// The box the boolean runs in. A point is inside only strictly within its sides.
#[derive(Clone, Copy, Debug)]
struct Window {
    min: Point,
    max: Point,
    /// Within this distance of a side, a point of the boolean's result is on it.
    on_side: f64,
}

impl Window {
    fn around(bounds: Rect, margin: f64) -> Window {
        let min = [bounds.min[0] - margin, bounds.min[1] - margin];
        let max = [bounds.max[0] + margin, bounds.max[1] + margin];
        let size = (max[0] - min[0]).max(max[1] - min[1]);
        Window {
            min,
            max,
            on_side: size * ON_SIDE,
        }
    }

    fn clearance(&self) -> f64 {
        self.on_side * CLEARANCE
    }

    fn inside(&self, [x, y]: Point) -> bool {
        x > self.min[0] && x < self.max[0] && y > self.min[1] && y < self.max[1]
    }

    /// The distance from `point` to the nearest side's line.
    fn side_distance(&self, [x, y]: Point) -> f64 {
        (x - self.min[0])
            .abs()
            .min((x - self.max[0]).abs())
            .min((y - self.min[1]).abs())
            .min((y - self.max[1]).abs())
    }

    fn width(&self) -> f64 {
        self.max[0] - self.min[0]
    }

    fn height(&self) -> f64 {
        self.max[1] - self.min[1]
    }

    /// The box as a stored exterior.
    fn ring(&self) -> Vec<Point> {
        self.corners().into_iter().map(|c| c.1).collect()
    }

    /// How far along the sides `point` (on a side) lies, counter-clockwise from `min`: the way a
    /// stored exterior runs, with the inside of the box on its left.
    fn along(&self, [x, y]: Point) -> f64 {
        let (w, h) = (self.width(), self.height());
        let sides = [
            ((y - self.min[1]).abs(), x - self.min[0]),
            ((x - self.max[0]).abs(), w + (y - self.min[1])),
            ((y - self.max[1]).abs(), w + h + (self.max[0] - x)),
            ((x - self.min[0]).abs(), 2.0 * w + h + (self.max[1] - y)),
        ];
        sides
            .into_iter()
            .fold((f64::INFINITY, 0.0), |best, side| {
                if side.0 < best.0 { side } else { best }
            })
            .1
    }

    /// The corners, each with how far along the sides it lies.
    fn corners(&self) -> [(f64, Point); 4] {
        let (w, h) = (self.width(), self.height());
        [
            (0.0, self.min),
            (w, [self.max[0], self.min[1]]),
            (w + h, self.max),
            (2.0 * w + h, [self.min[0], self.max[1]]),
        ]
    }

    /// The corners strictly between `from` and `to`, going counter-clockwise.
    fn corners_between(&self, from: f64, to: f64) -> Vec<Point> {
        let corners = self.corners();
        let ahead = corners
            .iter()
            .filter(|c| c.0 > from && (to <= from || c.0 < to));
        let wrapped = corners.iter().filter(|c| to <= from && c.0 < to);
        ahead.chain(wrapped).map(|c| c.1).collect()
    }

    /// Where the edge `a`→`b` crosses the sides, in order from `a`, into `out`. `None` when an
    /// end lies on a side's line, or the edge passes through a corner.
    fn crossings(&self, a: Point, b: Point, out: &mut Vec<(f64, Point)>) -> Option<()> {
        out.clear();
        for axis in 0..2 {
            let other = 1 - axis;
            for side in [self.min[axis], self.max[axis]] {
                let (da, db) = (a[axis] - side, b[axis] - side);
                if da == 0.0 || db == 0.0 {
                    return None;
                }
                if (da < 0.0) == (db < 0.0) {
                    continue;
                }
                let t = da / (da - db);
                let at = a[other] + t * (b[other] - a[other]);
                if at == self.min[other] || at == self.max[other] {
                    return None;
                }
                if at < self.min[other] || at > self.max[other] {
                    continue;
                }
                let mut point = [0.0; 2];
                point[axis] = side;
                point[other] = at;
                out.push((t, point));
            }
        }
        out.sort_by(|p, q| p.0.total_cmp(&q.0));
        Some(())
    }
}

/// Where a ring crosses a side of the box.
#[derive(Clone, Copy, Debug)]
struct Crossing {
    point: Point,
    along: f64,
    /// The ring enters the box here (else it leaves).
    entry: bool,
}

/// A run of a ring inside the box, from an entry to an exit, by crossing index.
#[derive(Debug)]
struct Chain {
    entry: usize,
    points: Vec<Point>,
    exit: usize,
}

/// A run of a ring outside the box, from an exit to `entry`: it is kept as it is.
#[derive(Debug)]
struct Outside {
    points: Vec<Point>,
    entry: usize,
}

/// Where a ring of the outline lies: all outside the box, all inside it, or across a side.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Outside,
    Inside,
    Across,
}

/// What a ring of the boolean's result is, read against the sides.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Read {
    /// It never meets a side: it's new, or a ring that lay all inside the box.
    Inner,
    /// The box itself, there because the box lies in land with no ring crossing its sides.
    Window,
    /// It runs through crossings; its stretches are recorded for splicing.
    Across,
}

/// The outline split at the sides of the box.
#[derive(Debug)]
struct Split {
    window: Window,
    crossings: Vec<Crossing>,
    chains: Vec<Chain>,
    /// Indexed by crossing; set for exits.
    outside: Vec<Option<Outside>>,
    /// The place of each ring, by polygon, exterior first.
    places: Vec<Vec<Place>>,
    /// Crossing indices sorted by how far along the sides they lie.
    order: Vec<usize>,
    /// Each crossing's position in `order`.
    rank: Vec<usize>,
}

impl Split {
    fn of(outline: &MultiPolygon, window: Window) -> Option<Split> {
        let mut split = Split {
            window,
            crossings: Vec::new(),
            chains: Vec::new(),
            outside: Vec::new(),
            places: Vec::new(),
            order: Vec::new(),
            rank: Vec::new(),
        };
        let mut found = Vec::new();
        for polygon in &outline.0 {
            let places = polygon
                .rings()
                .map(|ring| split.add_ring(ring, &mut found))
                .collect::<Option<Vec<_>>>()?;
            split.places.push(places);
        }
        split.order = (0..split.crossings.len()).collect();
        split.order.sort_by(|&a, &b| {
            split.crossings[a]
                .along
                .total_cmp(&split.crossings[b].along)
        });
        split.rank = vec![0; split.crossings.len()];
        for (rank, &c) in split.order.iter().enumerate() {
            split.rank[c] = rank;
        }
        split.clear_of_each_other().then_some(split)
    }

    /// Splits `ring` at the sides, adding its crossings, chains and outside paths.
    fn add_ring(&mut self, ring: &[Point], found: &mut Vec<(f64, Point)>) -> Option<Place> {
        let window = self.window;
        let mut inside = window.inside(*ring.first()?);
        // The ring as points and crossings in order: `Err` holds a crossing's index.
        let mut steps: Vec<Result<Point, usize>> = Vec::with_capacity(ring.len());
        let mut crossed = false;
        for (i, &a) in ring.iter().enumerate() {
            let b = ring[(i + 1) % ring.len()];
            if window.inside(a) && window.side_distance(a) < window.clearance() {
                return None;
            }
            steps.push(Ok(a));
            window.crossings(a, b, found)?;
            for &(_, point) in found.iter() {
                inside = !inside;
                crossed = true;
                steps.push(Err(self.crossings.len()));
                self.crossings.push(Crossing {
                    point,
                    along: window.along(point),
                    entry: inside,
                });
                self.outside.push(None);
            }
            if inside != window.inside(b) {
                return None;
            }
        }
        if !crossed {
            return Some(if inside {
                Place::Inside
            } else {
                Place::Outside
            });
        }
        let start = steps
            .iter()
            .position(|step| matches!(*step, Err(c) if self.crossings[c].entry))?;
        steps.rotate_left(start);
        let Some(&Err(first)) = steps.first() else {
            return None;
        };
        // Run from crossing to crossing; the last run, outside, leads back to the first entry.
        let mut points = Vec::new();
        let mut from = first;
        for step in steps.into_iter().skip(1).chain(std::iter::once(Err(first))) {
            match step {
                Ok(point) => points.push(point),
                Err(to) => {
                    let points = std::mem::take(&mut points);
                    if self.crossings[from].entry {
                        self.chains.push(Chain {
                            entry: from,
                            points,
                            exit: to,
                        });
                    } else {
                        self.outside[from] = Some(Outside { points, entry: to });
                    }
                    from = to;
                }
            }
        }
        Some(Place::Across)
    }

    /// Whether the crossings keep their distance from each other and from the corners.
    fn clear_of_each_other(&self) -> bool {
        let clearance = self.window.clearance();
        let perimeter = 2.0 * (self.window.width() + self.window.height());
        let mut marks: Vec<f64> = self
            .order
            .iter()
            .map(|&c| self.crossings[c].along)
            .collect();
        marks.extend(self.window.corners().map(|c| c.0));
        marks.sort_by(f64::total_cmp);
        let wrap = marks
            .first()
            .zip(marks.last())
            .is_none_or(|(first, last)| first + perimeter - last >= clearance);
        wrap && marks.windows(2).all(|pair| pair[1] - pair[0] >= clearance)
    }

    /// The crossing after `crossing`, going counter-clockwise along the sides.
    fn next_along(&self, crossing: usize) -> usize {
        self.order[(self.rank[crossing] + 1) % self.order.len()]
    }

    /// The outline's piece inside the box, as rings for an even-odd fill. `None` when the
    /// crossings don't pair up as a valid outline's do.
    fn piece(&self, outline: &MultiPolygon) -> Option<Vec<Vec<Point>>> {
        let mut rings: Vec<Vec<Point>> = outline
            .0
            .iter()
            .zip(&self.places)
            .flat_map(|(polygon, places)| polygon.rings().zip(places))
            .filter(|(_, place)| **place == Place::Inside)
            .map(|(ring, _)| ring.to_vec())
            .collect();
        if self.crossings.is_empty() {
            if outline.contains(self.window.min) {
                rings.push(self.window.ring());
            }
            return Some(rings);
        }
        let mut chain_at = vec![None; self.crossings.len()];
        for (i, chain) in self.chains.iter().enumerate() {
            chain_at[chain.entry] = Some(i);
        }
        let mut used = vec![false; self.chains.len()];
        for start in 0..self.chains.len() {
            if used[start] {
                continue;
            }
            let mut ring = Vec::new();
            let mut at = start;
            loop {
                used[at] = true;
                let chain = &self.chains[at];
                ring.push(self.crossings[chain.entry].point);
                ring.extend_from_slice(&chain.points);
                let exit = self.crossings[chain.exit];
                ring.push(exit.point);
                let next = self.next_along(chain.exit);
                if !self.crossings[next].entry {
                    return None;
                }
                let next_along = self.crossings[next].along;
                ring.extend(self.window.corners_between(exit.along, next_along));
                at = chain_at[next]?;
                if at == start {
                    break;
                }
                if used[at] {
                    return None;
                }
            }
            rings.push(ring);
        }
        Some(rings)
    }

    /// The outline with the region cut out, or `None` if the boolean's result doesn't meet the
    /// sides as the piece does.
    fn cut(&self, outline: &MultiPolygon, region: &MultiPolygon) -> Option<MultiPolygon> {
        let piece = self.piece(outline)?;
        if piece.is_empty() {
            return Some(outline.clone());
        }
        let piece = MultiPolygon(
            piece
                .into_iter()
                .map(|exterior| Polygon {
                    exterior,
                    holes: Vec::new(),
                })
                .collect(),
        );
        let result = whole_difference(&piece, region);

        // From each entry, the result's run inside the box and the exit it reaches.
        let mut runs: Vec<Option<(Vec<Point>, usize)>> = vec![None; self.crossings.len()];
        let mut reads = Vec::with_capacity(result.0.len());
        for polygon in &result.0 {
            let read = polygon
                .rings()
                .map(|ring| self.read(ring, &mut runs))
                .collect::<Option<Vec<_>>>()?;
            reads.push(read);
        }

        let mut polygons = Vec::new();
        let mut loose = Vec::new();
        for (polygon, places) in outline.0.iter().zip(&self.places) {
            let holes = polygon.holes.iter().zip(&places[1..]);
            let holes = holes.filter(|(_, place)| **place == Place::Outside);
            let holes = holes.map(|(hole, _)| hole.clone());
            if places[0] == Place::Outside {
                polygons.push(Polygon {
                    exterior: polygon.exterior.clone(),
                    holes: holes.collect(),
                });
            } else {
                loose.extend(holes);
            }
        }
        for ring in self.splice(&runs)? {
            let area = signed_area(&ring);
            if ring.len() < 3 || area == 0.0 {
                return None;
            }
            if area > 0.0 {
                polygons.push(Polygon {
                    exterior: ring,
                    holes: Vec::new(),
                });
            } else {
                loose.push(ring);
            }
        }
        for (polygon, read) in result.0.into_iter().zip(reads) {
            let mut rings = std::iter::once(polygon.exterior).chain(polygon.holes);
            let mut read = read.into_iter();
            match (rings.next(), read.next()) {
                (Some(exterior), Some(Read::Inner)) => polygons.push(Polygon {
                    exterior,
                    holes: rings.collect(),
                }),
                _ => loose.extend(
                    rings
                        .zip(read)
                        .filter(|(_, read)| *read == Read::Inner)
                        .map(|(ring, _)| ring),
                ),
            }
        }
        place_holes(&mut polygons, loose)?;
        Some(MultiPolygon(polygons))
    }

    /// Reads a ring of the boolean's result against the sides. For a ring through crossings,
    /// records the run from each entry to its exit in `runs`, and checks that each stretch
    /// between an exit and the next entry follows the sides, as the piece's does.
    fn read(&self, ring: &[Point], runs: &mut [Option<(Vec<Point>, usize)>]) -> Option<Read> {
        // For each point on a side: its index, and the crossing it is, or `None` for a corner.
        let mut marks: Vec<(usize, Option<usize>)> = Vec::new();
        for (i, &point) in ring.iter().enumerate() {
            if !on_side_point(self.window, point) {
                continue;
            }
            let mark = self.mark(point)?;
            marks.push((i, (mark != usize::MAX).then_some(mark)));
        }
        let crossings: Vec<(usize, usize)> = marks
            .iter()
            .filter_map(|&(i, crossing)| crossing.map(|c| (i, c)))
            .collect();
        if crossings.is_empty() {
            return match (marks.is_empty(), self.crossings.is_empty()) {
                (true, _) => Some(Read::Inner),
                (false, true) => Some(Read::Window),
                (false, false) => None,
            };
        }
        let on_side = |i: usize| marks.binary_search_by_key(&i, |m| m.0).is_ok();
        for (k, &(i, from)) in crossings.iter().enumerate() {
            let (j, to) = crossings[(k + 1) % crossings.len()];
            let between = (1..)
                .map(|step| (i + step) % ring.len())
                .take_while(|&index| index != j);
            if self.crossings[from].entry {
                let points: Vec<Point> = between.map(|index| ring[index]).collect();
                let stays_inside = points.iter().all(|&p| !on_side_point(self.window, p));
                if self.crossings[to].entry || !stays_inside || runs[from].is_some() {
                    return None;
                }
                runs[from] = Some((points, to));
            } else {
                let mut between = between;
                if to != self.next_along(from) || !between.all(&on_side) {
                    return None;
                }
            }
        }
        Some(Read::Across)
    }

    /// The crossing a point of the result on a side is, or `usize::MAX` for a corner; `None`
    /// when it is neither.
    fn mark(&self, point: Point) -> Option<usize> {
        let along = self.window.along(point);
        let near = |at: f64| (at - along).abs() <= self.window.on_side * 2.0;
        let at = self
            .order
            .partition_point(|&c| self.crossings[c].along < along);
        let crossing = [at.wrapping_sub(1), at]
            .into_iter()
            .filter_map(|rank| self.order.get(rank).copied())
            .find(|&c| near(self.crossings[c].along));
        let corner = self.window.corners().into_iter().any(|c| {
            (c.1[0] - point[0]).abs() <= self.window.on_side
                && (c.1[1] - point[1]).abs() <= self.window.on_side
        });
        crossing.or(corner.then_some(usize::MAX))
    }

    /// The result's rings through crossings, each run inside the box followed by the outline's
    /// own path outside it. The crossings are left out: they lie on the outline's edges.
    fn splice(&self, runs: &[Option<(Vec<Point>, usize)>]) -> Option<Vec<Vec<Point>>> {
        let mut done = vec![false; self.crossings.len()];
        let mut rings = Vec::new();
        for start in self.chains.iter().map(|chain| chain.entry) {
            if done[start] {
                continue;
            }
            let mut ring = Vec::new();
            let mut at = start;
            loop {
                done[at] = true;
                let (points, exit) = runs[at].as_ref()?;
                ring.extend_from_slice(points);
                let outside = self.outside[*exit].as_ref()?;
                ring.extend_from_slice(&outside.points);
                at = outside.entry;
                if at == start {
                    break;
                }
                if done[at] {
                    return None;
                }
            }
            rings.push(ring);
        }
        Some(rings)
    }
}

fn on_side_point(window: Window, point: Point) -> bool {
    !window.inside(point) || window.side_distance(point) <= window.on_side
}

/// Gives each of the `loose` holes to the innermost exterior around it. `None` if one lies in
/// none.
fn place_holes(polygons: &mut [Polygon], loose: Vec<Vec<Point>>) -> Option<()> {
    let boxes: Vec<Rect> = polygons
        .iter()
        .map(Polygon::bounds)
        .collect::<Option<_>>()?;
    let mut areas: Vec<Option<f64>> = vec![None; polygons.len()];
    let mut parents = Vec::with_capacity(loose.len());
    for hole in &loose {
        let point = *hole.first()?;
        let around: Vec<usize> = (0..polygons.len())
            .filter(|&i| boxes[i].contains(point))
            .collect();
        let parent = match around[..] {
            [only] => only,
            _ => {
                let mut best: Option<(usize, f64)> = None;
                for i in around {
                    if !ring_contains(&polygons[i].exterior, point) {
                        continue;
                    }
                    let area = *areas[i].get_or_insert_with(|| signed_area(&polygons[i].exterior));
                    if best.is_none_or(|(_, smallest)| area < smallest) {
                        best = Some((i, area));
                    }
                }
                best?.0
            }
        };
        parents.push(parent);
    }
    for (hole, parent) in loose.into_iter().zip(parents) {
        polygons[parent].holes.push(hole);
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use geo::Validation;
    use proptest::prelude::*;

    use super::super::{brush_region, stroke_region, to_geo};
    use super::*;

    /// A wavy ring of `n` points around `centre`, counter-clockwise, or clockwise for a hole.
    fn wavy(centre: Point, radius: f64, n: usize, clockwise: bool) -> Vec<Point> {
        let mut ring: Vec<Point> = (0..n)
            .map(|i| {
                let t = i as f64 / n as f64 * TAU;
                let r = radius * (1.0 + 0.04 * (t * 37.0).sin());
                [centre[0] + r * t.cos(), centre[1] + r * t.sin()]
            })
            .collect();
        if clockwise {
            ring.reverse();
        }
        ring
    }

    fn coast(n: usize) -> MultiPolygon {
        MultiPolygon(vec![Polygon {
            exterior: wavy([0.0, 0.0], 1_000.0, n, false),
            holes: Vec::new(),
        }])
    }

    fn area(region: &MultiPolygon) -> f64 {
        region
            .0
            .iter()
            .flat_map(Polygon::rings)
            .map(signed_area)
            .sum()
    }

    fn points(region: &MultiPolygon) -> Vec<Point> {
        region
            .0
            .iter()
            .flat_map(Polygon::rings)
            .flatten()
            .copied()
            .collect()
    }

    /// Cuts near the region, and checks the result is valid and covers what the whole cut does.
    fn near_matches_whole(outline: &MultiPolygon, region: &MultiPolygon) -> MultiPolygon {
        let near = difference(outline, region).expect("the near cut applies");
        let whole = whole_difference(outline, region);
        assert!(to_geo(&near).is_valid(), "the near cut is a valid outline");
        for polygon in &near.0 {
            assert!(
                signed_area(&polygon.exterior) > 0.0,
                "exteriors run counter-clockwise"
            );
            assert!(
                polygon.holes.iter().all(|h| signed_area(h) < 0.0),
                "holes clockwise"
            );
        }
        let apart = area(&whole_difference(&near, &whole)) + area(&whole_difference(&whole, &near));
        // The whole cut rounds every point of the outline to the boolean's grid, which moves
        // its area by about a billionth; a piece cut wrongly is far bigger than this allows.
        assert!(
            apart <= area(&whole).abs() * 1e-7,
            "near and whole cuts differ by {apart}"
        );
        assert_eq!(near.0.len(), whole.0.len(), "the same number of parts");
        let holes = |r: &MultiPolygon| r.0.iter().map(|p| p.holes.len()).sum::<usize>();
        assert_eq!(holes(&near), holes(&whole), "the same number of holes");
        near
    }

    #[test]
    fn a_bite_out_of_the_coast_keeps_the_far_coast_exactly() {
        let outline = coast(4_000);
        let cut = near_matches_whole(&outline, &stroke_region(&[[1_000.0, 0.0]], 60.0));
        let far = outline.0[0].exterior[2_000];
        assert!(
            points(&cut).contains(&far),
            "a point far from the cut is kept bit for bit"
        );
        assert!(signed_area(&cut.0[0].exterior) < signed_area(&outline.0[0].exterior));
    }

    #[test]
    fn a_cut_inside_the_land_makes_a_hole() {
        let cut = near_matches_whole(&coast(4_000), &stroke_region(&[[100.0, 50.0]], 60.0));
        assert_eq!(cut.0.len(), 1);
        assert_eq!(cut.0[0].holes.len(), 1);
        assert_eq!(cut.0[0].exterior, coast(4_000).0[0].exterior);
    }

    #[test]
    fn a_region_off_the_coast_changes_nothing() {
        let outline = coast(4_000);
        let cut = near_matches_whole(&outline, &stroke_region(&[[2_000.0, 0.0]], 60.0));
        assert_eq!(cut, outline);
    }

    #[test]
    fn strokes_along_a_circle_cut_a_growing_channel() {
        // As the frame-time erase script does: a ring of short strokes inside the land, so the
        // hole they cut crosses the box of every later stroke.
        let mut outline = coast(2_000);
        let at = |t: f64| [600.0 * (t * TAU * 0.5).cos(), 600.0 * (t * TAU * 0.5).sin()];
        for step in 0..24 {
            let t = f64::from(step) / 24.0;
            let region = brush_region(&[at(t), at(t + 1.0 / 24.0)], 120.0, 4.8);
            outline = near_matches_whole(&outline, &region);
        }
        assert_eq!(outline.0[0].holes.len(), 1, "one long channel");
    }

    #[test]
    fn cutting_an_island_in_two_shares_out_its_lakes() {
        // A long strip with a lake at each end, cut across the middle.
        let n = 1_000;
        let mut exterior: Vec<Point> = (0..n).map(|i| [i as f64 * 4.0, 0.0]).collect();
        exterior.extend((0..n).map(|i| [(n - i) as f64 * 4.0, 300.0]));
        let lake = |x: f64| wavy([x, 150.0], 60.0, 200, true);
        let outline = MultiPolygon(vec![Polygon {
            exterior,
            holes: vec![lake(400.0), lake(3_600.0)],
        }]);
        let region = brush_region(&[[2_001.0, -100.0], [2_001.0, 400.0]], 50.0, 2.0);
        let cut = near_matches_whole(&outline, &region);
        assert_eq!(cut.0.len(), 2);
        assert!(cut.0.iter().all(|polygon| polygon.holes.len() == 1));
    }

    #[test]
    fn cutting_from_a_lake_to_the_sea_opens_the_lake() {
        let outline = MultiPolygon(vec![Polygon {
            exterior: wavy([0.0, 0.0], 1_000.0, 4_000, false),
            holes: vec![wavy([800.0, 0.0], 80.0, 300, true)],
        }]);
        let region = brush_region(&[[850.0, 0.0], [1_100.0, 0.0]], 30.0, 1.2);
        let cut = near_matches_whole(&outline, &region);
        assert!(cut.0[0].holes.is_empty(), "the lake now opens onto the sea");
    }

    #[test]
    fn an_island_in_a_lake_is_cut_on_its_own() {
        let outline = MultiPolygon(vec![
            Polygon {
                exterior: wavy([0.0, 0.0], 1_000.0, 4_000, false),
                holes: vec![wavy([0.0, 0.0], 400.0, 1_000, true)],
            },
            Polygon {
                exterior: wavy([0.0, 0.0], 150.0, 500, false),
                holes: Vec::new(),
            },
        ]);
        near_matches_whole(&outline, &stroke_region(&[[150.0, 0.0]], 40.0));
        near_matches_whole(&outline, &stroke_region(&[[0.0, 0.0]], 40.0));
        let gone = near_matches_whole(&outline, &stroke_region(&[[0.0, 0.0]], 250.0));
        assert_eq!(gone.0.len(), 1, "the whole island is cut away");
    }

    #[test]
    fn the_public_difference_cuts_near_on_a_large_outline() {
        let outline = coast(4_000);
        let region = stroke_region(&[[1_000.0, 0.0]], 60.0);
        assert!(worth_it(&outline, &region));
        assert!(
            !worth_it(&coast(400), &region),
            "a small outline is cut whole"
        );
        let far = outline.0[0].exterior[2_000];
        assert!(points(&super::super::difference(&outline, &region)).contains(&far));
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(32))]

        #[test]
        fn random_strokes_cut_as_the_whole_boolean_does(
            angle in 0.0..TAU,
            reach in 0.8..1.1f64,
            heading in 0.0..TAU,
            length in 0.0..300.0f64,
            radius in 5.0..150.0f64,
        ) {
            let outline = MultiPolygon(vec![Polygon {
                exterior: wavy([0.0, 0.0], 1_000.0, 2_000, false),
                holes: vec![wavy([700.0, 300.0], 90.0, 400, true)],
            }]);
            let from = [1_000.0 * reach * angle.cos(), 1_000.0 * reach * angle.sin()];
            let to = [from[0] + length * heading.cos(), from[1] + length * heading.sin()];
            near_matches_whole(&outline, &brush_region(&[from, to], radius, radius * 0.04));
        }
    }
}
