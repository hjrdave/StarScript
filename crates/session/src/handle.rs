//! The eight resize handles on a box in Canvas units, and what dragging one does to it.

use starscript_core::Rect;

/// The eight resize handles, by position on the box.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Handle {
    /// The top-left corner.
    TopLeft,
    /// The middle of the top edge.
    Top,
    /// The top-right corner.
    TopRight,
    /// The middle of the right edge.
    Right,
    /// The bottom-right corner.
    BottomRight,
    /// The middle of the bottom edge.
    Bottom,
    /// The bottom-left corner.
    BottomLeft,
    /// The middle of the left edge.
    Left,
}

impl Handle {
    /// Every handle, clockwise from the top-left corner.
    pub const ALL: [Handle; 8] = [
        Handle::TopLeft,
        Handle::Top,
        Handle::TopRight,
        Handle::Right,
        Handle::BottomRight,
        Handle::Bottom,
        Handle::BottomLeft,
        Handle::Left,
    ];

    /// Where on the box the handle sits, from (0, 0) top-left to (1, 1) bottom-right.
    pub fn anchor(self) -> [f64; 2] {
        match self {
            Handle::TopLeft => [0.0, 0.0],
            Handle::Top => [0.5, 0.0],
            Handle::TopRight => [1.0, 0.0],
            Handle::Right => [1.0, 0.5],
            Handle::BottomRight => [1.0, 1.0],
            Handle::Bottom => [0.5, 1.0],
            Handle::BottomLeft => [0.0, 1.0],
            Handle::Left => [0.0, 0.5],
        }
    }

    /// `rect` after dragging this handle by `delta` Canvas units, keeping the opposite side or
    /// corner fixed. Dragging past the opposite side flips the box rather than inverting it.
    pub fn resize(self, rect: &Rect, delta: [f64; 2]) -> Rect {
        let [ax, ay] = self.anchor();
        let mut min = rect.min;
        let mut max = rect.max;
        if ax == 0.0 {
            min[0] += delta[0];
        } else if ax == 1.0 {
            max[0] += delta[0];
        }
        if ay == 0.0 {
            min[1] += delta[1];
        } else if ay == 1.0 {
            max[1] += delta[1];
        }
        Rect {
            min: [min[0].min(max[0]), min[1].min(max[1])],
            max: [min[0].max(max[0]), min[1].max(max[1])],
        }
    }
}
