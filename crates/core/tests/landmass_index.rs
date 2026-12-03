//! The Map's Landmass index, which lets the Land Eraser find its targets without reading every
//! Stamp in the active Group (#696).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use starscript_core::file::MapFile;
use starscript_core::land::{BrushStroke, brush_command, stroke_region};
use starscript_core::{
    Canvas, Command, DistanceUnit, History, Id, Map, MultiPolygon, PlacedStamp, Polygon,
    RoughnessCache, Scale, Selection, Stamp,
};

fn group(map: &mut Map, parent: Option<Id>) -> Id {
    let id = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id,
        parent,
        index: None,
        name: "Land".into(),
    })
    .unwrap();
    id
}

fn square(x: f64) -> MultiPolygon {
    MultiPolygon(vec![Polygon {
        exterior: vec![[x, 0.0], [x + 100.0, 0.0], [x + 100.0, 100.0], [x, 100.0]],
        holes: Vec::new(),
    }])
}

fn landmass(map: &mut Map, parent: Id, index: Option<usize>, x: f64) -> Id {
    let id = Id::new();
    map.execute(&Command::CreateLandmass {
        id,
        parent: Some(parent),
        index,
        geometry: square(x),
        fill: None,
    })
    .unwrap();
    id
}

fn stamps(map: &mut Map, parent: Id, count: usize) {
    let stamps = (0..count)
        .map(|i| PlacedStamp {
            id: Id::new(),
            name: None,
            stamp: Stamp::new("base/tree".parse().unwrap(), [i as f64, 500.0]),
        })
        .collect();
    map.execute(&Command::PlaceStamps {
        parent: Some(parent),
        stamps,
    })
    .unwrap();
}

fn new_map() -> Map {
    Map::new(Canvas::new(
        1_000,
        1_000,
        Scale::new(1.0, DistanceUnit::Miles),
    ))
}

fn sorted(mut ids: Vec<Id>) -> Vec<Id> {
    ids.sort_unstable();
    ids
}

#[test]
fn a_group_lists_its_landmasses_and_not_its_stamps_or_other_groups() {
    let mut map = new_map();
    let (land, other) = (group(&mut map, None), group(&mut map, None));
    stamps(&mut map, land, 10);
    let a = landmass(&mut map, land, None, 0.0);
    let b = landmass(&mut map, land, None, 200.0);
    let elsewhere = landmass(&mut map, other, None, 400.0);
    assert_eq!(map.landmasses_in(Some(land)), sorted(vec![a, b]));
    assert_eq!(map.landmasses_in(Some(other)), vec![elsewhere]);
    assert!(map.landmasses_in(None).is_empty());
}

#[test]
fn the_index_follows_delete_undo_move_and_a_reopened_file() {
    let mut map = new_map();
    let (land, other) = (group(&mut map, None), group(&mut map, None));
    let a = landmass(&mut map, land, None, 0.0);
    let b = landmass(&mut map, land, None, 200.0);
    let mut history = History::new(1 << 20);
    history
        .execute_step(
            &mut map,
            &Command::Delete { ids: vec![a] },
            Selection::default(),
        )
        .unwrap();
    assert_eq!(map.landmasses_in(Some(land)), vec![b]);
    history.undo(&mut map).unwrap();
    assert_eq!(map.landmasses_in(Some(land)), sorted(vec![a, b]));
    // Deleting the Group takes its Landmasses with it.
    history
        .execute_step(
            &mut map,
            &Command::Delete { ids: vec![land] },
            Selection::default(),
        )
        .unwrap();
    assert!(map.landmasses_in(Some(land)).is_empty());
    history.undo(&mut map).unwrap();
    history
        .execute_step(
            &mut map,
            &Command::Move {
                id: b,
                parent: Some(other),
                index: 0,
            },
            Selection::default(),
        )
        .unwrap();
    assert_eq!(map.landmasses_in(Some(land)), vec![a]);
    assert_eq!(map.landmasses_in(Some(other)), vec![b]);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("index.ssmap");
    MapFile::create(&path, &map, None).unwrap();
    let (_, opened) = MapFile::open(&path).unwrap();
    assert_eq!(opened.landmasses_in(Some(land)), vec![a]);
    assert_eq!(opened.landmasses_in(Some(other)), vec![b]);
}

#[test]
fn stacked_puts_ids_in_the_groups_order_from_the_bottom() {
    let mut map = new_map();
    let land = group(&mut map, None);
    let top = landmass(&mut map, land, None, 0.0);
    stamps(&mut map, land, 3);
    // Created later, but put at the bottom.
    let bottom = landmass(&mut map, land, Some(0), 200.0);
    assert_eq!(
        map.stacked(Some(land), vec![top, bottom]),
        vec![bottom, top]
    );
    assert_eq!(map.stacked(Some(land), vec![top]), vec![top]);
}

#[test]
fn an_eraser_stroke_cuts_the_landmasses_it_touches_bottom_first() {
    let mut map = new_map();
    let land = group(&mut map, None);
    stamps(&mut map, land, 100);
    let left = landmass(&mut map, land, None, 0.0);
    let right = landmass(&mut map, land, Some(0), 100.0);
    landmass(&mut map, land, None, 600.0);
    let stroke = BrushStroke {
        region: stroke_region(&[[90.0, 50.0], [110.0, 50.0]], 5.0),
        start: [90.0, 50.0],
        erase: true,
    };
    let command = brush_command(
        &map,
        &mut RoughnessCache::new(),
        &[],
        Some(land),
        stroke,
        Id::new(),
    );
    match command {
        Some(Command::SubtractRegion { ids, .. }) => assert_eq!(ids, vec![right, left]),
        other => panic!("expected a cut, got {other:?}"),
    }
}
