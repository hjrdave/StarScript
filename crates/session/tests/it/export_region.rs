//! The Export Region maths: drawing, moving and resizing the custom export rectangle.

use starscript_core::Rect;
use starscript_session::Handle;
use starscript_session::export::region::{RegionDrag, is_usable};

const CANVAS: [f64; 2] = [1000.0, 800.0];
const RECT: Rect = Rect {
    min: [100.0, 200.0],
    max: [300.0, 400.0],
};

#[test]
fn drawing_normalises_any_direction() {
    let drag = RegionDrag::Draw {
        anchor: [300.0, 400.0],
    };
    assert_eq!(drag.rect([100.0, 200.0], CANVAS), RECT);
}

#[test]
fn drawing_stops_at_the_canvas_edge() {
    let drag = RegionDrag::Draw {
        anchor: [900.0, 700.0],
    };
    let rect = drag.rect([1500.0, 900.0], CANVAS);
    assert_eq!(rect.min, [900.0, 700.0]);
    assert_eq!(rect.max, CANVAS);
    let outside = RegionDrag::Draw {
        anchor: [-50.0, -50.0],
    };
    assert_eq!(outside.rect([10.0, 10.0], CANVAS).min, [0.0, 0.0]);
}

#[test]
fn moving_keeps_the_size_and_stops_at_the_edge() {
    let drag = RegionDrag::Move {
        start: [150.0, 250.0],
        original: RECT,
    };
    let rect = drag.rect([160.0, 240.0], CANVAS);
    assert_eq!((rect.width(), rect.height()), (200.0, 200.0));
    assert_eq!(rect.min, [110.0, 190.0]);
    let far = drag.rect([5000.0, -5000.0], CANVAS);
    assert_eq!(far.max[0], 1000.0);
    assert_eq!(far.min[1], 0.0);
    assert_eq!((far.width(), far.height()), (200.0, 200.0));
}

#[test]
fn resizing_keeps_the_opposite_corner_and_stays_inside() {
    let drag = RegionDrag::Resize {
        handle: Handle::BottomRight,
        start: [300.0, 400.0],
        original: RECT,
    };
    let rect = drag.rect([350.0, 450.0], CANVAS);
    assert_eq!(rect.min, RECT.min);
    assert_eq!(rect.max, [350.0, 450.0]);
    assert_eq!(drag.rect([9999.0, 9999.0], CANVAS).max, CANVAS);
    let edge = RegionDrag::Resize {
        handle: Handle::Left,
        start: [100.0, 300.0],
        original: RECT,
    };
    let rect = edge.rect([-40.0, 999.0], CANVAS);
    assert_eq!((rect.min, rect.max), ([0.0, 200.0], [300.0, 400.0]));
}

#[test]
fn resizing_past_the_opposite_side_flips() {
    let drag = RegionDrag::Resize {
        handle: Handle::Left,
        start: [100.0, 300.0],
        original: RECT,
    };
    let rect = drag.rect([400.0, 300.0], CANVAS);
    assert_eq!((rect.min[0], rect.max[0]), (300.0, 400.0));
}

#[test]
fn tiny_regions_are_not_usable() {
    assert!(is_usable(&RECT));
    let sliver = Rect {
        min: [0.0, 0.0],
        max: [0.5, 100.0],
    };
    assert!(!is_usable(&sliver));
}
