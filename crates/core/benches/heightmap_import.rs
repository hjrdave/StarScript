//! The Heightmap Importer decodes an image once, then re-traces it each time a setting changes
//! in the preview. Criterion posts the trend for decoding a 2048 by 2048 PNG (which averages it
//! down to the grid) and for tracing that grid, without and with smoothing.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use std::hint::black_box;

use criterion::Criterion;
use starscript_core::Rect;
use starscript_core::land::{Heightmap, HeightmapLand, HeightmapSettings};

const SIDE: u32 = 2048;

/// A grayscale PNG of rolling hills: overlapping waves, so there are many coasts to trace.
fn hills() -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, SIDE, SIDE);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    let data: Vec<u8> = (0..SIDE)
        .flat_map(|y| (0..SIDE).map(move |x| (f64::from(x), f64::from(y))))
        .map(|(x, y)| {
            let h = (x / 97.0).sin() + (y / 131.0).cos() + ((x + y) / 53.0).sin() * 0.5;
            ((h + 2.5) / 5.0 * 255.0) as u8
        })
        .collect();
    writer.write_image_data(&data).unwrap();
    writer.finish().unwrap();
    bytes
}

fn main() {
    let mut criterion = Criterion::default().configure_from_args();
    let image = hills();
    criterion.bench_function("heightmap_decode_2048", |b| {
        b.iter(|| black_box(Heightmap::decode(black_box(&image)).unwrap()));
    });
    let heightmap = Heightmap::decode(&image).unwrap();
    for (name, smoothing) in [("sharp", 0.0), ("smoothed", 1.0)] {
        criterion.bench_function(&format!("heightmap_landmasses_2048_{name}"), |b| {
            b.iter(|| {
                black_box(heightmap.landmasses(&HeightmapSettings {
                    sea_level: 0.5,
                    land: HeightmapLand::Light,
                    smoothing,
                    area: Rect {
                        min: [0.0, 0.0],
                        max: [1920.0, 1920.0],
                    },
                    min_area: 100.0,
                }))
            });
        });
    }
    criterion.final_summary();
}
