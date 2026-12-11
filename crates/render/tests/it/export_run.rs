//! Exporting a Map to PNG from code, with no window: an [`ExportRun`] stepped to the end
//! writes the PNG and its credits file, as StarScript Desktop's progress dialog does.
//!
//! Needs a GPU adapter; without one each test returns early, as the golden tests do.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use starscript_core::{
    Canvas, Color, Command, DistanceUnit, ExportSettings, FillStyle, Id, Map, MultiPolygon,
    Polygon, RoughnessCache, Scale, ShoreKind, ShoreStyle, SizeMode,
};
use starscript_render::{
    CanvasRenderer, CreditsFile, ExportContext, ExportJob, ExportOutcome, ExportRun, ExportStatus,
    Fonts, GpuCapabilities, MapScene, PngMeta, RgbaImage,
};

use crate::common::{gpu, is, pixel};

const LAND: Color = Color::rgb(0xc8, 0xb4, 0x7c);
const WATER: Color = Color::rgb(0x20, 0x60, 0xa0);

/// A flat-water 400 x 200 Canvas with a block of land over its left half.
fn island_map() -> Map {
    let mut canvas = Canvas::new(400, 200, Scale::new(1.0, DistanceUnit::Miles));
    canvas.background.water = WATER;
    canvas.background.texture.strength = 0.0;
    let mut map = Map::new(canvas);
    let group = Id::new();
    for command in [
        Command::SetDefaultShore {
            kind: ShoreKind::Landmass,
            shore: ShoreStyle::plain(),
        },
        Command::SetDefaultFillStyle {
            style: FillStyle::FLAT,
        },
        Command::CreateEmptyGroup {
            id: group,
            parent: None,
            index: None,
            name: "Land".into(),
        },
        Command::CreateLandmass {
            id: Id::new(),
            parent: Some(group),
            index: None,
            geometry: MultiPolygon(vec![Polygon {
                exterior: vec![[0.0, 0.0], [200.0, 0.0], [200.0, 200.0], [0.0, 200.0]],
                holes: Vec::new(),
            }]),
            fill: Some(LAND),
        },
    ] {
        map.execute(&command).expect("the Command applies");
    }
    map
}

fn read_png(path: &std::path::Path) -> RgbaImage {
    let file = std::fs::File::open(path).unwrap();
    let mut reader = png::Decoder::new(std::io::BufReader::new(file))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    RgbaImage {
        width: info.width,
        height: info.height,
        pixels,
    }
}

#[test]
fn a_map_exports_to_png_and_credits_file_without_a_window() {
    let Some(headless) = gpu() else { return };
    let map = island_map();
    let settings = ExportSettings {
        size: SizeMode::Width { pixels: 400 },
        ..ExportSettings::default()
    };
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("island.png");
    let job = ExportJob::new(&map, &settings, PngMeta::default(), &dest)
        .unwrap()
        .with_max_tile_side(256);
    let credits = CreditsFile {
        text: "Sword by Lorc\n".into(),
        assets: 1,
    };
    let mut run = ExportRun::new(job, dest.clone(), Some(credits));

    let mut renderer = CanvasRenderer::new(
        &headless.device,
        GpuCapabilities::query(&headless.adapter, &headless.device),
    );
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let mut cx = ExportContext {
        device: &headless.device,
        queue: &headless.queue,
        renderer: &mut renderer,
        scene: &mut scene,
        map: &map,
        roughness: &mut roughness,
    };
    let mut tiles = 0;
    let (size, credited) = loop {
        match run.step(&mut cx) {
            ExportOutcome::Running(ExportStatus::Rendering { done, .. }) => tiles = done,
            ExportOutcome::Running(ExportStatus::WaitingForDerivedData) => {}
            ExportOutcome::Finished(size, credited) => break (size, credited),
            ExportOutcome::Failed(message) => panic!("the export failed: {message}"),
        }
    };
    assert!(run.is_over());
    assert!(tiles > 1, "the export ran in more than one tile");
    assert_eq!((size.width, size.height), (400, 200));
    assert_eq!(credited, Some(1));

    let image = read_png(&dest);
    assert_eq!((image.width, image.height), (400, 200));
    assert!(is(pixel(&image, 100, 100), LAND), "land on the left");
    assert!(is(pixel(&image, 300, 100), WATER), "water on the right");
    let credits = std::fs::read_to_string(dir.path().join("island.credits.txt")).unwrap();
    assert_eq!(credits, "Sword by Lorc\n");
}
