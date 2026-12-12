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

use starscript_render::{
    CanvasRenderer, CanvasScene, GpuCapabilities, Headless, RgbaImage, View, render_to_image,
};

mod background;
mod labels;
mod land;
mod progressive;
mod shores;
mod stamps;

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
