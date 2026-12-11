//! Grouping, linking, locking, deleting, duplicating and selecting through the Session.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{group, land, rect, run, session, stamp};
use starscript_core::{Command, Id, Node};
use starscript_session::{EditError, Session};

fn pinned(session: &Session, id: Id) -> bool {
    matches!(session.map().node(id), Some(Node::Object(o)) if o.move_locked)
}

#[test]
fn new_groups_go_above_the_active_one_and_get_selected() {
    let mut session = session(100, 100);
    let first = session.new_group().unwrap();
    let second = session.new_group().unwrap();
    session.select(vec![first]);
    let third = session.new_group().unwrap();
    assert_eq!(session.map().children(None), &[first, third, second]);
    assert_eq!(session.selection(), &[third]);
    assert_eq!(session.active_group(), Some(third));
    assert_eq!(session.undo_label(), Some("Create Group"));
}

#[test]
fn grouping_wraps_the_selection_and_ungrouping_frees_it() {
    let mut session = session(100, 100);
    let layer = group(&mut session);
    let a = stamp(&mut session, layer, 0.0, 0.0);
    let b = stamp(&mut session, layer, 10.0, 0.0);
    session.select(vec![b, a]);
    let wrapper = session.group_selection().unwrap().expect("a Group");
    assert_eq!(session.selection(), [wrapper]);
    // The Group keeps the Stacking order, whatever order they were picked in.
    assert_eq!(session.map().children(Some(wrapper)), &[a, b]);
    assert!(session.ungroup_selection().unwrap());
    assert!(!session.map().contains(wrapper));
    assert_eq!(session.selection(), [a, b]);
    session.select(Vec::new());
    assert_eq!(session.group_selection().unwrap(), None);
    assert!(!session.ungroup_selection().unwrap());
}

#[test]
fn linking_needs_two_and_unlinking_needs_a_link() {
    let mut session = session(100, 100);
    let layer = group(&mut session);
    let a = stamp(&mut session, layer, 0.0, 0.0);
    let b = stamp(&mut session, layer, 10.0, 0.0);
    session.select(vec![a]);
    assert!(!session.can_link());
    assert!(!session.link_selection().unwrap());
    session.select(vec![a, b]);
    assert!(session.link_selection().unwrap());
    session.select(vec![a]);
    assert_eq!(session.linked_movers().unwrap(), [b]);
    assert!(session.can_unlink());
    assert!(session.unlink_selection().unwrap());
    assert!(!session.can_unlink());
    assert!(!session.unlink_selection().unwrap());
}

#[test]
fn pinning_the_selection_is_one_named_undo_step_and_a_lock_refuses_it() {
    let mut session = session(100, 100);
    let layer = session.new_group().unwrap();
    let a = stamp(&mut session, layer, 10.0, 10.0);
    let b = stamp(&mut session, layer, 30.0, 20.0);
    session.select(vec![a, b]);
    session.set_selection_pinned(true).unwrap();
    assert!(pinned(&session, a) && pinned(&session, b));
    assert_eq!(session.undo_label(), Some("Pin to Canvas"));
    session.undo().unwrap();
    assert!(!pinned(&session, a) && !pinned(&session, b));

    // A locked Object refuses every Command, the pin included, and nothing is half done.
    session.select(vec![b]);
    session.set_selection_locked(true).unwrap();
    session.select(vec![a, b]);
    assert!(matches!(
        session.set_selection_pinned(true),
        Err(EditError::Refused(_))
    ));
    assert!(!pinned(&session, a) && !pinned(&session, b));
    assert_eq!(session.selection(), [a, b]);

    session.set_selection_locked(false).unwrap();
    assert_eq!(session.undo_label(), Some("Unlock"));
}

#[test]
fn deleting_the_selection_counts_what_went_and_is_one_undo_step() {
    let mut session = session(100, 100);
    let layer = group(&mut session);
    let a = stamp(&mut session, layer, 0.0, 0.0);
    let b = stamp(&mut session, layer, 10.0, 0.0);
    assert_eq!(session.delete_selection().unwrap(), 0);
    session.select(vec![a, b]);
    assert_eq!(session.delete_selection().unwrap(), 2);
    assert!(session.selection().is_empty());
    assert!(!session.map().contains(a));
    session.undo().unwrap();
    assert!(session.map().contains(a) && session.map().contains(b));
    assert_eq!(session.selection(), [a, b]);
}

#[test]
fn deleting_the_active_group_takes_what_it_holds() {
    let mut session = session(100, 100);
    let layer = session.new_group().unwrap();
    let a = stamp(&mut session, layer, 0.0, 0.0);
    assert_eq!(session.delete_active_group().unwrap(), 1);
    assert!(!session.map().contains(layer) && !session.map().contains(a));
}

#[test]
fn duplicating_selects_the_copy_and_is_one_named_undo_step() {
    let mut session = session(100, 100);
    let first = session.new_group().unwrap();
    let second = session.new_group().unwrap();
    session.select(vec![first]);
    let copy = session.duplicate_selection().unwrap().expect("copies");
    assert_eq!(session.map().children(None), &[first, copy[0], second]);
    assert_eq!(session.selection(), &copy[..]);
    assert_eq!(session.undo_label(), Some("Duplicate Group"));
    session.undo().unwrap();
    assert_eq!(session.map().children(None), &[first, second]);
    assert_eq!(session.selection(), [first]);
}

#[test]
fn a_duplicate_with_nothing_selected_does_nothing() {
    let mut session = session(100, 100);
    session.new_group().unwrap();
    session.select(Vec::new());
    let steps = session.undo_len();
    assert!(session.duplicate_selection().unwrap().is_none());
    assert_eq!(session.undo_len(), steps);
}

#[test]
fn select_all_and_inverse_work_in_the_active_group() {
    let mut session = session(100, 100);
    let top = group(&mut session);
    let outside = stamp(&mut session, top, 0.0, 0.0);
    let layer = session.new_group().unwrap();
    let ids: Vec<Id> = (0..3)
        .map(|i| stamp(&mut session, layer, f64::from(i), 0.0))
        .collect();
    let steps = session.undo_len();
    session.select(vec![ids[1]]);
    assert!(session.select_inverse());
    assert_eq!(session.selection(), [ids[0], ids[2]]);
    assert!(session.select_all());
    assert_eq!(session.selection(), ids.as_slice());
    assert!(session.select_inverse());
    assert!(session.selection().is_empty());
    // What is outside the active Group is dropped.
    session.select(vec![outside, ids[0]]);
    assert_eq!(session.active_group(), Some(layer));
    assert!(session.select_inverse());
    assert_eq!(session.selection(), [ids[1], ids[2]]);
    assert_eq!(session.undo_len(), steps, "no Undo step");
}

#[test]
fn union_and_split_apart_work_on_the_selection_in_one_undo_step() {
    let mut session = session(100, 100);
    let layer = group(&mut session);
    let a = land(&mut session, layer, rect(0.0, 0.0, 10.0, 10.0));
    let b = land(&mut session, layer, rect(5.0, 5.0, 15.0, 15.0));
    session.select(vec![a, b]);
    assert!(session.can_combine() && !session.can_split());
    assert_eq!(session.selected_landmasses(), [b, a], "topmost first");
    assert!(session.union_selection().unwrap());
    assert_eq!(session.selection(), &[b]);
    assert!(!session.map().contains(a));
    session.undo().unwrap();
    assert!(session.map().contains(a) && session.map().contains(b));

    session.select(vec![a, b]);
    assert!(session.subtract_selection().unwrap());
    assert_eq!(session.selection(), [a], "what was cut stays selected");
    session.undo().unwrap();

    // Two islands split into two Landmasses with one Undo step.
    session.select(vec![a]);
    run(
        &mut session,
        Command::AddRegion {
            id: a,
            region: rect(50.0, 50.0, 10.0, 10.0),
        },
    );
    assert!(session.can_split());
    assert_eq!(session.part_count(a), 2);
    let before = session.map().children(Some(layer)).len();
    assert!(session.split_selection().unwrap());
    assert_eq!(session.map().children(Some(layer)).len(), before + 1);
    assert_eq!(session.selection().len(), 2);
    assert_eq!(session.undo_label(), Some("Split Apart"));
    session.undo().unwrap();
    assert_eq!(session.map().children(Some(layer)).len(), before);
    assert_eq!(session.selection(), [a]);
}
