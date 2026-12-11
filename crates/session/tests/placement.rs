//! Where new Objects go, and the placing and River edits that need no tool, through the
//! Session.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{group, run, session, stamp};
use starscript_core::asset::AssetRef;
use starscript_core::{
    Align, Command, DefaultGroups, Id, Node, NodeRef, ObjectKind, River, RiverPoint,
};
use starscript_session::{Placing, Session};

fn river(session: &mut Session, parent: Id) -> Id {
    let id = Id::new();
    let path = vec![
        RiverPoint::new([10.0, 10.0], 4.0),
        RiverPoint::new([50.0, 20.0], 4.0),
        RiverPoint::new([90.0, 10.0], 4.0),
    ];
    run(
        session,
        Command::CreateRiver {
            id,
            parent: Some(parent),
            index: None,
            river: Box::new(River::new(path)),
        },
    );
    id
}

fn river_of(session: &Session, id: Id) -> River {
    match session.map().node(id) {
        Some(Node::Object(object)) => match &object.kind {
            ObjectKind::River(river) => (**river).clone(),
            _ => panic!("a River"),
        },
        _ => panic!("a River"),
    }
}

#[test]
fn new_objects_go_into_the_active_group_else_the_templates() {
    let mut session = session(100, 100);
    let land = group(&mut session);
    let labels = group(&mut session);
    session.default_groups = DefaultGroups {
        land: Some(land),
        assets: None,
        labels: Some(labels),
    };
    assert_eq!(session.placement_parent(Placing::Land), Some(land));
    assert_eq!(session.placement_parent(Placing::Label), Some(labels));
    assert_eq!(session.placement_parent(Placing::Stamp), None);
    session.select(vec![labels]);
    assert_eq!(session.placement_parent(Placing::Land), Some(labels));
}

#[test]
fn the_credits_label_is_one_undo_step_bottom_left_and_selected() {
    let mut session = session(800, 400);
    assert_eq!(session.add_credits_label(&[]).unwrap(), None);
    let lines = vec!["Art by A".to_owned(), "Art by B".to_owned()];
    let id = session.add_credits_label(&lines).unwrap().expect("a Label");
    assert_eq!(session.selection(), [id]);
    assert_eq!(session.undo_label(), Some("Add Credits Label"));
    let label = session.map().resolved_label(id).expect("a Label");
    assert_eq!(label.text, "Art by A\nArt by B");
    assert_eq!(label.align, Align::Left);
    assert!(label.position[0] < 100.0 && label.position[1] > 300.0);
}

#[test]
fn the_stamp_eraser_only_touches_the_active_group() {
    let mut session = session(100, 100);
    let outside = group(&mut session);
    let kept = stamp(&mut session, outside, 50.0, 50.0);
    let layer = session.new_group().unwrap();
    let erased = stamp(&mut session, layer, 50.0, 50.0);
    assert!(session.erase_stamps(&[[50.0, 50.0]], 5.0).unwrap());
    assert!(!session.map().contains(erased));
    assert!(session.map().contains(kept));
    assert!(!session.erase_stamps(&[[0.0, 0.0]], 5.0).unwrap());
}

#[test]
fn shuffling_takes_another_variant_in_one_undo_step() {
    let mut session = session(100, 100);
    let layer = group(&mut session);
    let id = stamp(&mut session, layer, 0.0, 0.0);
    let other: AssetRef = "pack/other".parse().unwrap();
    let group_of = |_: &AssetRef| vec!["pack/asset".parse().unwrap(), other.clone()];
    session.select(vec![id]);
    // Some seed picks the other variant; one that picks the same changes nothing.
    let shuffled = (0..16).any(|seed| session.shuffle_variants(group_of, seed).unwrap());
    assert!(shuffled);
    assert_eq!(session.undo_label(), Some("Shuffle Variant"));
    let Some(Node::Object(object)) = session.map().node(id) else {
        panic!("a Stamp");
    };
    let ObjectKind::Stamp(placed) = &object.kind else {
        panic!("a Stamp");
    };
    assert_eq!(placed.asset, other);
    assert!(!session.shuffle_variants(|_| Vec::new(), 0).unwrap());
}

#[test]
fn stepping_river_seeds_changes_the_bends_of_every_selected_river() {
    let mut session = session(100, 100);
    let layer = group(&mut session);
    let a = river(&mut session, layer);
    let b = river(&mut session, layer);
    assert!(!session.step_river_seeds(1).unwrap(), "nothing selected");
    session.select(vec![a, b]);
    let before = river_of(&session, a).seed();
    assert!(session.step_river_seeds(1).unwrap());
    assert_eq!(river_of(&session, a).seed(), before.wrapping_add(1));
    assert_eq!(river_of(&session, b).seed(), before.wrapping_add(1));
    assert_eq!(session.selected_rivers().len(), 2);
    assert_eq!(session.undo_label(), Some("Edit River"));
    session.undo().unwrap();
    assert_eq!(river_of(&session, a).seed(), before);
}

#[test]
fn scaling_river_widths_touches_only_the_given_points() {
    let mut session = session(100, 100);
    let layer = group(&mut session);
    let id = river(&mut session, layer);
    let node = NodeRef {
        part: 0,
        ring: 0,
        index: 1,
    };
    assert!(!session.scale_river_widths(id, &[], 2.0).unwrap());
    assert!(session.scale_river_widths(id, &[node], 2.0).unwrap());
    let widths: Vec<f64> = river_of(&session, id)
        .path()
        .iter()
        .map(|p| p.width)
        .collect();
    assert_eq!(widths, [4.0, 8.0, 4.0]);
    assert!(!session.scale_river_widths(layer, &[node], 2.0).unwrap());
}
