//! A Map file can come from anyone, so nothing its schema stores runs (#637 finding 3).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use std::path::PathBuf;

use rusqlite::Connection;
use starscript_core::file::{FileError, MapFile, read_canvas, read_preview};
use starscript_core::{Canvas, DistanceUnit, Map, Scale};

fn saved_map() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("crafted.ssmap");
    let map = Map::new(Canvas::new(100, 100, Scale::new(1.0, DistanceUnit::Miles)));
    MapFile::create(&path, &map, None).unwrap();
    (dir, path)
}

fn craft(path: &PathBuf, sql: &str) {
    Connection::open(path).unwrap().execute_batch(sql).unwrap();
}

fn assert_refused(path: &PathBuf, what: &str) {
    for result in [
        MapFile::open(path).map(|_| ()),
        read_preview(path).map(|_| ()),
        read_canvas(path).map(|_| ()),
    ] {
        assert!(
            matches!(&result, Err(FileError::Damaged(text)) if text.contains(what)),
            "{result:?}"
        );
    }
}

#[test]
fn a_file_with_a_trigger_is_refused() {
    let (_dir, path) = saved_map();
    craft(
        &path,
        "CREATE TABLE stolen (value);
         CREATE TRIGGER copy AFTER UPDATE ON meta BEGIN
             INSERT INTO stolen VALUES (new.value);
         END;",
    );
    assert_refused(&path, "trigger called copy");
}

#[test]
fn a_view_in_place_of_a_table_is_refused() {
    let (_dir, path) = saved_map();
    craft(
        &path,
        "ALTER TABLE meta RENAME TO real_meta;
         CREATE VIEW meta AS SELECT * FROM real_meta;",
    );
    assert_refused(&path, "view called meta");
}

#[test]
fn an_index_in_place_of_a_table_is_refused() {
    let (_dir, path) = saved_map();
    craft(
        &path,
        "DROP TABLE embedded;
         CREATE INDEX embedded ON nodes (kind);",
    );
    assert_refused(&path, "index called embedded");
}

/// A newer minor format may add a table (ADR 0005). It opens, and a save keeps it.
#[test]
fn an_unknown_table_and_index_are_kept() {
    let (_dir, path) = saved_map();
    craft(
        &path,
        "CREATE TABLE future (key TEXT PRIMARY KEY, value);
         CREATE INDEX future_by_value ON future (value);
         INSERT INTO future VALUES ('a', 1);",
    );
    let (mut file, map) = MapFile::open(&path).unwrap();
    file.save(&map, None).unwrap();
    drop(file);
    let count: i64 = Connection::open(&path)
        .unwrap()
        .query_row("SELECT count(*) FROM future", [], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 1);
    assert!(read_preview(&path).is_ok());
}
