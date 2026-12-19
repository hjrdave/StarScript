use std::sync::Arc;

use cosmic_text::{Attrs, Buffer, CacheKeyFlags, Family, Metrics, Shaping, Weight, Wrap};
use lyon::math::{Angle, Box2D, Transform, point};
use lyon::path::Path;
use starscript_core::{Align, ResolvedLabel};

use super::fonts::{Fonts, style};
use super::glyph::{Placement, draw_glyph};
use crate::color::ColorExt as _;
use crate::vector::{FillRule, Paint, VectorGroup, VectorShape};

/// How far a fake italic slants: the horizontal shift per unit of height, about 14°.
const FAKE_ITALIC_SLANT: f32 = 0.25;

/// A Label's text shaped into glyph outlines, in the Label's own frame: x runs along the
/// text and y down, with the origin at the Label's position, before rotation.
///
/// Shaping depends only on the text and typography, so moving, rotating or recoloring a
/// Label reuses its layout ([`LayoutKey`]).
#[derive(Clone, Debug)]
pub struct LabelLayout {
    outlines: Path,
    /// The text block: the line boxes of every line, unioned.
    bounds: Box2D,
    missing_glyphs: usize,
    /// Where a text caret can stand, for editing the text in place.
    stops: Vec<CaretStop>,
    /// The first line's baseline in the Label's own frame.
    baseline: f32,
}

/// How many slices a selection on an arched line is cut into.
const ARC_SLICES: usize = 12;

/// A place between two characters where a caret can stand, in the Label's own frame.
#[derive(Clone, Copy, Debug)]
struct CaretStop {
    /// The number of characters before it in the text.
    index: usize,
    /// The line it is on.
    line: usize,
    x: f32,
    top: f32,
    bottom: f32,
    /// The arc its line is bent onto, if any.
    arc: Option<Bend>,
}

/// The circle an arched line follows, in the Label's own frame before bending.
#[derive(Clone, Copy, Debug)]
struct Bend {
    radius: f32,
    /// The x of the line's middle, where the arc touches the baseline.
    center: f32,
    baseline: f32,
}

impl CaretStop {
    /// Where the point at height `y` over this stop falls once its line is bent onto the arc.
    fn at(&self, x: f32, y: f32) -> [f64; 2] {
        let Some(Bend {
            radius,
            center,
            baseline,
        }) = self.arc
        else {
            return [f64::from(x), f64::from(y)];
        };
        let (sin, cos) = ((x - center) / radius).sin_cos();
        let up = y - baseline;
        [
            f64::from(center + radius * sin - up * sin),
            f64::from(baseline + radius - radius * cos + up * cos),
        ]
    }
}

/// The Label fields shaping depends on. Equal keys give equal layouts.
#[derive(Clone, PartialEq, Debug)]
pub struct LayoutKey {
    text: String,
    family: String,
    weight: u16,
    italic: bool,
    size: f64,
    letter_spacing: f64,
    line_height: f64,
    arch: f64,
    align: Align,
}

impl LayoutKey {
    pub fn of(label: &ResolvedLabel) -> Self {
        Self {
            text: label.display_text(),
            family: label.font.family.clone(),
            weight: label.font.weight,
            italic: label.font.italic,
            size: label.size,
            letter_spacing: label.letter_spacing,
            line_height: label.line_height,
            arch: label.arch,
            align: label.align,
        }
    }
}

impl LabelLayout {
    /// Shapes `label`'s text in its font, with letter spacing, line height and alignment.
    pub fn shape(fonts: &mut Fonts, label: &ResolvedLabel) -> Self {
        let family = fonts.family_name(&label.font.family);
        let weight = fonts.weight(&family, &label.font);
        let system = &mut fonts.system;
        let size = label.size as f32;
        let spacing = label.letter_spacing as f32;
        let mut buffer = Buffer::new(system, Metrics::new(size, size * label.line_height as f32));
        buffer.set_wrap(Wrap::None);
        buffer.set_size(None, None);
        let attrs = Attrs::new()
            .family(Family::Name(&family))
            .weight(Weight(weight))
            .style(style(&label.font))
            .letter_spacing(spacing);
        buffer.set_text(&label.display_text(), &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(system, false);

        let mut builder = Path::builder();
        let mut bounds: Option<Box2D> = None;
        let mut missing_glyphs = 0;
        let mut stops = Vec::new();
        let mut first_baseline = None;
        let text = label.display_text();
        // The characters before each line, counting the line breaks.
        let mut line_starts = Vec::new();
        let mut before = 0;
        for line in text.split('\n') {
            line_starts.push(before);
            before += line.chars().count() + 1;
        }
        let mut block_top = f32::INFINITY;
        let mut block_bottom = f32::NEG_INFINITY;
        let runs: Vec<_> = buffer.layout_runs().collect();
        for run in &runs {
            block_top = block_top.min(run.line_top);
            block_bottom = block_bottom.max(run.line_top + run.line_height);
        }
        // Lines center vertically on the position.
        let dy = -(block_top + block_bottom) / 2.0;
        for run in &runs {
            // Letter spacing follows every character, but the last shouldn't push the line
            // off center.
            let width = if run.glyphs.is_empty() {
                0.0
            } else {
                (run.line_w - spacing * size).max(0.0)
            };
            let dx = match label.align {
                Align::Left => 0.0,
                Align::Center => -width / 2.0,
                Align::Right => -width,
            };
            // The arc's radius: the line's width spans `arch` half circles. Its sign is the
            // side of the line the circle's center is on (below for an arch up, y down).
            let radius = (label.arch != 0.0 && width > 0.0)
                .then(|| f64::from(width) / (label.arch * std::f64::consts::PI))
                .map(|r| r as f32);
            let center = dx + width / 2.0;
            let baseline = run.line_y + dy;
            first_baseline.get_or_insert(baseline);
            let (top, bottom) = (run.line_top + dy, run.line_top + run.line_height + dy);
            if radius.is_none() {
                let line = Box2D::new(point(dx, top), point(dx + width, bottom));
                bounds = Some(bounds.map_or(line, |b| b.union(&line)));
            }
            let line_start = line_starts.get(run.line_i).copied().unwrap_or(0);
            let stop = |index: usize, x: f32| CaretStop {
                index,
                line: run.line_i,
                x,
                top,
                bottom,
                arc: radius.map(|radius| Bend {
                    radius,
                    center,
                    baseline,
                }),
            };
            for glyph in run.glyphs {
                let index =
                    line_start + run.text.get(..glyph.start).map_or(0, |s| s.chars().count());
                stops.push(stop(index, glyph.x + dx));
            }
            stops.push(stop(line_start + run.text.chars().count(), dx + width));
            for glyph in run.glyphs {
                // Where the glyph's middle falls on the straight line, and the turn that
                // takes it onto the arc.
                let mid = glyph.x + dx + glyph.w / 2.0;
                let (pivot, sin, cos) = match radius {
                    Some(r) => {
                        let angle = (mid - center) / r;
                        let (sin, cos) = angle.sin_cos();
                        (point(center + r * sin, baseline + r - r * cos), sin, cos)
                    }
                    None => (point(mid, baseline), 0.0, 1.0),
                };
                if radius.is_some() {
                    let half = glyph.w / 2.0;
                    for (x, y) in [(-half, top), (half, top), (half, bottom), (-half, bottom)] {
                        let (x, y) = (x, y - baseline);
                        let corner =
                            point(pivot.x + x * cos - y * sin, pivot.y + x * sin + y * cos);
                        // Not `union`: it ignores boxes with no area.
                        bounds = Some(bounds.map_or(Box2D::new(corner, corner), |b| {
                            Box2D::new(b.min.min(corner), b.max.max(corner))
                        }));
                    }
                }
                if glyph.glyph_id == 0 {
                    // Never draw the missing-glyph box.
                    missing_glyphs += 1;
                    continue;
                }
                let origin = point(
                    glyph.x + glyph.font_size * glyph.x_offset + dx,
                    run.line_y + glyph.y - glyph.font_size * glyph.y_offset + dy,
                );
                let slant = if glyph.cache_key_flags.contains(CacheKeyFlags::FAKE_ITALIC) {
                    FAKE_ITALIC_SLANT
                } else {
                    0.0
                };
                let placement = Placement {
                    pivot,
                    offset: point(origin.x - mid, origin.y - baseline),
                    sin,
                    cos,
                };
                draw_glyph(system, glyph, placement, slant, &mut builder);
            }
        }
        Self {
            outlines: builder.build(),
            bounds: bounds.unwrap_or_else(Box2D::zero),
            missing_glyphs,
            stops,
            baseline: first_baseline.unwrap_or(0.0),
        }
    }

    /// The first line's baseline, as a y in the Label's own frame (y runs down, so one line's
    /// baseline is above 0, below its middle). 0 for no text.
    pub(crate) fn baseline(&self) -> f64 {
        f64::from(self.baseline)
    }

    /// The caret before the `index`th character as a line from top to bottom on the Canvas,
    /// or `None` past the end of the text. On an arched Label it stands across the arc.
    pub fn caret(&self, label: &ResolvedLabel, index: usize) -> Option<[[f64; 2]; 2]> {
        let stop = self.stops.iter().find(|s| s.index == index)?;
        Some([
            to_canvas(label, stop.at(stop.x, stop.top)),
            to_canvas(label, stop.at(stop.x, stop.bottom)),
        ])
    }

    /// The quads behind the characters from `from` up to `to`, on the Canvas, clockwise from
    /// the top-left. A straight line has one quad; an arched line is cut into slices that
    /// follow the curve.
    pub fn selection(&self, label: &ResolvedLabel, from: usize, to: usize) -> Vec<[[f64; 2]; 4]> {
        let (from, to) = (from.min(to), from.max(to));
        let mut lines: Vec<(CaretStop, f32, f32)> = Vec::new();
        for stop in self.stops.iter().filter(|s| (from..=to).contains(&s.index)) {
            match lines.iter_mut().find(|(first, ..)| first.line == stop.line) {
                Some((_, min, max)) => {
                    *min = min.min(stop.x);
                    *max = max.max(stop.x);
                }
                None => lines.push((*stop, stop.x, stop.x)),
            }
        }
        let mut quads = Vec::new();
        for (stop, min, max) in lines {
            if max <= min {
                continue;
            }
            let slices = if stop.arc.is_some() { ARC_SLICES } else { 1 };
            for i in 0..slices {
                let x0 = min + (max - min) * i as f32 / slices as f32;
                let x1 = min + (max - min) * (i + 1) as f32 / slices as f32;
                quads.push(
                    [
                        stop.at(x0, stop.top),
                        stop.at(x1, stop.top),
                        stop.at(x1, stop.bottom),
                        stop.at(x0, stop.bottom),
                    ]
                    .map(|corner| to_canvas(label, corner)),
                );
            }
        }
        quads
    }

    /// The number of characters before the caret stop nearest the Canvas point.
    pub fn nearest_index(&self, label: &ResolvedLabel, canvas_point: [f64; 2]) -> Option<usize> {
        let [x, y] = to_local(label, canvas_point);
        let near = |s: &&CaretStop| {
            if s.arc.is_some() {
                // Along the curve, so measure to the middle of the bent caret.
                let [mx, my] = s.at(s.x, (s.top + s.bottom) / 2.0);
                return ((mx - x).powi(2) + (my - y).powi(2)) as i64;
            }
            let dy = (f64::from(s.top) + f64::from(s.bottom)) / 2.0 - y;
            (dy * dy * 1000.0 + (f64::from(s.x) - x).powi(2)) as i64
        };
        self.stops.iter().min_by_key(near).map(|s| s.index)
    }

    /// Characters no bundled font could draw. They are left out, never drawn as boxes.
    pub fn missing_glyphs(&self) -> usize {
        self.missing_glyphs
    }

    /// The glyph outlines in the Label's own frame.
    pub fn outlines(&self) -> &Path {
        &self.outlines
    }

    /// The text block in the Label's own frame, as `[min, max]`.
    pub fn bounds(&self) -> [[f64; 2]; 2] {
        [
            [f64::from(self.bounds.min.x), f64::from(self.bounds.min.y)],
            [f64::from(self.bounds.max.x), f64::from(self.bounds.max.y)],
        ]
    }

    /// The corners of the text block on the Canvas, clockwise from the top-left, grown by
    /// the halo.
    pub fn corners(&self, label: &ResolvedLabel) -> [[f64; 2]; 4] {
        let grow = label.halo.width;
        let [min, max] = self.bounds();
        let (min, max) = (
            [min[0] - grow, min[1] - grow],
            [max[0] + grow, max[1] + grow],
        );
        [
            [min[0], min[1]],
            [max[0], min[1]],
            [max[0], max[1]],
            [min[0], max[1]],
        ]
        .map(|corner| to_canvas(label, corner))
    }

    /// Whether a Canvas point falls on the text block or its halo.
    pub fn contains(&self, label: &ResolvedLabel, canvas_point: [f64; 2]) -> bool {
        let [x, y] = to_local(label, canvas_point);
        let grow = label.halo.width;
        let [min, max] = self.bounds();
        x >= min[0] - grow && x <= max[0] + grow && y >= min[1] - grow && y <= max[1] + grow
    }

    /// What to draw for `label`: its fill on top of its halo, faded by `opacity` (such as
    /// the Groups above it) as well as the Label's own.
    pub fn group(&self, label: &ResolvedLabel, opacity: f32) -> VectorGroup {
        let opacity = opacity * label.opacity;
        let path = Arc::new(self.outlines.clone().transformed(&transform(label)));
        let mut shapes = vec![VectorShape {
            path: path.clone(),
            color: label.fill.faded(opacity),
            // Variable fonts overlap their contours, which even-odd would punch holes in.
            paint: Paint::Fill(FillRule::NonZero),
            style: starscript_core::FillStyle::FLAT,
        }];
        if label.halo.width > 0.0 {
            // The stroke is centered on the outline, and the fill hides its inner half.
            shapes.push(VectorShape {
                path,
                color: label.halo.color.faded(opacity),
                paint: Paint::Stroke {
                    width: (2.0 * label.halo.width) as f32,
                },
                style: starscript_core::FillStyle::FLAT,
            });
        }
        VectorGroup {
            shapes,
            effect: false,
            object: None,
            placement: crate::vector::Placement::Canvas,
            offset: [0.0, 0.0],
        }
    }
}

/// The Label's frame to Canvas: rotate clockwise about the position, then move there.
pub(crate) fn transform(label: &ResolvedLabel) -> Transform {
    Transform::rotation(Angle::degrees(label.rotation as f32))
        .then_translate([label.position[0] as f32, label.position[1] as f32].into())
}

/// A point in the Label's own frame on the Canvas, in `f64` for picking and handles.
pub fn to_canvas(label: &ResolvedLabel, local: [f64; 2]) -> [f64; 2] {
    let (sin, cos) = label.rotation.to_radians().sin_cos();
    [
        label.position[0] + local[0] * cos - local[1] * sin,
        label.position[1] + local[0] * sin + local[1] * cos,
    ]
}

/// A Canvas point in the Label's own frame.
pub fn to_local(label: &ResolvedLabel, canvas: [f64; 2]) -> [f64; 2] {
    let (sin, cos) = label.rotation.to_radians().sin_cos();
    let [dx, dy] = [canvas[0] - label.position[0], canvas[1] - label.position[1]];
    [dx * cos + dy * sin, -dx * sin + dy * cos]
}
