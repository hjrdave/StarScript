//! A frame of 10,000 Stamps, the Map of the `ten_thousand_stamps` golden test.
//!
//! Each iteration pans and zooms the view and renders a frame with readback, as the golden test
//! does. It prefers a software adapter (lavapipe, WARP) and falls back to a real GPU, so on a
//! Mac the numbers are a hardware GPU's. It skips when there is no adapter at all.
//!
//! Run with `cargo bench -p starscript-render --bench ten_thousand_stamps`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use std::hint::black_box;
use std::path::PathBuf;
use std::sync::Arc;

use criterion::Criterion;
use starscript_core::asset::{PackLibrary, PackRoots};
use starscript_core::{Canvas, Command, DistanceUnit, Id, Map, RoughnessCache, Scale, Stamp};
use starscript_render::{
    CanvasRenderer, CanvasScene, Fonts, GpuCapabilities, Headless, MapScene, SpriteStore, View,
    render_to_image,
};

const STAMPS: usize = 10_000;

fn ten_thousand_stamps() -> Map {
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
    for i in 0..STAMPS {
        let mut stamp = Stamp::new(
            assets[i % assets.len()].parse().unwrap(),
            [
                (i % 100) as f64 * 40.0 + 20.0,
                (i / 100) as f64 * 25.0 + 12.0,
            ],
        );
        stamp.rotation = (i % 7) as f64 * 5.0;
        stamp.flip = i % 2 == 0;
        map.execute(&Command::CreateStamp {
            id: Id::new(),
            parent: Some(group),
            index: None,
            stamp: Box::new(stamp),
        })
        .unwrap();
    }
    map
}

fn sprites() -> SpriteStore {
    let roots = PackRoots {
        built_in: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/it/packs"),
        user: None,
    };
    let (library, problems) = PackLibrary::load(&roots);
    assert!(problems.is_empty(), "{problems:?}");
    SpriteStore::synchronous(Arc::new(library))
}

fn main() {
    let gpu = match Headless::new(true).or_else(|_| Headless::new(false)) {
        Ok(gpu) => gpu,
        Err(err) => {
            println!("skipping: {err}");
            return;
        }
    };
    let capabilities = GpuCapabilities::query(&gpu.adapter, &gpu.device);
    println!(
        "adapter: {} ({:?})",
        capabilities.info.name, capabilities.info.device_type
    );

    let map = ten_thousand_stamps();
    let content = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
    let scene = CanvasScene::new(map.canvas()).with_content(content);
    let mut renderer = CanvasRenderer::new(&gpu.device, capabilities);
    renderer.set_sprites(sprites());
    let start = View::whole_canvas(scene.canvas_size, 960);

    let mut criterion = Criterion::default().configure_from_args();
    let mut group = criterion.benchmark_group("ten_thousand_stamps");
    group.sample_size(10);
    group.bench_function("frame_with_readback", |b| {
        // The golden test's gesture: pan every frame, zoom in every other one, then start over.
        let mut view = start;
        let mut frame = 0;
        b.iter(|| {
            if frame == 8 {
                (view, frame) = (start, 0);
            }
            view.pan([12.0, 6.0]);
            if frame % 2 == 0 {
                view.zoom_at([480.0, 300.0], 1.1);
            }
            frame += 1;
            render_to_image(&gpu.device, &gpu.queue, &mut renderer, &scene, &view)
                .map(black_box)
                .expect("the readback succeeds");
        });
    });
    group.finish();
    criterion.final_summary();
}
