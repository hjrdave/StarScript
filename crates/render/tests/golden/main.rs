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

use starscript_core::{
    Canvas, Color, Command, DistanceUnit, FillStyle, Id, Lake, Map, Node, ObjectKind,
    RoughnessCache, Scale, ShoreGlow, ShoreKind, ShoreOutline, ShoreShading, ShoreStyle,
};
use starscript_render::{
    CanvasRenderer, CanvasScene, Fonts, GpuCapabilities, Headless, MapScene, RgbaImage, View,
    render_to_image,
};

mod background;
mod grid;
mod labels;
mod land;
mod paths;
mod progressive;
mod scale_bars;
mod shores;
mod stamps;
mod windroses;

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

/// The Map built by `core`'s `land_and_water` Command script: an island with a hole and an
/// islet, plus a Lake listed beneath the island in the tree.
/// Everything `map` draws, as the editor and export build it.
fn scene_of(map: &Map) -> CanvasScene {
    let content = MapScene::new(Fonts::bundled()).content(map, &mut RoughnessCache::new());
    CanvasScene::new(map.canvas()).with_content(content)
}

fn land_and_water() -> Map {
    let text = include_str!("../../../core/tests/it/scripts/land_and_water.json");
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

/// Sets the Landmass default to the one these scenes were drawn with before Inked became the
/// default (issue 916), so their golden images stay as they are.
fn pin_gradient_shore(map: &mut Map) {
    map.execute(&Command::SetDefaultShore {
        kind: ShoreKind::Landmass,
        shore: ShoreStyle::landmass_gradient(),
    })
    .expect("a valid Shore style");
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
