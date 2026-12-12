use starscript_core::{Canvas, DistanceUnit, Scale};
use starscript_render::{CanvasScene, View};

use super::{Gpu, assert_matches_golden, gpu, pixel, render};

/// A small Canvas fitted with a margin, so the image shows the area off the Canvas, the Canvas edge
/// and the ocean texture.
fn backdrop_scene() -> (CanvasScene, View) {
    let scene = CanvasScene::new(&Canvas::new(800, 600, Scale::new(1.0, DistanceUnit::Miles)));
    // 0.4 px per unit puts the Canvas edges exactly on pixel boundaries: 320x240 at (16, 12).
    let view = View {
        origin: [-40.0, -30.0],
        zoom: 0.4,
        size: [352, 264],
    };
    (scene, view)
}

#[test]
fn ocean_backdrop() {
    let Some(gpu) = gpu() else { return };
    let (scene, view) = backdrop_scene();
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let image = render(headless, &scene, &view);
    // Smoke checks that hold on any adapter: off-Canvas outside, water inside.
    assert_eq!(pixel(&image, 4, 4), [0x1c, 0x1c, 0x1f, 0xff]);
    let inside = pixel(&image, 176, 132);
    assert!(
        inside[2] > inside[0],
        "the Canvas is water-colored: {inside:?}"
    );
    if let Gpu::Software(_) = gpu {
        assert_matches_golden("ocean_backdrop", &image);
    }
}

#[test]
fn flat_background_is_one_color_and_follows_the_map() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let mut canvas = Canvas::new(800, 600, Scale::new(1.0, DistanceUnit::Miles));
    canvas.background.water = starscript_core::Color::rgb(0xe0, 0xc8, 0x90);
    canvas.background.texture.strength = 0.0;
    let scene = CanvasScene::new(&canvas);
    let (_, view) = backdrop_scene();
    let image = render(headless, &scene, &view);
    for (x, y) in [(40, 40), (176, 132), (300, 200)] {
        assert_eq!(
            pixel(&image, x, y),
            [0xe0, 0xc8, 0x90, 0xff],
            "at ({x}, {y})"
        );
    }
}

/// A vignette tints the corners towards its color and leaves the middle alone, grain
/// speckles a flat background and stains darken some of it. Neither changes the default background (format 1.28).
#[test]
fn paper_grain_and_vignette() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let flat = || {
        let mut canvas = Canvas::new(800, 600, Scale::new(1.0, DistanceUnit::Miles));
        canvas.background.water = starscript_core::Color::rgb(0xe0, 0xd4, 0xbc);
        canvas.background.texture.strength = 0.0;
        canvas
    };
    let (_, view) = backdrop_scene();
    let middle = (176, 132);
    let corner = (18, 14);

    let mut canvas = flat();
    canvas.background.texture.vignette = 1.0;
    canvas.background.texture.vignette_color = starscript_core::Color::rgb(0xa0, 0x60, 0x20);
    canvas.background.texture.vignette_width = 0.3;
    let image = render(headless, &CanvasScene::new(&canvas), &view);
    assert_eq!(pixel(&image, middle.0, middle.1), [0xe0, 0xd4, 0xbc, 0xff]);
    let tinted = pixel(&image, corner.0, corner.1);
    assert!(
        tinted[2] < 0xa0 && tinted[0] > tinted[2] + 0x30,
        "the corner is tinted brown: {tinted:?}"
    );

    let mut canvas = flat();
    canvas.background.texture.grain = 0.5;
    let image = render(headless, &CanvasScene::new(&canvas), &view);
    let row: Vec<[u8; 4]> = (100..140).map(|x| pixel(&image, x, 132)).collect();
    assert!(
        row.iter().any(|p| *p != row[0]),
        "grain speckles a flat background"
    );

    // Stains darken some of a flat background and never lighten it.
    let mut canvas = flat();
    canvas.background.texture.stains = 1.0;
    let image = render(headless, &CanvasScene::new(&canvas), &view);
    let plain = [0xe0, 0xd4, 0xbc, 0xff];
    let inside = (16..336).flat_map(|x| (12..252).map(move |y| (x, y)));
    let darker = inside
        .map(|(x, y)| pixel(&image, x, y))
        .inspect(|p| assert!(p[0] <= plain[0] && p[2] <= plain[2], "lightened: {p:?}"))
        .filter(|p| *p != plain)
        .count();
    assert!(darker > 0, "some stain shows");
}

/// The background's seed picks the sheet: the same settings on another seed draw different
/// mottling, grain and stains (format 1.30).
#[test]
fn another_seed_draws_another_sheet() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let (_, view) = backdrop_scene();
    let sheet = |seed| {
        let mut canvas = Canvas::new(800, 600, Scale::new(1.0, DistanceUnit::Miles));
        let texture = &mut canvas.background.texture;
        texture.grain = 0.3;
        texture.stains = 1.0;
        texture.seed = seed;
        render(headless, &CanvasScene::new(&canvas), &view)
    };
    let (a, b) = (sheet(0), sheet(1));
    let row = |image: &_| (0..336).map(|x| pixel(image, x, 132)).collect::<Vec<_>>();
    assert_ne!(row(&a), row(&b));
    assert_eq!(
        row(&a),
        row(&sheet(0)),
        "a seed always draws the same sheet"
    );
}

/// The paper style draws the paper color in the middle and burns towards the edge color in
/// the corners, more than at the middle of an edge (format 1.29).
#[test]
fn paper_style_burns_the_corners() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let mut canvas = Canvas::new(4096, 3072, Scale::new(1.0, DistanceUnit::Miles));
    let background = &mut canvas.background;
    background.water = starscript_core::Color::rgb(0xe5, 0xdd, 0xc8);
    let texture = &mut background.texture;
    texture.style = starscript_core::BackgroundStyle::Paper;
    texture.grain = 0.5;
    texture.grain_size = 2.5;
    texture.vignette = 0.95;
    texture.vignette_color = starscript_core::Color::rgb(0xcf, 0xa6, 0x76);
    texture.vignette_width = 0.32;
    texture.stains = 0.6;
    let scene = CanvasScene::new(&canvas);
    let view = View::whole_canvas(scene.canvas_size, 512);
    let image = render(headless, &scene, &view);
    // The mean of a 16-pixel square around a point, so grain and washes average out.
    let mean = |cx: u32, cy: u32| {
        let mut sum = [0u32; 3];
        for y in cy - 8..cy + 8 {
            for x in cx - 8..cx + 8 {
                let p = pixel(&image, x, y);
                for c in 0..3 {
                    sum[c] += u32::from(p[c]);
                }
            }
        }
        sum.map(|v| v / 256)
    };
    let middle = mean(256, 192);
    let edge = mean(256, 10);
    let corner = mean(10, 10);
    assert!(
        middle[0] > 0xc8 && middle[2] > 0xa8,
        "a pale middle: {middle:?}"
    );
    assert!(
        edge[2] + 6 < middle[2],
        "the edge is darker: {edge:?} {middle:?}"
    );
    assert!(
        corner[2] + 6 < edge[2],
        "the corner is darker still: {corner:?} {edge:?}"
    );
    assert!(
        corner[0] > corner[2] + 0x30,
        "the corner is a warm brown: {corner:?}"
    );
}

#[test]
fn whole_canvas_preview_shows_no_off_canvas() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let scene = CanvasScene::new(&Canvas::new(
        4096,
        3072,
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    let view = View::whole_canvas(scene.canvas_size, 512);
    let image = render(headless, &scene, &view);
    assert_eq!([image.width, image.height], [512, 384]);
    for (x, y) in [(0, 0), (511, 0), (0, 383), (511, 383)] {
        let corner = pixel(&image, x, y);
        assert!(
            corner[2] > corner[0],
            "corner ({x}, {y}) is water, not off-Canvas: {corner:?}"
        );
    }
}
