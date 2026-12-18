//! The Grid (ADR 0042): square, pointy hex and flat hex cells, rotated and with an offset
//! origin, at each Draws place over land, Stamps and a Label.

use starscript_core::{
    Canvas, Color, Command, DistanceUnit, FillStyle, Grid, GridDraws, GridShape, Id, Label, Map,
    MultiPolygon, Polygon, Scale, ShoreKind, ShoreStyle,
};
use starscript_render::{
    CanvasRenderer, GpuCapabilities, Headless, RgbaImage, View, render_to_image,
};

use super::{Gpu, assert_matches_golden, gpu, scene_of, stamp, test_sprites};

const TILE: [u32; 2] = [240, 160];

/// A Landmass, a Group of Stamps over it and a Label over those, with a Grid of `shape` drawn
/// at `draws`.
fn map(shape: GridShape, draws: GridDraws) -> Map {
    let mut map = Map::new(Canvas::new(
        TILE[0],
        TILE[1],
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    let trees = Id::new();
    let commands = [
        Command::SetDefaultShore {
            kind: ShoreKind::Landmass,
            shore: ShoreStyle::plain(),
        },
        Command::SetDefaultFillStyle {
            style: FillStyle::FLAT,
        },
        Command::CreateLandmass {
            id: Id::new(),
            parent: None,
            index: None,
            geometry: MultiPolygon(vec![Polygon {
                exterior: vec![[30.0, 20.0], [210.0, 30.0], [200.0, 140.0], [40.0, 130.0]],
                holes: Vec::new(),
            }]),
            fill: None,
        },
        Command::CreateEmptyGroup {
            id: trees,
            parent: None,
            index: None,
            name: "Trees".into(),
        },
        Command::CreateLabel {
            id: Id::new(),
            parent: None,
            index: None,
            label: Box::new(Label {
                text: "Thule".into(),
                position: [120.0, 120.0],
                size: Some(36.0),
                ..Label::default()
            }),
        },
        Command::SetGrid {
            grid: Some(Box::new(Grid {
                origin: [7.0, 11.0],
                rotation: 15.0,
                color: Color::rgb(0x90, 0x10, 0x10),
                thickness: 2.0,
                opacity: 1.0,
                draws,
                ..Grid::new(shape, 28.0)
            })),
        },
    ];
    for command in commands {
        map.execute(&command).expect("the Command applies");
    }
    for (asset, at) in [
        ("test-pack/mountain-1", [80.0, 70.0]),
        ("test-pack/tree", [150.0, 60.0]),
    ] {
        let mut placed = stamp(asset, at);
        placed.scale = 1.5;
        map.execute(&Command::CreateStamp {
            id: Id::new(),
            parent: Some(trees),
            index: None,
            stamp: Box::new(placed),
        })
        .expect("the Command applies");
    }
    map
}

fn render_tile(headless: &Headless, map: &Map) -> RgbaImage {
    let canvas = scene_of(map);
    let view = View::whole_canvas(canvas.canvas_size, TILE[0]);
    let mut renderer = CanvasRenderer::new(
        &headless.device,
        GpuCapabilities::query(&headless.adapter, &headless.device),
    );
    renderer.set_sprites(test_sprites());
    render_to_image(
        &headless.device,
        &headless.queue,
        &mut renderer,
        &canvas,
        &view,
    )
    .expect("the readback succeeds")
}

/// One row per shape (square, pointy hex, flat hex) and one column per Draws place (under
/// Stamps, under Labels, over everything).
#[test]
fn grid_shapes_at_each_draws_place() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let shapes = [GridShape::Square, GridShape::PointyHex, GridShape::FlatHex];
    let places = [
        GridDraws::UnderStamps,
        GridDraws::UnderLabels,
        GridDraws::OverEverything,
    ];
    let (width, height) = (TILE[0] * 3, TILE[1] * 3);
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    for (row, &shape) in shapes.iter().enumerate() {
        for (col, &draws) in places.iter().enumerate() {
            let tile = render_tile(headless, &map(shape, draws));
            assert_eq!([tile.width, tile.height], TILE);
            for y in 0..TILE[1] {
                let from = (y * TILE[0] * 4) as usize;
                let to =
                    ((((row as u32) * TILE[1] + y) * width + col as u32 * TILE[0]) * 4) as usize;
                pixels[to..to + (TILE[0] * 4) as usize]
                    .copy_from_slice(&tile.pixels[from..from + (TILE[0] * 4) as usize]);
            }
        }
    }
    let image = RgbaImage {
        width,
        height,
        pixels,
    };
    if let Gpu::Software(_) = gpu {
        assert_matches_golden("grid_shapes_at_each_draws_place", &image);
    }
}
