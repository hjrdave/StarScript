//! Windroses through the public API: the generated star, rhumb lines clipped to an area,
//! Commands with undo and redo, and the Map file (ADR 0035).

use starscript_core::file::{FileError, MapFile};
use starscript_core::{
    AssetRef, Canvas, Color, Command, CommandError, DistanceUnit, History, Id, Map, Node,
    ObjectKind, PathPattern, Point, Rect, RoseStyle, Scale, StarPoint, Windrose,
};

/// Points rounded to 3 decimals, so snapshots don't depend on the last bits.
fn rounded(points: &[Point]) -> Vec<[f64; 2]> {
    let r = |v: f64| {
        let v = (v * 1000.0).round() / 1000.0;
        if v == 0.0 { 0.0 } else { v }
    };
    points.iter().map(|p| [r(p[0]), r(p[1])]).collect()
}

fn rounded_star(star: &[StarPoint]) -> Vec<[Vec<[f64; 2]>; 2]> {
    star.iter()
        .map(|point| [rounded(&point.light), rounded(&point.dark)])
        .collect()
}

#[test]
fn a_four_point_star_has_one_long_point_per_cardinal_direction() {
    let windrose = Windrose::new([0.0, 0.0], 100.0, 4);
    let star = windrose.star();
    assert_eq!(star.len(), 4);
    // North first: its tip straight up, the light half on its left, the dark on its right,
    // each reaching out to a waist a quarter of the size away, halfway to the next point.
    let side = 25.0 * std::f64::consts::FRAC_1_SQRT_2;
    assert_eq!(
        rounded_star(&star[..1]),
        rounded_star(&[StarPoint {
            light: [[0.0, 0.0], [0.0, -100.0], [-side, -side]],
            dark: [[0.0, 0.0], [0.0, -100.0], [side, -side]],
        }])
    );
    let tips: Vec<Point> = star.iter().map(|point| point.light[1]).collect();
    assert_eq!(
        rounded(&tips),
        [[0.0, -100.0], [100.0, 0.0], [0.0, 100.0], [-100.0, 0.0]]
    );
}

#[test]
fn an_eight_point_star_puts_its_shorter_points_first() {
    let windrose = Windrose::new([10.0, 20.0], 100.0, 8);
    let tips: Vec<Point> = windrose.star().iter().map(|point| point.light[1]).collect();
    let short = 70.0 * std::f64::consts::FRAC_1_SQRT_2;
    assert_eq!(
        rounded(&tips),
        rounded(&[
            [10.0 + short, 20.0 - short],
            [10.0 + short, 20.0 + short],
            [10.0 - short, 20.0 + short],
            [10.0 - short, 20.0 - short],
            [10.0, -80.0],
            [110.0, 20.0],
            [10.0, 120.0],
            [-90.0, 20.0],
        ])
    );
}

#[test]
fn rotated_stars_match_their_snapshots() {
    for points in [4, 8, 16, 32] {
        let mut windrose = Windrose::new([50.0, 40.0], 100.0, points);
        windrose.rotation = 30.0;
        insta::assert_json_snapshot!(
            format!("rotated_star_{points}"),
            rounded_star(&windrose.star())
        );
    }
}

#[test]
fn a_rotation_turns_every_tip() {
    let mut windrose = Windrose::new([0.0, 0.0], 100.0, 4);
    windrose.rotation = 90.0;
    let tips: Vec<Point> = windrose.star().iter().map(|point| point.light[1]).collect();
    assert_eq!(
        rounded(&tips),
        [[100.0, 0.0], [0.0, 100.0], [-100.0, 0.0], [0.0, -100.0]]
    );
}

fn canvas() -> Rect {
    Rect {
        min: [0.0, 0.0],
        max: [400.0, 300.0],
    }
}

fn inside(area: Rect, p: Point) -> bool {
    p[0] >= area.min[0] - 1e-9
        && p[0] <= area.max[0] + 1e-9
        && p[1] >= area.min[1] - 1e-9
        && p[1] <= area.max[1] + 1e-9
}

fn on_edge(area: Rect, p: Point) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    near(p[0], area.min[0])
        || near(p[0], area.max[0])
        || near(p[1], area.min[1])
        || near(p[1], area.max[1])
}

#[test]
fn rhumb_lines_run_from_the_center_to_the_edge_of_the_canvas() {
    let windrose = Windrose::new([200.0, 150.0], 50.0, 4);
    let lines = windrose.rhumb_segments(canvas(), canvas());
    assert_eq!(
        lines
            .iter()
            .map(|[a, b]| rounded(&[*a, *b]))
            .collect::<Vec<_>>(),
        [
            [[200.0, 150.0], [200.0, 0.0]],
            [[200.0, 150.0], [400.0, 150.0]],
            [[200.0, 150.0], [200.0, 300.0]],
            [[200.0, 150.0], [0.0, 150.0]],
        ]
    );
}

#[test]
fn rhumb_lines_match_the_points_or_their_own_count() {
    let mut windrose = Windrose::new([200.0, 150.0], 50.0, 16);
    assert_eq!(windrose.rhumb_segments(canvas(), canvas()).len(), 16);
    windrose.rhumb_lines.count = Some(32);
    assert_eq!(windrose.rhumb_segments(canvas(), canvas()).len(), 32);
    windrose.rhumb_lines.shown = false;
    assert!(windrose.rhumb_segments(canvas(), canvas()).is_empty());
}

#[test]
fn rhumb_lines_from_a_center_near_a_corner_stay_inside_and_reach_the_edge() {
    let mut windrose = Windrose::new([5.0, 5.0], 50.0, 32);
    windrose.rotation = 7.0;
    let lines = windrose.rhumb_segments(canvas(), canvas());
    // Even the lines pointing away from the Canvas cross the little of it above or left of
    // the center.
    assert_eq!(lines.len(), 32);
    for [a, b] in lines {
        assert!(inside(canvas(), a) && inside(canvas(), b), "{a:?} {b:?}");
        assert_eq!(rounded(&[a]), [[5.0, 5.0]]);
        assert!(on_edge(canvas(), b), "{b:?} stops short of the edge");
    }
}

#[test]
fn rhumb_lines_from_a_center_outside_the_canvas_are_clipped_to_it() {
    let mut windrose = Windrose::new([-100.0, 150.0], 50.0, 8);
    windrose.rhumb_lines.count = Some(16);
    let lines = windrose.rhumb_segments(canvas(), canvas());
    assert!(!lines.is_empty());
    for [a, b] in &lines {
        assert!(inside(canvas(), *a) && inside(canvas(), *b), "{a:?} {b:?}");
        assert!(
            on_edge(canvas(), *a) && on_edge(canvas(), *b),
            "{a:?} {b:?}"
        );
    }
    // The line due east crosses the whole Canvas.
    assert!(
        lines
            .iter()
            .any(|[a, b]| rounded(&[*a, *b]) == [[0.0, 150.0], [400.0, 150.0]])
    );
}

#[test]
fn rhumb_lines_reach_the_edge_of_the_canvas_not_of_a_larger_view() {
    let windrose = Windrose::new([200.0, 150.0], 50.0, 4);
    let view = Rect {
        min: [-1000.0, -1000.0],
        max: [1000.0, 1000.0],
    };
    let ends: Vec<Point> = windrose
        .rhumb_segments(canvas(), view)
        .iter()
        .map(|line| line[1])
        .collect();
    assert_eq!(
        rounded(&ends),
        [[200.0, 0.0], [400.0, 150.0], [200.0, 300.0], [0.0, 150.0]]
    );
}

#[test]
fn rhumb_lines_from_a_corner_keep_only_those_pointing_in() {
    let windrose = Windrose::new([0.0, 0.0], 50.0, 8);
    let lines = windrose.rhumb_segments(canvas(), canvas());
    // East and south run along the Canvas edges and south-east across it; the rest point away.
    let ends: Vec<Point> = lines.iter().map(|line| line[1]).collect();
    assert_eq!(rounded(&ends), [[400.0, 0.0], [300.0, 300.0], [0.0, 300.0]]);
}

#[test]
fn a_set_length_stops_rhumb_lines_short_and_a_given_area_clips_them() {
    let mut windrose = Windrose::new([200.0, 150.0], 50.0, 4);
    windrose.rhumb_lines.length = Some(60.0);
    let lines = windrose.rhumb_segments(canvas(), canvas());
    assert_eq!(
        rounded(&[lines[0][1], lines[1][1]]),
        [[200.0, 90.0], [260.0, 150.0]]
    );
    let area = Rect {
        min: [210.0, 140.0],
        max: [300.0, 160.0],
    };
    let lines = windrose.rhumb_segments(canvas(), area);
    assert_eq!(lines.len(), 1);
    assert_eq!(rounded(&lines[0]), [[210.0, 150.0], [260.0, 150.0]]);
}

#[test]
fn dashed_rhumb_lines_keep_their_dashes_in_place_when_clipped() {
    let mut windrose = Windrose::new([0.0, 0.0], 10.0, 4);
    windrose.rotation = 90.0;
    windrose.rhumb_lines.count = Some(1);
    windrose.rhumb_lines.pattern = PathPattern::Dashed;
    windrose.rhumb_lines.thickness = 2.0;
    windrose.rhumb_lines.length = Some(30.0);
    let whole = Rect {
        min: [-50.0, -50.0],
        max: [50.0, 50.0],
    };
    let dashes: Vec<_> = windrose
        .rhumb_segments(whole, whole)
        .iter()
        .map(|l| rounded(l))
        .collect();
    // Dashes four times the thickness, with gaps twice it, from the center.
    assert_eq!(
        dashes,
        [
            [[0.0, 0.0], [8.0, 0.0]],
            [[12.0, 0.0], [20.0, 0.0]],
            [[24.0, 0.0], [30.0, 0.0]],
        ]
    );
    let part = Rect {
        min: [5.0, -1.0],
        max: [15.0, 1.0],
    };
    let dashes: Vec<_> = windrose
        .rhumb_segments(whole, part)
        .iter()
        .map(|l| rounded(l))
        .collect();
    assert_eq!(
        dashes,
        [[[5.0, 0.0], [8.0, 0.0]], [[12.0, 0.0], [15.0, 0.0]]]
    );
}

fn map() -> Map {
    Map::new(Canvas::new(400, 300, Scale::new(1.0, DistanceUnit::Miles)))
}

fn windrose(map: &Map, id: Id) -> &Windrose {
    match map.node(id) {
        Some(Node::Object(object)) => match &object.kind {
            ObjectKind::Windrose(windrose) => windrose,
            other => panic!("not a Windrose: {other:?}"),
        },
        other => panic!("not an Object: {other:?}"),
    }
}

fn create(id: Id, parent: Option<Id>, windrose: Windrose) -> Command {
    Command::CreateWindrose {
        id,
        parent,
        index: None,
        windrose: Box::new(windrose),
    }
}

/// A Windrose with every setting away from its default.
fn edited() -> Windrose {
    let mut windrose = Windrose::new([120.5, 80.25], 64.0, 32);
    windrose.rotation = 12.5;
    windrose.rose = RoseStyle::Asset {
        asset: AssetRef::new("compasses", "ornate").unwrap(),
    };
    windrose.rhumb_lines.shown = false;
    windrose.rhumb_lines.count = Some(12);
    windrose.rhumb_lines.length = Some(250.0);
    windrose.rhumb_lines.color = Color::rgba(0x10, 0x20, 0x30, 0x80);
    windrose.rhumb_lines.thickness = 2.5;
    windrose.rhumb_lines.opacity = 0.75;
    windrose.rhumb_lines.pattern = PathPattern::Dashed;
    windrose
}

#[test]
fn windrose_commands_round_trip_through_undo_and_redo() {
    let mut map = map();
    let mut history = History::new(usize::MAX);
    let id = Id::new();
    let state = |map: &Map| (map.children(None).to_vec(), map.node(id).cloned());
    let empty = state(&map);

    let first = Windrose::new([200.0, 150.0], 40.0, 16);
    history
        .execute_step(&mut map, &create(id, None, first.clone()), Vec::new())
        .unwrap();
    assert_eq!(windrose(&map, id), &first);
    assert_eq!(history.undo_label(), Some("Add Windrose"));
    let created = state(&map);

    history
        .execute_step(
            &mut map,
            &Command::SetWindrose {
                id,
                windrose: Box::new(edited()),
            },
            Vec::new(),
        )
        .unwrap();
    assert_eq!(windrose(&map, id), &edited());
    assert_eq!(history.undo_label(), Some("Edit Windrose"));
    let changed = state(&map);

    history
        .execute_step(&mut map, &Command::Delete { ids: vec![id] }, Vec::new())
        .unwrap();
    assert_eq!(map.node(id), None);

    history.undo(&mut map).unwrap();
    assert_eq!(state(&map), changed);
    history.undo(&mut map).unwrap();
    assert_eq!(state(&map), created);
    history.undo(&mut map).unwrap();
    assert_eq!(state(&map), empty);
    history.redo(&mut map).unwrap();
    assert_eq!(state(&map), created);
    history.redo(&mut map).unwrap();
    assert_eq!(state(&map), changed);
    history.redo(&mut map).unwrap();
    assert_eq!(map.node(id), None);
}

#[test]
fn a_new_windrose_gets_a_numbered_name() {
    let mut map = map();
    let id = Id::new();
    map.execute(&create(id, None, Windrose::default())).unwrap();
    match map.node(id) {
        Some(Node::Object(object)) => assert_eq!(object.name.as_deref(), Some("Windrose 001")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_invalid_windrose_is_refused() {
    let invalid = [
        Windrose::new([0.0, 0.0], 100.0, 6),
        Windrose::new([0.0, 0.0], 0.0, 8),
        Windrose::new([f64::NAN, 0.0], 100.0, 8),
        Windrose {
            rotation: f64::INFINITY,
            ..Windrose::default()
        },
    ];
    let mut lines = Windrose::default();
    lines.rhumb_lines.count = Some(0);
    let mut thin = Windrose::default();
    thin.rhumb_lines.thickness = 0.0;
    let mut faint = Windrose::default();
    faint.rhumb_lines.opacity = 1.5;
    let mut short = Windrose::default();
    short.rhumb_lines.length = Some(-1.0);
    let mut dotted = Windrose::default();
    dotted.rhumb_lines.pattern = PathPattern::Dotted;
    for bad in invalid
        .into_iter()
        .chain([lines, thin, faint, short, dotted])
    {
        let mut map = map();
        let err = map
            .execute(&create(Id::new(), None, bad.clone()))
            .unwrap_err();
        assert!(
            matches!(err, CommandError::InvalidWindrose { .. }),
            "{bad:?}: {err}"
        );
    }

    let mut map = map();
    let id = Id::new();
    map.execute(&create(id, None, Windrose::default())).unwrap();
    let err = map
        .execute(&Command::SetWindrose {
            id,
            windrose: Box::new(Windrose::new([0.0, 0.0], 100.0, 5)),
        })
        .unwrap_err();
    assert!(matches!(err, CommandError::InvalidWindrose { .. }), "{err}");
}

#[test]
fn set_windrose_refuses_other_kinds_and_locked_windroses() {
    let mut map = map();
    let group = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id: group,
        parent: None,
        index: None,
        name: "Compasses".into(),
    })
    .unwrap();
    let err = map
        .execute(&Command::SetWindrose {
            id: group,
            windrose: Box::new(Windrose::default()),
        })
        .unwrap_err();
    assert!(matches!(err, CommandError::NotAWindrose(_)), "{err}");

    let id = Id::new();
    map.execute(&create(id, Some(group), Windrose::default()))
        .unwrap();
    map.execute(&Command::SetLocked { id, locked: true })
        .unwrap();
    let err = map
        .execute(&Command::SetWindrose {
            id,
            windrose: Box::new(edited()),
        })
        .unwrap_err();
    assert!(matches!(err, CommandError::Locked(_)), "{err}");
}

#[test]
fn a_duplicated_windrose_moves_by_the_offset() {
    let mut map = map();
    let id = Id::new();
    map.execute(&create(id, None, Windrose::new([10.0, 20.0], 50.0, 8)))
        .unwrap();
    let copy = Id::new();
    map.execute(&Command::Duplicate {
        ids: vec![id],
        new_ids: vec![copy],
        offset: [50.0, 10.0],
    })
    .unwrap();
    assert_eq!(windrose(&map, copy).center, [60.0, 30.0]);
    assert_eq!(windrose(&map, id).center, [10.0, 20.0]);
}

#[test]
fn a_windrose_survives_saving_and_opening() {
    let mut map = map();
    let star = Id::new();
    let asset = Id::new();
    let mut solid = Windrose::new([7.25, -3.5], 33.0, 4);
    solid.rose = RoseStyle::Star {
        light: Color::rgb(0xff, 0xee, 0xdd),
        dark: Color::rgb(0x11, 0x22, 0x33),
    };
    map.execute(&create(star, None, solid.clone())).unwrap();
    map.execute(&create(asset, None, edited())).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("windroses.ssmap");
    MapFile::create(&file, &map, None).unwrap();
    let (_, opened) = MapFile::open(&file).unwrap();
    assert_eq!(windrose(&opened, star), &solid);
    assert_eq!(windrose(&opened, asset), &edited());
    assert_eq!(opened.node(star), map.node(star));
    assert_eq!(opened.node(asset), map.node(asset));
}

#[test]
fn a_pasted_windrose_moves_by_the_offset() {
    let mut map = map();
    let id = Id::new();
    map.execute(&create(id, None, Windrose::new([10.0, 20.0], 50.0, 8)))
        .unwrap();
    let subtrees = vec![map.subtree(id)];
    let pasted = Id::new();
    map.execute(&Command::Paste {
        parent: None,
        index: None,
        subtrees,
        new_ids: vec![pasted],
        offset: [5.0, -5.0],
    })
    .unwrap();
    assert_eq!(windrose(&map, pasted).center, [15.0, 15.0]);
}

#[test]
fn a_windrose_has_no_outline_to_translate() {
    let mut map = map();
    let id = Id::new();
    map.execute(&create(id, None, Windrose::default())).unwrap();
    assert!(
        map.execute(&Command::Translate {
            ids: vec![id],
            offset: [1.0, 1.0],
        })
        .is_err()
    );
}

#[test]
fn a_saved_windrose_out_of_range_is_damage() {
    let mut map = map();
    map.execute(&create(Id::new(), None, Windrose::default()))
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("damaged.ssmap");
    MapFile::create(&file, &map, None).unwrap();
    let db = rusqlite::Connection::open(&file).unwrap();
    db.execute(
        "UPDATE nodes SET props = json_set(props, '$.kind.points', 5) WHERE kind = 'windrose'",
        [],
    )
    .unwrap();
    drop(db);
    let err = MapFile::open(&file).unwrap_err();
    assert!(matches!(err, FileError::Damaged(_)), "{err}");
}
