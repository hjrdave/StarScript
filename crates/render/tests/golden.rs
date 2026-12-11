//! Golden-image tests (ADR 0008).
//!
//! On a software adapter (lavapipe on Linux, WARP on Windows) renders are compared with PNGs in
//! `tests/golden/`, allowing a per-channel tolerance and a cap on the share of pixels that
//! differ. With only a hardware adapter, as on macOS, each test is a render smoke test instead.
//!
//! - `STARSCRIPT_GOLDEN_UPDATE=1` rewrites each golden PNG that is missing or no longer matches the
//!   current render, and prints which. A PNG that still matches is left untouched.
//! - `STARSCRIPT_REQUIRE_SOFTWARE_GPU=1` fails instead of falling back when there is no software
//!   adapter. CI's `golden (Linux lavapipe)` job sets it.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use std::path::PathBuf;

use starscript_core::asset::{ArtFormat, PackSource, read_pack};
use starscript_core::scatter::Terrain;
use starscript_core::{
    Align, CLASSIC_GLOW_FALLOFF, Canvas, Color, Command, DistanceUnit, FillStyle, FontFace, Id,
    Label, LabelStyle, LabelStyles, Lake, Landmass, Map, MultiPolygon, Node, ObjectKind, Polygon,
    River, RiverPoint, Roughness, RoughnessCache, Scale, ShoreGlow, ShoreKind, ShoreLines,
    ShoreOutline, ShoreRipples, ShoreShading, ShoreStyle, ending_at_shore, starting_at_shore,
};
use starscript_render::atlas::{Atlas, AtlasEntry, MIN_PAGE_SIZE};
use starscript_render::raster::{Art, Raster};
use starscript_render::{
    CanvasRenderer, CanvasScene, Fonts, GpuCapabilities, Headless, MapScene, RgbaImage, View,
    read_texture, render_to_image,
};

/// Largest allowed difference in any channel before a pixel counts as differing.
const CHANNEL_TOLERANCE: u8 = 3;
/// Largest allowed share of differing pixels.
const MAX_DIFFERING: f64 = 0.005;

enum Gpu {
    /// Reproducible pixels: compare with the golden image.
    Software(Headless),
    /// Real GPU only: render and sanity-check, but don't compare.
    Hardware(Headless),
}

fn gpu() -> Option<Gpu> {
    match Headless::new(true) {
        Ok(gpu) => return Some(Gpu::Software(gpu)),
        Err(err) if env_flag("STARSCRIPT_REQUIRE_SOFTWARE_GPU") => {
            panic!("STARSCRIPT_REQUIRE_SOFTWARE_GPU is set but {err}");
        }
        Err(_) => {}
    }
    match Headless::new(false) {
        Ok(gpu) => Some(Gpu::Hardware(gpu)),
        Err(err) => {
            eprintln!("skipping render test: {err}");
            None
        }
    }
}

/// Set and non-empty, so CI can pass an empty value to mean off.
fn env_flag(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|value| !value.is_empty())
}

fn render(headless: &Headless, scene: &CanvasScene, view: &View) -> RgbaImage {
    let capabilities = GpuCapabilities::query(&headless.adapter, &headless.device);
    eprintln!(
        "adapter: {} ({:?}, {:?}), MSAA {}x",
        capabilities.info.name,
        capabilities.info.backend,
        capabilities.info.device_type,
        capabilities.msaa_samples
    );
    let mut renderer = CanvasRenderer::new(&headless.device, capabilities);
    render_to_image(
        &headless.device,
        &headless.queue,
        &mut renderer,
        scene,
        view,
    )
    .expect("the readback succeeds")
}

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("{name}.png"))
}

/// Compares a render with the golden image, or with `STARSCRIPT_GOLDEN_UPDATE` rewrites the golden
/// image, but only one that is missing or no longer matches: a software adapter's output varies
/// by a few pixels within the tolerance, and rewriting every image would show that noise as a
/// change.
fn assert_matches_golden(name: &str, actual: &RgbaImage) {
    let path = golden_path(name);
    let mismatch = match image::open(&path) {
        Ok(expected) => mismatch(&expected.into_rgba8(), actual),
        Err(err) => Some(format!("{}: {err}", path.display())),
    };
    let Some(why) = mismatch else { return };
    if env_flag("STARSCRIPT_GOLDEN_UPDATE") {
        save(&path, actual).expect("golden image writes");
        eprintln!("rewrote golden image {name}: {why}");
        return;
    }
    let failed = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.actual.png"));
    let _ = save(&failed, actual);
    panic!(
        "{name}: {why}; actual render saved to {}; run with STARSCRIPT_GOLDEN_UPDATE=1 to rewrite it",
        failed.display()
    );
}

/// Why `actual` doesn't match `expected` within the tolerance, or `None` when it does.
fn mismatch(expected: &image::RgbaImage, actual: &RgbaImage) -> Option<String> {
    if (expected.width(), expected.height()) != (actual.width, actual.height) {
        return Some(format!(
            "size {}x{} differs from the golden image's {}x{}",
            actual.width,
            actual.height,
            expected.width(),
            expected.height()
        ));
    }
    let differing = expected
        .as_raw()
        .chunks(4)
        .zip(actual.pixels.chunks(4))
        .filter(|(e, a)| {
            e.iter()
                .zip(a.iter())
                .any(|(e, a)| e.abs_diff(*a) > CHANNEL_TOLERANCE)
        })
        .count();
    let share = differing as f64 / f64::from(actual.width * actual.height);
    (share > MAX_DIFFERING).then(|| {
        format!(
            "{:.3}% of pixels differ (limit {:.3}%)",
            share * 100.0,
            MAX_DIFFERING * 100.0
        )
    })
}

fn save(path: &std::path::Path, image: &RgbaImage) -> image::ImageResult<()> {
    image::save_buffer(
        path,
        &image.pixels,
        image.width,
        image.height,
        image::ExtendedColorType::Rgba8,
    )
}

/// A `width` x `height` image of one color, for the comparison tests.
fn solid(width: u32, height: u32, rgba: [u8; 4]) -> RgbaImage {
    RgbaImage {
        width,
        height,
        pixels: rgba.repeat((width * height) as usize),
    }
}

fn to_image(image: &RgbaImage) -> image::RgbaImage {
    image::RgbaImage::from_raw(image.width, image.height, image.pixels.clone()).unwrap()
}

#[test]
fn noise_within_the_tolerance_matches_so_an_update_leaves_the_image_alone() {
    let golden = solid(100, 100, [10, 20, 30, 255]);
    let mut noisy = golden.clone();
    // Every pixel off by the full channel tolerance, and a few just under the pixel cap.
    for byte in noisy.pixels.iter_mut().step_by(4) {
        *byte += CHANNEL_TOLERANCE;
    }
    for pixel in 0..(100.0 * 100.0 * MAX_DIFFERING) as usize {
        noisy.pixels[pixel * 4 + 1] = 200;
    }
    assert_eq!(mismatch(&to_image(&golden), &noisy), None);
}

#[test]
fn a_real_change_or_a_new_size_is_a_mismatch() {
    let golden = to_image(&solid(100, 100, [10, 20, 30, 255]));
    let changed = solid(100, 100, [200, 20, 30, 255]);
    let why = mismatch(&golden, &changed).unwrap();
    assert!(why.contains("100.000% of pixels differ"), "{why}");
    let resized = solid(50, 100, [10, 20, 30, 255]);
    let why = mismatch(&golden, &resized).unwrap();
    assert!(why.contains("size 50x100"), "{why}");
}

fn pixel(image: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * image.width + x) * 4) as usize;
    image.pixels[i..i + 4].try_into().unwrap()
}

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

/// The Map built by `core`'s `land_and_water` Command script: an island with a hole and an
/// islet, plus a Lake listed beneath the island in the tree.
/// Everything `map` draws, as the editor and export build it.
fn scene_of(map: &Map) -> CanvasScene {
    let content = MapScene::new(Fonts::bundled()).content(map, &mut RoughnessCache::new());
    CanvasScene::new(map.canvas()).with_content(content)
}

fn land_and_water() -> Map {
    let text = include_str!("../../core/tests/it/scripts/land_and_water.json");
    let script: serde_json::Value = serde_json::from_str(text).expect("the script is JSON");
    let mut map = Map::new(Canvas::new(
        1000,
        1000,
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    for step in script["steps"].as_array().expect("steps") {
        let command: Command =
            serde_json::from_value(step["step"].clone()).expect("every step is a Command");
        map.execute(&command).expect("the script's Commands apply");
    }
    // These scenes predate Shore and Fill styles: draw them as bare flat fills.
    for kind in [ShoreKind::Landmass, ShoreKind::Lake] {
        map.execute(&Command::SetDefaultShore {
            kind,
            shore: ShoreStyle::plain(),
        })
        .expect("a valid Shore style");
    }
    map.execute(&Command::SetDefaultFillStyle {
        style: FillStyle::FLAT,
    })
    .expect("a valid Fill style");
    // And with the opaque blue Lakes had before the flat Lake look (issue 947).
    let lakes = lakes_of(&map);
    map.execute(&Command::SetFill {
        ids: lakes,
        fill: Lake::DEEP_FILL,
    })
    .expect("a valid fill");
    map
}

/// Every Lake of `map`.
fn lakes_of(map: &Map) -> Vec<Id> {
    map.draw_order()
        .into_iter()
        .filter(|&id| matches!(map.node(id), Some(Node::Object(o)) if matches!(o.kind, ObjectKind::Lake(_))))
        .collect()
}

/// 0.4 px per unit: the 1000-unit Canvas is 400 px at (16, 16).
fn land_and_water_view() -> View {
    View {
        origin: [-40.0, -40.0],
        zoom: 0.4,
        size: [432, 432],
    }
}

#[test]
fn island_with_a_hole_and_a_lake() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let scene = scene_of(&land_and_water());
    let view = land_and_water_view();
    let image = render(headless, &scene, &view);
    let at = |x: f64, y: f64| pixel(&image, (16.0 + x * 0.4) as u32, (16.0 + y * 0.4) as u32);
    let near = |actual: [u8; 4], expected: starscript_core::Color| {
        let expected = [expected.r, expected.g, expected.b, expected.a];
        actual.iter().zip(expected).all(|(a, e)| a.abs_diff(e) <= 2)
    };
    assert!(near(at(450.0, 650.0), Landmass::DEFAULT_FILL), "land");
    assert!(
        near(at(600.0, 400.0), Lake::DEEP_FILL),
        "the Lake draws above the land"
    );
    assert!(near(at(860.0, 850.0), Landmass::DEFAULT_FILL), "the islet");
    for (x, y) in [(320.0, 560.0), (50.0, 50.0)] {
        let water = at(x, y);
        assert!(water[2] > water[0], "ocean at ({x}, {y}): {water:?}");
    }
    if let Gpu::Software(_) = gpu {
        assert_matches_golden("island_with_a_hole_and_a_lake", &image);
    }
}

/// A Landmass with a Lake, two Rivers tapering into the Lake, one out to sea and one out of the
/// Lake to the coast, all with the default Shore styles.
fn rivers() -> Map {
    let mut map = Map::new(Canvas::new(
        1000,
        1000,
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    let group = Id::new();
    let run = |map: &mut Map, command: Command| {
        map.execute(&command).expect("the Command applies");
    };
    run(
        &mut map,
        Command::CreateEmptyGroup {
            id: group,
            parent: None,
            index: None,
            name: "Land".into(),
        },
    );
    let square = |points: &[[f64; 2]]| {
        MultiPolygon(vec![Polygon {
            exterior: points.to_vec(),
            holes: Vec::new(),
        }])
    };
    run(
        &mut map,
        Command::CreateLandmass {
            id: Id::new(),
            parent: Some(group),
            index: None,
            geometry: square(&[[80.0, 60.0], [920.0, 100.0], [880.0, 760.0], [120.0, 900.0]]),
            fill: None,
        },
    );
    run(
        &mut map,
        Command::CreateLake {
            id: Id::new(),
            parent: Some(group),
            index: None,
            geometry: square(&[
                [560.0, 420.0],
                [760.0, 400.0],
                [800.0, 560.0],
                [600.0, 600.0],
            ]),
            // The fill and look this scene was drawn with, before the flat Lake look (issue 947).
            fill: Some(Lake::DEEP_FILL),
        },
    );
    run(
        &mut map,
        Command::SetDefaultShore {
            kind: ShoreKind::Lake,
            shore: deep_lake(),
        },
    );
    // Each path runs on into the water, and is cut at the shore as the River tool does; one
    // that starts in the Lake begins at its shore with an open source.
    let terrain = Terrain::of(&map, &mut RoughnessCache::new());
    let river = |path: &[RiverPoint], seed| {
        let path = ending_at_shore(path, &terrain);
        let start = starting_at_shore(&path, &terrain);
        River::new(start.clone().unwrap_or(path))
            .with_seed(seed)
            .with_open_source(start.is_some())
    };
    let from_the_west = river(
        &[
            RiverPoint::new([180.0, 160.0], 4.0),
            RiverPoint::new([380.0, 300.0], 10.0),
            RiverPoint::new([600.0, 470.0], 22.0),
        ],
        5,
    );
    let from_the_north = river(
        &[
            RiverPoint::new([700.0, 160.0], 5.0),
            RiverPoint::new([640.0, 300.0], 9.0),
            RiverPoint::new([620.0, 460.0], 14.0),
        ],
        2,
    );
    // Starting in the Lake, it reaches land at the Lake's edge and runs out to sea.
    let to_the_sea = river(
        &[
            RiverPoint::new([660.0, 590.0], 12.0),
            RiverPoint::new([560.0, 720.0], 22.0),
            RiverPoint::new([520.0, 900.0], 36.0),
        ],
        11,
    );
    // Starting in the middle of the Lake, it flows out of it across the land to the east coast.
    let out_of_the_lake = river(
        &[
            RiverPoint::new([680.0, 500.0], 14.0),
            RiverPoint::new([790.0, 470.0], 14.0),
            RiverPoint::new([960.0, 380.0], 22.0),
        ],
        7,
    );
    for river in [from_the_west, from_the_north, to_the_sea, out_of_the_lake] {
        run(
            &mut map,
            Command::CreateRiver {
                id: Id::new(),
                parent: Some(group),
                index: None,
                river: Box::new(river),
            },
        );
    }
    pin_gradient_shore(&mut map);
    map
}

/// Sets the Landmass default to the one these scenes were drawn with before Inked became the
/// default (issue 916), so their golden images stay as they are.
fn pin_gradient_shore(map: &mut Map) {
    map.execute(&Command::SetDefaultShore {
        kind: ShoreKind::Landmass,
        shore: ShoreStyle::landmass_gradient(),
    })
    .expect("a valid Shore style");
}

#[test]
fn rivers_taper_and_bend_into_the_water() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let image = render(headless, &scene_of(&rivers()), &land_and_water_view());
    let at = |x: f64, y: f64| pixel(&image, (16.0 + x * 0.4) as u32, (16.0 + y * 0.4) as u32);
    let water = at(380.0, 300.0);
    assert!(
        water[2] > water[0],
        "the River at a point it passes: {water:?}"
    );
    let land = at(300.0, 600.0);
    assert!(land[0] > land[2], "land beside it: {land:?}");
    if let Gpu::Software(_) = gpu {
        assert_matches_golden("rivers", &image);
    }
}

/// A Lake Brush click on Aged land, at the first seed that leaves droplets beside the Lake,
/// in the flat Lake look new Maps have (issue 947).
fn flat_lake_with_droplets() -> Map {
    use starscript_core::land::{LakeShape, lake_region};

    let mut map = Map::new(Canvas::new(
        1000,
        1000,
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    let group = Id::new();
    let run = |map: &mut Map, command: Command| {
        map.execute(&command).expect("the Command applies");
    };
    run(
        &mut map,
        Command::CreateEmptyGroup {
            id: group,
            parent: None,
            index: None,
            name: "Land".into(),
        },
    );
    run(
        &mut map,
        Command::CreateLandmass {
            id: Id::new(),
            parent: Some(group),
            index: None,
            geometry: MultiPolygon(vec![Polygon {
                exterior: vec![[60.0, 60.0], [940.0, 60.0], [940.0, 940.0], [60.0, 940.0]],
                holes: Vec::new(),
            }]),
            fill: None,
        },
    );
    let lake = (0..64)
        .map(|seed| {
            let shape = LakeShape {
                irregularity: 1.0,
                detail: 2,
                seed,
            };
            lake_region(&[[500.0, 500.0]], 220.0, 1.0, shape)
        })
        .find(|lake| lake.0.len() > 1)
        .expect("some seed leaves droplets");
    run(
        &mut map,
        Command::CreateLake {
            id: Id::new(),
            parent: Some(group),
            index: None,
            geometry: lake,
            fill: None,
        },
    );
    map.execute(&Command::SetDefaultFillStyle {
        style: FillStyle::AGED,
    })
    .expect("a valid Fill style");
    map
}

#[test]
fn a_flat_lake_with_droplets_glows_on_the_land_around_it() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let map = flat_lake_with_droplets();
    let image = render(headless, &scene_of(&map), &land_and_water_view());
    let at = |x: f64, y: f64| pixel(&image, (16.0 + x * 0.4) as u32, (16.0 + y * 0.4) as u32);
    let lake = at(500.0, 500.0);
    assert!(
        lake[2] > lake[0],
        "the pale water of the Lake at its middle: {lake:?}"
    );
    let land = at(120.0, 120.0);
    assert!(land[0] > land[2], "land far from the Lake: {land:?}");
    // Only on lavapipe at the Mesa in tests/golden/README.md can its golden image be made.
    if let Gpu::Software(_) = gpu {
        let name = "flat_lake_with_droplets";
        if golden_path(name).exists() || env_flag("STARSCRIPT_GOLDEN_UPDATE") {
            assert_matches_golden(name, &image);
        } else {
            eprintln!("no golden image {name} yet: make it with STARSCRIPT_GOLDEN_UPDATE=1");
        }
    }
}

/// A frame drawn mid-gesture skips ripples and inner shading; the redraw once the gesture
/// stops, on the same renderer, is the fully rendered frame.
#[test]
fn redraw_after_a_gesture_is_fully_rendered() {
    use starscript_render::Quality;

    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let mut map = land_and_water();
    for (kind, shore) in [
        (ShoreKind::Landmass, ShoreStyle::landmass_gradient()),
        // The Lake look this scene was drawn with, before the flat Lake look (issue 947).
        (ShoreKind::Lake, deep_lake()),
    ] {
        map.execute(&Command::SetDefaultShore { kind, shore })
            .expect("a valid Shore style");
    }
    let full = scene_of(&map);
    let gesture = full.clone().with_quality(Quality::Interactive);
    let mut view = land_and_water_view();

    let capabilities = GpuCapabilities::query(&headless.adapter, &headless.device);
    let mut renderer = CanvasRenderer::new(&headless.device, capabilities);
    let mut draw = |scene: &CanvasScene, view: &View| {
        render_to_image(
            &headless.device,
            &headless.queue,
            &mut renderer,
            scene,
            view,
        )
        .expect("the readback succeeds")
    };
    let before = draw(&full, &view);
    // Pan and zoom, drawing at gesture quality, then come back to where the view started.
    for step in 0..4 {
        view.pan([7.0, -3.0]);
        view.zoom_at([200.0, 200.0], if step % 2 == 0 { 1.2 } else { 1.0 / 1.2 });
        draw(&gesture, &view);
    }
    let start = land_and_water_view();
    let during = draw(&gesture, &start);
    let after = draw(&full, &start);
    assert_ne!(
        during.pixels, after.pixels,
        "the gesture frame has no effects"
    );
    assert_eq!(before.pixels, after.pixels, "the redraw is the full frame");
    if let Gpu::Software(_) = gpu {
        assert_matches_golden("shore_effects", &after);
    }
}

#[test]
fn rough_coastlines() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let mut map = land_and_water();
    map.execute(&Command::SetDefaultRoughness {
        roughness: Roughness::new(14.0, 60.0, 3),
    })
    .expect("valid Roughness");
    let scene = scene_of(&map);
    let image = render(headless, &scene, &land_and_water_view());
    let smooth = render(
        headless,
        &scene_of(&land_and_water()),
        &land_and_water_view(),
    );
    assert_ne!(image.pixels, smooth.pixels, "Roughness changes the coast");
    if let Gpu::Software(_) = gpu {
        assert_matches_golden("rough_coastlines", &image);
    }
}

/// The Deep Lake look, dropped as a preset in issue 970: an outline and a wide, pale
/// shallow-water shading, so over `Lake::DEEP_FILL` a Lake is light at its shore.
fn deep_lake() -> ShoreStyle {
    ShoreStyle {
        outline: ShoreOutline {
            width: 1.0,
            color: Color::rgb(0x3a, 0x6a, 0x8a),
        },
        shading: ShoreShading {
            width: 24.0,
            color: Color::rgba(0xa8, 0xd8, 0xea, 0xb0),
            falloff: 0.0,
            bands: 0,
        },
        glow: ShoreGlow::default(),
        ..ShoreStyle::lake_default()
    }
}

/// The Hand drawn look, dropped as a preset in issue 916: pen hatching of many thin, short,
/// tapered water lines close together.
fn hand_drawn() -> ShoreStyle {
    ShoreStyle {
        outline: ShoreOutline {
            width: 1.25,
            color: Color::rgb(0x1e, 0x18, 0x12),
        },
        shading: ShoreShading {
            width: 16.0,
            color: Color::rgba(0x8a, 0x6a, 0x38, 0x60),
            falloff: 0.0,
            bands: 0,
        },
        glow: ShoreGlow {
            width: 9.0,
            color: Color::rgba(0x3c, 0x96, 0x8c, 0x80),
            falloff: CLASSIC_GLOW_FALLOFF,
        },
        lines: ShoreLines {
            spacing: 3.0,
            length: 40.0,
            width: 1.0,
            color: Color::rgba(0x2a, 0x20, 0x16, 0xe0),
            taper: 0.8,
            variation: 0.4,
            length_spread: 0.95,
            seed: 1,
            hug: 0.0,
            wobble: 0.0,
        },
        preset: None,
        ..ShoreStyle::inked()
    }
}

/// The Hand drawn Shore look (a preset until issue 916) on every Landmass: a thin dark
/// outline, dense short tapered water lines, a narrow glow and a soft inner shade, and no wave
/// marks, none of which may cover the middle of the land.
#[test]
fn hand_drawn_shore() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let mut map = land_and_water();
    map.execute(&Command::SetDefaultShore {
        kind: ShoreKind::Landmass,
        shore: hand_drawn(),
    })
    .expect("a valid Shore style");
    let image = render(headless, &scene_of(&map), &land_and_water_view());
    let plain = render(
        headless,
        &scene_of(&land_and_water()),
        &land_and_water_view(),
    );
    assert_ne!(image.pixels, plain.pixels, "the preset draws something");
    let at = |x: f64, y: f64| pixel(&image, (16.0 + x * 0.4) as u32, (16.0 + y * 0.4) as u32);
    assert_eq!(
        at(450.0, 650.0),
        pixel(
            &plain,
            (16.0 + 450.0 * 0.4) as u32,
            (16.0 + 650.0 * 0.4) as u32
        ),
        "the middle of the land is unchanged"
    );
    // The image is not committed until it has been rendered on a software GPU.
    if let Gpu::Software(_) = gpu
        && (env_flag("STARSCRIPT_GOLDEN_UPDATE") || golden_path("hand_drawn_shore").exists())
    {
        assert_matches_golden("hand_drawn_shore", &image);
    }
}

/// The Inked Shore preset, the Landmass default, on every Landmass: a firm dark outline,
/// thick short hatching, a pale glow and a strong inner shade, none of which may cover the
/// middle of the land.
#[test]
fn inked_shore() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let mut map = land_and_water();
    map.execute(&Command::SetDefaultShore {
        kind: ShoreKind::Landmass,
        shore: ShoreStyle::landmass_default(),
    })
    .expect("a valid Shore style");
    let image = render(headless, &scene_of(&map), &land_and_water_view());
    let plain = render(
        headless,
        &scene_of(&land_and_water()),
        &land_and_water_view(),
    );
    assert_ne!(image.pixels, plain.pixels, "the preset draws something");
    let at = |x: f64, y: f64| pixel(&image, (16.0 + x * 0.4) as u32, (16.0 + y * 0.4) as u32);
    assert_eq!(
        at(450.0, 650.0),
        pixel(
            &plain,
            (16.0 + 450.0 * 0.4) as u32,
            (16.0 + 650.0 * 0.4) as u32
        ),
        "the middle of the land is unchanged"
    );
    // The image is not committed until it has been rendered on a software GPU.
    if let Gpu::Software(_) = gpu
        && (env_flag("STARSCRIPT_GOLDEN_UPDATE") || golden_path("inked_shore").exists())
    {
        assert_matches_golden("inked_shore", &image);
    }
}

/// A wide, soft Outer glow and Inner shade fade smoothly: along a row out from the coast, no
/// pixel differs much from its neighbour and the strength never dips, at two zooms (issue 859,
/// ADR 0023). Stepped bands jumped by about 20 levels from one band to the next.
#[test]
fn wide_shore_gradients_have_no_steps() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let mut canvas = Canvas::new(1000, 600, Scale::new(1.0, DistanceUnit::Miles));
    canvas.background.texture.strength = 0.0;
    let mut map = Map::new(canvas);
    let group = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id: group,
        parent: None,
        index: None,
        name: "Land".into(),
    })
    .expect("a Layer");
    let (min, max) = ([300.0, 60.0], [1000.0, 540.0]);
    map.execute(&Command::CreateLandmass {
        id: Id::new(),
        parent: Some(group),
        index: None,
        geometry: MultiPolygon(vec![Polygon {
            exterior: vec![min, [max[0], min[1]], max, [min[0], max[1]]],
            holes: Vec::new(),
        }]),
        fill: None,
    })
    .expect("a Landmass");
    let mut shore = ShoreStyle::plain();
    shore.glow.width = 250.0;
    shore.glow.color = Color::rgba(0xf0, 0xf8, 0xf0, 0xd0);
    shore.glow.falloff = 1.0;
    shore.shading.width = 160.0;
    shore.shading.color = Color::rgba(0x40, 0x30, 0x20, 0xd0);
    shore.shading.falloff = 1.0;
    map.execute(&Command::SetDefaultShore {
        kind: ShoreKind::Landmass,
        shore,
    })
    .expect("a valid Shore style");
    // Flat, so the mottle doesn't read as steps.
    map.execute(&Command::SetDefaultFillStyle {
        style: FillStyle::FLAT,
    })
    .expect("a valid Fill style");
    let scene = scene_of(&map);
    for (zoom, from, to) in [(1.0, 0.0, 600.0), (3.0, 150.0, 450.0)] {
        let view = View {
            origin: [from, 200.0],
            zoom,
            size: [((to - from) * zoom) as u32, 200],
        };
        let image = render(headless, &scene, &view);
        let x_of = |canvas_x: f64| ((canvas_x - from) * zoom) as u32;
        // Clear of the glow's far edge, the coast and the shade's inner edge by a pixel or two.
        let spans = [
            (x_of(55.0f64.max(from)) + 2, x_of(300.0) - 2),
            (x_of(300.0) + 2, x_of(460.0f64.min(to)) - 2),
        ];
        let row = 100;
        let mut steepest = 0;
        for (start, end) in spans {
            for x in start..end {
                let (a, b) = (pixel(&image, x, row), pixel(&image, x + 1, row));
                let step = (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap();
                steepest = steepest.max(step);
                // Lighter towards the coast over the water and away from it over the land:
                // no dips between the rings, beyond a level of rounding.
                assert!(
                    b[0] + 1 >= a[0],
                    "a dip at {x} at zoom {zoom}: {a:?} then {b:?}"
                );
            }
        }
        eprintln!("zoom {zoom}: steepest step {steepest}");
        assert!(steepest <= 4, "a step of {steepest} at zoom {zoom}");
        // The gradient is there: the glow lightens the water near the coast.
        let water = pixel(&image, 0, row);
        let near = pixel(&image, x_of(296.0), row);
        assert!(near[0] > water[0] + 60, "{near:?} against {water:?}");
    }
    if let Gpu::Software(_) = gpu
        && (env_flag("STARSCRIPT_GOLDEN_UPDATE") || golden_path("smooth_shore_gradients").exists())
    {
        let view = View {
            origin: [0.0, 0.0],
            zoom: 0.5,
            size: [500, 300],
        };
        assert_matches_golden("smooth_shore_gradients", &render(headless, &scene, &view));
    }
}

/// Two islands a few ripple-widths apart, in one Group, with ripples but no outline or shading.
/// Ripples draw beneath every fill of the Group, so neither island's ripples may cover the
/// other island: every pixel inside either island is the land color.
#[test]
fn ripples_of_nearby_islands_never_cover_land() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let mut map = Map::new(Canvas::new(400, 200, Scale::new(1.0, DistanceUnit::Miles)));
    let group = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id: group,
        parent: None,
        index: None,
        name: "Land".into(),
    })
    .expect("a Layer");
    let square = |min: [f64; 2], max: [f64; 2]| {
        starscript_core::MultiPolygon(vec![starscript_core::Polygon {
            exterior: vec![min, [max[0], min[1]], max, [min[0], max[1]]],
            holes: Vec::new(),
        }])
    };
    for geometry in [
        square([40.0, 50.0], [160.0, 150.0]),
        square([180.0, 50.0], [300.0, 150.0]),
    ] {
        map.execute(&Command::CreateLandmass {
            id: Id::new(),
            parent: Some(group),
            index: None,
            geometry,
            fill: None,
        })
        .expect("a Landmass");
    }
    let ripples = ShoreRipples {
        count: 4,
        spacing: 10.0,
        width: 3.0,
        color: starscript_core::Color::rgb(255, 255, 255),
        fade: 0.0,
    };
    map.execute(&Command::SetDefaultShore {
        kind: ShoreKind::Landmass,
        shore: ShoreStyle {
            ripples,
            ..ShoreStyle::plain()
        },
    })
    .expect("a valid Shore style");
    map.execute(&Command::SetDefaultFillStyle {
        style: FillStyle::FLAT,
    })
    .expect("a valid Fill style");

    let scene = scene_of(&map);
    let view = View {
        origin: [0.0, 0.0],
        zoom: 2.0,
        size: [800, 400],
    };
    let image = render(headless, &scene, &view);
    let land = Landmass::DEFAULT_FILL;
    let mut ripple_pixels = 0;
    for y in (60..140).step_by(3) {
        for x in (50..290).step_by(3) {
            let inside = (40..=160).contains(&x) || (180..=300).contains(&x);
            let px = pixel(&image, x * 2, y * 2);
            if inside && !(150..=190).contains(&x) {
                assert!(
                    px[0].abs_diff(land.r) <= 2 && px[1].abs_diff(land.g) <= 2,
                    "land at ({x}, {y}) is {px:?}"
                );
            } else if !inside && px[0] > 200 && px[1] > 200 && px[2] > 200 {
                ripple_pixels += 1;
            }
        }
    }
    // The gap is 20 units wide: ripples from both islands show in it.
    assert!(ripple_pixels > 0, "ripples are drawn over the water");
    let plain = {
        let mut map = map.clone();
        map.execute(&Command::SetDefaultShore {
            kind: ShoreKind::Landmass,
            shore: ShoreStyle::plain(),
        })
        .expect("valid");
        render(headless, &scene_of(&map), &view)
    };
    assert_ne!(image.pixels, plain.pixels, "ripples change the picture");
}

/// Fills a 2048 page with the test pack's art and Silhouettes at many sizes, until the atlas
/// spills onto a second page, and compares the first page with its golden image. The page
/// holds premultiplied pixels, so the golden PNG shows them as stored, not as drawn.
#[test]
fn atlas_page() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let pack_dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/it/packs/test-pack");
    let pack = read_pack(&pack_dir, PackSource::BuiltIn).expect("the test pack loads");
    let mut arts = Vec::new();
    for asset in &pack.assets {
        arts.push(Art::load(&pack.path(&asset.file)).unwrap());
        arts.push(Art::load(&pack.path(asset.silhouette.as_ref().unwrap())).unwrap());
    }

    let mut atlas = Atlas::new(MIN_PAGE_SIZE);
    let mut placed: Vec<(AtlasEntry, Raster)> = Vec::new();
    // Rounds of large to small SVG art, until a round spills onto a second page. Small entries late
    // in that round backfill the first page.
    let widths = [384, 256, 192, 128, 96, 64, 48, 32, 24, 16];
    for round in 0.. {
        for width in widths {
            for art in &arts {
                // PNGs, such as the Silhouettes, have one native size: place each once.
                if art.format() == ArtFormat::Png && (round > 0 || width != widths[0]) {
                    continue;
                }
                // Vary sizes a little between rounds so shelves don't line up exactly.
                let raster = art.rasterise_fit(width + round * 3);
                let entry = atlas
                    .insert(&headless.device, &headless.queue, &raster)
                    .unwrap();
                placed.push((entry, raster));
            }
        }
        if atlas.page_count() > 1 {
            break;
        }
    }
    placed.retain(|(entry, _)| entry.page == 0);
    assert!(atlas.page_count() >= 2);
    eprintln!("{} pages", atlas.page_count());

    let page = read_texture(&headless.device, &headless.queue, atlas.page_texture(0))
        .expect("the readback succeeds");
    assert_eq!([page.width, page.height], [MIN_PAGE_SIZE, MIN_PAGE_SIZE]);
    // Uploads are byte copies, so every entry reads back exactly, on any adapter.
    let mut used = 0u64;
    for (entry, raster) in &placed {
        used += u64::from(entry.rect.width * entry.rect.height);
        for y in 0..raster.height {
            let start = (((entry.rect.y + y) * page.width + entry.rect.x) * 4) as usize;
            let row = (y * raster.width * 4) as usize;
            assert_eq!(
                &page.pixels[start..start + (raster.width * 4) as usize],
                &raster.pixels[row..row + (raster.width * 4) as usize],
                "row {y} of {entry:?}"
            );
        }
    }
    let fill = used as f64 / f64::from(MIN_PAGE_SIZE * MIN_PAGE_SIZE);
    eprintln!(
        "{} entries fill {:.1}% of the page",
        placed.len(),
        fill * 100.0
    );
    assert!(fill > 0.7, "the page is only {:.1}% full", fill * 100.0);
    if let Gpu::Software(_) = gpu {
        assert_matches_golden("atlas_page", &page);
    }
}

/// A Map with one Group holding `labels`, rendered whole at half size.
fn render_labels(headless: &Headless, size: [u32; 2], labels: Vec<Label>) -> RgbaImage {
    let mut map = Map::new(Canvas::new(
        size[0],
        size[1],
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    let group = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id: group,
        parent: None,
        index: None,
        name: "Labels".into(),
    })
    .unwrap();
    for label in labels {
        map.execute(&Command::CreateLabel {
            id: Id::new(),
            parent: Some(group),
            index: None,
            label: Box::new(label),
        })
        .unwrap();
    }
    let mut scene = MapScene::new(Fonts::bundled());
    let canvas = CanvasScene::new(map.canvas())
        .with_content(scene.content(&map, &mut RoughnessCache::new()));
    let view = View::whole_canvas(canvas.canvas_size, size[0].max(size[1]) / 2);
    render(headless, &canvas, &view)
}

fn label(text: &str, family: &str, position: [f64; 2]) -> Label {
    Label {
        text: text.into(),
        position,
        font: Some(FontFace {
            family: family.into(),
            ..FontFace::default()
        }),
        size: Some(64.0),
        ..Label::default()
    }
}

/// Multi-line, letter-spaced, all-caps and haloed Labels, one in each quarter.
#[test]
fn labels() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let multi_line = Label {
        align: Align::Left,
        line_height: Some(1.1),
        ..label(
            "The Sundered\nIsles of\nWestmarch",
            "IM Fell Double Pica",
            [40.0, 200.0],
        )
    };
    let spaced = Label {
        letter_spacing: Some(0.35),
        rotation: -12.0,
        ..label("Spaced Out", "Almendra", [900.0, 200.0])
    };
    let all_caps = Label {
        all_caps: Some(true),
        letter_spacing: Some(0.1),
        font: Some(FontFace {
            family: "Cinzel".into(),
            weight: 700,
            ..FontFace::default()
        }),
        ..label("Kingdom of Thule", "Cinzel", [520.0, 640.0])
    };
    let haloed = Label {
        fill: Some(Color::rgb(0x6b, 0x16, 0x10)),
        halo: Some(starscript_core::Halo {
            width: 5.0,
            color: Color::rgb(0xf4, 0xec, 0xd8),
            ..Default::default()
        }),
        align: Align::Right,
        ..label("Haloed\nRight", "Uncial Antiqua", [1160.0, 560.0])
    };
    let image = render_labels(
        headless,
        [1200, 800],
        vec![multi_line, spaced, all_caps, haloed],
    );
    if let Gpu::Software(_) = gpu {
        assert_matches_golden("labels", &image);
    }
}

/// "Ærendál" in every display family, then Greek that only Noto Serif has, with no
/// missing-glyph boxes.
#[test]
fn label_fallback() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let mut labels: Vec<Label> = starscript_fonts::LABEL_FAMILIES
        .iter()
        .enumerate()
        .map(|(i, family)| label("Ærendál", family, [300.0, 70.0 + 110.0 * i as f64]))
        .collect();
    labels.push(Label {
        size: Some(56.0),
        ..label("Ærendál\nΩμέγα", "Uncial Antiqua", [880.0, 300.0])
    });
    let image = render_labels(headless, [1200, 600], labels);
    if let Gpu::Software(_) = gpu {
        assert_matches_golden("label_fallback", &image);
    }
}

/// A translucent Label looks the same inside its letters with or without a halo: the halo
/// sits only around the fill, and its own overlaps don't build up.
#[test]
fn halos_never_show_through_translucent_fill() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let stem = Label {
        opacity: Some(0.5),
        size: Some(400.0),
        ..label("I", "Noto Serif", [200.0, 200.0])
    };
    let haloed = Label {
        halo: Some(starscript_core::Halo {
            width: 12.0,
            color: Color::rgba(0xff, 0xff, 0xff, 0x80),
            ..Default::default()
        }),
        ..stem.clone()
    };
    let plain = render_labels(headless, [400, 400], vec![stem]);
    let with_halo = render_labels(headless, [400, 400], vec![haloed]);
    // The center of the stem, at half size.
    let (inside, inside_haloed) = (pixel(&plain, 100, 100), pixel(&with_halo, 100, 100));
    for (a, b) in inside.iter().zip(inside_haloed.iter()) {
        assert!(a.abs_diff(*b) <= 2, "{inside:?} vs {inside_haloed:?}");
    }
    // Just outside the stem, the halo shows.
    let beside = |image: &RgbaImage| (60..100).map(|x| pixel(image, x, 100)[0]).max().unwrap();
    assert!(beside(&with_halo) > beside(&plain) + 40);
}

/// Deleting a Label style in use copies its values into the Labels as overrides, so the Map
/// looks exactly the same afterwards.
#[test]
fn deleting_a_style_in_use_changes_nothing_visually() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let mut map = Map::new(Canvas::new(1200, 600, Scale::new(1.0, DistanceUnit::Miles)))
        .with_label_styles(LabelStyles::starter());
    let group = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id: group,
        parent: None,
        index: None,
        name: "Labels".into(),
    })
    .unwrap();
    let styles: Vec<Id> = map.label_styles().iter().map(|s| s.id).collect();
    for (i, style) in styles.iter().enumerate() {
        map.execute(&Command::CreateLabel {
            id: Id::new(),
            parent: Some(group),
            index: None,
            label: Box::new(Label {
                text: "Thule".into(),
                position: [600.0, 70.0 + 110.0 * i as f64],
                style: *style,
                ..Label::default()
            }),
        })
        .unwrap();
    }
    let draw = |map: &Map| {
        let mut scene = MapScene::new(Fonts::bundled());
        let canvas = CanvasScene::new(map.canvas())
            .with_content(scene.content(map, &mut RoughnessCache::new()));
        let view = View::whole_canvas(canvas.canvas_size, 600);
        render(headless, &canvas, &view)
    };
    let before = draw(&map);
    for style in styles
        .into_iter()
        .filter(|id| *id != LabelStyle::DEFAULT_ID)
    {
        map.execute(&Command::DeleteLabelStyle { id: style })
            .unwrap();
    }
    let after = draw(&map);
    assert_eq!(before.pixels, after.pixels);
    if let Gpu::Software(_) = gpu {
        assert_matches_golden("label_styles_deleted", &after);
    }
}

/// A store over the core crate's test pack.
fn test_sprites() -> starscript_render::SpriteStore {
    use starscript_core::asset::{PackLibrary, PackRoots};
    let roots = PackRoots {
        built_in: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/it/packs"),
        user: None,
    };
    let (library, problems) = PackLibrary::load(&roots);
    assert!(problems.is_empty(), "{problems:?}");
    starscript_render::SpriteStore::synchronous(std::sync::Arc::new(library))
}

fn stamp(asset: &str, position: [f64; 2]) -> starscript_core::Stamp {
    starscript_core::Stamp::new(asset.parse().expect("a valid reference"), position)
}

fn render_stamps(headless: &Headless, stamps: Vec<starscript_core::Stamp>) -> RgbaImage {
    render_stamps_sorted(headless, stamps, false)
}

fn render_stamps_sorted(
    headless: &Headless,
    stamps: Vec<starscript_core::Stamp>,
    depth_sort: bool,
) -> RgbaImage {
    let mut map = Map::new(Canvas::new(480, 320, Scale::new(1.0, DistanceUnit::Miles)));
    let group = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id: group,
        parent: None,
        index: None,
        name: "Assets".into(),
    })
    .unwrap();
    if depth_sort {
        map.execute(&Command::SetDepthSort {
            id: group,
            depth_sort,
        })
        .unwrap();
    }
    for stamp in stamps {
        map.execute(&Command::CreateStamp {
            id: Id::new(),
            parent: Some(group),
            index: None,
            stamp: Box::new(stamp),
        })
        .unwrap();
    }
    let canvas = scene_of(&map);
    let view = View::whole_canvas(canvas.canvas_size, 960);
    let capabilities = GpuCapabilities::query(&headless.adapter, &headless.device);
    let mut renderer = CanvasRenderer::new(&headless.device, capabilities);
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

#[test]
fn stamps() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let mut tinted = stamp("test-pack/mountain-2", [380.0, 150.0]);
    tinted.tint = Some(Color::rgb(0xa0, 0x30, 0x20));
    tinted.fill = Some(Color::rgb(0xe8, 0xd8, 0xa8));
    let mut flipped = stamp("test-pack/castle", [90.0, 270.0]);
    flipped.flip = true;
    flipped.scale = 1.5;
    let mut turned = stamp("test-pack/tree", [220.0, 280.0]);
    turned.rotation = 30.0;
    turned.scale = 2.0;
    turned.opacity = 0.6;
    let stamps = vec![
        // The nearer mountain hides the lines of the one behind it.
        stamp("test-pack/mountain-1", [110.0, 120.0]),
        stamp("test-pack/mountain-1", [150.0, 150.0]),
        stamp("test-pack/mountain-2", [250.0, 150.0]),
        tinted,
        flipped,
        turned,
    ];
    let image = render_stamps(headless, stamps);
    if let Gpu::Software(_) = gpu {
        assert_matches_golden("stamps", &image);
    }
}

/// A mountain range placed in random order draws back to front under Depth sort, exactly as
/// the same range placed back to front draws without it.
#[test]
fn depth_sorted_mountain_range() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let range = |order: &[usize]| -> Vec<starscript_core::Stamp> {
        let places = [
            [170.0, 110.0],
            [192.0, 124.0],
            [214.0, 138.0],
            [236.0, 152.0],
            [258.0, 166.0],
            [280.0, 180.0],
        ];
        order
            .iter()
            .map(|&i| stamp("test-pack/mountain-1", places[i]))
            .collect()
    };
    let shuffled = render_stamps_sorted(headless, range(&[3, 0, 5, 2, 4, 1]), true);
    let in_order = render_stamps(headless, range(&[0, 1, 2, 3, 4, 5]));
    let unsorted = render_stamps(headless, range(&[3, 0, 5, 2, 4, 1]));
    assert!(
        shuffled.pixels == in_order.pixels,
        "sorted draws back to front"
    );
    assert!(
        shuffled.pixels != unsorted.pixels,
        "placement order matters without Depth sort"
    );
    if let Gpu::Software(_) = gpu {
        assert_matches_golden("depth_sorted_mountain_range", &shuffled);
    }
}

/// A square of land with a Lake in it, and a Group of Stamps over both, optionally clipped to
/// the land.
fn render_clipped(headless: &Headless, clip: bool, stamps: &[starscript_core::Stamp]) -> RgbaImage {
    use starscript_core::{MultiPolygon, Polygon};
    let square = |min: [f64; 2], max: [f64; 2]| {
        MultiPolygon(vec![Polygon {
            exterior: vec![min, [max[0], min[1]], max, [min[0], max[1]]],
            holes: vec![],
        }])
    };
    let new_empty_group = |map: &mut Map, name: &str| {
        let id = Id::new();
        map.execute(&Command::CreateEmptyGroup {
            id,
            parent: None,
            index: None,
            name: name.into(),
        })
        .unwrap();
        id
    };
    let mut map = Map::new(Canvas::new(480, 320, Scale::new(1.0, DistanceUnit::Miles)));
    let land_group = new_empty_group(&mut map, "Land");
    let land = Id::new();
    map.execute(&Command::CreateLandmass {
        id: land,
        parent: Some(land_group),
        index: None,
        geometry: square([120.0, 60.0], [360.0, 260.0]),
        fill: None,
    })
    .unwrap();
    map.execute(&Command::CreateLake {
        id: Id::new(),
        parent: Some(land_group),
        index: None,
        geometry: square([220.0, 110.0], [300.0, 200.0]),
        // The fill this scene was drawn with, before the flat Lake look (issue 947).
        fill: Some(Lake::DEEP_FILL),
    })
    .unwrap();
    let art = new_empty_group(&mut map, "Art");
    if clip {
        map.execute(&Command::SetClip {
            id: art,
            target: Some(land),
        })
        .unwrap();
    }
    for stamp in stamps {
        map.execute(&Command::CreateStamp {
            id: Id::new(),
            parent: Some(art),
            index: None,
            stamp: Box::new(stamp.clone()),
        })
        .unwrap();
    }
    for kind in [ShoreKind::Landmass, ShoreKind::Lake] {
        map.execute(&Command::SetDefaultShore {
            kind,
            shore: ShoreStyle::plain(),
        })
        .unwrap();
    }
    let canvas = scene_of(&map);
    let view = View::whole_canvas(canvas.canvas_size, 960);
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

/// Stamps on a clipped Group are cut at the coast and absent inside a Lake.
#[test]
fn clipped_stamps_stop_at_the_coast_and_the_lake() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let big = |asset: &str, at: [f64; 2]| {
        let mut s = stamp(asset, at);
        s.scale = 2.5;
        s
    };
    let stamps = [
        // On the west coast, half in the sea.
        big("test-pack/mountain-1", [120.0, 160.0]),
        // Wholly in the sea.
        big("test-pack/castle", [50.0, 100.0]),
        // On the Lake.
        big("test-pack/mountain-2", [260.0, 150.0]),
        // On land.
        big("test-pack/tree", [180.0, 230.0]),
    ];
    let clipped = render_clipped(headless, true, &stamps);
    let unclipped = render_clipped(headless, false, &stamps);
    let bare = render_clipped(headless, true, &[]);
    // The image is 2 px per unit.
    let region_equal = |a: &RgbaImage, b: &RgbaImage, min: [u32; 2], max: [u32; 2]| {
        (min[1] * 2..max[1] * 2)
            .all(|y| (min[0] * 2..max[0] * 2).all(|x| pixel(a, x, y) == pixel(b, x, y)))
    };
    assert!(
        !region_equal(&unclipped, &bare, [0, 0], [118, 320]),
        "the Stamps do draw in the sea when not clipped"
    );
    assert!(
        region_equal(&clipped, &bare, [0, 0], [118, 320]),
        "clipped Stamps are absent from the sea"
    );
    assert!(
        !region_equal(&unclipped, &bare, [222, 112], [298, 198]),
        "the Stamp over the Lake draws when not clipped"
    );
    assert!(
        region_equal(&clipped, &bare, [222, 112], [298, 198]),
        "clipped Stamps are absent inside the Lake"
    );
    assert!(
        !region_equal(&clipped, &bare, [125, 62], [215, 258]),
        "clipped Stamps still draw on land"
    );
    if let Gpu::Software(_) = gpu {
        assert_matches_golden("clipped_stamps", &clipped);
    }
}

/// Stamps of an Asset no pack has draw a placeholder box where they sit, and nothing else changes.
#[test]
fn missing_art_draws_placeholder() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let empty = render_stamps(headless, Vec::new());
    let ghost = render_stamps(headless, vec![stamp("no-such/asset", [240.0, 160.0])]);
    assert_ne!(empty.pixels, ghost.pixels, "the placeholder box is drawn");
    let (width, height) = (empty.width, empty.height);
    let differing: Vec<(u32, u32)> = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .filter(|&(x, y)| pixel(&empty, x, y) != pixel(&ghost, x, y))
        .collect();
    assert!(
        differing
            .iter()
            .all(|&(x, y)| x.abs_diff(width / 2) < width / 4 && y.abs_diff(height / 2) < height / 4),
        "the placeholder is drawn around the Stamp, not elsewhere"
    );
    assert_eq!(pixel(&empty, 0, 0), pixel(&ghost, 0, 0));
}

/// 10k Stamps: renders panned and zoomed frames and reports the time per frame and per pick.
/// The bound is loose (it must hold on a software adapter); the numbers are in the output of
/// `cargo test -p starscript-render --test golden ten_thousand_stamps -- --nocapture`.
#[test]
fn ten_thousand_stamps() {
    use std::time::Instant;

    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let mut map = Map::new(Canvas::new(
        4000,
        2500,
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    let group = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id: group,
        parent: None,
        index: None,
        name: "Assets".into(),
    })
    .unwrap();
    let assets = ["test-pack/mountain-1", "test-pack/castle", "test-pack/tree"];
    for i in 0..10_000usize {
        let mut s = stamp(
            assets[i % assets.len()],
            [
                (i % 100) as f64 * 40.0 + 20.0,
                (i / 100) as f64 * 25.0 + 12.0,
            ],
        );
        s.rotation = (i % 7) as f64 * 5.0;
        s.flip = i % 2 == 0;
        map.execute(&Command::CreateStamp {
            id: Id::new(),
            parent: Some(group),
            index: None,
            stamp: Box::new(s),
        })
        .unwrap();
    }

    let started = Instant::now();
    let canvas = scene_of(&map);
    eprintln!("10k Stamps: scene built in {:?}", started.elapsed());
    let capabilities = GpuCapabilities::query(&headless.adapter, &headless.device);
    let mut renderer = CanvasRenderer::new(&headless.device, capabilities);
    renderer.set_sprites(test_sprites());
    let mut view = View::whole_canvas(canvas.canvas_size, 960);
    let frames = 8;
    let started = Instant::now();
    for frame in 0..frames {
        view.pan([12.0, 6.0]);
        if frame % 2 == 0 {
            view.zoom_at([480.0, 300.0], 1.1);
        }
        render_to_image(
            &headless.device,
            &headless.queue,
            &mut renderer,
            &canvas,
            &view,
        )
        .expect("the readback succeeds");
    }
    let per_frame = started.elapsed() / frames;
    eprintln!("10k Stamps: {per_frame:?} per frame (including readback)");
    assert!(per_frame.as_secs_f64() < 5.0, "{per_frame:?} per frame");

    let shape = starscript_core::SpriteShape {
        size: [32.0, 32.0],
        anchor: [0.5, 1.0],
    };
    let started = Instant::now();
    let index = starscript_core::StampIndex::build(&map, |_| Some(shape));
    eprintln!("10k Stamps: index built in {:?}", started.elapsed());
    let started = Instant::now();
    let picks = 1000;
    for i in 0..picks {
        index.pick([(i * 4) as f64, (i * 2) as f64], |_, _| true);
    }
    eprintln!("10k Stamps: {:?} per pick", started.elapsed() / picks);
}

/// A Map with several rough islands and a few hundred Stamps, small enough to render a dozen
/// times in CI but with enough Objects to see them arrive one by one.
fn progressive_map() -> Map {
    use starscript_core::{MultiPolygon, Polygon};

    let mut map = Map::new(Canvas::new(1200, 800, Scale::new(1.0, DistanceUnit::Miles)));
    map.execute(&Command::SetDefaultRoughness {
        roughness: Roughness::new(6.0, 30.0, 5),
    })
    .unwrap();
    let group = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id: group,
        parent: None,
        index: None,
        name: "Land".into(),
    })
    .unwrap();
    for i in 0..8 {
        let x = 150.0 + (i % 4) as f64 * 290.0;
        let y = 200.0 + (i / 4) as f64 * 400.0;
        map.execute(&Command::CreateLandmass {
            id: Id::new(),
            parent: Some(group),
            index: None,
            geometry: MultiPolygon(vec![Polygon {
                exterior: vec![
                    [x, y],
                    [x + 220.0, y + 20.0],
                    [x + 200.0, y + 240.0],
                    [x, y + 200.0],
                ],
                holes: Vec::new(),
            }]),
            fill: None,
        })
        .unwrap();
    }
    pin_gradient_shore(&mut map);
    let assets = ["test-pack/mountain-1", "test-pack/castle", "test-pack/tree"];
    for i in 0..300usize {
        map.execute(&Command::CreateStamp {
            id: Id::new(),
            parent: Some(group),
            index: None,
            stamp: Box::new(stamp(
                assets[i % assets.len()],
                [40.0 + (i % 30) as f64 * 38.0, 60.0 + (i / 30) as f64 * 70.0],
            )),
        })
        .unwrap();
    }
    map
}

/// How many pixels differ by more than the golden tolerance.
fn differing(a: &RgbaImage, b: &RgbaImage) -> usize {
    assert_eq!((a.width, a.height), (b.width, b.height));
    a.pixels
        .chunks(4)
        .zip(b.pixels.chunks(4))
        .filter(|(a, b)| {
            a.iter()
                .zip(b.iter())
                .any(|(a, b)| a.abs_diff(*b) > CHANNEL_TOLERANCE)
        })
        .count()
}

struct Progressive {
    /// Drawn with nothing tessellated or rasterised yet.
    first: RgbaImage,
    /// Frames drawn as each Object landed, compared with the first frame.
    changed: Vec<usize>,
    /// Drawn once all the background work was ready.
    last: RgbaImage,
    /// Drawn by a renderer that built everything itself, with no background work.
    built: RgbaImage,
}

/// Renders `map` as the editor does after a Map opens (a frame at once, more as tessellation
/// completes) and as a renderer that was never in a hurry.
fn progressive(headless: &Headless, map: &Map) -> Progressive {
    use starscript_core::asset::{PackLibrary, PackRoots};
    use std::sync::Arc;

    let scene = scene_of(map);
    let view = View::whole_canvas(scene.canvas_size, 600);
    let capabilities = || GpuCapabilities::query(&headless.adapter, &headless.device);
    let draw = |renderer: &mut CanvasRenderer| {
        render_to_image(&headless.device, &headless.queue, renderer, &scene, &view)
            .expect("the readback succeeds")
    };

    let mut renderer = CanvasRenderer::new(&headless.device, capabilities());
    renderer.set_sprites(test_sprites());
    let built = draw(&mut renderer);

    let roots = PackRoots {
        built_in: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/it/packs"),
        user: None,
    };
    let (library, problems) = PackLibrary::load(&roots);
    assert!(problems.is_empty(), "{problems:?}");
    let mut renderer = CanvasRenderer::new(&headless.device, capabilities());
    renderer.set_sprites(starscript_render::SpriteStore::new(Arc::new(library)));
    let rebuild = renderer.start_tessellation(&scene.content);
    let cache = renderer.tessellation_cache();
    assert!(rebuild.len() >= 8, "every Object is still to do");
    assert!(cache.is_building());
    let first = draw(&mut renderer);

    let mut changed = Vec::new();
    rebuild.run(|| changed.push(differing(&first, &draw(&mut renderer))));
    renderer.wait_until_ready(&scene.content);
    assert!(!cache.is_building());
    let last = draw(&mut renderer);
    Progressive {
        first,
        changed,
        last,
        built,
    }
}

#[test]
fn the_first_frame_comes_before_the_rebuild_and_objects_appear_as_they_complete() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let run = progressive(headless, &progressive_map());

    // The first frame is already a Canvas (ocean) but lacks the Objects and Stamps.
    assert!(
        differing(&run.first, &run.built) > 1000,
        "the first frame leaves out work that is not done"
    );
    // One frame per Object landing, plus the one when the rebuild ends; each shows at least
    // as much as the one before, and more than the first frame by the end.
    assert!(run.changed.len() >= 9, "{:?}", run.changed);
    assert!(
        run.changed.windows(2).all(|pair| pair[0] <= pair[1] + 50),
        "Objects only get added: {:?}",
        run.changed
    );
    assert!(run.changed[0] > 0, "the first Object to land shows");
    assert!(
        run.changed.last() > run.changed.first(),
        "more Objects appear as they complete: {:?}",
        run.changed
    );
}

#[test]
fn the_canvas_after_a_rebuild_matches_a_fully_built_map() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let run = progressive(headless, &progressive_map());
    let share =
        differing(&run.last, &run.built) as f64 / f64::from(run.last.width * run.last.height);
    assert!(share <= MAX_DIFFERING, "{share:.4} of pixels differ");
}

#[test]
fn the_final_frame_matches_the_golden_image_of_a_fully_built_map() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let run = progressive(headless, &progressive_map());
    if let Gpu::Software(_) = gpu {
        assert_matches_golden("progressive_rebuild", &run.last);
    }
}
