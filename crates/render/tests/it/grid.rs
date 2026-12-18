//! A Canvas export holds the Grid, whole or in tiles, and a hidden Grid doesn't export.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use std::convert::Infallible;

use starscript_core::{
    Canvas, Color, Command, DistanceUnit, ExportSettings, Grid, GridShape, Map, RoughnessCache,
    Scale, SizeMode,
};
use starscript_render::{
    CanvasRenderer, Fonts, GpuCapabilities, Headless, MapScene, RgbaImage, TiledExport,
};

use crate::common::{gpu, is, pixel};

const WATER: Color = Color::rgb(0x20, 0x60, 0xa0);
const LINE: Color = Color::rgb(0x10, 0x10, 0x10);

/// Flat water 200 across with a square Grid of 50-unit cells centered on the Canvas, its lines
/// 6 units wide at x and y = 25, 75, 125 and 175.
fn map(shown: bool) -> Map {
    let mut canvas = Canvas::new(200, 200, Scale::new(1.0, DistanceUnit::Miles));
    canvas.background.water = WATER;
    canvas.background.texture.strength = 0.0;
    let mut map = Map::new(canvas);
    let grid = Grid {
        color: LINE,
        thickness: 6.0,
        opacity: 1.0,
        shown,
        ..Grid::new(GridShape::Square, 50.0)
    };
    map.execute(&Command::SetGrid {
        grid: Some(Box::new(Grid {
            origin: [100.0, 100.0],
            ..grid
        })),
    })
    .expect("the Command applies");
    map
}

fn export(headless: &Headless, map: &Map, max_tile_side: Option<u32>) -> RgbaImage {
    let mut renderer = CanvasRenderer::new(
        &headless.device,
        GpuCapabilities::query(&headless.adapter, &headless.device),
    );
    let settings = ExportSettings {
        size: SizeMode::Width { pixels: 200 },
        ..Default::default()
    };
    let mut pixels = Vec::new();
    // The scene's view is the editor's: an export draws the whole Grid whatever it is.
    let mut scene = MapScene::new(Fonts::bundled());
    scene.set_view(Some(starscript_core::Rect {
        min: [0.0, 0.0],
        max: [30.0, 30.0],
    }));
    let size = TiledExport {
        device: &headless.device,
        queue: &headless.queue,
        renderer: &mut renderer,
        scene: &mut scene,
        map,
        roughness: &mut RoughnessCache::new(),
        settings: &settings,
        max_tile_side,
    }
    .run(
        |_| {},
        |row| {
            pixels.extend_from_slice(row);
            Ok::<_, Infallible>(())
        },
    )
    .expect("the export renders");
    RgbaImage {
        width: size.width,
        height: size.height,
        pixels,
    }
}

#[test]
fn the_canvas_export_shows_the_grid_whole_and_in_tiles() {
    let Some(headless) = gpu() else { return };
    let map = map(true);
    for tiles in [None, Some(128)] {
        let image = export(&headless, &map, tiles);
        for (x, y) in [(25, 50), (175, 150), (100, 75), (150, 175)] {
            assert!(
                is(pixel(&image, x, y), LINE),
                "a line at {x}, {y}, tiles {tiles:?}"
            );
        }
        assert!(is(pixel(&image, 50, 50), WATER), "a cell, tiles {tiles:?}");
    }
}

#[test]
fn a_hidden_grid_does_not_export() {
    let Some(headless) = gpu() else { return };
    let image = export(&headless, &map(false), None);
    for (x, y) in [(25, 50), (175, 150), (50, 50)] {
        assert!(is(pixel(&image, x, y), WATER), "{x}, {y}");
    }
}
