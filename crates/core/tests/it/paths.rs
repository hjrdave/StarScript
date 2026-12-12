//! Paths through the public API: Commands through History, the Map file, duplication and box
//! picking (ADR 0033).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use starscript_core::file::MapFile;
use starscript_core::{
    Canvas, Color, Command, CommandError, DEFAULT_BUDGET_BYTES, DistanceUnit, ExecuteError,
    History, Id, Map, Node, ObjectKind, Path, PathPattern, PathPoint, PathStyle, Rect, Scale,
    paths_in_box,
};

fn map() -> Map {
    Map::new(Canvas::new(
        2048,
        2048,
        Scale::new(1.0, DistanceUnit::Miles),
    ))
}

fn road() -> Path {
    Path::new(vec![
        PathPoint::new([100.0, 100.0]),
        PathPoint::new([300.0, 250.0]),
        PathPoint::straight([600.0, 250.0]),
    ])
}

fn add_path(map: &mut Map, history: &mut History, path: Path) -> Id {
    let id = Id::new();
    history
        .execute_step(
            map,
            &Command::CreatePath {
                id,
                parent: None,
                index: None,
                path: Box::new(path),
            },
            vec![],
        )
        .unwrap();
    id
}

fn path(map: &Map, id: Id) -> &Path {
    match map.node(id) {
        Some(Node::Object(object)) => match &object.kind {
            ObjectKind::Path(path) => path,
            other => panic!("not a Path: {other:?}"),
        },
        other => panic!("not an Object: {other:?}"),
    }
}

#[test]
fn adding_a_path_undoes_and_redoes() {
    let mut map = map();
    let mut history = History::new(DEFAULT_BUDGET_BYTES);
    let id = add_path(&mut map, &mut history, road());
    assert_eq!(path(&map, id), &road());
    assert_eq!(history.undo_label(), Some("Add Path"));
    match map.node(id) {
        Some(Node::Object(object)) => assert_eq!(object.name.as_deref(), Some("Path 001")),
        other => panic!("{other:?}"),
    }

    history.undo(&mut map).unwrap();
    assert_eq!(map.node(id), None);
    history.redo(&mut map).unwrap();
    assert_eq!(path(&map, id), &road());
}

#[test]
fn editing_the_points_undoes_and_redoes() {
    let mut map = map();
    let mut history = History::new(DEFAULT_BUDGET_BYTES);
    let id = add_path(&mut map, &mut history, road());
    let mut edited = road().with_closed(true);
    edited.points[1].position = [320.0, 400.0];
    history
        .execute_step(
            &mut map,
            &Command::SetPath {
                id,
                path: Box::new(edited.clone()),
            },
            vec![],
        )
        .unwrap();
    assert_eq!(path(&map, id), &edited);

    history.undo(&mut map).unwrap();
    assert_eq!(path(&map, id), &road());
    history.redo(&mut map).unwrap();
    assert_eq!(path(&map, id), &edited);
}

#[test]
fn changing_the_style_keeps_the_points_and_undoes() {
    let mut map = map();
    let mut history = History::new(DEFAULT_BUDGET_BYTES);
    let a = add_path(&mut map, &mut history, road());
    let b = add_path(&mut map, &mut history, road().with_closed(true));
    let border = PathStyle::picked("Border").unwrap();
    history
        .execute_step(
            &mut map,
            &Command::SetPathStyle {
                ids: vec![a, b],
                style: border.clone(),
            },
            vec![],
        )
        .unwrap();
    assert_eq!(path(&map, a).style, border);
    assert_eq!(path(&map, b).style, border);
    assert_eq!(path(&map, a).points, road().points);

    history.undo(&mut map).unwrap();
    assert_eq!(path(&map, a).style, PathStyle::default());
    assert_eq!(path(&map, b).style, PathStyle::default());
    history.redo(&mut map).unwrap();
    assert_eq!(path(&map, b).style, border);
}

#[test]
fn deleting_a_path_undoes_and_redoes() {
    let mut map = map();
    let mut history = History::new(DEFAULT_BUDGET_BYTES);
    let id = add_path(&mut map, &mut history, road());
    history
        .execute_step(&mut map, &Command::Delete { ids: vec![id] }, vec![])
        .unwrap();
    assert_eq!(map.node(id), None);
    history.undo(&mut map).unwrap();
    assert_eq!(path(&map, id), &road());
    history.redo(&mut map).unwrap();
    assert_eq!(map.node(id), None);
}

#[test]
fn invalid_paths_and_other_kinds_are_refused() {
    let mut map = map();
    let mut history = History::new(DEFAULT_BUDGET_BYTES);
    let one_point = Path::new(vec![PathPoint::new([0.0, 0.0])]);
    let err = history
        .execute_step(
            &mut map,
            &Command::CreatePath {
                id: Id::new(),
                parent: None,
                index: None,
                path: Box::new(one_point),
            },
            vec![],
        )
        .unwrap_err();
    assert!(
        matches!(err, ExecuteError::Command(CommandError::InvalidPath { .. })),
        "{err}"
    );

    let id = add_path(&mut map, &mut history, road());
    let too_thin = PathStyle {
        width: 0.0,
        ..PathStyle::default()
    };
    let err = history
        .execute_step(
            &mut map,
            &Command::SetPathStyle {
                ids: vec![id],
                style: too_thin,
            },
            vec![],
        )
        .unwrap_err();
    assert!(
        matches!(err, ExecuteError::Command(CommandError::InvalidPath { .. })),
        "{err}"
    );

    let group = Id::new();
    history
        .execute_step(
            &mut map,
            &Command::CreateEmptyGroup {
                id: group,
                parent: None,
                index: None,
                name: "Roads".into(),
            },
            vec![],
        )
        .unwrap();
    let err = history
        .execute_step(
            &mut map,
            &Command::SetPath {
                id: group,
                path: Box::new(road()),
            },
            vec![],
        )
        .unwrap_err();
    assert!(
        matches!(err, ExecuteError::Command(CommandError::NotAPath(_))),
        "{err}"
    );
}

#[test]
fn a_locked_path_refuses_edits() {
    let mut map = map();
    let mut history = History::new(DEFAULT_BUDGET_BYTES);
    let id = add_path(&mut map, &mut history, road());
    history
        .execute_step(&mut map, &Command::SetLocked { id, locked: true }, vec![])
        .unwrap();
    let err = history
        .execute_step(
            &mut map,
            &Command::SetPathStyle {
                ids: vec![id],
                style: PathStyle::picked("Road").unwrap(),
            },
            vec![],
        )
        .unwrap_err();
    assert!(
        matches!(err, ExecuteError::Command(CommandError::Locked(_))),
        "{err}"
    );
}

#[test]
fn paths_and_styles_survive_saving_and_opening() {
    let mut map = map();
    let mut history = History::new(DEFAULT_BUDGET_BYTES);
    let open = add_path(&mut map, &mut history, road());
    let styled = PathStyle {
        pattern: PathPattern::Dotted,
        width: 2.5,
        color: Color::rgba(0x12, 0x34, 0x56, 0x78),
        preset: None,
        ..PathStyle::default()
    };
    let closed = add_path(
        &mut map,
        &mut history,
        road().with_closed(true).with_style(styled),
    );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("paths.ssmap");
    MapFile::create(&file, &map, None).unwrap();
    let (_, opened) = MapFile::open(&file).unwrap();
    assert_eq!(path(&opened, open), path(&map, open));
    assert_eq!(path(&opened, closed), path(&map, closed));
    assert_eq!(opened.node(closed), map.node(closed));
}

#[test]
fn a_duplicated_path_moves_by_the_offset() {
    let mut map = map();
    let mut history = History::new(DEFAULT_BUDGET_BYTES);
    let id = add_path(&mut map, &mut history, road());
    let copy = Id::new();
    history
        .execute_step(
            &mut map,
            &Command::Duplicate {
                ids: vec![id],
                new_ids: vec![copy],
                offset: [50.0, 10.0],
            },
            vec![],
        )
        .unwrap();
    assert_eq!(path(&map, copy).points[0].position, [150.0, 110.0]);
    assert!(path(&map, copy).points[2].straight);
}

#[test]
fn a_box_picks_the_unlocked_paths_it_meets() {
    let mut map = map();
    let mut history = History::new(DEFAULT_BUDGET_BYTES);
    let crossed = add_path(&mut map, &mut history, road());
    let far = add_path(
        &mut map,
        &mut history,
        Path::new(vec![
            PathPoint::new([1000.0, 1000.0]),
            PathPoint::new([1200.0, 1000.0]),
        ]),
    );
    let locked = add_path(&mut map, &mut history, road());
    history
        .execute_step(
            &mut map,
            &Command::SetLocked {
                id: locked,
                locked: true,
            },
            vec![],
        )
        .unwrap();
    // Across the straight leg from (300, 250) to (600, 250), with no point inside.
    let rect = Rect {
        min: [400.0, 240.0],
        max: [450.0, 260.0],
    };
    assert_eq!(paths_in_box(&map, &rect), vec![crossed]);
    let everything = Rect {
        min: [0.0, 0.0],
        max: [2048.0, 2048.0],
    };
    assert_eq!(paths_in_box(&map, &everything), vec![crossed, far]);
}
