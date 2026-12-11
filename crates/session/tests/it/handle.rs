//! Dragging a resize handle of a box.

use starscript_core::Rect;
use starscript_session::Handle;

const RECT: Rect = Rect {
    min: [100.0, 200.0],
    max: [300.0, 400.0],
};

#[test]
fn a_corner_moves_both_sides_and_keeps_the_opposite_corner() {
    let rect = Handle::TopLeft.resize(&RECT, [-10.0, 20.0]);
    assert_eq!((rect.min, rect.max), ([90.0, 220.0], RECT.max));
}

#[test]
fn an_edge_moves_only_its_own_side() {
    let rect = Handle::Bottom.resize(&RECT, [50.0, 30.0]);
    assert_eq!((rect.min, rect.max), (RECT.min, [300.0, 430.0]));
}

#[test]
fn dragging_past_the_opposite_side_flips_the_box() {
    let rect = Handle::Right.resize(&RECT, [-300.0, 0.0]);
    assert_eq!((rect.min, rect.max), ([0.0, 200.0], [100.0, 400.0]));
}
