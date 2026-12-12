//! Opening, editing, saving and exporting a Map with no UI: only the public API of
//! `starscript-session`, plus `starscript-render` for the PNG. These are the calls the
//! StarScript CLI or MCP server would make (#1078); nothing here needs a window, egui or eframe.
//!
//! The export step needs a GPU adapter; without one it is skipped, as the render tests are.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests may panic on failure"
)]

mod common;

use std::path::Path;

use common::{Boxes, bounds, rect};
use starscript_core::{
    Canvas, Command, DistanceUnit, ExportSettings, Id, Map, MultiPolygon, Node, Point, Rect,
    RoughnessCache, Scale, SizeMode,
};
use starscript_render::{
    CanvasRenderer, ExportContext, ExportJob, ExportOutcome, ExportRun, Fonts, GpuCapabilities,
    Headless, MapScene, PngMeta,
};
use starscript_session::{Alignment, Clipboard, SaveState, Session, export_path, with_extension};

const WIDTH: u32 = 400;
const HEIGHT: u32 = 300;

/// Writes an empty Map file at `path`: the file a CLI would be handed to open.
fn blank_map_file(path: &Path) {
    let map = Map::new(Canvas::new(
        WIDTH,
        HEIGHT,
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    SaveState::default().save_as(path, &map, None).unwrap();
}

/// Creates a movable Landmass at `geometry` in `group` with the new-Object settings, as the
/// Land Brush would, and returns its id.
fn create_land(session: &mut Session, group: Id, geometry: MultiPolygon) -> Id {
    let id = Id::new();
    session
        .create(Command::CreateLandmass {
            id,
            parent: Some(group),
            index: None,
            geometry,
            fill: None,
        })
        .unwrap();
    session
        .run(&Command::SetMoveLocked { id, locked: false }, vec![id])
        .unwrap();
    id
}

/// The Objects under the Group `id`, in stacking order.
fn objects_in(session: &Session, id: Id) -> Vec<Id> {
    session.map().children(Some(id)).to_vec()
}

/// The box around the Objects `ids`.
fn around(session: &Session, ids: &[Id]) -> Rect {
    ids.iter()
        .map(|&id| bounds(session, id))
        .reduce(|a, b| Rect {
            min: [a.min[0].min(b.min[0]), a.min[1].min(b.min[1])],
            max: [a.max[0].max(b.max[0]), a.max[1].max(b.max[1])],
        })
        .expect("at least one Object")
}

fn center(rect: Rect) -> Point {
    [
        (rect.min[0] + rect.max[0]) / 2.0,
        (rect.min[1] + rect.max[1]) / 2.0,
    ]
}

fn is_group(session: &Session, id: Id) -> bool {
    matches!(session.map().node(id), Some(Node::Group(_)))
}

#[test]
fn a_map_opens_edits_saves_reopens_and_exports_with_no_ui() {
    let dir = tempfile::tempdir().unwrap();
    let path = with_extension(dir.path().join("island"));
    blank_map_file(&path);

    // Open.
    let (mut file, map) = SaveState::open(&path).unwrap();
    let mut session = Session::new(map);
    assert!(!file.has_unsaved_changes(session.map()));

    // Create two Landmasses in a new Group.
    let land_group = session.new_group().unwrap();
    let west = create_land(&mut session, land_group, rect(20.0, 40.0, 60.0, 30.0));
    let east = create_land(&mut session, land_group, rect(200.0, 100.0, 40.0, 50.0));

    // Align their tops.
    session.select(vec![west, east]);
    assert!(session.align(Alignment::Top, &mut Boxes).unwrap().moved);
    assert_eq!(bounds(&session, west).min[1], 40.0);
    assert_eq!(bounds(&session, east).min[1], 40.0);

    // Group them.
    let pair = session.group_selection().unwrap().expect("a new Group");
    assert_eq!(objects_in(&session, pair), [west, east]);

    // Copy and paste the Group, through the clipboard text as the system clipboard carries it.
    let copied = session.copy_selection(|_| None).expect("something to copy");
    let copied = Clipboard::from_text(&copied.to_text()).expect("the text reads back");
    let at = [200.0, 220.0];
    let pasted = session.paste(copied, at, |_| true, "Noto Serif").unwrap();
    let [copy] = pasted[..] else {
        panic!("one Group pasted, got {pasted:?}");
    };
    assert!(is_group(&session, copy));
    let copy_objects = objects_in(&session, copy);
    assert_eq!(copy_objects.len(), 2);
    let copy_center = center(around(&session, &copy_objects));
    assert!((copy_center[0] - at[0]).abs() < 1e-9, "{copy_center:?}");
    assert!((copy_center[1] - at[1]).abs() < 1e-9, "{copy_center:?}");

    // Save.
    assert!(file.has_unsaved_changes(session.map()));
    file.save(session.map(), None)
        .expect("the Map has a file")
        .unwrap();
    assert!(!file.has_unsaved_changes(session.map()));

    // Reopen and check that every edit was kept.
    let (reopened_file, reopened) = SaveState::open(&path).unwrap();
    let reopened = Session::new(reopened);
    assert!(!reopened_file.has_unsaved_changes(reopened.map()));
    let mut groups = objects_in(&reopened, land_group);
    groups.sort();
    let mut want = vec![pair, copy];
    want.sort();
    assert_eq!(groups, want);
    assert_eq!(objects_in(&reopened, pair), [west, east]);
    assert_eq!(objects_in(&reopened, copy), copy_objects);
    for id in [west, east].into_iter().chain(copy_objects.iter().copied()) {
        assert_eq!(bounds(&reopened, id), bounds(&session, id), "{id:?}");
    }

    // Export a PNG of the reopened Map.
    let Ok(gpu) = Headless::new(true).or_else(|_| Headless::new(false)) else {
        eprintln!("skipping the export step: no GPU adapter");
        return;
    };
    export_png(&reopened, dir.path(), &gpu);
}

/// Exports `session`'s Map at its Canvas size to `island.png` in `dir`, stepping an
/// [`ExportRun`] to the end, and checks the PNG.
fn export_png(session: &Session, dir: &Path, gpu: &Headless) {
    let map = session.map();
    let settings = ExportSettings {
        size: SizeMode::Width { pixels: WIDTH },
        file_name: Some("island".into()),
        ..ExportSettings::default()
    };
    let dest = export_path(&settings, dir).expect("a plain file name");
    let job = ExportJob::new(map, &settings, PngMeta::default(), &dest).unwrap();
    let mut run = ExportRun::new(job, dest.clone(), None);
    let mut renderer = CanvasRenderer::new(
        &gpu.device,
        GpuCapabilities::query(&gpu.adapter, &gpu.device),
    );
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let mut cx = ExportContext {
        device: &gpu.device,
        queue: &gpu.queue,
        renderer: &mut renderer,
        scene: &mut scene,
        map,
        roughness: &mut roughness,
    };
    let size = loop {
        match run.step(&mut cx) {
            ExportOutcome::Running(_) => {}
            ExportOutcome::Finished(size, _) => break size,
            ExportOutcome::Failed(message) => panic!("the export failed: {message}"),
        }
    };
    assert_eq!((size.width, size.height), (WIDTH, HEIGHT));

    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&dest).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!((info.width, info.height), (WIDTH, HEIGHT));
    let channels = info.color_type.samples();
    let pixel = |x: u32, y: u32| {
        let i = (y * info.width + x) as usize * channels;
        pixels[i..i + channels].to_vec()
    };
    // Inside the west Landmass, and open water near the bottom left corner.
    assert_ne!(pixel(50, 55), pixel(10, 290), "the Landmasses were drawn");
}
