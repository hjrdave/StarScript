//! Replacing the Map's land with the Landmass Wizard's, as one Undo step.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common::{group, label, land, rect, run, session, stamp};
use starscript_core::land::{LandForm, LandmassWizard};
use starscript_core::{
    Command, DefaultGroups, Id, Map, MultiPolygon, Node, ObjectKind, River, RiverPoint,
};
use starscript_session::{GENERATE_LANDMASSES, GENERATED_LAND, ReplacedLand, Session};

/// Every node with its parent and children, so two Maps can be compared whole.
fn snapshot(map: &Map) -> Vec<(Id, Option<Id>, Vec<Id>, Node)> {
    let mut nodes: Vec<_> = map
        .ids()
        .map(|id| {
            (
                id,
                map.parent(id),
                map.children(Some(id)).to_vec(),
                map.node(id).unwrap().clone(),
            )
        })
        .collect();
    nodes.sort_by_key(|node| node.0);
    nodes
}

fn outlines(session: &Session) -> Vec<MultiPolygon> {
    let canvas = session.map().canvas();
    LandmassWizard {
        form: LandForm::Continent,
        land: 0.3,
        scale: 0.5,
        seed: 7,
        area: canvas.rect(),
    }
    .generate()
}

fn lake(session: &mut Session, parent: Id, geometry: MultiPolygon) -> Id {
    let id = Id::new();
    run(
        session,
        Command::CreateLake {
            id,
            parent: Some(parent),
            index: None,
            geometry,
            fill: None,
        },
    );
    id
}

fn river(session: &mut Session) -> Id {
    let id = Id::new();
    run(
        session,
        Command::CreateRiver {
            id,
            parent: None,
            index: None,
            river: Box::new(River::new(vec![
                RiverPoint::new([20.0, 20.0], 4.0),
                RiverPoint::new([80.0, 80.0], 8.0),
            ])),
        },
    );
    id
}

fn kind(map: &Map, id: Id) -> Option<&ObjectKind> {
    match map.node(id) {
        Some(Node::Object(object)) => Some(&object.kind),
        _ => None,
    }
}

#[test]
fn the_land_to_replace_is_every_landmass_and_the_lakes_over_them() {
    let mut session = session(1000, 800);
    let group = group(&mut session);
    let a = land(&mut session, group, rect(0.0, 0.0, 200.0, 200.0));
    let b = land(&mut session, group, rect(500.0, 500.0, 100.0, 100.0));
    let inside = lake(&mut session, group, rect(50.0, 50.0, 20.0, 20.0));
    let at_sea = lake(&mut session, group, rect(300.0, 300.0, 20.0, 20.0));
    let replaced = ReplacedLand::of(session.map());
    let mut landmasses = vec![a, b];
    landmasses.sort_unstable();
    assert_eq!(replaced.landmasses, landmasses);
    assert_eq!(replaced.lakes, vec![inside]);
    assert!(!replaced.lakes.contains(&at_sea));
}

#[test]
fn replacing_land_is_one_step_that_keeps_rivers_stamps_and_labels() {
    let mut session = session(1000, 800);
    let group = group(&mut session);
    let old = land(&mut session, group, rect(0.0, 0.0, 200.0, 200.0));
    let old_lake = lake(&mut session, group, rect(50.0, 50.0, 20.0, 20.0));
    let river = river(&mut session);
    let stamp = stamp(&mut session, group, 100.0, 100.0);
    let label = label(&mut session, group, [120.0, 120.0]);
    let before = snapshot(session.map());
    let steps = session.undo_len();

    let outlines = outlines(&session);
    assert!(!outlines.is_empty());
    let made = session.replace_land(&outlines).unwrap().expect("a Group");

    assert_eq!(session.undo_len(), steps + 1);
    assert_eq!(session.undo_label(), Some(GENERATE_LANDMASSES));
    let map = session.map();
    assert!(!map.contains(old) && !map.contains(old_lake));
    for kept in [river, stamp, label] {
        assert!(map.contains(kept));
    }
    let Some(Node::Group(node)) = map.node(made) else {
        panic!("a Group");
    };
    assert_eq!(node.name, GENERATED_LAND);
    let children = map.children(Some(made));
    assert_eq!(children.len(), outlines.len());
    let generated: Vec<MultiPolygon> = children
        .iter()
        .map(|&id| match kind(map, id) {
            Some(ObjectKind::Landmass(landmass)) => landmass.geometry.clone(),
            other => panic!("a Landmass: {other:?}"),
        })
        .collect();
    assert_eq!(generated, outlines);
    let after = snapshot(session.map());

    session.undo().unwrap();
    assert_eq!(snapshot(session.map()), before, "undo restores the Map");
    session.redo().unwrap();
    assert_eq!(
        snapshot(session.map()),
        after,
        "redo brings back the same land"
    );
}

#[test]
fn on_a_map_with_no_land_it_only_adds() {
    let mut session = session(1000, 800);
    let river = river(&mut session);
    let outlines = outlines(&session);
    let made = session.replace_land(&outlines).unwrap().expect("a Group");
    assert!(session.map().contains(river));
    assert_eq!(session.map().children(Some(made)).len(), outlines.len());
    // The new Group goes at the bottom, under the River.
    assert_eq!(session.map().children(None).first(), Some(&made));
}

#[test]
fn nothing_to_add_changes_nothing() {
    let mut session = session(1000, 800);
    let group = group(&mut session);
    land(&mut session, group, rect(0.0, 0.0, 200.0, 200.0));
    let steps = session.undo_len();
    assert_eq!(session.replace_land(&[]).unwrap(), None);
    assert_eq!(session.undo_len(), steps);
    assert_eq!(ReplacedLand::of(session.map()).landmasses.len(), 1);
}

#[test]
fn the_new_group_goes_into_the_group_new_land_goes_into() {
    let mut session = session(1000, 800);
    let land_group = group(&mut session);
    session.default_groups = DefaultGroups {
        land: Some(land_group),
        ..DefaultGroups::default()
    };
    let made = session
        .replace_land(&outlines(&session))
        .unwrap()
        .expect("a Group");
    assert_eq!(session.map().parent(made), Some(land_group));
}

#[test]
fn a_session_gives_up_its_map_with_the_edits() {
    let mut session = session(1000, 800);
    let outlines = outlines(&session);
    session.replace_land(&outlines).unwrap();
    let map = session.into_map();
    assert_eq!(ReplacedLand::of(&map).landmasses.len(), outlines.len());
}

#[test]
fn running_it_again_replaces_the_last_runs_group_too() {
    let mut session = session(1000, 800);
    let outlines = outlines(&session);
    let first = session.replace_land(&outlines).unwrap().expect("a Group");
    let second = session.replace_land(&outlines).unwrap().expect("a Group");
    assert!(!session.map().contains(first));
    assert_eq!(session.map().children(None), [second]);

    // Something else in the Group keeps it.
    let stamp = stamp(&mut session, second, 100.0, 100.0);
    session.replace_land(&outlines).unwrap().expect("a Group");
    assert_eq!(session.map().parent(stamp), Some(second));
    session.undo().unwrap();
    assert_eq!(
        session.map().children(Some(second)).len(),
        outlines.len() + 1
    );
}
