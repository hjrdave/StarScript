//! Background thumbnails (issue 929): the sample Canvas, and its render for each template.
//!
//! The renders need a GPU adapter; without one those tests return early, as the golden tests do.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use std::path::PathBuf;
use std::sync::Arc;

use starscript_core::asset::{PackLibrary, PackRoots};
use starscript_core::{Background, Color, FillStyle, MapTemplate};
use starscript_render::{
    BACKGROUND_THUMBNAIL_PIXELS, BackgroundThumbnailer, FillThumbnailer, GpuCapabilities, Headless,
    RgbaImage, SpriteStore, background_sample_map, background_sample_size,
};

fn gpu() -> Option<Headless> {
    Headless::new(true).or_else(|_| Headless::new(false)).ok()
}

fn sprites() -> SpriteStore {
    let roots = PackRoots {
        built_in: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/packs"),
        user: None,
    };
    let (library, problems) = PackLibrary::load(&roots);
    assert!(problems.is_empty(), "{problems:?}");
    SpriteStore::synchronous(Arc::new(library))
}

/// The background of the bundled template named `name`.
fn template(name: &str) -> Background {
    let (templates, problems) = MapTemplate::load_all();
    assert!(problems.is_empty(), "{problems:?}");
    templates
        .iter()
        .find(|t| t.name() == name)
        .unwrap_or_else(|| panic!("a {name} template"))
        .background()
        .clone()
}

/// How much the image's luminance varies: its standard deviation, from 0 to 255.
fn luminance_spread(image: &RgbaImage) -> f64 {
    let lumas: Vec<f64> = image
        .pixels
        .chunks(4)
        .map(|p| 0.299 * f64::from(p[0]) + 0.587 * f64::from(p[1]) + 0.114 * f64::from(p[2]))
        .collect();
    let n = lumas.len() as f64;
    let mean = lumas.iter().sum::<f64>() / n;
    (lumas.iter().map(|l| (l - mean).powi(2)).sum::<f64>() / n).sqrt()
}

#[test]
fn the_sample_is_the_background_on_a_canvas_of_its_sample_size() {
    for name in ["Parchment", "Flat Colour", "Still Waters"] {
        let background = template(name);
        let map = background_sample_map(&background).unwrap();
        let canvas = map.canvas();
        assert_eq!(
            [canvas.width, canvas.height],
            background_sample_size(&background)
        );
        assert_eq!(canvas.background, background, "{name}");
    }
}

#[test]
fn a_background_out_of_range_is_an_error_not_a_panic() {
    let mut background = Background::default();
    background.texture.strength = 5.0;
    assert!(background_sample_map(&background).is_err());
}

#[test]
fn parchment_shows_its_texture_and_flat_colour_does_not() {
    let Some(gpu) = gpu() else {
        eprintln!("skipping render test: no adapter");
        return;
    };
    let capabilities = GpuCapabilities::query(&gpu.adapter, &gpu.device);
    let mut thumbnailer = BackgroundThumbnailer::new(&gpu.device, capabilities, sprites());
    let mut render = |background: &Background| {
        thumbnailer
            .render(&gpu.device, &gpu.queue, background)
            .unwrap()
    };
    let parchment = render(&template("Parchment"));
    let flat = render(&template("Flat Colour"));
    for image in [&parchment, &flat] {
        assert_eq!([image.width, image.height], BACKGROUND_THUMBNAIL_PIXELS);
    }
    let (textured, plain) = (luminance_spread(&parchment), luminance_spread(&flat));
    assert!(textured > 4.0, "Parchment's luminance varies by {textured}");
    assert!(
        textured > 4.0 * plain,
        "Parchment {textured}, Flat Colour {plain}"
    );
    // The same background draws the same again.
    assert_eq!(render(&template("Parchment")), parchment);
}

#[test]
fn aged_shows_its_mottle_and_flat_does_not() {
    let Some(gpu) = gpu() else {
        eprintln!("skipping render test: no adapter");
        return;
    };
    let capabilities = GpuCapabilities::query(&gpu.adapter, &gpu.device);
    let mut thumbnailer = FillThumbnailer::new(&gpu.device, capabilities, sprites());
    let land = Color::rgb(0xf3, 0xd9, 0xb0);
    let mut render = |style: &FillStyle| {
        thumbnailer
            .render(&gpu.device, &gpu.queue, style, land)
            .unwrap()
    };
    let aged = luminance_spread(&render(&FillStyle::AGED));
    let flat = luminance_spread(&render(&FillStyle::FLAT));
    assert!(aged > 2.0, "Aged's luminance varies by {aged}");
    assert!(aged > 4.0 * flat.max(0.1), "Aged {aged}, Flat {flat}");
}
