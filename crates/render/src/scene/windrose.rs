//! Windroses (ADR 0035): the rhumb lines, then the star or the Asset rose over them.
//!
//! While the Map is shown in the editor, the rhumb lines are built only inside a window a little
//! larger than the view, as the Grid's are (see [`super::grid`]), so a dashed line across a big
//! Canvas stays fast; once the view leaves the window, every Windrose's lines are built again.
//! Export asks for the whole Canvas.

use std::sync::Arc;

use lyon::math::point;
use lyon::path::Path;
use starscript_core::{
    FillStyle, Id, Landmass, Map, Node, ObjectKind, Point, Rect, RoseStyle, Windrose,
};

use crate::color::{Color, ColorExt as _};
use crate::stamp::StampDraw;
use crate::vector::{FillRule, Paint, VectorGroup, VectorShape};

/// What a Windrose draws as vector groups, faded by `opacity` (its own and its Groups'): its
/// rhumb lines on the Canvas `canvas` and inside `area`, then its star unless the rose is an
/// Asset, which draws as a Stamp after them (see [`rose_stamp`]).
pub(super) fn groups(
    windrose: &Windrose,
    canvas: Rect,
    area: Rect,
    opacity: f32,
) -> Vec<VectorGroup> {
    let mut groups = Vec::new();
    let lines = &windrose.rhumb_lines;
    if lines.shown {
        // Always a group while shown, empty when no line is in the area, so the view never
        // changes how many groups the Windrose draws.
        let segments = windrose.rhumb_segments(canvas, area);
        groups.push(stroke(
            &segments,
            lines.color.faded(lines.opacity * opacity),
            lines.thickness as f32,
        ));
    }
    if let RoseStyle::Star { light, dark } = &windrose.rose {
        let (light, dark) = (light.faded(opacity), dark.faded(opacity));
        // One group drawn once per sample, where the first shape to cover a sample wins: the
        // longest points come first, so they are on top, and a faded star shows no seams.
        let shapes = windrose
            .star()
            .iter()
            .rev()
            .flat_map(|point| [(point.light, light), (point.dark, dark)])
            .map(|(triangle, color)| VectorShape {
                path: Arc::new(triangle_path(triangle)),
                color,
                paint: Paint::Fill(FillRule::NonZero),
                style: FillStyle::FLAT,
            })
            .collect();
        groups.push(VectorGroup {
            shapes,
            ..VectorGroup::default()
        });
    }
    groups
}

/// Whether `id` is a Windrose whose rhumb lines are shown.
pub(super) fn shows_rhumbs(map: &Map, id: Id) -> bool {
    match map.node(id) {
        Some(Node::Object(object)) => {
            matches!(&object.kind, ObjectKind::Windrose(windrose) if windrose.rhumb_lines.shown)
        }
        _ => false,
    }
}

/// The Asset rose as a Stamp, faded by `opacity`: centered on the Windrose, turned by its
/// rotation, its larger side twice the size. `None` for a star.
pub(super) fn rose_stamp(windrose: &Windrose, opacity: f32) -> Option<StampDraw> {
    let RoseStyle::Asset { asset } = &windrose.rose else {
        return None;
    };
    Some(StampDraw {
        asset: asset.clone(),
        position: windrose.center,
        scale: 1.0,
        rotation: windrose.rotation,
        flip: false,
        tint: None,
        fill: Landmass::DEFAULT_FILL,
        opacity,
        fit: Some(windrose.size * 2.0),
    })
}

/// The segments as one stroke, `width` Canvas units wide. One group, so lines that cross near
/// the center never darken where they meet.
fn stroke(segments: &[[Point; 2]], color: Color, width: f32) -> VectorGroup {
    let mut builder = Path::builder();
    for [a, b] in segments {
        builder.begin(point(a[0] as f32, a[1] as f32));
        builder.line_to(point(b[0] as f32, b[1] as f32));
        builder.end(false);
    }
    VectorGroup {
        shapes: vec![VectorShape {
            path: Arc::new(builder.build()),
            color,
            paint: Paint::Stroke { width },
            style: FillStyle::FLAT,
        }],
        ..VectorGroup::default()
    }
}

fn triangle_path(triangle: [Point; 3]) -> Path {
    let mut builder = Path::builder();
    let [a, b, c] = triangle.map(|[x, y]| point(x as f32, y as f32));
    builder.begin(a);
    builder.line_to(b);
    builder.line_to(c);
    builder.close();
    builder.build()
}
