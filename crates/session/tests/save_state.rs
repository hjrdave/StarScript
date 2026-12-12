//! Opening and saving a Map file through the public API, as a CLI or MCP server would.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use starscript_core::{Canvas, DistanceUnit, Map, Scale};
use starscript_session::{EXTENSION, SaveState, with_extension};

fn map() -> Map {
    Map::new(Canvas::new(100, 100, Scale::new(1.0, DistanceUnit::Miles)))
}

#[test]
fn a_new_map_is_untitled_unchanged_and_cannot_save_without_a_path() {
    let map = map();
    let mut state = SaveState::default();
    assert_eq!(state.name(), "Untitled");
    assert_eq!(state.path(), None);
    assert_eq!(state.save_generation(), None);
    assert!(!state.has_unsaved_changes(&map));
    assert!(state.save(&map, None).is_none());
}

#[test]
fn save_as_makes_the_file_the_open_one_and_open_reads_it_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Coast.ssmap");
    let mut map = map();
    map.export_settings.transparent_background = true;
    let mut state = SaveState::default();

    state.save_as(&path, &map, None).unwrap();
    assert_eq!(state.path(), Some(path.as_path()));
    assert_eq!(state.name(), "Coast.ssmap");
    assert!(state.save_generation().is_some());
    assert!(!state.has_unsaved_changes(&map));

    let (reopened, loaded) = SaveState::open(&path).unwrap();
    assert_eq!(reopened.path(), Some(path.as_path()));
    assert!(loaded.export_settings.transparent_background);
    assert!(!reopened.has_unsaved_changes(&loaded));
    assert!(!reopened.dropped_paint());
}

#[test]
fn saving_again_writes_to_the_open_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.ssmap");
    let mut map = map();
    let mut state = SaveState::default();
    state.save_as(&path, &map, None).unwrap();

    map.brush_settings.land_paint.size = 90.0;
    assert!(state.has_unsaved_changes(&map));
    state.save(&map, None).unwrap().unwrap();
    assert!(!state.has_unsaved_changes(&map));

    let (_, loaded) = SaveState::open(&path).unwrap();
    assert_eq!(loaded.brush_settings.land_paint.size, 90.0);
}

#[test]
fn save_as_a_new_path_keeps_the_old_file_and_moves_on() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.ssmap");
    let second = dir.path().join("second.ssmap");
    let map = map();
    let mut state = SaveState::default();
    state.save_as(&first, &map, None).unwrap();
    state.save_as(&second, &map, None).unwrap();

    assert_eq!(state.path(), Some(second.as_path()));
    assert!(first.exists() && second.exists());
}

#[test]
fn a_recovered_map_has_unsaved_changes_until_saved() {
    let map = map();
    let state = SaveState::recovered();
    assert!(state.has_unsaved_changes(&map));
}

#[test]
fn opening_a_missing_file_fails() {
    let dir = tempfile::tempdir().unwrap();
    assert!(SaveState::open(&dir.path().join("missing.ssmap")).is_err());
}

#[test]
fn with_extension_adds_the_map_file_extension_once() {
    assert_eq!(EXTENSION, "ssmap");
    assert_eq!(
        with_extension(PathBuf::from("maps/Coast")),
        PathBuf::from("maps/Coast.ssmap")
    );
    assert_eq!(
        with_extension(PathBuf::from("maps/Coast.ssmap")),
        PathBuf::from("maps/Coast.ssmap")
    );
}
