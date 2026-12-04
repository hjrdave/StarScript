//! Attach to Layer Below: a Layer, a Group or an Object, clips to the Landmasses in the Layer
//! below it (ADR 0018).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use starscript_core::file::MapFile;
use starscript_core::{
    Canvas, Command, CommandError, DistanceUnit, History, Id, Map, MultiPolygon, Node, Polygon,
    Scale, Stamp,
};

fn new_map() -> Map {
    Map::new(Canvas::new(100, 100, Scale::new(1.0, DistanceUnit::Miles)))
}

fn empty_group(map: &mut Map, parent: Option<Id>) -> Id {
    let id = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id,
        parent,
        index: None,
        name: "Layer".into(),
    })
    .unwrap();
    id
}

fn land(map: &mut Map, parent: Id) -> Id {
    land_in(map, Some(parent))
}

fn land_in(map: &mut Map, parent: Option<Id>) -> Id {
    let id = Id::new();
    map.execute(&Command::CreateLandmass {
        id,
        parent,
        index: None,
        geometry: MultiPolygon(vec![Polygon {
            exterior: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]],
            holes: Vec::new(),
        }]),
        fill: None,
    })
    .unwrap();
    id
}

fn stamp(map: &mut Map, parent: Id) -> Id {
    stamp_in(map, Some(parent))
}

fn stamp_in(map: &mut Map, parent: Option<Id>) -> Id {
    let id = Id::new();
    map.execute(&Command::CreateStamp {
        id,
        parent,
        index: None,
        stamp: Box::new(Stamp::default()),
    })
    .unwrap();
    id
}

fn attach(map: &mut Map, id: Id, attached: bool) -> Result<(), CommandError> {
    map.execute(&Command::SetAttached { id, attached })
        .map(|_| ())
}

fn is_attached(map: &Map, id: Id) -> bool {
    match map.node(id) {
        Some(Node::Group(group)) => group.attached,
        Some(Node::Object(object)) => object.attached,
        None => false,
    }
}

#[test]
fn an_attached_layer_clips_to_the_landmasses_in_the_layer_below_at_any_depth() {
    let mut map = new_map();
    let below = empty_group(&mut map, None);
    let above = empty_group(&mut map, None);
    let (a, b) = (land(&mut map, below), land(&mut map, below));
    // A Group inside the Layer below counts too, and a Stamp in it does not.
    let group = empty_group(&mut map, Some(below));
    let deep = land(&mut map, group);
    stamp(&mut map, group);
    let covered = stamp(&mut map, above);

    assert!(map.clip_targets(covered).is_empty());
    attach(&mut map, above, true).unwrap();
    assert!(is_attached(&map, above));
    let mut targets = map.clip_targets(covered);
    targets.sort();
    let mut expected = vec![a, b, deep];
    expected.sort();
    assert_eq!(targets, expected);

    attach(&mut map, above, false).unwrap();
    assert!(map.clip_targets(covered).is_empty());
}

#[test]
fn the_layer_below_is_in_the_same_parent_and_the_lowest_has_none() {
    let mut map = new_map();
    let bottom = empty_group(&mut map, None);
    let top = empty_group(&mut map, None);
    assert_eq!(map.layer_below(top), Some(bottom));
    assert_eq!(map.layer_below(bottom), None);
    assert_eq!(
        attach(&mut map, bottom, true),
        Err(CommandError::NothingBelow(bottom))
    );
    // Inside a Group, "below" is the next one down in that Group, not outside it.
    let group = empty_group(&mut map, None);
    let (low, high) = (
        empty_group(&mut map, Some(group)),
        empty_group(&mut map, Some(group)),
    );
    assert_eq!(map.layer_below(high), Some(low));
    assert_eq!(map.layer_below(low), None);
}

#[test]
fn a_group_nested_in_an_attached_group_clips_the_same_way_and_a_nearer_setting_wins() {
    let mut map = new_map();
    let below = empty_group(&mut map, None);
    let a = land(&mut map, below);
    let group = empty_group(&mut map, None);
    let inner = empty_group(&mut map, Some(group));
    let covered = stamp(&mut map, inner);
    attach(&mut map, group, true).unwrap();
    assert_eq!(map.clip_targets(covered), vec![a]);

    // The inner Group's own Clip replaces the Group's.
    let other = land(&mut map, below);
    map.execute(&Command::SetClip {
        id: inner,
        target: Some(other),
    })
    .unwrap();
    assert_eq!(map.clip_targets(covered), vec![other]);
}

#[test]
fn attaching_replaces_a_clip_to_one_landmass_in_the_same_step_and_undo_restores_it() {
    let mut map = new_map();
    let below = empty_group(&mut map, None);
    let a = land(&mut map, below);
    let above = empty_group(&mut map, None);
    map.execute(&Command::SetClip {
        id: above,
        target: Some(a),
    })
    .unwrap();
    let mut history = History::default();
    history
        .execute_step(
            &mut map,
            &Command::SetAttached {
                id: above,
                attached: true,
            },
            vec![],
        )
        .unwrap();
    let Some(Node::Group(l)) = map.node(above) else {
        panic!("a Layer")
    };
    assert!(l.attached && l.clip.is_none());
    assert_eq!(history.undo_label(), Some("Attach to Layer Below"));
    history.undo(&mut map).unwrap();
    let Some(Node::Group(l)) = map.node(above) else {
        panic!("a Layer")
    };
    assert!(!l.attached && l.clip == Some(a));
}

#[test]
fn a_locked_group_refuses_and_so_does_an_object_inside_it() {
    let mut map = new_map();
    let below = empty_group(&mut map, None);
    let above = empty_group(&mut map, None);
    let s = stamp(&mut map, above);
    map.execute(&Command::SetLocked {
        id: above,
        locked: true,
    })
    .unwrap();
    assert_eq!(
        attach(&mut map, above, true),
        Err(CommandError::Locked(above))
    );
    assert!(matches!(
        attach(&mut map, s, true),
        Err(CommandError::InLockedGroup { .. })
    ));
    let _ = below;
}

#[test]
fn an_attached_group_survives_a_save_and_reopen_and_older_files_open_unattached() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("attached.ssmap");
    let mut map = new_map();
    let below = empty_group(&mut map, None);
    land(&mut map, below);
    let above = empty_group(&mut map, None);
    attach(&mut map, above, true).unwrap();
    MapFile::create(&path, &map, None).unwrap();
    let (_, reopened) = MapFile::open(&path).unwrap();
    assert!(is_attached(&reopened, above));
    assert_eq!(reopened.view(), map.view());

    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(
        "UPDATE nodes SET props = json_remove(props, '$.attached') WHERE kind = 'layer';
         UPDATE meta SET value = '1.11' WHERE key = 'format_version';",
    )
    .unwrap();
    drop(conn);
    let (_, old) = MapFile::open(&path).unwrap();
    assert!(!is_attached(&old, above));
}

#[test]
fn an_object_attaches_to_the_landmass_just_below_it_and_undo_releases_it() {
    let mut map = new_map();
    let coast = land_in(&mut map, None);
    let covered = stamp_in(&mut map, None);
    assert_eq!(map.layer_below(covered), Some(coast));
    assert!(map.clip_targets(covered).is_empty());

    let mut history = History::default();
    history
        .execute_step(
            &mut map,
            &Command::SetAttached {
                id: covered,
                attached: true,
            },
            vec![],
        )
        .unwrap();
    assert!(is_attached(&map, covered));
    assert_eq!(map.clip_targets(covered), vec![coast]);
    assert_eq!(history.undo_label(), Some("Attach to Layer Below"));
    history.undo(&mut map).unwrap();
    assert!(!is_attached(&map, covered));
    assert!(map.clip_targets(covered).is_empty());
    // The lowest row has nothing to attach to.
    assert_eq!(
        attach(&mut map, coast, true),
        Err(CommandError::NothingBelow(coast))
    );
}

#[test]
fn the_layer_below_is_the_row_just_below_of_any_kind() {
    let mut map = new_map();
    let group = empty_group(&mut map, None);
    let inner = land(&mut map, group);
    let coast = land_in(&mut map, None);
    let top = empty_group(&mut map, None);
    // A top-level Landmass between two Groups is the Layer below the upper one.
    assert_eq!(map.layer_below(top), Some(coast));
    assert_eq!(map.layer_below(coast), Some(group));
    let covered = stamp(&mut map, top);
    attach(&mut map, top, true).unwrap();
    assert_eq!(map.clip_targets(covered), vec![coast]);
    // An Object attached to a Group clips to every Landmass in it.
    attach(&mut map, coast, true).unwrap();
    assert_eq!(map.clip_targets(coast), vec![inner]);
    // A Layer below with no Landmass clips to nothing.
    let marker = stamp_in(&mut map, None);
    let label = stamp_in(&mut map, None);
    attach(&mut map, label, true).unwrap();
    assert_eq!(map.layer_below(label), Some(marker));
    assert!(map.clip_targets(label).is_empty());
}

#[test]
fn an_objects_own_attach_replaces_its_groups_setting() {
    let mut map = new_map();
    let below = empty_group(&mut map, None);
    let a = land(&mut map, below);
    let group = empty_group(&mut map, None);
    let b = land(&mut map, group);
    let covered = stamp(&mut map, group);
    let plain = stamp(&mut map, group);
    attach(&mut map, group, true).unwrap();
    assert_eq!(map.clip_targets(covered), vec![a]);
    // Attached itself, the Stamp clips to the Landmass just below it in the Group.
    attach(&mut map, covered, true).unwrap();
    assert_eq!(map.clip_targets(covered), vec![b]);
    assert_eq!(map.clip_targets(plain), vec![a]);
}

#[test]
fn an_attached_object_survives_a_save_and_reopen_and_older_files_open_unattached() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("attached-object.ssmap");
    let mut map = new_map();
    let low = land_in(&mut map, None);
    // A Landmass keeps its geometry apart from its props, so check one as well as a Stamp.
    let high = land_in(&mut map, None);
    let covered = stamp_in(&mut map, None);
    attach(&mut map, high, true).unwrap();
    attach(&mut map, covered, true).unwrap();
    MapFile::create(&path, &map, None).unwrap();
    let (file, reopened) = MapFile::open(&path).unwrap();
    assert_eq!(file.format_version().to_string(), "1.29");
    assert!(is_attached(&reopened, high) && is_attached(&reopened, covered));
    assert!(!is_attached(&reopened, low));
    assert_eq!(reopened.view(), map.view());
    drop(file);

    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(
        "UPDATE nodes SET props = json_remove(props, '$.attached');
         UPDATE meta SET value = '1.22' WHERE key = 'format_version';",
    )
    .unwrap();
    drop(conn);
    let (_, old) = MapFile::open(&path).unwrap();
    assert!(!is_attached(&old, high) && !is_attached(&old, covered));
}
