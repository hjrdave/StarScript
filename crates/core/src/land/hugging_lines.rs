//! Water lines that hug the coast (issue 921, ADR 0016): rows of horizontal ink drawn wherever
//! the water's stretched distance to land is under the row's reach, as if the coast were
//! smeared sideways. A steep coast throws lines straight out `length`; a level coast gets long
//! lines lying within `hug` of it, so flat stretches fill in instead of going bare.

use super::shore_lines::{MAX_LINE_ROWS, unit_stream};
use crate::geometry::MultiPolygon;
use crate::shore::{MIN_LINE_SPACING, ShoreLines};

/// A point along a hugging water line.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct InkPoint {
    /// Where it is along the row, in Canvas units.
    pub x: f64,
    /// How much of the line's width is left here, from 0 to 1.
    pub width: f64,
    /// How strong the ink is here, from 0 to 1.
    pub strength: f64,
}

/// A hugging water line: points along one row, left to right, at least two of them.
#[derive(Clone, PartialEq, Debug)]
pub struct InkLine {
    /// The row's height on the Canvas.
    pub y: f64,
    /// The points along it, left to right.
    pub points: Vec<InkPoint>,
}

/// At most this many points in all, however long the coast, to bound the geometry.
pub const MAX_INK_POINTS: usize = 250_000;

/// At most this many sub-rows the land is measured on; a taller outline gets coarser ones.
const MAX_SUB_ROWS: f64 = 20_000.0;

/// How many sub-rows a hug spans on each side of a row.
const SUB_ROWS_PER_HUG: f64 = 10.0;

/// How many samples a line's `length` is cut into.
const SAMPLES_PER_LENGTH: f64 = 24.0;

/// The share of a row left out in gaps at full variation.
const GAP_SHARE: f64 = 0.24;

/// How soon a gap's edge fades in, as a share of the gap noise.
const GAP_SOFTNESS: f64 = 0.12;

/// How much of a row's reach its ends fade over.
const END_SOFTNESS: f64 = 0.3;

/// How much of its reach a row can lose at full length spread.
const SPREAD_CUT: f64 = 0.9;

/// The hugging water lines beside `outline` for `lines` (see [`ShoreLines::hug`]). Rows are
/// `spacing` apart, from `hug` above the outline to `hug` below it, and sit relative to its
/// bottom, so they move with the land. What a row looks like depends only on `seed` and where
/// it is on the Canvas, so Canvas, export and tiled export agree (ADR 0007). Holes count as
/// land, because a Lake inside land has its own coast. Nothing is drawn for a `hug` or
/// `length` of 0.
pub fn hugging_lines(outline: &MultiPolygon, lines: &ShoreLines) -> Vec<InkLine> {
    let (length, hug) = (lines.length, lines.hug);
    let valid = [length, hug, lines.spacing].iter().all(|v| v.is_finite()) && length > 0.0;
    let (true, true, Some(bounds)) = (valid, hug > 0.0, outline.bounds()) else {
        return Vec::new();
    };
    let unit = |value: f64| {
        if value.is_finite() {
            value.clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    let look = Look {
        length,
        hug,
        taper: unit(lines.taper),
        variation: unit(lines.variation),
        min_reach: 1.0 - SPREAD_CUT * unit(lines.length_spread),
        wobble: unit(lines.wobble),
        seed: lines.seed,
    };
    let top = bounds.min[1] - hug;
    let height = bounds.max[1] + hug - top;
    let spacing = lines
        .spacing
        .max(MIN_LINE_SPACING)
        .max(height / MAX_LINE_ROWS as f64);
    let sub = (hug / SUB_ROWS_PER_HUG).max(height / MAX_SUB_ROWS);
    let land = Land::new(outline, top, sub, height);
    let step = (length / SAMPLES_PER_LENGTH).max(0.25);

    let mut drawn = Vec::new();
    let mut points = 0;
    let mut base = top + spacing / 2.0;
    while base < top + height && points < MAX_INK_POINTS {
        for line in look.row(&land, base, spacing, step) {
            points += line.points.len();
            drawn.push(line);
        }
        base += spacing;
    }
    drawn
}

/// The settings a row is drawn with, each in range.
struct Look {
    length: f64,
    hug: f64,
    taper: f64,
    variation: f64,
    min_reach: f64,
    wobble: f64,
    seed: u32,
}

impl Look {
    /// The lines of the row `base` (before its jitter) sits on, sampled every `step`.
    fn row(&self, land: &Land, base: f64, spacing: f64, step: f64) -> Vec<InkLine> {
        let mut unit = unit_stream(self.seed, [0.0, base]);
        let y = base + (unit() - 0.5) * spacing * 0.5 * self.variation;
        let reach = self.min_reach + (1.0 - self.min_reach) * unit().powf(0.7);
        let ink = 1.0 - self.variation * 0.5 * unit();
        let weight = 1.0 - self.variation * 0.4 * unit();
        let wobble_seed = (unit() * 1e9) as u64;
        let gap_seed = (unit() * 1e9) as u64;
        let gaps = self.variation * GAP_SHARE;

        // The sub-rows within a hug, each with its distance from the row, and where the
        // stretched distance to their land can be under 1.
        let near: Vec<(f64, &[(f64, f64)])> = land
            .sub_rows_near(y, self.hug)
            .map(|(dy, stretches)| ((dy / self.hug).powi(2), stretches))
            .collect();
        let mut reached: Vec<(f64, f64)> = near
            .iter()
            .flat_map(|&(vy, stretches)| {
                let out = self.length * (1.0 - vy).max(0.0).sqrt();
                stretches.iter().map(move |&(a, b)| (a - out, b + out))
            })
            .collect();
        let reached = merge(&mut reached);
        let water = subtract(&reached, &land.stretches_at(y));

        let mut lines = Vec::new();
        for (from, to) in water {
            let samples = ((to - from) / step).ceil().max(1.0) as usize;
            let mut run: Vec<InkPoint> = Vec::new();
            for i in 0..=samples {
                let x = from + (to - from) * i as f64 / samples as f64;
                let point = self.point(x, &near, reach, gaps, [wobble_seed, gap_seed]);
                match point {
                    Some(point) => run.push(InkPoint {
                        width: point.width * weight,
                        strength: point.strength * ink,
                        ..point
                    }),
                    None => flush(&mut run, y, &mut lines),
                }
            }
            flush(&mut run, y, &mut lines);
        }
        lines
    }

    /// The ink at `x` on a row with these sub-rows near it, or `None` where it draws nothing.
    fn point(
        &self,
        x: f64,
        near: &[(f64, &[(f64, f64)])],
        reach: f64,
        gaps: f64,
        [wobble_seed, gap_seed]: [u64; 2],
    ) -> Option<InkPoint> {
        // The stretched distance to the nearest land, and how far sideways that land is.
        let (mut best, mut across) = (f64::INFINITY, 0.0);
        for &(vy, stretches) in near {
            let h = distance(x, stretches) / self.length;
            let d = h * h + vy;
            if d < best {
                best = d;
                across = h;
            }
        }
        let reach = reach * (1.0 - self.wobble * noise(x / (self.length * 1.3), wobble_seed));
        let t = best.sqrt() / reach.max(1e-9);
        if t >= 1.0 {
            return None;
        }
        let gap = if gaps > 0.0 {
            (noise(x / (self.length * 1.6), gap_seed) - gaps) / GAP_SOFTNESS
        } else {
            1.0
        };
        if gap <= 0.0 {
            return None;
        }
        // Ink fades along the line, sideways from the coast, not with the distance off it, so
        // a line lying along a level coast stays dark; its ends soften where its reach runs out.
        let along = (across / reach).min(1.0);
        let end = ((1.0 - t) / END_SOFTNESS).min(1.0);
        let end = end * end * (3.0 - 2.0 * end);
        Some(InkPoint {
            x,
            width: 1.0 - self.taper * along.max(1.0 - end).powi(2),
            strength: (1.0 - 0.85 * along.powf(1.6)) * end * gap.min(1.0),
        })
    }
}

/// Ends the run of points so far, keeping it as a line if it has at least two.
fn flush(run: &mut Vec<InkPoint>, y: f64, lines: &mut Vec<InkLine>) {
    if run.len() >= 2 {
        lines.push(InkLine {
            y,
            points: std::mem::take(run),
        });
    } else {
        run.clear();
    }
}

/// The land of an outline, measured along sub-rows `sub` apart from `top`. Its edges are kept
/// in buckets, one per stretch between neighbouring sub-rows, so a row only tests the edges
/// that can cross it.
struct Land<'a> {
    outline: &'a MultiPolygon,
    top: f64,
    sub: f64,
    /// For each bucket, the edges that reach into it: their polygon and their first point.
    buckets: Vec<Vec<(usize, usize)>>,
    /// The land along each sub-row.
    sub_rows: Vec<Vec<(f64, f64)>>,
}

impl<'a> Land<'a> {
    fn new(outline: &'a MultiPolygon, top: f64, sub: f64, height: f64) -> Self {
        let count = (height / sub).ceil() as usize + 1;
        let bucket = |y: f64| (((y - top) / sub).floor().max(0.0) as usize).min(count - 1);
        let mut buckets = vec![Vec::new(); count];
        for (p, polygon) in outline.0.iter().enumerate() {
            let ring = &polygon.exterior;
            for (i, (a, b)) in ring.iter().zip(ring.iter().cycle().skip(1)).enumerate() {
                if a[1] == b[1] {
                    continue;
                }
                // One bucket either side as well, so rounding at a bucket's edge loses nothing.
                let first = bucket(a[1].min(b[1])).saturating_sub(1);
                let last = (bucket(a[1].max(b[1])) + 1).min(count - 1);
                for edges in &mut buckets[first..=last] {
                    edges.push((p, i));
                }
            }
        }
        let mut land = Self {
            outline,
            top,
            sub,
            buckets,
            sub_rows: Vec::new(),
        };
        land.sub_rows = (0..count)
            .map(|s| land.stretches_at(top + sub * s as f64))
            .collect();
        land
    }

    /// The stretches of land at height `y`, as sorted, merged `(from, to)` pairs of x. Only
    /// exteriors count.
    fn stretches_at(&self, y: f64) -> Vec<(f64, f64)> {
        let index = (y - self.top) / self.sub;
        if !(index >= 0.0 && (index as usize) < self.buckets.len()) {
            return Vec::new();
        }
        let mut crossings: Vec<(usize, f64)> = self.buckets[index as usize]
            .iter()
            .filter_map(|&(p, i)| {
                let ring = &self.outline.0[p].exterior;
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                ((a[1] <= y) != (b[1] <= y))
                    .then(|| (p, a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0])))
            })
            .collect();
        crossings.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut stretches: Vec<(f64, f64)> = crossings
            .chunk_by(|a, b| a.0 == b.0)
            .flat_map(|polygon| polygon.chunks_exact(2).map(|pair| (pair[0].1, pair[1].1)))
            .collect();
        merge(&mut stretches)
    }

    /// The sub-rows within `hug` of `y`: how far each is from it (signed) and its land.
    fn sub_rows_near(&self, y: f64, hug: f64) -> impl Iterator<Item = (f64, &[(f64, f64)])> {
        let first = ((y - hug - self.top) / self.sub).ceil().max(0.0) as usize;
        let last = ((y + hug - self.top) / self.sub).floor();
        let last = if last < 0.0 { 0 } else { last as usize + 1 };
        let last = last.min(self.sub_rows.len());
        (first..last.max(first)).map(move |s| {
            let dy = self.top + self.sub * s as f64 - y;
            (dy, self.sub_rows[s].as_slice())
        })
    }
}

/// How far `x` is from the nearest of the sorted, separate `stretches`; 0 inside one.
fn distance(x: f64, stretches: &[(f64, f64)]) -> f64 {
    let after = stretches.partition_point(|&(from, _)| from <= x);
    let before = after
        .checked_sub(1)
        .map_or(f64::INFINITY, |i| (x - stretches[i].1).max(0.0));
    let ahead = stretches
        .get(after)
        .map_or(f64::INFINITY, |&(from, _)| from - x);
    before.min(ahead)
}

/// The intervals sorted, with overlapping ones merged.
fn merge(intervals: &mut [(f64, f64)]) -> Vec<(f64, f64)> {
    intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f64, f64)> = Vec::with_capacity(intervals.len());
    for &(from, to) in intervals.iter() {
        match merged.last_mut() {
            Some(last) if from <= last.1 => last.1 = last.1.max(to),
            _ => merged.push((from, to)),
        }
    }
    merged
}

/// The parts of the sorted, separate `intervals` outside the sorted, separate `holes`.
fn subtract(intervals: &[(f64, f64)], holes: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for &(from, to) in intervals {
        let mut start = from;
        for &(a, b) in holes {
            if b <= start || a >= to {
                continue;
            }
            if a > start {
                out.push((start, a));
            }
            start = start.max(b);
        }
        if start < to {
            out.push((start, to));
        }
    }
    out
}

/// Smooth noise along a line, from 0 to 1, the same for the same `x` and `seed`.
fn noise(x: f64, seed: u64) -> f64 {
    let cell = x.floor();
    let f = x - cell;
    let f = f * f * (3.0 - 2.0 * f);
    let at = |c: f64| {
        let mut z = seed ^ (c as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    };
    let (a, b) = (at(cell), at(cell + 1.0));
    a + (b - a) * f
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Color;
    use crate::geometry::Polygon;

    fn polygon(points: &[[f64; 2]]) -> MultiPolygon {
        MultiPolygon(vec![Polygon {
            exterior: points.to_vec(),
            holes: Vec::new(),
        }])
    }

    fn square(min: [f64; 2], max: [f64; 2]) -> MultiPolygon {
        polygon(&[min, [max[0], min[1]], max, [min[0], max[1]]])
    }

    fn settings() -> ShoreLines {
        ShoreLines {
            spacing: 5.0,
            length: 40.0,
            width: 2.0,
            color: Color::rgb(0, 0, 0),
            taper: 0.5,
            variation: 0.0,
            length_spread: 0.0,
            seed: 1,
            hug: 20.0,
            wobble: 0.0,
        }
    }

    /// The x a line's ink covers, at a height within `tolerance` of `y`.
    fn covered(lines: &[InkLine], y: f64, tolerance: f64) -> Vec<(f64, f64)> {
        lines
            .iter()
            .filter(|line| (line.y - y).abs() <= tolerance)
            .map(|line| (line.points[0].x, line.points[line.points.len() - 1].x))
            .collect()
    }

    #[test]
    fn nothing_is_drawn_without_a_hug_or_a_length() {
        let land = square([0.0, 0.0], [100.0, 100.0]);
        let no_hug = ShoreLines {
            hug: 0.0,
            ..settings()
        };
        assert!(hugging_lines(&land, &no_hug).is_empty());
        let no_length = ShoreLines {
            length: 0.0,
            ..settings()
        };
        assert!(hugging_lines(&land, &no_length).is_empty());
        assert!(hugging_lines(&MultiPolygon(Vec::new()), &settings()).is_empty());
    }

    #[test]
    fn a_steep_coast_throws_lines_out_their_length() {
        let land = square([0.0, 0.0], [100.0, 400.0]);
        let lines = hugging_lines(&land, &settings());
        // Halfway up, a row reaches out `length` from each side and never onto the land.
        let row = covered(&lines, 200.0, 2.5);
        assert!(!row.is_empty());
        for (from, to) in row {
            assert!(to <= 0.0 + 1e-9 || from >= 100.0 - 1e-9, "{from}..{to}");
            let out = if to <= 0.0 { -from } else { to - 100.0 };
            assert!((out - 40.0).abs() < 2.0, "reaches {out}");
        }
    }

    #[test]
    fn a_level_coast_gets_long_lines_lying_along_it() {
        // A wide, flat island: the rows above and below it are within `hug` of its top and
        // bottom all along, so they draw the whole way across, and further out they don't.
        let land = square([0.0, 0.0], [600.0, 50.0]);
        let lines = hugging_lines(&land, &settings());
        let above: Vec<_> = lines.iter().filter(|l| l.y < 0.0).collect();
        assert!(!above.is_empty());
        assert!(above.iter().all(|l| l.y > -20.0));
        let longest = above
            .iter()
            .map(|l| l.points[l.points.len() - 1].x - l.points[0].x)
            .fold(0.0, f64::max);
        assert!(longest > 600.0, "longest line above is {longest}");
        // Today's lines start only where a row crosses the coast, so a level top has none.
        let crossing = super::super::shore_lines(&land, 5.0, 40.0);
        assert!(crossing.iter().all(|l| (0.0..=50.0).contains(&l[0][1])));
    }

    #[test]
    fn ink_is_strongest_at_the_coast_and_fades_along_the_line() {
        let land = square([0.0, 0.0], [100.0, 400.0]);
        let lines = hugging_lines(&land, &settings());
        let line = lines
            .iter()
            .find(|l| (l.y - 200.0).abs() <= 2.5 && l.points[0].x > 99.0)
            .unwrap();
        let first = line.points[0];
        let last = line.points[line.points.len() - 1];
        assert!(first.strength > 0.9 && first.width > 0.9);
        assert!(last.strength < 0.2 && last.width < first.width);
        assert!(
            line.points
                .windows(2)
                .all(|w| w[1].strength <= w[0].strength + 1e-9)
        );
    }

    #[test]
    fn variation_and_wobble_break_rows_up_and_vary_them() {
        let land = square([0.0, 0.0], [1000.0, 50.0]);
        let even = hugging_lines(&land, &settings());
        let uneven = hugging_lines(
            &land,
            &ShoreLines {
                variation: 0.8,
                wobble: 0.8,
                length_spread: 0.5,
                ..settings()
            },
        );
        let above = |lines: &[InkLine]| lines.iter().filter(|l| l.y < -5.0).count();
        assert!(above(&uneven) > above(&even), "rows break into strokes");
        let strengths: Vec<f64> = uneven.iter().map(|l| l.points[0].strength).collect();
        assert!(strengths.iter().any(|&s| (s - strengths[0]).abs() > 0.05));
    }

    #[test]
    fn the_same_seed_gives_the_same_lines_and_another_seed_other_ones() {
        let land = square([0.0, 0.0], [200.0, 300.0]);
        let look = ShoreLines {
            variation: 0.7,
            wobble: 0.6,
            ..settings()
        };
        assert_eq!(hugging_lines(&land, &look), hugging_lines(&land, &look));
        assert_ne!(
            hugging_lines(&land, &look),
            hugging_lines(&land, &ShoreLines { seed: 2, ..look })
        );
    }

    #[test]
    fn the_rows_move_with_the_land() {
        let land = square([0.0, 0.0], [200.0, 300.0]);
        let moved = square([0.0, -100.0], [200.0, 200.0]);
        let (a, b) = (
            hugging_lines(&land, &settings()),
            hugging_lines(&moved, &settings()),
        );
        assert_eq!(a.len(), b.len());
        for (a, b) in a.iter().zip(&b) {
            assert!((a.y - 100.0 - b.y).abs() < 1e-6);
            assert_eq!(a.points.len(), b.points.len());
        }
    }

    #[test]
    fn holes_count_as_land_and_get_no_lines() {
        let mut land = square([0.0, 0.0], [400.0, 400.0]);
        land.0[0].holes = vec![vec![
            [100.0, 100.0],
            [300.0, 100.0],
            [300.0, 300.0],
            [100.0, 300.0],
        ]];
        let lines = hugging_lines(&land, &settings());
        assert!(lines.iter().all(|l| {
            l.points
                .iter()
                .all(|p| !(p.x > 0.0 && p.x < 400.0 && l.y > 0.0 && l.y < 400.0))
        }));
    }

    #[test]
    fn two_coasts_close_together_draw_no_ink_on_either_land() {
        let land = MultiPolygon(vec![
            square([0.0, 0.0], [100.0, 300.0]).0.remove(0),
            square([130.0, 0.0], [230.0, 300.0]).0.remove(0),
        ]);
        let lines = hugging_lines(&land, &settings());
        for line in lines.iter().filter(|l| l.y > 1.0 && l.y < 299.0) {
            for p in &line.points {
                assert!(
                    !(p.x > 1e-9 && p.x < 100.0 - 1e-9)
                        && !(p.x > 130.0 + 1e-9 && p.x < 230.0 - 1e-9),
                    "ink at {} on land",
                    p.x
                );
            }
        }
    }

    #[test]
    fn a_huge_outline_is_capped_in_points() {
        let land = polygon(&[[0.0, 0.0], [5.0, 0.0], [5.0, 1e7], [0.0, 1e7]]);
        let lines = hugging_lines(&land, &settings());
        let points: usize = lines.iter().map(|l| l.points.len()).sum();
        assert!(points <= MAX_INK_POINTS + 10_000);
    }

    #[test]
    fn distance_subtract_and_merge() {
        let stretches = [(0.0, 10.0), (20.0, 30.0)];
        assert_eq!(distance(5.0, &stretches), 0.0);
        assert_eq!(distance(14.0, &stretches), 4.0);
        assert_eq!(distance(-3.0, &stretches), 3.0);
        assert_eq!(distance(35.0, &stretches), 5.0);
        assert_eq!(
            subtract(&[(-5.0, 40.0)], &stretches),
            vec![(-5.0, 0.0), (10.0, 20.0), (30.0, 40.0)]
        );
        assert_eq!(
            merge(&mut [(5.0, 8.0), (0.0, 6.0), (10.0, 12.0)]),
            vec![(0.0, 8.0), (10.0, 12.0)]
        );
    }
}
