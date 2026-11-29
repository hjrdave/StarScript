//! Cutting a small region out of a large outline without running the boolean over all of it
//! (#696). Only the coast near the region can change, so [`difference`] clips the outline to a
//! box around the region, cuts the region out of that piece with geo, and splices the result
//! back into the stretches of coast outside the box, which are copied as they are.
//!
//! It returns `None` when the shortcut would not pay, or when one of its checks fails, and the
//! caller then runs the full boolean.

use geo::BooleanOps;

use crate::geometry::{MultiPolygon, Point, Polygon, Rect, ring_contains};

use super::{normalised, signed_area, to_geo};

/// How far the box reaches past the region, as a share of the region's larger side.
const MARGIN_SHARE: f64 = 0.25;

/// The least margin, in Canvas units.
const MIN_MARGIN: f64 = 1.0;

/// How close to the box's edge a point counts as on it, as a share of the box's larger side.
/// geo's boolean rounds to about a billionth of its input's size, well inside this.
const EDGE_SHARE: f64 = 1e-7;

/// `outline` with `region` cut out, as [`super::difference`] gives it, or `None` to run the full
/// boolean instead: when more than `max_near_share` of the outline's points lie in the box, or
/// when the outline meets the box's edge in a way the splice cannot follow.
pub(super) fn difference(
    outline: &MultiPolygon,
    region: &MultiPolygon,
    max_near_share: f64,
) -> Option<MultiPolygon> {
    let window = Window::around(region)?;
    let mut split = Split::default();
    let mut total = 0;
    for polygon in &outline.0 {
        // The splice tells exteriors from holes by which way they turn.
        if signed_area(&polygon.exterior) <= 0.0
            || polygon.holes.iter().any(|hole| signed_area(hole) >= 0.0)
        {
            return None;
        }
        for ring in polygon.rings() {
            total += ring.len();
            split.add_ring(ring, &window);
        }
    }
    if !split.ok || split.near_points as f64 > max_near_share * total as f64 {
        return None;
    }
    if !split.crossings_apart(&window) {
        return None;
    }

    let mut proxy: Vec<Vec<Point>> = split
        .inside
        .iter()
        .map(|path| {
            let mut ring = path.points.clone();
            let (exit, entry) = (&split.exits[path.to], &split.entries[path.from]);
            ring.extend(window.corners(exit.at, entry.at));
            ring
        })
        .chain(split.inner.iter().cloned())
        .collect();
    // Closing each piece along the box's edge may have flipped the whole box inside out, the
    // same for every point in it. Compare one point with the outline and flip it back.
    let probe = window.probe();
    let in_proxy = proxy
        .iter()
        .filter(|ring| ring_contains(ring, probe))
        .count()
        % 2
        == 1;
    if in_proxy != outline.contains(probe) {
        proxy.push(window.corners(0.0, window.perimeter()));
    }
    let proxy = MultiPolygon(
        proxy
            .into_iter()
            .map(|exterior| Polygon {
                exterior,
                holes: Vec::new(),
            })
            .collect(),
    );
    let cut = if proxy.is_empty() {
        MultiPolygon::default()
    } else {
        normalised(to_geo(&proxy).difference(&to_geo(region)))
    };
    splice(&split, &window, &cut)
}

/// The box the boolean runs in: the region's bounds and a margin, so the region never reaches
/// the box's edge.
#[derive(Clone, Copy)]
struct Window {
    min: Point,
    max: Point,
    margin: f64,
    /// How close to the edge a point counts as on it.
    eps: f64,
}

const BOTTOM: u8 = 1;
const RIGHT: u8 = 2;
const TOP: u8 = 4;
const LEFT: u8 = 8;

impl Window {
    fn around(region: &MultiPolygon) -> Option<Window> {
        let Rect { min, max } = region.bounds()?;
        let margin = ((max[0] - min[0]).max(max[1] - min[1]) * MARGIN_SHARE).max(MIN_MARGIN);
        let min = [min[0] - margin, min[1] - margin];
        let max = [max[0] + margin, max[1] + margin];
        let scale = (max[0] - min[0])
            .max(max[1] - min[1])
            .max(min[0].abs().max(min[1].abs()))
            .max(max[0].abs().max(max[1].abs()));
        let window = Window {
            min,
            max,
            margin,
            eps: scale * EDGE_SHARE,
        };
        window.perimeter().is_finite().then_some(window)
    }

    fn width(&self) -> f64 {
        self.max[0] - self.min[0]
    }

    fn height(&self) -> f64 {
        self.max[1] - self.min[1]
    }

    fn perimeter(&self) -> f64 {
        2.0 * (self.width() + self.height())
    }

    /// Strictly inside the box.
    fn inside(&self, [x, y]: Point) -> bool {
        self.min[0] < x && x < self.max[0] && self.min[1] < y && y < self.max[1]
    }

    /// Inside the box and within `distance` of its edge.
    fn near_edge(&self, [x, y]: Point, distance: f64) -> bool {
        x - self.min[0] <= distance
            || self.max[0] - x <= distance
            || y - self.min[1] <= distance
            || self.max[1] - y <= distance
    }

    /// The sides `point` lies on, as bits; 0 when it is on none.
    fn sides(&self, [x, y]: Point) -> u8 {
        let e = self.eps;
        let along_x = self.min[0] - e <= x && x <= self.max[0] + e;
        let along_y = self.min[1] - e <= y && y <= self.max[1] + e;
        let mut sides = 0;
        if along_x && (y - self.min[1]).abs() <= e {
            sides |= BOTTOM;
        }
        if along_y && (x - self.max[0]).abs() <= e {
            sides |= RIGHT;
        }
        if along_x && (y - self.max[1]).abs() <= e {
            sides |= TOP;
        }
        if along_y && (x - self.min[0]).abs() <= e {
            sides |= LEFT;
        }
        sides
    }

    /// How far along the edge `point` (on it) lies, counter-clockwise from the `min` corner.
    fn position(&self, point: Point) -> f64 {
        let [x, y] = point;
        let (w, h) = (self.width(), self.height());
        let sides = self.sides(point);
        if sides & BOTTOM != 0 {
            x - self.min[0]
        } else if sides & RIGHT != 0 {
            w + y - self.min[1]
        } else if sides & TOP != 0 {
            w + h + self.max[0] - x
        } else {
            2.0 * w + h + self.max[1] - y
        }
    }

    /// `point`, near the edge, moved onto the nearest side.
    fn snap(&self, [x, y]: Point) -> Point {
        let x = x.clamp(self.min[0], self.max[0]);
        let y = y.clamp(self.min[1], self.max[1]);
        let gaps = [
            (y - self.min[1], [x, self.min[1]]),
            (self.max[0] - x, [self.max[0], y]),
            (self.max[1] - y, [x, self.max[1]]),
            (x - self.min[0], [self.min[0], y]),
        ];
        gaps.into_iter()
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map_or([x, y], |(_, point)| point)
    }

    /// The part of segment `a`–`b` strictly inside the box, as the open range of `t` in
    /// `a + t (b - a)`, or `None` if it has none (Liang–Barsky).
    fn clip(&self, a: Point, b: Point) -> Option<(f64, f64)> {
        let d = [b[0] - a[0], b[1] - a[1]];
        let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
        for axis in 0..2 {
            for (p, q) in [
                (-d[axis], a[axis] - self.min[axis]),
                (d[axis], self.max[axis] - a[axis]),
            ] {
                if p == 0.0 {
                    if q <= 0.0 {
                        return None;
                    }
                } else if p < 0.0 {
                    t0 = t0.max(q / p);
                } else {
                    t1 = t1.min(q / p);
                }
            }
        }
        (t0 < t1).then_some((t0, t1))
    }

    /// The box's corners met going counter-clockwise along its edge from position `from` to
    /// `to`, in order. A full turn when `to - from` is the perimeter.
    fn corners(&self, from: f64, to: f64) -> Vec<Point> {
        let length = self.perimeter();
        let span = if to - from >= length {
            length
        } else {
            (to - from).rem_euclid(length)
        };
        let (w, h) = (self.width(), self.height());
        let corners = [
            (0.0, self.min),
            (w, [self.max[0], self.min[1]]),
            (w + h, self.max),
            (2.0 * w + h, [self.min[0], self.max[1]]),
        ];
        let mut met: Vec<(f64, Point)> = corners
            .into_iter()
            .map(|(at, corner)| ((at - from).rem_euclid(length), corner))
            .filter(|&(offset, _)| span >= length || (0.0 < offset && offset < span))
            .collect();
        met.sort_by(|a, b| a.0.total_cmp(&b.0));
        met.into_iter().map(|(_, corner)| corner).collect()
    }

    /// A point in the box but outside the region's bounds.
    fn probe(&self) -> Point {
        [
            self.min[0] + self.margin * 0.5,
            self.min[1] + self.margin * 0.381_966,
        ]
    }
}

/// Where the outline crosses the box's edge.
struct Crossing {
    point: Point,
    /// Its [`Window::position`].
    at: f64,
}

/// A stretch of one ring from one crossing to the next, both included. Inside the box it runs
/// from an entry (`from`) to an exit (`to`); outside, from an exit to an entry.
struct Path {
    from: usize,
    to: usize,
    points: Vec<Point>,
}

/// The outline's rings, split at the box's edge.
struct Split {
    entries: Vec<Crossing>,
    exits: Vec<Crossing>,
    inside: Vec<Path>,
    outside: Vec<Path>,
    /// Rings wholly inside the box.
    inner: Vec<Vec<Point>>,
    /// Rings that never enter it.
    far: Vec<Vec<Point>>,
    /// How many points lie in the box.
    near_points: usize,
    /// False when a point inside lies so close to the edge that the splice could mistake it
    /// for a crossing.
    ok: bool,
}

impl Default for Split {
    fn default() -> Split {
        Split {
            entries: Vec::new(),
            exits: Vec::new(),
            inside: Vec::new(),
            outside: Vec::new(),
            inner: Vec::new(),
            far: Vec::new(),
            near_points: 0,
            ok: true,
        }
    }
}

impl Split {
    fn add_ring(&mut self, ring: &[Point], window: &Window) {
        let guard = 4.0 * window.eps;
        let Some(start) = ring.iter().position(|&p| !window.inside(p)) else {
            self.ok &= !ring.iter().any(|&p| window.near_edge(p, guard));
            self.near_points += ring.len();
            self.inner.push(ring.to_vec());
            return;
        };
        let n = ring.len();
        let mut path = vec![ring[start]];
        // The stretch from `start` to the first entry, joined at the end to the last stretch.
        let mut head: Option<(usize, Vec<Point>)> = None;
        let mut entry: Option<usize> = None;
        let mut last_exit: Option<usize> = None;
        for step in 0..n {
            let a = ring[(start + step) % n];
            let b = ring[(start + step + 1) % n];
            let Some((t0, t1)) = window.clip(a, b) else {
                push_new(&mut path, b);
                continue;
            };
            let from = match entry {
                Some(from) => from,
                None => {
                    let point = if t0 > 0.0 {
                        window.snap(lerp(a, b, t0))
                    } else {
                        a
                    };
                    push_new(&mut path, point);
                    let index = self.entries.len();
                    self.entries.push(Crossing {
                        point,
                        at: window.position(point),
                    });
                    let stretch = std::mem::replace(&mut path, vec![point]);
                    match last_exit {
                        Some(exit) => self.outside.push(Path {
                            from: exit,
                            to: index,
                            points: stretch,
                        }),
                        None => head = Some((index, stretch)),
                    }
                    entry = Some(index);
                    index
                }
            };
            if window.inside(b) {
                self.ok &= !window.near_edge(b, guard);
                path.push(b);
                continue;
            }
            let point = if t1 < 1.0 {
                window.snap(lerp(a, b, t1))
            } else {
                b
            };
            push_new(&mut path, point);
            let index = self.exits.len();
            self.exits.push(Crossing {
                point,
                at: window.position(point),
            });
            self.near_points += path.len();
            let stretch = std::mem::replace(&mut path, vec![point]);
            self.inside.push(Path {
                from,
                to: index,
                points: stretch,
            });
            push_new(&mut path, b);
            entry = None;
            last_exit = Some(index);
        }
        match (head, last_exit) {
            (Some((first_entry, head)), Some(exit)) => {
                path.extend(head.into_iter().skip(1));
                self.outside.push(Path {
                    from: exit,
                    to: first_entry,
                    points: path,
                });
            }
            _ => self.far.push(ring.to_vec()),
        }
    }

    /// Whether every two crossings lie clearly apart along the edge, so each point of the cut
    /// on the edge names one of them.
    fn crossings_apart(&self, window: &Window) -> bool {
        let mut at: Vec<f64> = self
            .entries
            .iter()
            .chain(&self.exits)
            .map(|c| c.at)
            .collect();
        at.sort_by(f64::total_cmp);
        let gap = 8.0 * window.eps;
        let apart = at.windows(2).all(|pair| pair[1] - pair[0] > gap);
        let wraps = match (at.first(), at.last()) {
            (Some(first), Some(last)) if at.len() > 1 => first + window.perimeter() - last > gap,
            _ => true,
        };
        apart && wraps
    }
}

/// A stretch of the cut inside the box, from an entry to an exit.
struct Run {
    entry: usize,
    exit: usize,
    points: Vec<Point>,
}

/// The cut's rings joined to the outline's stretches outside the box, and grouped into parts.
fn splice(split: &Split, window: &Window, cut: &MultiPolygon) -> Option<MultiPolygon> {
    let tolerance = 4.0 * window.eps;
    let find = |crossings: &[Crossing], point: Point| {
        crossings.iter().position(|c| {
            (c.point[0] - point[0]).abs() <= tolerance && (c.point[1] - point[1]).abs() <= tolerance
        })
    };
    let mut rings: Vec<Vec<Point>> = split.far.clone();
    let mut runs: Vec<Run> = Vec::new();
    for ring in cut.0.iter().flat_map(Polygon::rings) {
        let sides: Vec<u8> = ring.iter().map(|&p| window.sides(p)).collect();
        if sides.iter().all(|&s| s == 0) {
            rings.push(ring.to_vec());
            continue;
        }
        let n = ring.len();
        let along = |i: usize| sides[i] & sides[(i + 1) % n] != 0;
        if (0..n).all(along) {
            // The box's whole edge: the outline goes on past it unchanged.
            continue;
        }
        let mut found = false;
        for start in (0..n).filter(|&i| along((i + n - 1) % n) && !along(i)) {
            found = true;
            let mut points = vec![ring[start]];
            let mut i = start;
            while !along(i) {
                i = (i + 1) % n;
                points.push(ring[i]);
            }
            let middle = &points[1..points.len() - 1];
            if middle.iter().any(|&p| window.sides(p) != 0) {
                return None;
            }
            runs.push(Run {
                entry: find(&split.entries, ring[start])?,
                exit: find(&split.exits, ring[i])?,
                points,
            });
        }
        if !found {
            return None;
        }
    }

    let mut run_at_entry: Vec<Option<usize>> = vec![None; split.entries.len()];
    let mut exit_used = vec![false; split.exits.len()];
    for (index, run) in runs.iter().enumerate() {
        if run_at_entry[run.entry].replace(index).is_some()
            || std::mem::replace(&mut exit_used[run.exit], true)
        {
            return None;
        }
    }
    if run_at_entry.iter().any(Option::is_none) || exit_used.iter().any(|used| !used) {
        return None;
    }
    let mut outside_at_exit: Vec<Option<&Path>> = vec![None; split.exits.len()];
    for path in &split.outside {
        outside_at_exit[path.from] = Some(path);
    }

    let mut used = vec![false; runs.len()];
    for first in 0..runs.len() {
        if used[first] {
            continue;
        }
        let mut ring = Vec::new();
        let mut crossing = Vec::new();
        let mut index = first;
        loop {
            used[index] = true;
            let run = &runs[index];
            ring.push(split.entries[run.entry].point);
            crossing.push(true);
            ring.extend_from_slice(&run.points[1..run.points.len() - 1]);
            crossing.resize(ring.len(), false);
            ring.push(split.exits[run.exit].point);
            crossing.push(true);
            let stretch = outside_at_exit[run.exit]?;
            ring.extend_from_slice(&stretch.points[1..stretch.points.len() - 1]);
            crossing.resize(ring.len(), false);
            index = run_at_entry[stretch.to]?;
            if index == first {
                break;
            }
            if used[index] {
                return None;
            }
        }
        rings.push(without_crossings(&ring, &crossing, tolerance));
    }
    regroup(rings)
}

/// `ring` without the crossings that lie on the straight line between their neighbours: the
/// splice adds them where the box's edge cut a segment of the outline.
fn without_crossings(ring: &[Point], crossing: &[bool], tolerance: f64) -> Vec<Point> {
    let n = ring.len();
    (0..n)
        .filter(|&i| {
            if !crossing[i] {
                return true;
            }
            let (p, x, q) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
            let along = [q[0] - p[0], q[1] - p[1]];
            let length = along[0].hypot(along[1]);
            let off = (along[0] * (x[1] - p[1]) - along[1] * (x[0] - p[0])).abs();
            !(length > 0.0 && off <= tolerance * length)
        })
        .map(|i| ring[i])
        .collect()
}

/// Exteriors (counter-clockwise rings) as parts, each hole in the smallest exterior around it.
fn regroup(rings: Vec<Vec<Point>>) -> Option<MultiPolygon> {
    let mut parts: Vec<(Polygon, f64, Rect)> = Vec::new();
    let mut holes = Vec::new();
    for ring in rings {
        if ring.len() < 3 {
            continue;
        }
        let area = signed_area(&ring);
        if area > 0.0 {
            let bounds = Rect::around(ring.iter().copied())?;
            let polygon = Polygon {
                exterior: ring,
                holes: Vec::new(),
            };
            parts.push((polygon, area, bounds));
        } else if area < 0.0 {
            holes.push(ring);
        }
    }
    for hole in holes {
        let bounds = Rect::around(hole.iter().copied())?;
        let around: Vec<usize> = (0..parts.len())
            .filter(|&i| parts[i].2.contains(bounds.min) && parts[i].2.contains(bounds.max))
            .collect();
        let owner = match around[..] {
            [only] => only,
            _ => around
                .into_iter()
                .filter(|&i| ring_contains(&parts[i].0.exterior, hole[0]))
                .min_by(|&a, &b| parts[a].1.total_cmp(&parts[b].1))?,
        };
        parts[owner].0.holes.push(hole);
    }
    Some(MultiPolygon(
        parts.into_iter().map(|(polygon, ..)| polygon).collect(),
    ))
}

fn lerp(a: Point, b: Point, t: f64) -> Point {
    [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]
}

fn push_new(path: &mut Vec<Point>, point: Point) {
    if path.last() != Some(&point) {
        path.push(point);
    }
}

#[cfg(test)]
mod tests {
    use geo::{Area, Validation};

    use super::*;

    /// A rough round coast of `vertices` points, like the frame-time Map's.
    fn coast(centre: Point, radius: f64, vertices: usize) -> MultiPolygon {
        let ring = (0..vertices)
            .map(|i| {
                let t = i as f64 / vertices as f64 * std::f64::consts::TAU;
                let r = radius * (1.0 + 0.04 * (t * 37.0).sin());
                [centre[0] + r * t.cos(), centre[1] + r * t.sin()]
            })
            .collect();
        MultiPolygon(vec![Polygon {
            exterior: ring,
            holes: Vec::new(),
        }])
    }

    fn square(min: Point, max: Point) -> Vec<Point> {
        vec![min, [max[0], min[1]], max, [min[0], max[1]]]
    }

    fn stroke(from: Point, to: Point, radius: f64) -> MultiPolygon {
        super::super::brush_region(
            &[from, to],
            radius,
            super::super::simplify_tolerance(radius, 1.0),
        )
    }

    fn full(outline: &MultiPolygon, region: &MultiPolygon) -> MultiPolygon {
        normalised(to_geo(outline).difference(&to_geo(region)))
    }

    /// The shortcut's cut, checked against the full boolean's: the same area, valid, oriented.
    fn cut(outline: &MultiPolygon, region: &MultiPolygon) -> MultiPolygon {
        let near = difference(outline, region, 1.0).expect("the shortcut applies");
        let expected = full(outline, region);
        let apart = to_geo(&near).xor(&to_geo(&expected)).unsigned_area();
        let size = to_geo(&expected).unsigned_area().max(1.0);
        assert!(apart <= size * 1e-8, "differs from the full cut by {apart}");
        assert_eq!(near.0.len(), expected.0.len(), "same number of parts");
        let holes = |m: &MultiPolygon| m.0.iter().map(|p| p.holes.len()).sum::<usize>();
        assert_eq!(holes(&near), holes(&expected), "same number of holes");
        assert!(to_geo(&near).is_valid(), "valid");
        for polygon in &near.0 {
            assert!(signed_area(&polygon.exterior) > 0.0);
            assert!(polygon.holes.iter().all(|hole| signed_area(hole) < 0.0));
        }
        near
    }

    fn points(region: &MultiPolygon) -> usize {
        region
            .0
            .iter()
            .flat_map(Polygon::rings)
            .map(<[Point]>::len)
            .sum()
    }

    #[test]
    fn a_stroke_inside_the_land_makes_a_hole_and_keeps_the_coast() {
        let land = coast([0.0, 0.0], 1_000.0, 4_000);
        let near = cut(&land, &stroke([-100.0, 0.0], [100.0, 0.0], 60.0));
        assert_eq!(
            near.0[0].exterior, land.0[0].exterior,
            "the coast is copied as it is"
        );
        assert_eq!(near.0[0].holes.len(), 1);
    }

    #[test]
    fn a_stroke_across_the_coast_cuts_a_bay_and_keeps_the_far_coast() {
        let land = coast([0.0, 0.0], 1_000.0, 4_000);
        let near = cut(&land, &stroke([900.0, 0.0], [1_100.0, 50.0], 60.0));
        let kept: std::collections::HashSet<[u64; 2]> = near.0[0]
            .exterior
            .iter()
            .map(|p| [p[0].to_bits(), p[1].to_bits()])
            .collect();
        let window = Window::around(&stroke([900.0, 0.0], [1_100.0, 50.0], 60.0)).expect("box");
        for &p in land.0[0].exterior.iter().filter(|&&p| !window.inside(p)) {
            assert!(
                kept.contains(&[p[0].to_bits(), p[1].to_bits()]),
                "{p:?} kept"
            );
        }
        // The box's edge adds no points where it cut the coast.
        let expected = full(&land, &stroke([900.0, 0.0], [1_100.0, 50.0], 60.0));
        assert!(points(&near) <= points(&expected) + 2);
    }

    #[test]
    fn a_stroke_off_the_land_changes_nothing() {
        let land = coast([0.0, 0.0], 1_000.0, 2_000);
        assert_eq!(
            cut(&land, &stroke([2_000.0, 0.0], [2_100.0, 0.0], 50.0)),
            land
        );
    }

    #[test]
    fn a_stroke_across_a_neck_splits_the_land_into_two_parts() {
        let land = MultiPolygon(vec![Polygon {
            exterior: vec![
                [0.0, 0.0],
                [400.0, 0.0],
                [400.0, 300.0],
                [220.0, 300.0],
                [220.0, 600.0],
                [400.0, 600.0],
                [400.0, 900.0],
                [0.0, 900.0],
                [0.0, 600.0],
                [180.0, 600.0],
                [180.0, 300.0],
                [0.0, 300.0],
            ],
            holes: Vec::new(),
        }]);
        let near = cut(&land, &stroke([100.0, 450.0], [300.0, 450.0], 30.0));
        assert_eq!(near.0.len(), 2);
    }

    #[test]
    fn a_stroke_can_widen_a_hole_join_it_to_the_sea_or_leave_an_island() {
        let land = MultiPolygon(vec![Polygon {
            exterior: square([0.0, 0.0], [1_000.0, 1_000.0]),
            holes: vec![
                square([400.0, 400.0], [600.0, 600.0])
                    .into_iter()
                    .rev()
                    .collect(),
            ],
        }]);
        cut(&land, &stroke([500.0, 500.0], [650.0, 500.0], 40.0));
        cut(&land, &stroke([550.0, 500.0], [1_050.0, 500.0], 40.0));
        // A ring of erasing round a patch of land leaves the patch as an island.
        let ring: Vec<Point> = (0..=64)
            .map(|i| {
                let t = f64::from(i) / 64.0 * std::f64::consts::TAU;
                [200.0 + 100.0 * t.cos(), 200.0 + 100.0 * t.sin()]
            })
            .collect();
        let circle = super::super::brush_region(&ring, 20.0, 0.5);
        let near = cut(&land, &circle);
        assert_eq!(
            near.0.len(),
            2,
            "the land and the island inside the new hole"
        );
    }

    #[test]
    fn a_long_edge_through_the_box_is_cut_where_the_stroke_meets_it() {
        let land = MultiPolygon(vec![Polygon {
            exterior: square([0.0, 0.0], [1_000.0, 1_000.0]),
            holes: Vec::new(),
        }]);
        let near = cut(&land, &stroke([480.0, 990.0], [520.0, 1_010.0], 30.0));
        assert!(near.0[0].exterior.contains(&[0.0, 0.0]));
        // And across a corner, where the edge turns inside the box.
        cut(&land, &stroke([990.0, 990.0], [1_010.0, 1_010.0], 30.0));
    }

    #[test]
    fn a_stroke_can_erase_a_whole_small_part() {
        let mut land = coast([0.0, 0.0], 1_000.0, 4_000);
        land.0.push(Polygon {
            exterior: square([1_500.0, 0.0], [1_520.0, 20.0]),
            holes: Vec::new(),
        });
        let near = cut(&land, &stroke([1_490.0, 10.0], [1_530.0, 10.0], 40.0));
        assert_eq!(near.0.len(), 1);
        assert!(
            cut(
                &MultiPolygon(land.0[1..].to_vec()),
                &stroke([1_510.0, 10.0], [1_511.0, 10.0], 40.0)
            )
            .is_empty()
        );
    }

    #[test]
    fn strokes_along_a_circle_match_the_full_cut_frame_by_frame() {
        // The frame-time script: erase along a circle inside the land, then out across the coast.
        let mut land = coast([0.0, 0.0], 1_000.0, 4_000);
        let mut reference = land.clone();
        let at = |t: f64, r: f64| {
            [
                r * (t * std::f64::consts::PI).cos(),
                r * (t * std::f64::consts::PI).sin(),
            ]
        };
        for frame in 0..30 {
            let t = f64::from(frame) / 30.0;
            let radius = 600.0 + 400.0 * t;
            let region = stroke(
                at(t, radius),
                at(t + 1.0 / 30.0, radius + 400.0 / 30.0),
                120.0,
            );
            land = cut(&land, &region);
            reference = full(&reference, &region);
        }
        let apart = to_geo(&land).xor(&to_geo(&reference)).unsigned_area();
        assert!(
            apart <= to_geo(&reference).unsigned_area() * 1e-7,
            "drifted by {apart}"
        );
        assert!(
            points(&land) <= points(&reference) + 60,
            "no creeping points"
        );
    }

    #[test]
    fn a_small_outline_inside_the_box_is_left_to_the_full_cut() {
        let land = MultiPolygon(vec![Polygon {
            exterior: square([0.0, 0.0], [10.0, 10.0]),
            holes: Vec::new(),
        }]);
        assert!(difference(&land, &stroke([2.0, 5.0], [8.0, 5.0], 2.0), 0.25).is_none());
    }

    #[test]
    fn an_outline_turning_the_wrong_way_is_left_to_the_full_cut() {
        let land = MultiPolygon(vec![Polygon {
            exterior: square([0.0, 0.0], [1_000.0, 1_000.0])
                .into_iter()
                .rev()
                .collect(),
            holes: Vec::new(),
        }]);
        assert!(difference(&land, &stroke([480.0, 990.0], [520.0, 1_010.0], 30.0), 1.0).is_none());
    }
}
