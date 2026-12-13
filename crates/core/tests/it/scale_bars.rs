//! Scale bars through the public API: their length on the Canvas from the Map's scale, unit
//! conversion, the nice-length helper, generated geometry and labels, Commands with undo and
//! redo, and the Map file (ADR 0036).

use starscript_core::file::MapFile;
use starscript_core::{
    Canvas, Color, Command, CommandError, DistanceUnit, History, Id, Map, Node, ObjectKind, Point,
    Scale, ScaleBar, ScaleBarBlock, ScaleBarLabel, ScaleBarLabels, ScaleBarStyle, Subtree,
    nice_length,
};

fn map() -> Map {
    Map::new(Canvas::new(400, 300, Scale::new(2.0, DistanceUnit::Miles)))
}

fn scale_bar(map: &Map, id: Id) -> &ScaleBar {
    match map.node(id) {
        Some(Node::Object(object)) => match &object.kind {
            ObjectKind::ScaleBar(bar) => bar,
            other => panic!("not a Scale bar: {other:?}"),
        },
        other => panic!("not an Object: {other:?}"),
    }
}

fn create(id: Id, bar: ScaleBar) -> Command {
    Command::CreateScaleBar {
        id,
        parent: None,
        index: None,
        scale_bar: Box::new(bar),
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn the_canvas_length_comes_from_the_maps_scale() {
    let mut map = map();
    // 100 miles at 2 miles per Canvas unit.
    let bar = ScaleBar::new([10.0, 20.0], 100.0, DistanceUnit::Miles);
    assert_eq!(bar.canvas_length(&map.canvas().scale), Some(50.0));

    let mut canvas = map.canvas().clone();
    canvas.scale = Scale::new(0.5, DistanceUnit::Miles);
    map.set_canvas(canvas);
    assert_eq!(bar.canvas_length(&map.canvas().scale), Some(200.0));
}

#[test]
fn the_canvas_length_converts_between_units() {
    // 1 mile is 1.609344 km; 1 league is 3 miles.
    let km = Scale::new(1.609_344, DistanceUnit::Kilometres);
    let miles = ScaleBar::new([0.0, 0.0], 10.0, DistanceUnit::Miles);
    assert!(close(miles.canvas_length(&km).unwrap(), 10.0));

    let leagues = Scale::new(1.0, DistanceUnit::Leagues);
    let bar = ScaleBar::new([0.0, 0.0], 30.0, DistanceUnit::Miles);
    assert!(close(bar.canvas_length(&leagues).unwrap(), 10.0));

    let bar = ScaleBar::new([0.0, 0.0], 8.0, DistanceUnit::Kilometres);
    let per_league = Scale::new(1.0, DistanceUnit::Leagues);
    assert!(close(
        bar.canvas_length(&per_league).unwrap(),
        8.0 / (3.0 * 1.609_344)
    ));

    assert!(close(
        DistanceUnit::Leagues.convert(2.0, DistanceUnit::Kilometres),
        6.0 * 1.609_344
    ));
}

#[test]
fn a_scale_that_is_not_positive_gives_no_length() {
    let bar = ScaleBar::new([0.0, 0.0], 10.0, DistanceUnit::Miles);
    assert_eq!(
        bar.canvas_length(&Scale::new(0.0, DistanceUnit::Miles)),
        None
    );
    assert_eq!(
        bar.canvas_length(&Scale::new(f64::NAN, DistanceUnit::Miles)),
        None
    );
}

#[test]
fn a_nice_length_is_one_two_or_five_times_a_power_of_ten() {
    assert_eq!(nice_length(1.0), Some(1.0));
    assert_eq!(nice_length(7.3), Some(5.0));
    assert_eq!(nice_length(19.9), Some(10.0));
    assert_eq!(nice_length(20.0), Some(20.0));
    assert_eq!(nice_length(450.0), Some(200.0));
    assert_eq!(nice_length(0.034), Some(0.02));
    assert_eq!(nice_length(0.0), None);
    assert_eq!(nice_length(-3.0), None);
    assert_eq!(nice_length(f64::INFINITY), None);
}

#[test]
fn a_fitting_bar_has_the_longest_nice_length_inside_the_width() {
    let scale = Scale::new(2.0, DistanceUnit::Miles);
    // 120 Canvas units are 240 miles, or about 386 km.
    let miles = ScaleBar::fitting(&scale, DistanceUnit::Miles, 120.0, [5.0, 6.0]).unwrap();
    assert_eq!(miles.length, 200.0);
    assert_eq!(miles.unit, DistanceUnit::Miles);
    assert_eq!(miles.position, [5.0, 6.0]);
    let km = ScaleBar::fitting(&scale, DistanceUnit::Kilometres, 120.0, [0.0, 0.0]).unwrap();
    assert_eq!(km.length, 200.0);
    assert!(km.canvas_length(&scale).unwrap() <= 120.0);
    assert_eq!(
        ScaleBar::fitting(&scale, DistanceUnit::Miles, 0.0, [0.0, 0.0]),
        None
    );
}

/// A 100-mile bar in 4 divisions, the first split in 2, 10 units tall with 8-unit labels, at
/// one mile per Canvas unit.
fn sample(style: ScaleBarStyle) -> ScaleBar {
    ScaleBar {
        divisions: 4,
        subdivisions: 2,
        style,
        height: 10.0,
        text_size: 8.0,
        ..ScaleBar::new([10.0, 20.0], 100.0, DistanceUnit::Miles)
    }
}

fn per_mile() -> Scale {
    Scale::new(1.0, DistanceUnit::Miles)
}

fn label(position: Point, text: &str) -> ScaleBarLabel {
    ScaleBarLabel {
        position,
        text: text.into(),
    }
}

#[test]
fn block_geometry_matches_its_snapshot() {
    insta::assert_json_snapshot!(sample(ScaleBarStyle::Blocks).geometry(&per_mile()).unwrap());
}

#[test]
fn tick_geometry_matches_its_snapshot() {
    insta::assert_json_snapshot!(sample(ScaleBarStyle::Ticks).geometry(&per_mile()).unwrap());
}

#[test]
fn double_line_geometry_matches_its_snapshot() {
    insta::assert_json_snapshot!(
        sample(ScaleBarStyle::DoubleLine)
            .geometry(&per_mile())
            .unwrap()
    );
}

#[test]
fn blocks_alternate_and_labels_sit_above_each_division() {
    let bar = ScaleBar {
        divisions: 2,
        subdivisions: 0,
        ..sample(ScaleBarStyle::Blocks)
    };
    let geometry = bar.geometry(&per_mile()).unwrap();
    assert_eq!(
        geometry.blocks,
        vec![
            ScaleBarBlock {
                corners: [[10.0, 15.0], [60.0, 15.0], [60.0, 25.0], [10.0, 25.0]],
                filled: true,
            },
            ScaleBarBlock {
                corners: [[60.0, 15.0], [110.0, 15.0], [110.0, 25.0], [60.0, 25.0]],
                filled: false,
            },
        ]
    );
    // The baseline is a quarter of the text size above the bar's top edge.
    assert_eq!(
        geometry.labels,
        vec![
            label([10.0, 13.0], "0"),
            label([60.0, 13.0], "50"),
            label([110.0, 13.0], "100 mi"),
        ]
    );
}

#[test]
fn the_first_division_splits_into_its_subdivisions() {
    let geometry = sample(ScaleBarStyle::Blocks).geometry(&per_mile()).unwrap();
    let starts: Vec<(f64, bool)> = geometry
        .blocks
        .iter()
        .map(|block| (block.corners[0][0], block.filled))
        .collect();
    assert_eq!(
        starts,
        vec![
            (10.0, true),
            (22.5, false),
            (35.0, true),
            (60.0, false),
            (85.0, true),
        ]
    );
}

#[test]
fn the_label_setting_picks_which_numbers_show() {
    let ends = ScaleBar {
        labels: ScaleBarLabels::Ends,
        show_unit: false,
        ..sample(ScaleBarStyle::Ticks)
    };
    assert_eq!(
        ends.geometry(&per_mile()).unwrap().labels,
        vec![label([10.0, 13.0], "0"), label([110.0, 13.0], "100")]
    );
    let none = ScaleBar {
        labels: ScaleBarLabels::None,
        ..sample(ScaleBarStyle::Ticks)
    };
    assert!(none.geometry(&per_mile()).unwrap().labels.is_empty());

    let thirds = ScaleBar {
        length: 10.0,
        divisions: 3,
        subdivisions: 0,
        unit: DistanceUnit::Kilometres,
        ..sample(ScaleBarStyle::Ticks)
    };
    let texts: Vec<String> = thirds
        .geometry(&Scale::new(1.0, DistanceUnit::Kilometres))
        .unwrap()
        .labels
        .into_iter()
        .map(|label| label.text)
        .collect();
    assert_eq!(texts, ["0", "3.33", "6.67", "10 km"]);
}

#[test]
fn the_geometry_turns_with_the_rotation_and_stretches_with_the_scale() {
    let bar = ScaleBar {
        rotation: 90.0,
        ..sample(ScaleBarStyle::Ticks)
    };
    let geometry = bar.geometry(&per_mile()).unwrap();
    // Turned a quarter clockwise, the bar runs down from its position.
    assert_eq!(geometry.labels.last().unwrap().position, [17.0, 120.0]);

    let geometry = bar.geometry(&Scale::new(0.5, DistanceUnit::Miles)).unwrap();
    assert_eq!(geometry.labels.last().unwrap().position, [17.0, 220.0]);
    assert_eq!(bar.geometry(&Scale::new(0.0, DistanceUnit::Miles)), None);
}

#[test]
fn scale_bar_commands_round_trip_through_undo_and_redo() {
    let mut map = map();
    let mut history = History::new(usize::MAX);
    let id = Id::new();
    let state = |map: &Map| (map.children(None).to_vec(), map.node(id).cloned());
    let empty = state(&map);

    let first = ScaleBar::new([20.0, 280.0], 50.0, DistanceUnit::Kilometres);
    history
        .execute_step(&mut map, &create(id, first.clone()), Vec::new())
        .unwrap();
    assert_eq!(scale_bar(&map, id), &first);
    assert_eq!(history.undo_label(), Some("Add Scale Bar"));
    let created = state(&map);

    let second = ScaleBar {
        rotation: 15.0,
        divisions: 5,
        subdivisions: 4,
        style: ScaleBarStyle::DoubleLine,
        color: Color::rgb(0x40, 0x20, 0x10),
        fill: Color::rgba(0xff, 0xee, 0xdd, 0x80),
        thickness: 3.0,
        height: 8.0,
        labels: ScaleBarLabels::Ends,
        show_unit: false,
        text_size: 20.0,
        ..first.clone()
    };
    history
        .execute_step(
            &mut map,
            &Command::SetScaleBar {
                id,
                scale_bar: Box::new(second.clone()),
            },
            Vec::new(),
        )
        .unwrap();
    assert_eq!(scale_bar(&map, id), &second);
    assert_eq!(history.undo_label(), Some("Edit Scale Bar"));
    let edited = state(&map);

    history
        .execute_step(&mut map, &Command::Delete { ids: vec![id] }, Vec::new())
        .unwrap();
    assert_eq!(map.node(id), None);

    history.undo(&mut map).unwrap();
    assert_eq!(state(&map), edited);
    history.undo(&mut map).unwrap();
    assert_eq!(state(&map), created);
    history.undo(&mut map).unwrap();
    assert_eq!(state(&map), empty);
    history.redo(&mut map).unwrap();
    assert_eq!(state(&map), created);
    history.redo(&mut map).unwrap();
    assert_eq!(state(&map), edited);
    history.redo(&mut map).unwrap();
    assert_eq!(map.node(id), None);
}

#[test]
fn a_new_scale_bar_gets_a_numbered_name() {
    let mut map = map();
    let id = Id::new();
    map.execute(&create(id, ScaleBar::default())).unwrap();
    match map.node(id) {
        Some(Node::Object(object)) => assert_eq!(object.name.as_deref(), Some("Scale Bar 001")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_invalid_scale_bar_is_refused() {
    let mut map = map();
    let id = Id::new();
    let bad = [
        ScaleBar::new([0.0, 0.0], 0.0, DistanceUnit::Miles),
        ScaleBar::new([0.0, 0.0], f64::INFINITY, DistanceUnit::Miles),
        ScaleBar::new([f64::NAN, 0.0], 10.0, DistanceUnit::Miles),
        ScaleBar {
            divisions: 0,
            ..ScaleBar::default()
        },
        ScaleBar {
            divisions: 101,
            ..ScaleBar::default()
        },
        ScaleBar {
            subdivisions: 21,
            ..ScaleBar::default()
        },
        ScaleBar {
            thickness: 0.0,
            ..ScaleBar::default()
        },
        ScaleBar {
            height: -1.0,
            ..ScaleBar::default()
        },
        ScaleBar {
            text_size: f64::NAN,
            ..ScaleBar::default()
        },
        ScaleBar {
            rotation: f64::INFINITY,
            ..ScaleBar::default()
        },
    ];
    for bar in bad {
        let err = map.execute(&create(id, bar.clone())).unwrap_err();
        assert!(
            matches!(err, CommandError::InvalidScaleBar { .. }),
            "{bar:?}: {err}"
        );
    }

    map.execute(&create(id, ScaleBar::default())).unwrap();
    let err = map
        .execute(&Command::SetScaleBar {
            id,
            scale_bar: Box::new(ScaleBar {
                divisions: 0,
                ..ScaleBar::default()
            }),
        })
        .unwrap_err();
    assert!(matches!(err, CommandError::InvalidScaleBar { .. }), "{err}");
}

#[test]
fn set_scale_bar_refuses_other_kinds_and_locked_scale_bars() {
    let mut map = map();
    let group = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id: group,
        parent: None,
        index: None,
        name: "Legend".into(),
    })
    .unwrap();
    let err = map
        .execute(&Command::SetScaleBar {
            id: group,
            scale_bar: Box::new(ScaleBar::default()),
        })
        .unwrap_err();
    assert!(matches!(err, CommandError::NotAScaleBar(_)), "{err}");

    let id = Id::new();
    map.execute(&Command::CreateScaleBar {
        id,
        parent: Some(group),
        index: None,
        scale_bar: Box::new(ScaleBar::default()),
    })
    .unwrap();
    map.execute(&Command::SetLocked { id, locked: true })
        .unwrap();
    let err = map
        .execute(&Command::SetScaleBar {
            id,
            scale_bar: Box::new(ScaleBar::default()),
        })
        .unwrap_err();
    assert!(matches!(err, CommandError::Locked(_)), "{err}");
}

#[test]
fn a_scale_bar_survives_saving_and_opening() {
    let mut map = map();
    let id = Id::new();
    let saved = ScaleBar {
        rotation: 12.5,
        subdivisions: 5,
        style: ScaleBarStyle::Ticks,
        color: Color::rgba(0x10, 0x20, 0x30, 0x80),
        thickness: 1.5,
        labels: ScaleBarLabels::Ends,
        ..ScaleBar::new([7.25, -3.5], 250.0, DistanceUnit::Leagues)
    };
    map.execute(&create(id, saved.clone())).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("scale-bars.ssmap");
    MapFile::create(&file, &map, None).unwrap();
    let (_, opened) = MapFile::open(&file).unwrap();
    assert_eq!(scale_bar(&opened, id), &saved);
    assert_eq!(opened.node(id), map.node(id));
}

#[test]
fn a_duplicated_scale_bar_moves_by_the_offset() {
    let mut map = map();
    let id = Id::new();
    map.execute(&create(
        id,
        ScaleBar::new([5.0, 6.0], 10.0, DistanceUnit::Miles),
    ))
    .unwrap();
    let copy = Id::new();
    map.execute(&Command::Duplicate {
        ids: vec![id],
        new_ids: vec![copy],
        offset: [50.0, 10.0],
    })
    .unwrap();
    assert_eq!(scale_bar(&map, copy).position, [55.0, 16.0]);
    assert_eq!(scale_bar(&map, id).position, [5.0, 6.0]);
}

#[test]
fn a_file_with_an_invalid_scale_bar_is_damaged() {
    let mut map = map();
    map.execute(&create(Id::new(), ScaleBar::default()))
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("bad-scale-bar.ssmap");
    MapFile::create(&file, &map, None).unwrap();
    let conn = rusqlite::Connection::open(&file).unwrap();
    let props: String = conn
        .query_row(
            "SELECT props FROM nodes WHERE kind = 'scale_bar'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let props = props.replace("\"divisions\":4", "\"divisions\":0");
    assert!(props.contains("\"divisions\":0"), "{props}");
    conn.execute(
        "UPDATE nodes SET props = ?1 WHERE kind = 'scale_bar'",
        [props],
    )
    .unwrap();
    drop(conn);
    let result = MapFile::open(&file);
    assert!(
        matches!(&result, Err(starscript_core::file::FileError::Damaged(text)) if text.contains("Scale bar")),
        "{:?}",
        result.map(|_| ())
    );
}

#[test]
fn a_pasted_scale_bar_moves_by_the_offset() {
    let mut map = map();
    let id = Id::new();
    map.execute(&create(
        id,
        ScaleBar::new([5.0, 6.0], 10.0, DistanceUnit::Miles),
    ))
    .unwrap();
    let copy = Id::new();
    map.execute(&Command::Paste {
        parent: None,
        index: None,
        subtrees: vec![Subtree {
            id,
            node: map.node(id).cloned().unwrap(),
            children: Vec::new(),
        }],
        new_ids: vec![copy],
        offset: [20.0, -4.0],
    })
    .unwrap();
    assert_eq!(scale_bar(&map, copy).position, [25.0, 2.0]);
}
