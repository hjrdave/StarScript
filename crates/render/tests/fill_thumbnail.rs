//! Fill style thumbnails (issue 740): the sample land, and its render for each finish and
//! texture.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use std::path::PathBuf;
use std::sync::Arc;

use starscript_core::asset::{AssetRef, PackLibrary, PackRoots};
use starscript_core::{Color, FillStyle, FillTexture, Grain, Map, Mottle, Node};
use starscript_render::{
    FILL_THUMBNAIL_PIXELS, FillThumbnailer, GpuCapabilities, Headless, RgbaImage, SpriteStore,
    fill_sample_map, fill_sample_size,
};

const LAND: Color = Color::rgb(0xc8, 0xb4, 0x7c);

fn gpu() -> Option<Headless> {
    Headless::new(true).or_else(|_| Headless::new(false)).ok()
}

/// The packs that ship with the app, which include the `textures` pack.
fn library() -> Arc<PackLibrary> {
    let roots = PackRoots {
        built_in: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/packs"),
        user: None,
    };
    let (library, problems) = PackLibrary::load(&roots);
    assert!(problems.is_empty(), "{problems:?}");
    Arc::new(library)
}

/// Every texture Asset in `library`.
fn textures(library: &PackLibrary) -> Vec<AssetRef> {
    library
        .packs()
        .iter()
        .flat_map(|pack| {
            pack.textures
                .iter()
                .map(|texture| AssetRef::new(&pack.id, &texture.id).unwrap())
        })
        .collect()
}

fn finishes() -> [FillStyle; 3] {
    [
        FillStyle::FLAT,
        FillStyle {
            grain: Some(Grain::DEFAULT),
            ..FillStyle::FLAT
        },
        FillStyle {
            mottle: Some(Mottle::DEFAULT),
            ..FillStyle::FLAT
        },
    ]
}

/// The Fill styles of the Objects of `map` that have their own.
fn styled(map: &Map) -> Vec<FillStyle> {
    map.ids()
        .filter_map(|id| match map.node(id) {
            Some(Node::Object(object)) => object.kind.fill_style(),
            _ => None,
        })
        .collect()
}

#[test]
fn the_sample_has_the_style_on_one_landmass_of_its_sample_size() {
    for style in finishes() {
        let map = fill_sample_map(&style, LAND).unwrap();
        assert_eq!(
            [map.canvas().width, map.canvas().height],
            fill_sample_size(&style)
        );
        assert_eq!(styled(&map), vec![style]);
    }
}

#[test]
fn a_style_out_of_range_is_an_error_not_a_panic() {
    let style = FillStyle {
        grain: Some(Grain {
            amount: 2.0,
            ..Grain::DEFAULT
        }),
        ..FillStyle::FLAT
    };
    assert!(fill_sample_map(&style, LAND).is_err());
}

fn render(thumbnailer: &mut FillThumbnailer, gpu: &Headless, style: &FillStyle) -> RgbaImage {
    thumbnailer
        .render(&gpu.device, &gpu.queue, style, LAND)
        .unwrap()
}

/// The thumbnails all differ from each other, are the thumbnail size, and draw the same again.
fn check(thumbnailer: &mut FillThumbnailer, gpu: &Headless, styles: &[FillStyle]) {
    let images: Vec<_> = styles
        .iter()
        .map(|style| render(thumbnailer, gpu, style))
        .collect();
    for image in &images {
        assert_eq!([image.width, image.height], FILL_THUMBNAIL_PIXELS);
    }
    for (i, a) in images.iter().enumerate() {
        for (j, b) in images.iter().enumerate().skip(i + 1) {
            assert_ne!(a.pixels, b.pixels, "{:?} and {:?}", styles[i], styles[j]);
        }
    }
    for (style, image) in styles.iter().zip(&images) {
        assert_eq!(&render(thumbnailer, gpu, style), image, "{style:?} again");
    }
}

#[test]
fn each_finish_renders_its_own_thumbnail() {
    let Some(gpu) = gpu() else {
        eprintln!("skipping render test: no adapter");
        return;
    };
    let capabilities = GpuCapabilities::query(&gpu.adapter, &gpu.device);
    let sprites = SpriteStore::synchronous(library());
    let mut thumbnailer = FillThumbnailer::new(&gpu.device, capabilities, sprites);
    check(&mut thumbnailer, &gpu, &finishes());
    // Flat is the plain fill colour, edge to edge.
    let flat = render(&mut thumbnailer, &gpu, &FillStyle::FLAT);
    let first = &flat.pixels[..4];
    assert!(
        flat.pixels.chunks(4).all(|p| p == first),
        "flat is one colour"
    );
}

#[test]
fn each_texture_renders_its_own_thumbnail() {
    let Some(gpu) = gpu() else {
        eprintln!("skipping render test: no adapter");
        return;
    };
    let library = library();
    let textures = textures(&library);
    assert!(textures.len() > 1, "the built-in packs have textures");
    let capabilities = GpuCapabilities::query(&gpu.adapter, &gpu.device);
    let mut thumbnailer =
        FillThumbnailer::new(&gpu.device, capabilities, SpriteStore::synchronous(library));
    let styles: Vec<FillStyle> = std::iter::once(FillStyle::FLAT)
        .chain(textures.into_iter().map(|asset| FillStyle {
            texture: Some(FillTexture::new(asset)),
            ..FillStyle::FLAT
        }))
        .collect();
    check(&mut thumbnailer, &gpu, &styles);
}
