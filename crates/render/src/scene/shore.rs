//! The Shore effects drawn along an outline: glow, water lines, waves, ripples and shading.

use std::sync::Arc;

use lyon::math::point;
use lyon::path::Path;
use starscript_core::{MultiPolygon, Polygon, ShoreStyle, falloff_strength, land};

use super::paths::{lines_path, region_path};
use crate::color::Color;
use crate::color::ColorExt as _;
use crate::shore_rings::{
    GLOW_BANDS, RingKey, glow_rings, ripple_rings, shading_bands, shading_rings,
};
use crate::vector::{FillRule, Paint, Placement, VectorGroup, VectorShape};

pub(super) fn stroke(path: Path, color: Color, width: f32, opacity: f32) -> VectorGroup {
    strokes(vec![Arc::new(path)], color, width, opacity)
}

/// One group stroking every path alike, drawn once per sample as one stroke would be.
pub(super) fn strokes(
    paths: Vec<Arc<Path>>,
    color: Color,
    width: f32,
    opacity: f32,
) -> VectorGroup {
    VectorGroup {
        shapes: paths
            .into_iter()
            .map(|path| VectorShape {
                path,
                color: color.faded(opacity),
                paint: Paint::Stroke { width },
                style: starscript_core::FillStyle::FLAT,
            })
            .collect(),
        effect: false,
        object: None,
        placement: Placement::Canvas,
        offset: [0.0, 0.0],
    }
}

/// A color with its alpha scaled by `factor`.
pub(super) fn faded(mut color: Color, factor: f64) -> Color {
    color.a = (f64::from(color.a) * factor.clamp(0.0, 1.0)).round() as u8;
    color
}

/// A tinted glow outward from the coast, filled between rings a gap apart, each ring's points
/// at its strength, so it fades smoothly between them (ADR 0023). It fades from the coast
/// closed by a gap. With `fill_coast`, as for a Landmass, that closed coast is filled at the
/// strength at the coast, so its inlets glow, and its land part lies beneath the land; a
/// Lake's is left out, since it would show through the Lake's translucent fill.
pub(super) fn glow_groups(
    ring: &mut impl FnMut(RingKey) -> Option<Arc<MultiPolygon>>,
    shore: &ShoreStyle,
    opacity: f32,
    fill_coast: bool,
    groups: &mut Vec<VectorGroup>,
) {
    let glow = &shore.glow;
    let rings: Vec<Option<Arc<MultiPolygon>>> =
        glow_rings(shore).into_iter().map(&mut *ring).collect();
    let Some(Some(coast)) = rings.first() else {
        return;
    };
    let color = glow.color.faded(opacity);
    if fill_coast {
        groups.push(VectorGroup::fill(region_path(coast), color, FillRule::EvenOdd).with_effect());
    }
    let strength = |k: usize| falloff_strength(glow.falloff, k as f64 / f64::from(GLOW_BANDS));
    gradient_groups(&rings, strength, false, color, groups);
}

/// The fills between each ring of `rings` and the next, the first ring's points at strength
/// 1, the next ring's at `strength(1)` and so on. `stepped`, each fill is instead flat at the
/// strength of its nearer ring. A fill next to a ring still being computed, with nothing to
/// stand in for it, is left out for now.
fn gradient_groups(
    rings: &[Option<Arc<MultiPolygon>>],
    strength: impl Fn(usize) -> f64,
    stepped: bool,
    color: Color,
    groups: &mut Vec<VectorGroup>,
) {
    for (k, pair) in rings.windows(2).enumerate() {
        let [Some(near), Some(far)] = pair else {
            continue;
        };
        let far_strength = if stepped {
            strength(k)
        } else {
            strength(k + 1)
        };
        let path = shaded_path(&[(near, strength(k)), (far, far_strength)]);
        groups.push(
            VectorGroup {
                shapes: vec![VectorShape {
                    path: Arc::new(path),
                    color,
                    paint: Paint::Shaded(FillRule::EvenOdd),
                    style: starscript_core::FillStyle::FLAT,
                }],
                effect: false,
                object: None,
                placement: Placement::Canvas,
                offset: [0.0, 0.0],
            }
            .with_effect(),
        );
        // Land too narrow for the next ring has none further in either.
        if far.is_empty() {
            break;
        }
    }
}

/// Every ring of the regions as closed subpaths of one path, each point carrying its region's
/// strength as its one attribute.
fn shaded_path(regions: &[(&MultiPolygon, f64)]) -> Path {
    let mut builder = Path::builder_with_attributes(1);
    for &(region, strength) in regions {
        let strength = [strength as f32];
        for ring in region.0.iter().flat_map(Polygon::rings) {
            let mut points = ring.iter().map(|&[x, y]| point(x as f32, y as f32));
            let Some(first) = points.next() else {
                continue;
            };
            builder.begin(first, &strength);
            for p in points {
                builder.line_to(p, &strength);
            }
            builder.end(true);
        }
    }
    builder.build()
}

/// How strong each stretch of a water line is, from the coast outward: a line is drawn in
/// stretches, each fainter than the one before, as one stroke cannot fade along its length.
pub(super) const LINE_FADE: [f64; 3] = [1.0, 0.6, 0.25];

/// The short horizontal lines beside the coast, fading as they run out over the water.
pub(super) fn line_groups(
    outline: &MultiPolygon,
    shore: &ShoreStyle,
    opacity: f32,
    groups: &mut Vec<VectorGroup>,
) {
    let lines = &shore.lines;
    if lines.length <= 0.0 || lines.width <= 0.0 || lines.color.a == 0 {
        return;
    }
    if lines.hug > 0.0 {
        ink_groups(&land::hugging_lines(outline, lines), lines, opacity, groups);
        return;
    }
    let found = land::shore_lines(outline, lines.spacing, lines.length);
    if lines.taper > 0.0 || lines.variation > 0.0 || lines.length_spread > 0.0 {
        let drawn = land::hand_drawn(&found, lines.variation, lines.length_spread, lines.seed);
        hand_drawn_groups(&drawn, lines, opacity, groups);
        return;
    }
    let stretches = LINE_FADE.len();
    for (k, strength) in LINE_FADE.into_iter().enumerate() {
        let (from, to) = (
            k as f64 / stretches as f64,
            (k + 1) as f64 / stretches as f64,
        );
        let point = |line: &land::ShoreLine, t: f64| {
            [line[0][0] + (line[1][0] - line[0][0]) * t, line[0][1]]
        };
        let pieces: Vec<Vec<[f64; 2]>> = found
            .iter()
            .map(|line| vec![point(line, from), point(line, to)])
            .collect();
        if pieces.is_empty() {
            return;
        }
        groups.push(
            stroke(
                lines_path(&pieces),
                faded(lines.color, strength),
                lines.width as f32,
                opacity,
            )
            .with_effect(),
        );
    }
}

/// Small wavy marks scattered over the open water, past the end of the water lines.
pub(super) fn wave_groups(
    outline: &MultiPolygon,
    shore: &ShoreStyle,
    opacity: f32,
    groups: &mut Vec<VectorGroup>,
) {
    let waves = &shore.waves;
    if waves.density <= 0.0 || waves.color.a == 0 {
        return;
    }
    // Start beyond the water lines, which reach `length` out; the glow is soft and not avoided.
    let clearance = shore.lines.length.max(0.0);
    let marks = land::wave_marks(outline, waves.density, waves.size, waves.seed, clearance);
    if marks.is_empty() {
        return;
    }
    groups.push(
        stroke(
            lines_path(&marks),
            waves.color,
            (waves.size / 8.0).max(0.5) as f32,
            opacity,
        )
        .with_effect(),
    );
}

/// Slices a hand-drawn water line is filled in. One fill has one color, so the ink fades in
/// this many steps; at 12 they read as one continuous fade even at 200%.
pub(super) const HAND_SLICES: usize = 12;

/// Points along each slice's edges, so the width curve stays smooth between slices.
const HAND_SLICE_POINTS: usize = 3;

/// How strong the ink of a hand-drawn line is at `t`, from 0 at the coast to 1 at its far end:
/// full at the coast, fading smoothly to 15% at the tip, like a pen running dry.
pub(super) fn hand_strength(t: f64) -> f64 {
    1.0 - 0.85 * t.clamp(0.0, 1.0).powf(1.6)
}

/// How much of a hand-drawn line's half width is left at `t` (0 at the coast, 1 at the far
/// end): thick near the coast, then thinning by `taper` as the pen lifts.
pub(super) fn hand_width(t: f64, taper: f64) -> f64 {
    1.0 - taper * t.clamp(0.0, 1.0).powf(2.0)
}

/// Water lines that taper and differ in weight, as ink strokes: each is filled with a width
/// that narrows smoothly by `taper` towards its far end and ink that fades smoothly along it
/// (see [`hand_strength`] and [`hand_width`]). Plain lines keep [`LINE_FADE`].
fn hand_drawn_groups(
    drawn: &[land::DrawnLine],
    lines: &starscript_core::ShoreLines,
    opacity: f32,
    groups: &mut Vec<VectorGroup>,
) {
    if drawn.is_empty() {
        return;
    }
    let taper = lines.taper.clamp(0.0, 1.0);
    for k in 0..HAND_SLICES {
        let (from, to) = (
            k as f64 / HAND_SLICES as f64,
            (k + 1) as f64 / HAND_SLICES as f64,
        );
        let along: Vec<f64> = (0..=HAND_SLICE_POINTS)
            .map(|i| from + (to - from) * i as f64 / HAND_SLICE_POINTS as f64)
            .collect();
        let mut builder = Path::builder();
        for line in drawn {
            let half = |t: f64| lines.width * line.weight * 0.5 * hand_width(t, taper);
            let x = |t: f64| line.from[0] + (line.to[0] - line.from[0]) * t;
            let y = line.from[1];
            let top = along.iter().map(|&t| [x(t), y - half(t)]);
            let bottom = along.iter().rev().map(|&t| [x(t), y + half(t)]);
            let mut outline = top.chain(bottom);
            let Some(first) = outline.next() else {
                continue;
            };
            builder.begin(point(first[0] as f32, first[1] as f32));
            for q in outline {
                builder.line_to(point(q[0] as f32, q[1] as f32));
            }
            builder.close();
        }
        // The middle of the slice sets its ink, so the steps sit evenly on the curve.
        let strength = hand_strength((from + to) / 2.0);
        groups.push(
            VectorGroup::fill(
                builder.build(),
                faded(lines.color, strength).faded(opacity),
                FillRule::NonZero,
            )
            .with_effect(),
        );
    }
}

/// How many strengths the ink of hugging water lines is drawn in. One fill has one color,
/// so a line's ink steps between them; at 16 the steps don't show.
pub(super) const INK_LEVELS: usize = 16;

/// Water lines that hug the coast (issue 921): each stretch between neighbouring points of a
/// line is a quad, as wide as the line is there, filled with the ink of its middle, rounded to
/// one of [`INK_LEVELS`] strengths. A level's quads are one fill.
fn ink_groups(
    drawn: &[land::InkLine],
    lines: &starscript_core::ShoreLines,
    opacity: f32,
    groups: &mut Vec<VectorGroup>,
) {
    let mut builders: Vec<Option<lyon::path::path::Builder>> =
        (0..INK_LEVELS).map(|_| None).collect();
    for line in drawn {
        let y = line.y;
        for pair in line.points.windows(2) {
            let [p, q] = [pair[0], pair[1]];
            let level = ((p.strength + q.strength) / 2.0 * INK_LEVELS as f64).round() as usize;
            let Some(slot) = level.checked_sub(1).and_then(|k| builders.get_mut(k)) else {
                continue;
            };
            let builder = slot.get_or_insert_with(Path::builder);
            let (hp, hq) = (lines.width * 0.5 * p.width, lines.width * 0.5 * q.width);
            builder.begin(point(p.x as f32, (y - hp) as f32));
            builder.line_to(point(q.x as f32, (y - hq) as f32));
            builder.line_to(point(q.x as f32, (y + hq) as f32));
            builder.line_to(point(p.x as f32, (y + hp) as f32));
            builder.close();
        }
    }
    for (k, builder) in builders.into_iter().enumerate() {
        let Some(builder) = builder else {
            continue;
        };
        let strength = (k + 1) as f64 / INK_LEVELS as f64;
        groups.push(
            VectorGroup::fill(
                builder.build(),
                faded(lines.color, strength).faded(opacity),
                FillRule::NonZero,
            )
            .with_effect(),
        );
    }
}

/// Lines stepping outward from the coast, each fainter than the last.
pub(super) fn ripple_groups(
    ring: &mut impl FnMut(RingKey) -> Option<Arc<MultiPolygon>>,
    shore: &ShoreStyle,
    opacity: f32,
    groups: &mut Vec<VectorGroup>,
) {
    let ripples = &shore.ripples;
    let keys = ripple_rings(shore);
    let last = keys.len().saturating_sub(1).max(1);
    for (k, key) in keys.into_iter().enumerate() {
        let along = k as f64 / last as f64;
        // A ring still being computed with nothing to stand in for it is left out for now.
        let Some(ring) = ring(key) else {
            continue;
        };
        groups.push(
            stroke(
                region_path(&ring),
                faded(ripples.color, 1.0 - ripples.fade * along),
                ripples.width as f32,
                opacity,
            )
            .with_effect(),
        );
    }
}

/// A glow inward from the coast. A Landmass or Lake's is filled between rings a gap apart, as
/// the Outer glow is (ADR 0023): it fades from the coast opened by a gap, and the land that
/// opening leaves out (narrow points and spits, of `land`, the fill paths) is filled at the
/// strength at the coast. A River's, `river`, is bands along its banks, each fainter than the
/// last, as before: `path` makes the path along a ring at a distance, and its mouth stays open.
pub(super) fn shading_groups(
    ring: &mut impl FnMut(RingKey) -> Option<Arc<MultiPolygon>>,
    river: bool,
    land: Vec<Arc<Path>>,
    path: &impl Fn(&MultiPolygon, f64) -> Path,
    shore: &ShoreStyle,
    opacity: f32,
    groups: &mut Vec<VectorGroup>,
) {
    let shading = &shore.shading;
    let keys = shading_rings(shore, !river);
    if keys.is_empty() {
        return;
    }
    let bands = shading_bands(shore);
    let strength = |k: f64| falloff_strength(shading.falloff, k / f64::from(bands));
    let color = shading.color.faded(opacity);
    if river {
        let band = shading.width / f64::from(bands);
        for (k, key) in keys.into_iter().enumerate() {
            let Some(ring) = ring(key) else {
                continue;
            };
            if ring.is_empty() {
                break;
            }
            groups.push(
                strokes(
                    vec![Arc::new(path(&ring, key.distance))],
                    faded(shading.color, strength(k as f64 + 0.5)),
                    band as f32,
                    opacity,
                )
                .with_effect(),
            );
        }
        return;
    }
    let rings: Vec<Option<Arc<MultiPolygon>>> = keys.into_iter().map(&mut *ring).collect();
    let Some(Some(coast)) = rings.first() else {
        return;
    };
    groups.push(beyond(coast, land, color));
    if coast.is_empty() {
        return;
    }
    // Banded, each stretch is one flat strength (issue 921).
    let stepped = shading.bands > 0;
    gradient_groups(&rings, |k| strength(k as f64), stepped, color, groups);
}

/// The land of `land` (fill paths) outside `ring`, filled with `color`: a group whose first
/// shape, clear, covers the ring, so each sample of it takes no color, and whose next shapes
/// fill the land.
fn beyond(ring: &MultiPolygon, land: Vec<Arc<Path>>, color: Color) -> VectorGroup {
    let mut group = VectorGroup::fill(
        region_path(ring),
        Color::rgba(0, 0, 0, 0),
        FillRule::EvenOdd,
    );
    group
        .shapes
        .extend(land.into_iter().map(|path| VectorShape {
            path,
            color,
            paint: Paint::Fill(FillRule::EvenOdd),
            style: starscript_core::FillStyle::FLAT,
        }));
    group.with_effect()
}
