//! The Layer tree is at most `MAX_NESTING` levels deep, on open and in Commands (#637).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use rusqlite::Connection;
use starscript_core::file::{FileError, MapFile};
use starscript_core::{
    Canvas, Command, DistanceUnit, Group, Id, InvariantError, MAX_NESTING, Map, Node, Scale,
    Subtree,
};

fn empty_map() -> Map {
    Map::new(Canvas::new(100, 100, Scale::new(1.0, DistanceUnit::Miles)))
}

fn empty_group(map: &mut Map, parent: Option<Id>) -> Result<Id, starscript_core::CommandError> {
    let id = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id,
        parent,
        index: None,
        name: "Group".into(),
    })?;
    Ok(id)
}

/// A chain of `levels` Groups, each inside the one before. Returns the ids, top first.
fn chain(map: &mut Map, parent: Option<Id>, levels: usize) -> Vec<Id> {
    let mut ids = Vec::new();
    let mut parent = parent;
    for _ in 0..levels {
        let id = empty_group(map, parent).unwrap();
        ids.push(id);
        parent = Some(id);
    }
    ids
}

fn group_subtree(levels: usize) -> Subtree {
    let mut tree = Subtree {
        id: Id::new(),
        node: Node::Group(Group::new("Group")),
        children: Vec::new(),
    };
    for _ in 1..levels {
        tree = Subtree {
            id: Id::new(),
            node: Node::Group(Group::new("Group")),
            children: vec![tree],
        };
    }
    tree
}

#[test]
fn groups_nest_down_to_the_limit_and_no_further() {
    let mut map = empty_map();
    let ids = chain(&mut map, None, MAX_NESTING);
    assert!(empty_group(&mut map, ids.last().copied()).is_err());
    // One level up still has room.
    assert!(empty_group(&mut map, Some(ids[MAX_NESTING - 2])).is_ok());
}

#[test]
fn a_move_that_would_go_too_deep_is_refused() {
    let mut map = empty_map();
    let deep = chain(&mut map, None, MAX_NESTING - 1);
    let pair = chain(&mut map, None, 2);
    let into = |map: &mut Map, parent: Id| {
        map.execute(&Command::Move {
            id: pair[0],
            parent: Some(parent),
            index: 0,
        })
    };
    // At the bottom of the chain, the pair's lower Group would sit at MAX_NESTING + 1.
    assert!(into(&mut map, deep[MAX_NESTING - 2]).is_err());
    assert_eq!(map.parent(pair[0]), None);
    assert!(into(&mut map, deep[MAX_NESTING - 3]).is_ok());
}

#[test]
fn a_view_deeper_than_the_limit_is_refused() {
    let view = |levels| {
        let mut view = empty_map().view();
        view.layers = vec![group_subtree(levels)];
        view
    };
    assert!(Map::from_view(view(MAX_NESTING)).is_ok());
    assert!(matches!(
        Map::from_view(view(MAX_NESTING + 1)),
        Err(InvariantError::TooDeep(_))
    ));
}

/// Saves a Map with one Group, then adds `extra` Group rows nested under it, straight into
/// the file as a crafted file would have them.
fn crafted_file(extra: usize) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("deep.ssmap");
    let mut map = empty_map();
    let top = empty_group(&mut map, None).unwrap();
    MapFile::create(&path, &map, None).unwrap();

    let mut conn = Connection::open(&path).unwrap();
    let props: String = conn
        .query_row(
            "SELECT props FROM nodes WHERE id = ?1",
            [top.as_uuid().as_bytes().as_slice()],
            |row| row.get(0),
        )
        .unwrap();
    let tx = conn.transaction().unwrap();
    {
        let mut insert = tx
            .prepare(
                "INSERT INTO nodes (id, parent, ord, kind, props) VALUES (?1, ?2, 0, 'layer', ?3)",
            )
            .unwrap();
        let mut parent = *top.as_uuid().as_bytes();
        for _ in 0..extra {
            let id = *Id::new().as_uuid().as_bytes();
            insert
                .execute((id.as_slice(), parent.as_slice(), &props))
                .unwrap();
            parent = id;
        }
    }
    tx.commit().unwrap();
    (dir, path)
}

#[test]
fn a_file_at_the_limit_opens() {
    let (_dir, path) = crafted_file(MAX_NESTING - 1);
    let (_, map) = MapFile::open(&path).unwrap();
    assert_eq!(map.ids().count(), MAX_NESTING);
}

#[test]
fn a_file_nested_too_deep_is_damaged() {
    let (_dir, path) = crafted_file(MAX_NESTING);
    let err = MapFile::open(&path).unwrap_err();
    assert!(
        matches!(&err, FileError::Damaged(what) if what.contains("levels deep")),
        "{err}"
    );
}

/// The file from the audit nested 200,000 Groups and overflowed the stack. Opening it now
/// fails with an error.
#[test]
fn a_very_deep_file_fails_without_overflowing_the_stack() {
    let (_dir, path) = crafted_file(100_000);
    assert!(matches!(MapFile::open(&path), Err(FileError::Damaged(_))));
}
