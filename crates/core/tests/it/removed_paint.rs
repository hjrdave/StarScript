//! Paint was removed (ADR 0026): a file saved with paint strokes still opens, without them,
//! and its next save removes them.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use rusqlite::Connection;
use starscript_core::file::MapFile;
use starscript_core::{BrushSettings, Canvas, DistanceUnit, Map, Scale};

/// Two strokes as format 1.19 to 1.32 wrote them: a paint stroke and an eraser stroke.
const STROKES: &str = r#"[
    {"id":"0190a0b0-0000-7000-8000-000000000001","points":[[10.0,10.0],[60.0,40.0]],
     "color":[194,77,58,255],"size":48.0,"softness":0.3,"opacity":1.0},
    {"id":"0190a0b0-0000-7000-8000-000000000002","points":[[30.0,20.0]],
     "color":[0,0,0,255],"size":24.0,"softness":0.0,"opacity":1.0,"erase":true}
]"#;

/// A saved Map whose file then has `strokes` set to `strokes`, as an older StarScript left it.
fn saved_with_strokes(dir: &tempfile::TempDir, strokes: &str) -> std::path::PathBuf {
    let path = dir.path().join("painted.ssmap");
    let map = Map::new(Canvas::new(800, 600, Scale::new(1.0, DistanceUnit::Miles)));
    MapFile::create(&path, &map, None).unwrap();
    set_meta(&path, "strokes", strokes);
    path
}

fn set_meta(path: &std::path::Path, key: &str, value: &str) {
    let conn = Connection::open(path).unwrap();
    conn.execute(
        "INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)",
        [key, value],
    )
    .unwrap();
}

fn meta(path: &std::path::Path, key: &str) -> Option<String> {
    let conn = Connection::open(path).unwrap();
    conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |row| {
        row.get(0)
    })
    .ok()
}

#[test]
fn a_file_with_paint_opens_without_it_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let path = saved_with_strokes(&dir, STROKES);
    let (file, map) = MapFile::open(&path).unwrap();
    assert!(file.dropped_paint());
    let view = serde_json::to_value(map.view()).unwrap();
    assert!(view.get("strokes").is_none());
    // Leaving the paint out is not an edit.
    assert_eq!(map.revision(), file.saved_revision());
}

#[test]
fn saving_removes_the_paint_from_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = saved_with_strokes(&dir, STROKES);
    let (mut file, map) = MapFile::open(&path).unwrap();
    file.save(&map, None).unwrap();
    assert_eq!(meta(&path, "strokes"), None);
    let (file, _) = MapFile::open(&path).unwrap();
    assert!(!file.dropped_paint());
}

#[test]
fn save_as_leaves_the_paint_out_of_the_copy() {
    let dir = tempfile::tempdir().unwrap();
    let path = saved_with_strokes(&dir, STROKES);
    let (mut file, map) = MapFile::open(&path).unwrap();
    let copy = dir.path().join("copy.ssmap");
    file.save_as(&copy, &map, None).unwrap();
    assert_eq!(meta(&copy, "strokes"), None);
}

#[test]
fn damaged_paint_does_not_stop_a_file_opening() {
    let dir = tempfile::tempdir().unwrap();
    for damaged in [
        r#"[{"id":"not an id","points":[]}]"#,
        r#"[{"size":-1.0}]"#,
        "not json at all",
    ] {
        let path = saved_with_strokes(&dir, damaged);
        let (file, _) = MapFile::open(&path).unwrap();
        assert!(file.dropped_paint(), "{damaged}");
    }
}

#[test]
fn an_empty_strokes_key_is_no_paint() {
    let dir = tempfile::tempdir().unwrap();
    let path = saved_with_strokes(&dir, "[]");
    let (file, _) = MapFile::open(&path).unwrap();
    assert!(!file.dropped_paint());
}

#[test]
fn a_map_without_paint_has_none_to_drop() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plain.ssmap");
    let map = Map::new(Canvas::new(800, 600, Scale::new(1.0, DistanceUnit::Miles)));
    MapFile::create(&path, &map, None).unwrap();
    let (file, _) = MapFile::open(&path).unwrap();
    assert!(!file.dropped_paint());
    assert_eq!(meta(&path, "strokes"), None);
}

#[test]
fn the_paint_tool_brush_settings_are_ignored_and_not_saved_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = saved_with_strokes(&dir, "[]");
    set_meta(
        &path,
        "brush_settings",
        r#"{"water_paint_size":64.0,"paint_color":[17,34,51,255],
            "painting":{"size":30.0,"softness":0.8,"opacity":0.5},"erasing":{"size":90.0}}"#,
    );
    let (mut file, map) = MapFile::open(&path).unwrap();
    assert_eq!(
        map.brush_settings,
        BrushSettings {
            water_paint_size: 64.0,
            ..BrushSettings::default()
        }
    );
    file.save(&map, None).unwrap();
    let saved: serde_json::Value =
        serde_json::from_str(&meta(&path, "brush_settings").unwrap()).unwrap();
    assert_eq!(saved["water_paint_size"], 64.0);
    for field in ["paint_color", "painting", "erasing"] {
        assert!(saved.get(field).is_none(), "{field} was saved");
    }
}
