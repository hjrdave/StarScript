//! Scale bars (ADR 0036): each style with each numbers setting, upright and turned.

use starscript_core::{
    Canvas, Color, Command, DistanceUnit, Id, Map, Scale, ScaleBar, ScaleBarLabels, ScaleBarStyle,
};
use starscript_render::View;

use super::{Gpu, assert_matches_golden, gpu, render, scene_of};

const SIZE: [u32; 2] = [900, 600];

/// One column per style (Blocks, Ticks, Double line) and one row per numbers setting (None,
/// Ends, each Division), upright in the top half and turned 20° in the bottom half.
fn map() -> Map {
    let mut map = Map::new(Canvas::new(
        SIZE[0],
        SIZE[1],
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    let styles = [
        ScaleBarStyle::Blocks,
        ScaleBarStyle::Ticks,
        ScaleBarStyle::DoubleLine,
    ];
    let labels = [
        ScaleBarLabels::None,
        ScaleBarLabels::Ends,
        ScaleBarLabels::Divisions,
    ];
    for (half, rotation) in [0.0, -20.0].into_iter().enumerate() {
        for (row, &labels) in labels.iter().enumerate() {
            for (col, &style) in styles.iter().enumerate() {
                let x = 40.0 + 300.0 * col as f64;
                let y = 70.0 + 100.0 * row as f64 + 300.0 * half as f64;
                let bar = ScaleBar {
                    rotation,
                    divisions: 4,
                    subdivisions: 2,
                    style,
                    color: Color::rgb(0x40, 0x20, 0x10),
                    fill: Color::rgb(0xf4, 0xe8, 0xc8),
                    thickness: 2.0,
                    height: 14.0,
                    labels,
                    text_size: 18.0,
                    ..ScaleBar::new([x, y], 200.0, DistanceUnit::Miles)
                };
                map.execute(&Command::CreateScaleBar {
                    id: Id::new(),
                    parent: None,
                    index: None,
                    scale_bar: Box::new(bar),
                })
                .expect("the Command applies");
            }
        }
    }
    map
}

#[test]
fn scale_bar_styles_and_numbers() {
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
        assert_matches_golden("scale_bar_styles_and_numbers", &image);
    }
}
