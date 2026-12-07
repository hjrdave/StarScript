//! Booleans hand the coast away from an edit back exactly as it was (#729).
//!
//! i_overlay works on an integer grid, so every vertex it returns has moved a little. It also
//! drops vertices that sit on a straight line, and may start a ring anywhere. Roughening seeds
//! each edge from its exact end points, measured from the outline's first vertex (ADR 0002), so
//! those small changes re-rolled the rough detail of the whole coast on every stroke. Here a
//! vertex of the result that came from the original, away from the edit, takes the original's
//! exact value back. Vertices the boolean dropped between two such vertices are put back, and
//! the ring holding the original's first vertex starts there again.
//!
//! Each kept vertex also says which original vertex it is ([`Origins`]), so the live preview can
//! find the stretches of coast an edit changed without comparing whole coasts.

use crate::geometry::{MultiPolygon, Point, Polygon, Rect};

/// How close a returned vertex must be to an original one to be taken as it, as a share of the
/// original's larger side. i_overlay moves a vertex by about a billionth of that; vertices drawn
/// by hand are far further apart than this.
const MATCH_SHARE: f64 = 1e-7;

/// How far past the edit's bounds a point is looked for inside it, in matching distances.
const NEAR_MATCHES: f64 = 16.0;

/// How far ahead along the original ring a returned vertex is looked for first. The boolean
/// keeps the original's order, so the next vertex is almost always one of these.
const LOOK_AHEAD: usize = 64;

/// For each ring of a result, in the order [`Polygon::rings`] lists them, the original vertex
/// each of its vertices is, as (ring, index) into the original's rings in the same order.
pub(crate) type Origins = Vec<Vec<Option<(usize, usize)>>>;

/// `result`, a boolean of `original` with `edit`, with its vertices away from `edit` exactly
/// those of `original` (see the module docs).
pub(super) fn kept(
    original: &MultiPolygon,
    edit: &MultiPolygon,
    result: MultiPolygon,
) -> MultiPolygon {
    kept_with_origins(original, edit, result).0
}

/// [`kept`], and which original vertex each vertex of the result is.
pub(super) fn kept_with_origins(
    original: &MultiPolygon,
    edit: &MultiPolygon,
    result: MultiPolygon,
) -> (MultiPolygon, Origins) {
    let Some(bounds) = original.bounds() else {
        let origins = result
            .0
            .iter()
            .flat_map(Polygon::rings)
            .map(|ring| vec![None; ring.len()])
            .collect();
        return (result, origins);
    };
    let tolerance = (bounds.width().max(bounds.height()) * MATCH_SHARE).max(1e-9);
    let index = Index::new(original, edit, tolerance);
    let origin = original.0.first().and_then(|p| p.exterior.first()).copied();

    let mut parts: Vec<(Polygon, Origins)> = result
        .0
        .into_iter()
        .map(|polygon| {
            let (exterior, from) = index.restored(&polygon.exterior, origin);
            let mut origins = vec![from];
            let holes = polygon
                .holes
                .iter()
                .map(|hole| {
                    let (hole, from) = index.restored(hole, None);
                    origins.push(from);
                    hole
                })
                .collect();
            (Polygon { exterior, holes }, origins)
        })
        .collect();
    // The first exterior's first vertex is where roughening measures from, so the part that
    // starts with the original's goes first.
    if let Some(origin) = origin
        && let Some(at) = parts
            .iter()
            .position(|(p, _)| p.exterior.first() == Some(&origin))
        && at != 0
    {
        let part = parts.remove(at);
        parts.insert(0, part);
    }
    let mut polygons = Vec::with_capacity(parts.len());
    let mut origins = Vec::new();
    for (polygon, from) in parts {
        polygons.push(polygon);
        origins.extend(from);
    }
    (MultiPolygon(polygons), origins)
}

/// The original's vertices, found by position.
struct Index<'a> {
    rings: Vec<&'a [Point]>,
    tolerance: f64,
    edit: &'a MultiPolygon,
    /// The edit's bounds with a margin, which a point must be in to be inside the edit.
    near: Option<Rect>,
    /// Every original vertex by x, sorted, built at the first vertex not found in order.
    by_x: std::cell::OnceCell<Vec<(f64, usize, usize)>>,
}

impl<'a> Index<'a> {
    fn new(original: &'a MultiPolygon, edit: &'a MultiPolygon, tolerance: f64) -> Self {
        let reach = tolerance * NEAR_MATCHES;
        Self {
            rings: original.0.iter().flat_map(Polygon::rings).collect(),
            tolerance,
            edit,
            near: edit.bounds().map(|b| Rect {
                min: [b.min[0] - reach, b.min[1] - reach],
                max: [b.max[0] + reach, b.max[1] + reach],
            }),
            by_x: std::cell::OnceCell::new(),
        }
    }

    /// Whether `p` is inside the edit, looking at its bounds first.
    fn inside_edit(&self, p: Point) -> bool {
        self.near.is_some_and(|near| near.contains(p)) && self.edit.contains(p)
    }

    fn close(&self, p: Point, (r, i): (usize, usize)) -> bool {
        let q = self.rings[r][i];
        (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) <= self.tolerance * self.tolerance
    }

    /// The original vertex that `p` is: one of the next few after `last`, or else the nearest
    /// anywhere within the tolerance. Snapping a vertex that close is harmless even where the
    /// edit crosses the coast.
    fn find(&self, p: Point, last: Option<(usize, usize)>) -> Option<(usize, usize)> {
        let ahead = last.and_then(|(r, i)| {
            let n = self.rings[r].len();
            (1..=LOOK_AHEAD.min(n))
                .map(|s| (r, (i + s) % n))
                .find(|&at| self.close(p, at))
        });
        ahead.or_else(|| self.nearest(p))
    }

    /// The nearest original vertex within the tolerance of `p`, by a search on x.
    fn nearest(&self, p: Point) -> Option<(usize, usize)> {
        let by_x = self.by_x.get_or_init(|| {
            let mut by_x: Vec<(f64, usize, usize)> = self
                .rings
                .iter()
                .enumerate()
                .flat_map(|(r, ring)| ring.iter().enumerate().map(move |(i, q)| (q[0], r, i)))
                .collect();
            by_x.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            by_x
        });
        let from = by_x.partition_point(|&(x, _, _)| x < p[0] - self.tolerance);
        by_x[from..]
            .iter()
            .take_while(|&&(x, _, _)| x <= p[0] + self.tolerance)
            .map(|&(_, r, i)| (r, i))
            .filter(|&at| self.close(p, at))
            .min_by(|&a, &b| self.distance(p, a).total_cmp(&self.distance(p, b)))
    }

    fn distance(&self, p: Point, (r, i): (usize, usize)) -> f64 {
        let q = self.rings[r][i];
        (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)
    }

    /// The original vertices of ring `r` after vertex `i` (`forward`) or before it, in that
    /// order, that the boolean dropped as lying on the straight line from vertex `i` to the new
    /// vertex `to`: missing from the result, outside the edit and on that segment. Marks them
    /// present.
    fn on_the_way(
        &self,
        r: usize,
        i: usize,
        to: Point,
        present: &mut [Vec<bool>],
        forward: bool,
    ) -> Vec<usize> {
        let original = self.rings[r];
        let n = original.len();
        let from = original[i];
        let mut out = Vec::new();
        for s in 1..n {
            let at = if forward {
                (i + s) % n
            } else {
                (i + n - s) % n
            };
            let q = original[at];
            if present[r][at] || self.inside_edit(q) || !self.on_segment(q, from, to) {
                break;
            }
            present[r][at] = true;
            out.push(at);
        }
        out
    }

    /// Whether `p` lies on the segment from `a` to `b`, to within the tolerance.
    fn on_segment(&self, p: Point, a: Point, b: Point) -> bool {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let length2 = dx * dx + dy * dy;
        if length2 == 0.0 {
            return false;
        }
        let t = ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length2;
        if !(0.0..1.0).contains(&t) || t == 0.0 {
            return false;
        }
        let (ex, ey) = (a[0] + t * dx - p[0], a[1] + t * dy - p[1]);
        ex * ex + ey * ey <= self.tolerance * self.tolerance
    }

    /// `ring` with its vertices from the original made exact, the original vertices dropped
    /// between two of them put back, and, if it holds `origin`, starting there; and which
    /// original vertex each of its vertices is.
    fn restored(
        &self,
        ring: &[Point],
        origin: Option<Point>,
    ) -> (Vec<Point>, Vec<Option<(usize, usize)>>) {
        let mut found: Vec<Option<(usize, usize)>> = Vec::with_capacity(ring.len());
        let mut last = None;
        for &p in ring {
            let at = self.find(p, last);
            if at.is_some() {
                last = at;
            }
            found.push(at);
        }
        let mut present: Vec<Vec<bool>> = self.rings.iter().map(|r| vec![false; r.len()]).collect();
        for &(r, i) in found.iter().flatten() {
            present[r][i] = true;
        }
        let mut out = Vec::with_capacity(ring.len());
        let mut from = Vec::with_capacity(ring.len());
        for (k, &p) in ring.iter().enumerate() {
            let Some((r, i)) = found[k] else {
                out.push(p);
                from.push(None);
                // A new vertex where the edit meets the coast, then an original one: originals
                // dropped as lying on the line between them come back (#931).
                if let Some((r, j)) = found[(k + 1) % ring.len()] {
                    let back = self.on_the_way(r, j, p, &mut present, false);
                    for at in back.into_iter().rev() {
                        out.push(self.rings[r][at]);
                        from.push(Some((r, at)));
                    }
                }
                continue;
            };
            let original = self.rings[r];
            out.push(original[i]);
            from.push(Some((r, i)));
            // The next vertex, if it is further on in the same ring, with every vertex between
            // missing from the result and outside the edit: those were dropped as lying on a
            // line, so they come back. (A ring that runs the other way finds them present.)
            if let Some((r2, j)) = found[(k + 1) % ring.len()]
                && r2 == r
            {
                let n = original.len();
                let gap = (j + n - i) % n;
                let dropped = |s: usize| {
                    let at = (i + s) % n;
                    !present[r][at] && !self.inside_edit(original[at])
                };
                if gap > 1 && (1..gap).all(dropped) {
                    for s in 1..gap {
                        out.push(original[(i + s) % n]);
                        from.push(Some((r, (i + s) % n)));
                    }
                }
            } else if found[(k + 1) % ring.len()].is_none() {
                // An original vertex, then a new one where the edit meets the coast.
                let next = ring[(k + 1) % ring.len()];
                for at in self.on_the_way(r, i, next, &mut present, true) {
                    out.push(original[at]);
                    from.push(Some((r, at)));
                }
            }
        }
        if let Some(origin) = origin
            && let Some(start) = out.iter().position(|&p| p == origin)
        {
            out.rotate_left(start);
            from.rotate_left(start);
        }
        (out, from)
    }
}
