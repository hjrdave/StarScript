//! A Map saved with paint opens without it (ADR 0026), and a toast says so.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use eframe::egui;
use egui_kittest::Harness;
use starscript_core::file::MapFile;
use starscript_core::{Canvas, DistanceUnit, Map, Scale};
use starscript_desktop::DesktopApp;

const DROPPED: &str = "This Map had paint, which StarScript no longer supports. It was left out.";

fn app() -> Harness<'static, DesktopApp> {
    let mut harness = Harness::builder()
        .with_step_dt(0.25)
        .with_size(egui::vec2(1280.0, 800.0))
        .build_eframe(|cc| DesktopApp::with_recovery_dir(cc, None));
    harness.run();
    harness
}

/// Saves an empty Map at `path`, then gives the file `strokes` as an older StarScript did.
fn saved_map(path: &Path, strokes: Option<&str>) {
    let map = Map::new(Canvas::new(
        1024,
        768,
        Scale::new(0.25, DistanceUnit::Miles),
    ));
    MapFile::create(path, &map, None).unwrap();
    if let Some(strokes) = strokes {
        let conn = rusqlite::Connection::open(path).unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO meta (key, value) VALUES ('strokes', ?1)",
            [strokes],
        )
        .unwrap();
    }
}

/// The newest toast's text.
fn notice(harness: &Harness<'static, DesktopApp>) -> Option<String> {
    harness
        .state()
        .editor()
        .notice()
        .map(|toast| toast.text.clone())
}

#[test]
fn opening_a_map_with_paint_says_it_was_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("painted.ssmap");
    saved_map(
        &path,
        Some(
            r#"[{"id":"0190a0b0-0000-7000-8000-000000000001","points":[[1.0,1.0]],"color":[0,0,0,255],"size":8.0,"softness":0.0,"opacity":1.0}]"#,
        ),
    );
    let mut harness = app();
    assert!(harness.state_mut().open_path(&path));
    harness.run();
    assert_eq!(notice(&harness).as_deref(), Some(DROPPED));
    // Leaving the paint out is not an edit.
    let app = harness.state();
    assert!(!app.tabs()[app.active_tab()].has_unsaved_changes());
}

#[test]
fn opening_a_map_without_paint_says_nothing_about_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plain.ssmap");
    saved_map(&path, None);
    let mut harness = app();
    assert!(harness.state_mut().open_path(&path));
    harness.run();
    assert_ne!(notice(&harness).as_deref(), Some(DROPPED));
}
