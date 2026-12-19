//! Paths (ADR 0033): each Path style's pattern at two widths, on an open curved Path, one with
//! a straight segment, and a closed one.

use starscript_core::{
    Canvas, Color, Command, DistanceUnit, Id, Map, Path, PathPattern, PathPoint, PathStyle, Scale,
};
use starscript_render::View;

use super::{Gpu, assert_matches_golden, gpu, render, scene_of};

const SIZE: [u32; 2] = [900, 800];

/// The three Paths of a row, with the row's top-left at (`x`, `y`): an open curve, an open
/// Path whose middle segment is straight, and a closed loop.
fn shapes(x: f64, y: f64) -> [Path; 3] {
    let at = |dx: f64, dy: f64| [x + dx, y + dy];
    [
        Path::new(vec![
            PathPoint::new(at(20.0, 60.0)),
            PathPoint::new(at(90.0, 10.0)),
            PathPoint::new(at(170.0, 70.0)),
            PathPoint::new(at(250.0, 20.0)),
        ]),
        Path::new(vec![
            PathPoint::new(at(320.0, 70.0)),
            PathPoint::new(at(370.0, 20.0)),
            PathPoint::straight(at(480.0, 60.0)),
            PathPoint::new(at(560.0, 15.0)),
        ]),
        Path::new(vec![
            PathPoint::new(at(640.0, 45.0)),
            PathPoint::new(at(730.0, 10.0)),
            PathPoint::new(at(850.0, 40.0)),
            PathPoint::new(at(740.0, 80.0)),
        ])
        .with_closed(true),
    ]
}

/// One row per pattern (Solid, Dashed, Dotted, Double) at width 3, then the same at width 8.
fn map() -> Map {
    let mut map = Map::new(Canvas::new(
        SIZE[0],
        SIZE[1],
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    let patterns = [
        PathPattern::Solid,
        PathPattern::Dashed,
        PathPattern::Dotted,
        PathPattern::Double,
    ];
    let rows = [3.0, 8.0]
        .into_iter()
        .flat_map(|width| patterns.map(|pattern| (pattern, width)));
    for (row, (pattern, width)) in rows.enumerate() {
        let style = PathStyle {
            pattern,
            width,
            color: Color::rgb(0x5a, 0x3d, 0x24),
            ..PathStyle::default()
        };
        for path in shapes(0.0, 100.0 * row as f64) {
            map.execute(&Command::CreatePath {
                id: Id::new(),
                parent: None,
                index: None,
                path: Box::new(path.with_style(style.clone())),
            })
            .expect("the Command applies");
        }
    }
    map
}

#[test]
fn path_patterns_and_widths() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let map = map();
    let scene = scene_of(&map);
    let image = render(
        headless,
        &scene,
        &View::whole_canvas(scene.canvas_size, SIZE[0]),
    );
    assert_eq!([image.width, image.height], SIZE);
    if let Gpu::Software(_) = gpu {
        assert_matches_golden("path_patterns_and_widths", &image);
    }
}
