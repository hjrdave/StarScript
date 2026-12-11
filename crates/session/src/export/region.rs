//! The maths behind the Export Region tool: drawing, moving and resizing the custom export
//! rectangle, kept in Canvas units and free of any window so it can be tested headlessly.
//! The outline itself is an editor overlay and never part of an export.

use starscript_core::Rect;

use crate::handle::Handle;

/// The smallest side, in Canvas units, a region may have. A smaller drag is dropped.
pub const MIN_SIDE: f64 = 1.0;

/// What a pointer drag on the region is doing.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum RegionDrag {
    /// Drawing a new rectangle from the point where the button went down.
    Draw {
        /// Where the button went down.
        anchor: [f64; 2],
    },
    /// Moving the rectangle as it was when the drag began.
    Move {
        /// Where the button went down.
        start: [f64; 2],
        /// The region when the drag began.
        original: Rect,
    },
    /// Dragging a handle of the rectangle as it was when the drag began.
    Resize {
        /// The handle being dragged.
        handle: Handle,
        /// Where the button went down.
        start: [f64; 2],
        /// The region when the drag began.
        original: Rect,
    },
}

impl RegionDrag {
    /// The region with the pointer at `pointer`, kept inside the Canvas of `canvas` size.
    /// Every frame works from where the drag began, so nothing drifts.
    pub fn rect(&self, pointer: [f64; 2], canvas: [f64; 2]) -> Rect {
        match *self {
            RegionDrag::Draw { anchor } => {
                let a = clamp_point(anchor, canvas);
                let b = clamp_point(pointer, canvas);
                Rect {
                    min: [a[0].min(b[0]), a[1].min(b[1])],
                    max: [a[0].max(b[0]), a[1].max(b[1])],
                }
            }
            RegionDrag::Move { start, original } => moved(
                &original,
                [pointer[0] - start[0], pointer[1] - start[1]],
                canvas,
            ),
            RegionDrag::Resize {
                handle,
                start,
                original,
            } => resized(
                &original,
                handle,
                [pointer[0] - start[0], pointer[1] - start[1]],
                canvas,
            ),
        }
    }
}

fn clamp_point(point: [f64; 2], canvas: [f64; 2]) -> [f64; 2] {
    [
        point[0].clamp(0.0, canvas[0]),
        point[1].clamp(0.0, canvas[1]),
    ]
}

/// `rect` moved by `delta`, stopping at the Canvas edges rather than changing size.
pub fn moved(rect: &Rect, delta: [f64; 2], canvas: [f64; 2]) -> Rect {
    let shift = |axis: usize| {
        let low = -rect.min[axis];
        let high = canvas[axis] - rect.max[axis];
        // A rectangle larger than the Canvas has no room to move.
        if low > high {
            0.0
        } else {
            delta[axis].clamp(low, high)
        }
    };
    let (dx, dy) = (shift(0), shift(1));
    Rect {
        min: [rect.min[0] + dx, rect.min[1] + dy],
        max: [rect.max[0] + dx, rect.max[1] + dy],
    }
}

/// `rect` with `handle` dragged by `delta`, kept inside the Canvas. Dragging past the
/// opposite side flips the rectangle.
pub fn resized(rect: &Rect, handle: Handle, delta: [f64; 2], canvas: [f64; 2]) -> Rect {
    let rect = handle.resize(rect, delta);
    Rect {
        min: clamp_point(rect.min, canvas),
        max: clamp_point(rect.max, canvas),
    }
}

/// Whether the region is big enough to keep.
pub fn is_usable(rect: &Rect) -> bool {
    rect.width() >= MIN_SIDE && rect.height() >= MIN_SIDE
}
