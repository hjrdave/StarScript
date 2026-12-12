use std::path::PathBuf;

use starscript_core::asset::{ArtFormat, PackSource, read_pack};
use starscript_core::{
    Canvas, Color, Command, DistanceUnit, Id, Lake, Map, Scale, ShoreKind, ShoreStyle,
};
use starscript_render::atlas::{Atlas, AtlasEntry, MIN_PAGE_SIZE};
use starscript_render::raster::{Art, Raster};
use starscript_render::{
    CanvasRenderer, GpuCapabilities, Headless, RgbaImage, View, read_texture, render_to_image,
};

use super::land::scene_of;
use super::{Gpu, assert_matches_golden, gpu, pixel};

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

/// A store over the core crate's test pack.
pub(super) fn test_sprites() -> starscript_render::SpriteStore {
    use starscript_core::asset::{PackLibrary, PackRoots};
    let roots = PackRoots {
        built_in: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/it/packs"),
        user: None,
    };
    let (library, problems) = PackLibrary::load(&roots);
    assert!(problems.is_empty(), "{problems:?}");
    starscript_render::SpriteStore::synchronous(std::sync::Arc::new(library))
}

pub(super) fn stamp(asset: &str, position: [f64; 2]) -> starscript_core::Stamp {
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
