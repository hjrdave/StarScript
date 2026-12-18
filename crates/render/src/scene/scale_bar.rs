//! Scale bars (ADR 0036): the blocks, lines and numbers core lays out at the Map's scale.

use std::sync::Arc;

use lyon::path::Path;
use starscript_core::{
    Align, FillStyle, ResolvedLabel, Scale, ScaleBar, ScaleBarGeometry, ScaleBarLabel,
};

use super::paths::{rings_path, segments_path};
use crate::color::{Color, ColorExt as _};
use crate::text::{Fonts, LabelLayout, transform};
use crate::vector::{FillRule, Paint, VectorGroup, VectorShape};

/// What a Scale bar draws at `scale`, faded by `opacity` (its own and its Groups'): one group,
/// so a faded bar shows no seams where its lines cross its blocks. `None` when it has no length
/// at that scale.
///
/// A group paints each sample with the first shape that covers it, so the shapes go from the
/// top down: the numbers, the lines, then the blocks.
pub(super) fn group(
    fonts: &mut Fonts,
    bar: &ScaleBar,
    scale: &Scale,
    opacity: f32,
) -> Option<VectorGroup> {
    let ScaleBarGeometry {
        blocks,
        lines,
        labels,
    } = bar.geometry(scale)?;
    let color = bar.color.faded(opacity);
    let mut shapes = Vec::new();
    if !labels.is_empty() {
        shapes.push(fill(numbers(fonts, bar, &labels), color));
    }
    shapes.push(VectorShape {
        path: Arc::new(segments_path(&lines)),
        color,
        paint: Paint::Stroke {
            width: bar.thickness as f32,
        },
        style: FillStyle::FLAT,
    });
    for filled in [true, false] {
        let mut corners = blocks
            .iter()
            .filter(|block| block.filled == filled)
            .map(|block| block.corners.as_slice())
            .peekable();
        if corners.peek().is_none() {
            continue;
        }
        let shade = if filled {
            color
        } else {
            bar.fill.faded(opacity)
        };
        shapes.push(fill(rings_path(corners), shade));
    }
    Some(VectorGroup {
        shapes,
        ..VectorGroup::default()
    })
}

/// The glyph outlines of every number, on the Canvas: each in the bundled default Label font
/// at the bar's text size, turned with the bar and centered on its baseline point.
fn numbers(fonts: &mut Fonts, bar: &ScaleBar, labels: &[ScaleBarLabel]) -> Path {
    let mut builder = Path::builder();
    let (sin, cos) = bar.rotation.to_radians().sin_cos();
    for number in labels {
        // Spacing, arch, curve and capitals are pinned, so a change to the default Label
        // style never changes how a Scale bar's numbers read.
        let mut label = ResolvedLabel {
            text: number.text.clone(),
            align: Align::Center,
            rotation: bar.rotation,
            size: bar.text_size,
            letter_spacing: 0.0,
            arch: 0.0,
            curve: None,
            all_caps: false,
            ..ResolvedLabel::default()
        };
        let layout = LabelLayout::shape(fonts, &label);
        // The layout centers its line on the position; core gives the baseline's middle.
        let down = layout.baseline();
        let [x, y] = number.position;
        label.position = [x + down * sin, y - down * cos];
        let placed = layout.outlines().clone().transformed(&transform(&label));
        builder.extend_from_paths(&[placed.as_slice()]);
    }
    builder.build()
}

fn fill(path: Path, color: Color) -> VectorShape {
    VectorShape {
        path: Arc::new(path),
        color,
        // Glyph contours may overlap, which even-odd would punch holes in.
        paint: Paint::Fill(FillRule::NonZero),
        style: FillStyle::FLAT,
    }
}
