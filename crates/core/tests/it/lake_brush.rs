//! The Lake Brush through the public API (#947): a click with droplets makes one Lake in one
//! Undo step.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use starscript_core::land::{BrushStroke, LakeShape, lake_region, water_command};
use starscript_core::{
    Canvas, Command, DistanceUnit, History, Id, Map, Node, ObjectKind, RoughnessCache, Scale,
};

#[test]
fn a_click_with_droplets_makes_one_lake_in_one_undo_step() {
    let mut map = Map::new(Canvas::new(
        1000,
        1000,
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    let press = [500.0, 500.0];
    let region = (0..64)
        .map(|seed| {
            let shape = LakeShape {
                irregularity: 1.0,
                detail: 2,
                seed,
            };
            lake_region(&[press], 60.0, 1.0, shape)
        })
        .find(|region| region.0.len() > 1)
        .expect("some seed drops droplets");
    let parts = region.0.len();

    let new_id = Id::new();
    let commands = water_command(
        &map,
        &mut RoughnessCache::default(),
        &[],
        None,
        BrushStroke {
            region,
            start: press,
            erase: false,
        },
        new_id,
    );
    let [command] = &commands[..] else {
        panic!("one Command: {commands:?}");
    };
    assert!(matches!(command, Command::CreateLake { id, .. } if *id == new_id));

    let mut history = History::new(1 << 20);
    history.execute_step(&mut map, command, vec![]).unwrap();
    assert_eq!(history.undo_len(), 1);
    let lakes: Vec<usize> = map
        .draw_order()
        .into_iter()
        .filter_map(|id| match map.node(id) {
            Some(Node::Object(object)) => match &object.kind {
                ObjectKind::Lake(_) => object.kind.geometry().map(|g| g.0.len()),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(lakes, vec![parts]);

    history.undo(&mut map).unwrap();
    assert!(map.node(new_id).is_none());
}
