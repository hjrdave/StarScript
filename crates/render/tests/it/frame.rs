//! The Frame draws over every Object on the Canvas, its margin hides what lies under it, and a
//! Canvas export holds it. Software adapters render these exactly enough to compare flat colors.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use std::convert::Infallible;

use starscript_core::{
    Canvas, Color, Command, DistanceUnit, ExportSettings, FillStyle, Frame, FrameMargin,
    FrameStyle, Id, Map, MultiPolygon, Polygon, RoughnessCache, Scale, ShoreKind, ShoreStyle,
    SizeMode,
};
use starscript_render::Fonts;
use starscript_render::{
    CanvasRenderer, GpuCapabilities, Headless, MapScene, RgbaImage, TiledExport,
};

use crate::common::{gpu, is, pixel};

const LAND: Color = Color::rgb(0xc8, 0xb4, 0x7c);
const WATER: Color = Color::rgb(0x20, 0x60, 0xa0);
const BAND: Color = Color::rgb(0x3b, 0x24, 0x12);
const MARGIN: Color = Color::rgb(0xf0, 0xe0, 0xc0);

/// A Canvas of flat water 200 wide, covered edge to edge by a flat Landmass, with a Line Frame
/// whose band runs from 20 to 30 in from each edge.
fn map(margin: FrameMargin) -> Map {
    let mut canvas = Canvas::new(200, 200, Scale::new(1.0, DistanceUnit::Miles));
    canvas.background.water = WATER;
    canvas.background.texture.strength = 0.0;
    let mut map = Map::new(canvas);
    let frame = Frame {
        inset: 20.0,
        width: 10.0,
        style: FrameStyle::Line,
        color: BAND,
        margin,
        ..Frame::default()
    };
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
                exterior: vec![
                    [-10.0, -10.0],
                    [210.0, -10.0],
                    [210.0, 210.0],
                    [-10.0, 210.0],
                ],
                holes: Vec::new(),
            }]),
            fill: Some(LAND),
        },
        Command::SetFrame {
            frame: Some(Box::new(frame)),
        },
    ];
    for command in commands {
        map.execute(&command).expect("the Command applies");
    }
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
    let size = TiledExport {
        device: &headless.device,
        queue: &headless.queue,
        renderer: &mut renderer,
        scene: &mut MapScene::new(Fonts::bundled()),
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
fn the_band_and_its_margin_draw_over_the_land() {
    let Some(headless) = gpu() else { return };
    let map = map(FrameMargin::Color { color: MARGIN });
    for tiles in [None, Some(128)] {
        let image = export(&headless, &map, tiles);
        assert!(
            is(pixel(&image, 25, 100), BAND),
            "the band, tiles {tiles:?}"
        );
        assert!(
            is(pixel(&image, 100, 174), BAND),
            "the band, tiles {tiles:?}"
        );
        assert!(
            is(pixel(&image, 5, 100), MARGIN),
            "the margin, tiles {tiles:?}"
        );
        assert!(is(pixel(&image, 100, 100), LAND), "inside, tiles {tiles:?}");
    }
}

#[test]
fn the_default_margin_is_the_water_color() {
    let Some(headless) = gpu() else { return };
    let image = export(&headless, &map(FrameMargin::Background), None);
    assert!(is(pixel(&image, 5, 100), WATER));
    assert!(is(pixel(&image, 25, 100), BAND));
}

#[test]
fn with_no_margin_the_land_shows_outside_the_band() {
    let Some(headless) = gpu() else { return };
    let image = export(&headless, &map(FrameMargin::None), None);
    assert!(is(pixel(&image, 5, 100), LAND));
    assert!(is(pixel(&image, 25, 100), BAND));
}

#[test]
fn removing_the_frame_shows_the_land_again() {
    let Some(headless) = gpu() else { return };
    let mut map = map(FrameMargin::Background);
    map.execute(&Command::SetFrame { frame: None })
        .expect("the Command applies");
    let image = export(&headless, &map, None);
    assert!(is(pixel(&image, 5, 100), LAND));
    assert!(is(pixel(&image, 25, 100), LAND));
}
