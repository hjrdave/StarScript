//! Vector fills and strokes behind a trait, so the renderer can be swapped (ADR 0001).

mod cache;
mod chunk;
mod renderer;
mod resident;

use std::sync::Arc;

use lyon::path::Path;
use starscript_core::{FillStyle, Id};

pub use lyon::tessellation::FillRule;

use crate::color::Color;

pub use cache::{TessellationCache, TessellationRebuild};
pub(crate) use renderer::LyonRenderer;
pub(crate) use resident::APPLY_BUDGET;

/// Where an Object is drawn and which edge clips it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Placement {
    /// A member of the Canvas, clipped at its edge.
    #[default]
    Canvas,
    /// A member of the Art board at this place among the scene's Art boards
    /// ([`CanvasScene::art_boards`](crate::CanvasScene::art_boards)), clipped at its edge. A
    /// scene without that Art board (export) leaves the Object out.
    Board(usize),
    /// Off every board: drawn in full around them, and left out of export.
    OffCanvas,
}

/// How far a stroke's mesh may be narrowed (ADR 0021): a stroke is tessellated at the top `W`
/// of its width range, and that mesh draws any width from `W / WIDTH_RANGE` to `W`. Narrowing a
/// lyon mesh draws what a fresh tessellation draws, and widening it does not. Measured in
/// #692: up to 2 a narrowed mesh leaves no more gaps than a fresh one, and at 3 and 4 it
/// starts to leave more.
pub(crate) const WIDTH_RANGE: f32 = 2.0;

/// The width a stroke drawn at `width` is tessellated at: the top of its range, the smallest
/// power of [`WIDTH_RANGE`] that is at least `width`. A width that is not positive and finite
/// is tessellated as it is.
pub(crate) fn tessellated_width(width: f32) -> f32 {
    if !(width > 0.0 && width.is_finite()) {
        return width;
    }
    let top = WIDTH_RANGE.powf((width.log2() / WIDTH_RANGE.log2()).ceil());
    // Rounding in the logarithm never leaves the top below the width.
    if top < width { top * WIDTH_RANGE } else { top }
}

/// How a path is painted.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Paint {
    Fill(FillRule),
    /// A stroke centred on the path, `width` Canvas units across, with round joins and caps.
    Stroke {
        width: f32,
    },
    /// A fill like [`Paint::Fill`] whose strength runs evenly between the path's points: each
    /// point's one attribute, from 0 to 1, scales the shape's colour there. Inner shade and
    /// Outer glow fill the land or water between two rings so, each ring's points at its
    /// strength, which makes one smooth gradient (ADR 0023).
    Shaded(FillRule),
}

/// One painted path in Canvas units.
#[derive(Clone, Debug)]
pub struct VectorShape {
    /// Shared, so a group is cheap to copy when part of the content is replaced.
    pub path: Arc<Path>,
    pub color: Color,
    pub paint: Paint,
    /// Grain and mottle over a fill; strokes have none.
    pub style: FillStyle,
}

impl Paint {
    /// Whether the two paints give the same mesh: the same fill, or strokes whose widths are
    /// tessellated at the same width. The width a stroke is drawn at is not part of its mesh.
    fn meshes_like(self, other: Self) -> bool {
        match (self, other) {
            (Paint::Stroke { width: a }, Paint::Stroke { width: b }) => {
                tessellated_width(a).to_bits() == tessellated_width(b).to_bits()
            }
            _ => self == other,
        }
    }
}

impl VectorShape {
    /// Whether the two shapes give the same mesh, though their strokes may be drawn at
    /// different widths.
    fn meshes_like(&self, other: &Self) -> bool {
        self.color == other.color
            && self.paint.meshes_like(other.paint)
            && self.style == other.style
            && self.same_path(other)
    }

    /// Whether the two shapes have the same path, and for a shaded fill the same strengths.
    fn same_path(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.path, &other.path)
            || match self.paint {
                Paint::Shaded(_) => self
                    .path
                    .iter_with_attributes()
                    .eq(other.path.iter_with_attributes()),
                _ => self.path.iter().eq(other.path.iter()),
            }
    }

    /// The width it is drawn at, if it is a stroke.
    fn stroke_width(&self) -> Option<f32> {
        match self.paint {
            Paint::Stroke { width } => Some(width),
            Paint::Fill(_) | Paint::Shaded(_) => None,
        }
    }
}

impl PartialEq for VectorShape {
    fn eq(&self, other: &Self) -> bool {
        self.color == other.color
            && self.paint == other.paint
            && self.style == other.style
            // A Path never changes once built, so the same Arc is the same path. Unchanged
            // Objects keep their Arcs between frames, which keeps the tessellation cache's
            // lookup from walking every point of every path (#662).
            && self.same_path(other)
    }
}

/// Shapes painted as one, such as a Label's fill and its halo. Every sample takes the colour
/// of the first shape in the group that covers it, so the group never blends with itself:
/// a translucent stroke doesn't darken where it overlaps itself, and a halo listed after the
/// fill shows only around it.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct VectorGroup {
    pub shapes: Vec<VectorShape>,
    /// A Shore effect (ripples or inner shading), which a frame drawn mid-gesture skips.
    pub effect: bool,
    /// The Object the group draws, whose tessellation is cached as a whole. A Clip mask's
    /// groups name the Landmass or Lake whose outline they fill. Groups of no Object (the
    /// backdrop) are tessellated afresh every time.
    pub object: Option<ObjectRef>,
    /// Which board's edge clips the group, or none: an Object off the boards shows in full
    /// around them, and is left out of export.
    pub placement: Placement,
    /// How far the group's meshes are moved, in Canvas units, when they are drawn. Its paths
    /// stay where they were tessellated, so a moved Object keeps its cached meshes. Zero
    /// unless the group is drawn away from its paths.
    pub offset: [f32; 2],
}

/// An Object at the version its groups were built from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ObjectRef {
    pub id: Id,
    pub version: u64,
}

impl VectorGroup {
    pub fn fill(path: impl Into<Arc<Path>>, color: Color, rule: FillRule) -> Self {
        Self {
            shapes: vec![VectorShape {
                path: path.into(),
                color,
                paint: Paint::Fill(rule),
                style: FillStyle::FLAT,
            }],
            effect: false,
            object: None,
            placement: Placement::Canvas,
            offset: [0.0, 0.0],
        }
    }

    /// Marks the group as drawing `object`.
    pub fn of_object(mut self, object: ObjectRef) -> Self {
        self.object = Some(object);
        self
    }

    /// Draws the group's fills with `style`.
    pub fn with_style(mut self, style: FillStyle) -> Self {
        for shape in &mut self.shapes {
            shape.style = style.clone();
        }
        self
    }

    /// Marks the group as a Shore effect.
    pub fn with_effect(mut self) -> Self {
        self.effect = true;
        self
    }

    /// Draws the group's meshes moved by `offset`, in Canvas units.
    pub fn with_offset(mut self, offset: [f32; 2]) -> Self {
        self.offset = offset;
        self
    }

    /// Whether the two groups give the same mesh: the same shapes, painted alike, though their
    /// strokes may be drawn at different widths within one range (ADR 0021). The offset is
    /// not part of the mesh: it moves the mesh when it is drawn.
    pub(crate) fn meshes_like(&self, other: &Self) -> bool {
        self.effect == other.effect
            && self.shapes.len() == other.shapes.len()
            && self
                .shapes
                .iter()
                .zip(&other.shapes)
                .all(|(a, b)| a.meshes_like(b))
    }

    /// The width each of the group's strokes is drawn at, in order.
    pub(crate) fn stroke_widths(&self) -> impl Iterator<Item = f32> + '_ {
        self.shapes.iter().filter_map(VectorShape::stroke_width)
    }

    /// Whether drawing the group's triangles plainly could cover a sample twice. Fill
    /// tessellation never overlaps itself; strokes and stacked shapes do.
    fn may_overlap(&self) -> bool {
        match self.shapes.as_slice() {
            [] => false,
            [shape] => matches!(shape.paint, Paint::Stroke { .. }),
            _ => true,
        }
    }
}

/// What a frame draws of the groups: those that reach `bounds`, and Shore effects only if
/// `effects`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DrawFilter {
    /// The visible Canvas area as `[min_x, min_y, max_x, max_y]`.
    pub bounds: [f32; 4],
    pub effects: bool,
}

impl DrawFilter {
    pub(crate) fn everything() -> Self {
        Self {
            bounds: [f32::MIN, f32::MIN, f32::MAX, f32::MAX],
            effects: true,
        }
    }
}

/// Whether two `[min_x, min_y, max_x, max_y]` boxes overlap.
pub(crate) fn overlaps(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

#[cfg(test)]
mod tests {
    use super::*;
    use lyon::math::point;

    fn shape(x: f32) -> VectorShape {
        let mut builder = Path::builder();
        builder.begin(point(x, 0.0));
        builder.line_to(point(x + 10.0, 0.0));
        builder.line_to(point(x + 10.0, 10.0));
        builder.close();
        VectorGroup::fill(builder.build(), Color::rgb(1, 2, 3), FillRule::NonZero)
            .shapes
            .remove(0)
    }

    #[test]
    fn shapes_sharing_a_path_are_equal_unless_another_field_differs() {
        let a = shape(0.0);
        let mut b = a.clone();
        assert!(Arc::ptr_eq(&a.path, &b.path));
        assert_eq!(a, b);
        b.color = Color::rgb(9, 9, 9);
        assert_ne!(a, b, "the colour still counts when the path is shared");
    }

    #[test]
    fn a_stroke_is_tessellated_at_the_top_of_its_width_range() {
        for (width, top) in [
            (1.0, 1.0),
            (1.5, 2.0),
            (2.0, 2.0),
            (2.01, 4.0),
            (3.0, 4.0),
            (21.0, 32.0),
            (0.3, 0.5),
        ] {
            assert_eq!(tessellated_width(width), top, "{width}");
        }
        for width in (1..2000).map(|i| i as f32 * 0.037) {
            let top = tessellated_width(width);
            assert!(top >= width && top / WIDTH_RANGE < width, "{width} → {top}");
        }
        assert_eq!(tessellated_width(0.0), 0.0);
        assert!(tessellated_width(f32::NAN).is_nan());
    }

    #[test]
    fn strokes_in_one_width_range_mesh_alike() {
        let stroke = |width| VectorShape {
            paint: Paint::Stroke { width },
            ..shape(0.0)
        };
        let group = |width| VectorGroup {
            shapes: vec![shape(0.0), stroke(width)],
            ..VectorGroup::default()
        };
        assert!(group(2.5).meshes_like(&group(4.0)));
        assert_ne!(group(2.5), group(4.0), "they still differ as groups");
        assert!(!group(2.0).meshes_like(&group(2.5)), "another range");
        assert!(!group(3.0).meshes_like(&group(3.0).with_effect()));
        assert_eq!(group(3.0).stroke_widths().collect::<Vec<_>>(), [3.0]);
    }

    #[test]
    fn groups_moved_apart_mesh_alike_but_differ() {
        let group = VectorGroup {
            shapes: vec![shape(0.0)],
            ..VectorGroup::default()
        };
        let moved = group.clone().with_offset([3.0, -4.0]);
        assert!(group.meshes_like(&moved));
        assert!(moved.meshes_like(&group));
        assert_ne!(group, moved, "the offset still counts as a group");
        assert_eq!(group.offset, [0.0, 0.0]);
    }

    #[test]
    fn shapes_with_separate_paths_compare_the_points() {
        assert_eq!(shape(0.0), shape(0.0));
        assert_ne!(shape(0.0), shape(1.0));
    }
}
