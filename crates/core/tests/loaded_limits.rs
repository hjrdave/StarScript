//! A loaded Map is held to the limits Commands enforce (#637 finding 5).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use std::path::PathBuf;

use rusqlite::Connection;
use starscript_core::file::{FileError, MapFile};
use starscript_core::{
    Blob, Canvas, Command, ContentHash, DistanceUnit, InvariantError, MAX_CANVAS_SIDE, Map,
    MapView, Scale,
};

fn canvas(width: u32, height: u32) -> Canvas {
    Canvas::new(width, height, Scale::new(1.0, DistanceUnit::Miles))
}

fn view() -> MapView {
    Map::new(canvas(100, 100)).view()
}

fn saved(map: &Map) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("crafted.ssmap");
    MapFile::create(&path, map, None).unwrap();
    (dir, path)
}

fn assert_damaged(path: &PathBuf, what: &str) {
    let result = MapFile::open(path);
    assert!(
        matches!(&result, Err(FileError::Damaged(text)) if text.contains(what)),
        "{:?}",
        result.map(|_| ())
    );
}

#[test]
fn the_canvas_sides_must_be_1_to_the_limit() {
    for (width, height) in [
        (0, 100),
        (100, 0),
        (u32::MAX, 0),
        (MAX_CANVAS_SIDE + 1, 100),
    ] {
        let mut bad = view();
        bad.canvas.width = width;
        bad.canvas.height = height;
        assert!(
            matches!(
                Map::from_view(bad),
                Err(InvariantError::InvalidBoard { .. })
            ),
            "{width} by {height}"
        );
    }
    let mut largest = view();
    largest.canvas.width = MAX_CANVAS_SIDE;
    assert!(Map::from_view(largest).is_ok());
}

#[test]
fn a_board_origin_must_be_finite() {
    let mut bad = view();
    bad.canvas.origin = [f64::NAN, 0.0];
    assert!(matches!(
        Map::from_view(bad),
        Err(InvariantError::InvalidBoard { .. })
    ));
    let mut bad = view();
    bad.boards[0].canvas.origin = [0.0, f64::INFINITY];
    assert!(matches!(
        Map::from_view(bad),
        Err(InvariantError::InvalidBoard { .. })
    ));
}

#[test]
fn a_file_with_a_zero_height_canvas_is_damaged() {
    let (_dir, path) = saved(&Map::new(canvas(100, 100)));
    let mut bad = canvas(u32::MAX, 0);
    bad.origin = [0.0, 0.0];
    Connection::open(&path)
        .unwrap()
        .execute(
            "UPDATE meta SET value = ?1 WHERE key = 'canvas'",
            [serde_json::to_string(&bad).unwrap()],
        )
        .unwrap();
    assert_damaged(&path, "is not valid");
}

#[test]
fn resizing_past_the_limit_is_refused() {
    let mut map = Map::new(canvas(100, 100));
    let resize = |width| Command::ResizeCanvas {
        origin: [0.0, 0.0],
        width,
        height: 100,
    };
    assert!(map.execute(&resize(MAX_CANVAS_SIDE + 1)).is_err());
    assert!(map.execute(&resize(MAX_CANVAS_SIDE)).is_ok());
}

#[test]
fn a_blob_must_match_its_hash() {
    let mut bad = view();
    bad.embedded.blobs.insert(
        ContentHash::of(b"the real art"),
        Blob::new(b"other art".as_slice()),
    );
    assert!(matches!(
        Map::from_view(bad),
        Err(InvariantError::BlobHashMismatch(_))
    ));

    let mut good = view();
    good.embedded.blobs.insert(
        ContentHash::of(b"the real art"),
        Blob::new(b"the real art".as_slice()),
    );
    assert!(Map::from_view(good).is_ok());
}

#[test]
fn a_file_whose_blob_was_swapped_is_damaged() {
    let mut start = view();
    let hash = ContentHash::of(b"the real art");
    start
        .embedded
        .blobs
        .insert(hash, Blob::new(b"the real art".as_slice()));
    let (_dir, path) = saved(&Map::from_view(start).unwrap());
    let changed = Connection::open(&path)
        .unwrap()
        .execute(
            "UPDATE blobs SET data = ?1 WHERE hash = ?2",
            (b"other art".as_slice(), hash.as_bytes().as_slice()),
        )
        .unwrap();
    assert_eq!(changed, 1, "the blob was saved");
    assert_damaged(&path, "does not match its content hash");
}
