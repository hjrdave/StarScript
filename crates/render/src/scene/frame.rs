//! The Frame around the Canvas (ADR 0041): its margin and band, drawn over every Object.

use std::sync::Arc;

use lyon::math::point;
use lyon::path::Path;
use starscript_core::{Frame, FramePiece, Id, Map, Rect};

use crate::color::Color;
use crate::vector::{FillRule, ObjectRef, VectorGroup};

/// The Frame's groups, kept while the Frame and the Canvas stay the same, so its meshes stay
/// cached.
pub(super) struct FrameCache {
    /// The id the Frame's groups are cached under.
    id: Id,
    version: u64,
    built: Option<(FrameKey, Vec<VectorGroup>)>,
}

/// What the Frame's groups are built from.
#[derive(PartialEq)]
struct FrameKey {
    frame: Frame,
    canvas: Rect,
    water: Color,
}

impl Default for FrameCache {
    fn default() -> Self {
        Self {
            id: Id::new(),
            version: 0,
            built: None,
        }
    }
}

impl FrameCache {
    /// The groups that draw `map`'s Frame: the margin, then each piece of the band. None when
    /// it has no Frame, or its band doesn't fit the Canvas.
    pub(super) fn groups(&mut self, map: &Map) -> Vec<VectorGroup> {
        let Some(frame) = map.frame() else {
            self.built = None;
            return Vec::new();
        };
        let canvas = map.canvas();
        let key = FrameKey {
            frame: frame.clone(),
            canvas: canvas.rect(),
            water: canvas.background.water,
        };
        if let Some((built, groups)) = &self.built
            && *built == key
        {
            return groups.clone();
        }
        self.version += 1;
        let object = ObjectRef {
            id: self.id,
            version: self.version,
        };
        let groups: Vec<VectorGroup> = frame
            .geometry(canvas)
            .map(|geometry| {
                geometry
                    .margin
                    .iter()
                    .chain(&geometry.band)
                    .map(|piece| group(piece).of_object(object))
                    .collect()
            })
            .unwrap_or_default();
        self.built = Some((key, groups.clone()));
        groups
    }
}

/// One piece as a group of its own, so pieces of one color never blend with themselves.
fn group(piece: &FramePiece) -> VectorGroup {
    let mut builder = Path::builder();
    for ring in &piece.rings {
        let mut points = ring.iter().map(|&[x, y]| point(x as f32, y as f32));
        let Some(first) = points.next() else {
            continue;
        };
        builder.begin(first);
        for p in points {
            builder.line_to(p);
        }
        builder.close();
    }
    VectorGroup::fill(Arc::new(builder.build()), piece.color, FillRule::NonZero)
}
