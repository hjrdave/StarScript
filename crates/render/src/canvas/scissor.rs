//! Scissoring a board's members to the board's rectangle.

use super::CanvasScene;
use crate::vector::Placement;
use crate::view::View;

/// Keeps Objects that belong to a board inside it by scissoring their draws to the board's
/// rectangle in target pixels. Objects off the boards draw across the whole target.
pub(super) struct Scissor {
    /// The Canvas, then the Artboards: each rectangle as `[x, y, width, height]` clamped to
    /// the target; `None` when none of it is in view.
    boards: Vec<Option<[u32; 4]>>,
    size: [u32; 2],
    off_canvas_objects: bool,
    /// The kind of draw the pass is currently set up for.
    current: Option<Placement>,
}

impl Scissor {
    pub(super) fn new(scene: &CanvasScene, view: &View) -> Self {
        let size = view.size.map(|v| v.max(1));
        let pixel = |axis: usize, canvas: f64| (canvas - view.origin[axis]) * view.zoom;
        let clamp = |axis: usize, v: f64| v.round().clamp(0.0, f64::from(size[axis])) as u32;
        let rect = |origin: [f64; 2], extent: [f64; 2]| {
            let min = [0, 1].map(|axis| clamp(axis, pixel(axis, origin[axis])));
            let max = [0, 1].map(|axis| clamp(axis, pixel(axis, origin[axis] + extent[axis])));
            (max[0] > min[0] && max[1] > min[1]).then_some([
                min[0],
                min[1],
                max[0] - min[0],
                max[1] - min[1],
            ])
        };
        let boards = std::iter::once(rect(scene.canvas_origin, scene.canvas_size))
            .chain(
                scene
                    .art_boards
                    .iter()
                    .map(|board| rect(board.origin, board.size)),
            )
            .collect();
        Self {
            boards,
            size,
            off_canvas_objects: scene.off_canvas_objects,
            current: None,
        }
    }

    /// The rectangle clipping `placement`: `None` for Objects off the boards. The inner
    /// `None` is a board with none of it in view; a board the scene lacks counts as that.
    fn rect(&self, placement: Placement) -> Option<Option<[u32; 4]>> {
        match placement {
            Placement::OffCanvas => None,
            Placement::Canvas => Some(self.boards[0]),
            Placement::Board(index) => Some(self.boards.get(index + 1).copied().flatten()),
        }
    }

    /// Sets the scissor for a draw of an Object off the boards or of a board's member, and
    /// says whether the draw can show anything.
    pub(super) fn set(&mut self, pass: &mut wgpu::RenderPass<'_>, placement: Placement) -> bool {
        let rect = self.rect(placement);
        if self.current != Some(placement) {
            self.current = Some(placement);
            match rect.flatten() {
                Some([x, y, w, h]) => pass.set_scissor_rect(x, y, w, h),
                None => pass.set_scissor_rect(0, 0, self.size[0], self.size[1]),
            }
        }
        match rect {
            None => self.off_canvas_objects,
            Some(rect) => rect.is_some(),
        }
    }
}
