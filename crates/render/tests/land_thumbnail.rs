//! Land thumbnails (issue 756): how a Landmass looks, its sample coast, and the render.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use starscript_core::asset::PackLibrary;
use starscript_core::{
    Canvas, Color, Command, DistanceUnit, FillStyle, Grain, Id, Map, MultiPolygon, Node, Polygon,
    Scale, ShoreKind, ShoreStyle,
};
use starscript_render::{
    GpuCapabilities, Headless, LandLook, LandThumbnailer, SHORE_THUMBNAIL_SCALE,
    SHORE_THUMBNAIL_SIZE, SpriteStore, land_sample_map,
};

fn gpu() -> Option<Headless> {
    Headless::new(true).or_else(|_| Headless::new(false)).ok()
}

fn square() -> MultiPolygon {
    MultiPolygon(vec![Polygon {
        exterior: vec![[10.0, 10.0], [90.0, 10.0], [90.0, 90.0], [10.0, 90.0]],
        holes: vec![],
    }])
}

/// A Map with one Landmass, and its id.
fn map_with_landmass() -> (Map, Id) {
    let mut map = Map::new(Canvas::new(100, 100, Scale::new(1.0, DistanceUnit::Miles)));
    let id = Id::new();
    map.execute(&Command::CreateLandmass {
        id,
        parent: None,
        index: None,
        geometry: square(),
        fill: Some(Color::rgb(0x90, 0xa0, 0x60)),
    })
    .unwrap();
    (map, id)
}

#[test]
fn a_landmass_looks_like_its_own_settings_or_the_map_defaults() {
    let (mut map, id) = map_with_landmass();
    let look = LandLook::of(&map, id).unwrap();
    assert_eq!(look.fill, Color::rgb(0x90, 0xa0, 0x60));
    assert_eq!(look.fill_style, map.defaults().fill_style);
    assert_eq!(look.shore, map.defaults().shore);
    assert_eq!(look.background, map.canvas().background);

    let grained = FillStyle {
        grain: Some(Grain::DEFAULT),
        ..FillStyle::FLAT
    };
    let soft = ShoreStyle::picked(ShoreKind::Landmass, "Soft glow").unwrap();
    map.execute(&Command::SetFillStyle {
        ids: vec![id],
        style: Some(grained.clone()),
    })
    .unwrap();
    map.execute(&Command::SetShore {
        ids: vec![id],
        shore: Some(soft.clone()),
    })
    .unwrap();
    let look = LandLook::of(&map, id).unwrap();
    assert_eq!((look.fill_style, look.shore), (grained, soft));
}

#[test]
fn only_a_landmass_has_a_look() {
    let (map, _) = map_with_landmass();
    assert!(LandLook::of(&map, Id::new()).is_none());
}

#[test]
fn the_sample_has_the_look_on_one_landmass() {
    let (map, id) = map_with_landmass();
    let look = LandLook::of(&map, id).unwrap();
    let sample = land_sample_map(&look).unwrap();
    let landmasses: Vec<Id> = sample
        .ids()
        .filter(|&id| matches!(sample.node(id), Some(Node::Object(_))))
        .collect();
    assert_eq!(landmasses.len(), 1);
    assert_eq!(LandLook::of(&sample, landmasses[0]), Some(look));
    assert_eq!(
        [sample.canvas().width, sample.canvas().height],
        SHORE_THUMBNAIL_SIZE
    );
}

#[test]
fn each_look_renders_its_own_thumbnail_and_the_same_one_again() {
    let Some(gpu) = gpu() else {
        eprintln!("skipping render test: no adapter");
        return;
    };
    let (map, id) = map_with_landmass();
    let look = LandLook::of(&map, id).unwrap();
    let capabilities = GpuCapabilities::query(&gpu.adapter, &gpu.device);
    let sprites = SpriteStore::synchronous(std::sync::Arc::new(PackLibrary::default()));
    let mut thumbnailer = LandThumbnailer::new(&gpu.device, capabilities, sprites);
    let mut render = |look: &LandLook| thumbnailer.render(&gpu.device, &gpu.queue, look).unwrap();
    let first = render(&look);
    assert_eq!(
        [first.width, first.height],
        SHORE_THUMBNAIL_SIZE.map(|n| n * SHORE_THUMBNAIL_SCALE)
    );
    // The land, on the left, is in the fill colour.
    let i = ((first.height / 2 * first.width + 2) * 4) as usize;
    let left = &first.pixels[i..i + 3];
    assert!(left[1] > left[2], "green-tan land at the left: {left:?}");
    assert_eq!(render(&look), first);

    let red = LandLook {
        fill: Color::rgb(0xc0, 0x40, 0x30),
        ..look.clone()
    };
    assert_ne!(render(&red).pixels, first.pixels);
    let soft = LandLook {
        shore: ShoreStyle::picked(ShoreKind::Landmass, "Soft glow").unwrap(),
        ..look
    };
    assert_ne!(render(&soft).pixels, first.pixels);
}
