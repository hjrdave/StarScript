//! Windroses (ADR 0035): stars of each point count with solid and dashed rhumb lines, and an
//! Asset rose drawn as a Stamp of the same Asset would be.

use starscript_core::{
    Canvas, Color, Command, DistanceUnit, FillStyle, Id, Map, MultiPolygon, PathPattern, Polygon,
    RhumbLines, RoseStyle, Scale, ShoreKind, ShoreStyle, Windrose,
};
use starscript_render::{
    CanvasRenderer, GpuCapabilities, Headless, RgbaImage, View, render_to_image,
};

use super::{Gpu, assert_matches_golden, gpu, mismatch, scene_of, stamp, test_sprites, to_image};

/// A Map with a Landmass under `windroses`.
fn map_with(size: [u32; 2], windroses: Vec<Windrose>) -> Map {
    let mut map = Map::new(Canvas::new(
        size[0],
        size[1],
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    map.execute(&Command::SetDefaultShore {
        kind: ShoreKind::Landmass,
        shore: ShoreStyle::plain(),
    })
    .expect("a valid Shore style");
    map.execute(&Command::SetDefaultFillStyle {
        style: FillStyle::FLAT,
    })
    .expect("a valid Fill style");
    map.execute(&Command::CreateLandmass {
        id: Id::new(),
        parent: None,
        index: None,
        geometry: MultiPolygon(vec![Polygon {
            exterior: vec![[40.0, 30.0], [300.0, 50.0], [280.0, 260.0], [60.0, 240.0]],
            holes: Vec::new(),
        }]),
        fill: None,
    })
    .expect("the Command applies");
    for windrose in windroses {
        map.execute(&Command::CreateWindrose {
            id: Id::new(),
            parent: None,
            index: None,
            windrose: Box::new(windrose),
        })
        .expect("the Command applies");
    }
    map
}

fn render(headless: &Headless, map: &Map, width: u32) -> RgbaImage {
    let canvas = scene_of(map);
    let view = View::whole_canvas(canvas.canvas_size, width);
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

/// A 4, 8, 16 and 32 point star, each turned a little, two with solid rhumb lines and two with
/// dashed ones in other colors and counts, and a small one centered near the top-right corner
/// of the Canvas, whose lines still reach the far edges.
#[test]
fn windrose_stars_and_rhumb_lines() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let dashed = |color: Color, count: Option<u32>| RhumbLines {
        color,
        count,
        thickness: 1.5,
        opacity: 0.8,
        pattern: PathPattern::Dashed,
        ..RhumbLines::default()
    };
    let windroses = vec![
        Windrose {
            rotation: 10.0,
            ..Windrose::new([90.0, 90.0], 50.0, 4)
        },
        Windrose {
            rotation: -15.0,
            rhumb_lines: RhumbLines {
                length: Some(120.0),
                ..RhumbLines::default()
            },
            ..Windrose::new([270.0, 90.0], 55.0, 8)
        },
        Windrose {
            rotation: 22.5,
            rose: RoseStyle::Star {
                light: Color::rgb(0xff, 0xf0, 0xc0),
                dark: Color::rgb(0x80, 0x20, 0x20),
            },
            rhumb_lines: dashed(Color::rgb(0x80, 0x20, 0x20), Some(16)),
            ..Windrose::new([90.0, 240.0], 60.0, 16)
        },
        Windrose {
            rotation: 5.0,
            rhumb_lines: dashed(Color::rgb(0x20, 0x40, 0x90), None),
            ..Windrose::new([250.0, 240.0], 65.0, 32)
        },
        Windrose::new([345.0, 15.0], 20.0, 8),
    ];
    let image = render(headless, &map_with([360, 320], windroses), 720);
    if let Gpu::Software(_) = gpu {
        assert_matches_golden("windrose_stars_and_rhumb_lines", &image);
    }
}

/// An Asset rose, turned, draws as the Stamp of that Asset centered on the Windrose, turned
/// alike and scaled so its larger side spans twice the Windrose's size.
#[test]
fn an_asset_rose_draws_like_a_stamp_of_the_same_asset() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let asset = "test-pack/mountain-1";
    let (center, size, rotation) = ([180.0, 160.0], 70.0, 30.0);
    let windrose = Windrose {
        rotation,
        rose: RoseStyle::Asset {
            asset: asset.parse().expect("a valid reference"),
        },
        rhumb_lines: RhumbLines {
            shown: false,
            ..RhumbLines::default()
        },
        ..Windrose::new(center, size, 8)
    };
    let rose = render(headless, &map_with([360, 320], vec![windrose]), 720);

    let shape = test_sprites()
        .shape(&asset.parse().expect("a valid reference"))
        .expect("the test pack has the Asset");
    let [width, height] = shape.size;
    let scale = 2.0 * size / width.max(height);
    // The Anchor, from the art's middle, scaled and turned clockwise.
    let [dx, dy] = [
        (shape.anchor[0] - 0.5) * width * scale,
        (shape.anchor[1] - 0.5) * height * scale,
    ];
    let (sin, cos) = f64::to_radians(rotation).sin_cos();
    let mut placed = stamp(
        asset,
        [
            center[0] + dx * cos - dy * sin,
            center[1] + dx * sin + dy * cos,
        ],
    );
    placed.scale = scale;
    placed.rotation = rotation;
    let mut map = map_with([360, 320], Vec::new());
    map.execute(&Command::CreateStamp {
        id: Id::new(),
        parent: None,
        index: None,
        stamp: Box::new(placed),
    })
    .expect("the Command applies");
    let as_stamp = render(headless, &map, 720);
    assert_eq!(mismatch(&to_image(&as_stamp), &rose), None);
    assert!(
        rose.pixels != render(headless, &map_with([360, 320], Vec::new()), 720).pixels,
        "the rose draws something"
    );
}
