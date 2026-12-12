//! Restacking the Selection through the Session.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{session, stamp};
use starscript_core::Id;
use starscript_session::{Arrange, Session};

/// A Group holding `n` Stamps, bottom first.
fn group_of_stamps(session: &mut Session, n: usize) -> (Id, Vec<Id>) {
    let group = session.new_group().unwrap();
    let ids = (0..n)
        .map(|i| stamp(session, group, i as f64, 0.0))
        .collect();
    (group, ids)
}

#[test]
fn arrange_moves_one_place_or_to_the_end_as_one_named_undo_step() {
    let mut session = session(100, 100);
    let (group, s) = group_of_stamps(&mut session, 4);
    let order = |session: &Session| session.map().children(Some(group)).to_vec();
    session.select(vec![s[1]]);
    assert!(session.arrange(Arrange::Forward).unwrap());
    assert_eq!(order(&session), [s[0], s[2], s[1], s[3]]);
    assert_eq!(session.undo_label(), Some("Bring Forward"));
    assert!(session.arrange(Arrange::Back).unwrap());
    assert_eq!(order(&session), [s[1], s[0], s[2], s[3]]);
    assert_eq!(session.undo_label(), Some("Send to Back"));
    assert!(session.arrange(Arrange::Front).unwrap());
    assert_eq!(order(&session), [s[0], s[2], s[3], s[1]]);
    assert_eq!(session.undo_label(), Some("Bring to Front"));
    assert!(session.arrange(Arrange::Backward).unwrap());
    assert_eq!(session.undo_label(), Some("Send Backward"));
    assert_eq!(order(&session), [s[0], s[2], s[1], s[3]]);
    session.undo().unwrap();
    assert_eq!(order(&session), [s[0], s[2], s[3], s[1]]);
}

#[test]
fn arrange_does_nothing_at_the_edge() {
    let mut session = session(100, 100);
    let (group, s) = group_of_stamps(&mut session, 3);
    let steps = session.undo_len();
    session.select(vec![s[2]]);
    assert!(!session.can_arrange(Arrange::Forward) && !session.can_arrange(Arrange::Front));
    assert!(session.can_arrange(Arrange::Backward) && session.can_arrange(Arrange::Back));
    assert!(!session.arrange(Arrange::Front).unwrap());
    session.select(vec![s[0]]);
    assert!(!session.can_arrange(Arrange::Backward) && !session.can_arrange(Arrange::Back));
    // The whole Group selected has nowhere to go either.
    session.select(s.clone());
    assert!(!session.can_arrange(Arrange::Forward) && !session.can_arrange(Arrange::Back));
    assert_eq!(session.undo_len(), steps);
    assert_eq!(session.map().children(Some(group)), &s[..]);
}

#[test]
fn arrange_keeps_the_relative_order_of_a_multiple_selection() {
    let mut session = session(100, 100);
    let (group, s) = group_of_stamps(&mut session, 5);
    let order = |session: &Session| session.map().children(Some(group)).to_vec();
    session.select(vec![s[3], s[1]]);
    assert!(session.arrange(Arrange::Forward).unwrap());
    assert_eq!(order(&session), [s[0], s[2], s[1], s[4], s[3]]);
    session.undo().unwrap();
    assert!(session.arrange(Arrange::Front).unwrap());
    assert_eq!(order(&session), [s[0], s[2], s[4], s[1], s[3]]);
    session.undo().unwrap();
    assert!(session.arrange(Arrange::Back).unwrap());
    assert_eq!(order(&session), [s[1], s[3], s[0], s[2], s[4]]);
    // A block already at the top only moves down.
    session.undo().unwrap();
    session.select(vec![s[3], s[4]]);
    assert!(!session.can_arrange(Arrange::Forward));
    assert!(session.arrange(Arrange::Backward).unwrap());
    assert_eq!(order(&session), [s[0], s[1], s[3], s[4], s[2]]);
}

#[test]
fn arrange_moves_each_node_within_its_own_group_in_one_undo_step() {
    let mut session = session(100, 100);
    let (first, a) = group_of_stamps(&mut session, 3);
    let (second, b) = group_of_stamps(&mut session, 3);
    session.select(vec![a[0], b[1]]);
    let steps = session.undo_len();
    assert!(session.arrange(Arrange::Front).unwrap());
    assert_eq!(session.undo_len(), steps + 1);
    assert_eq!(session.map().children(Some(first)), &[a[1], a[2], a[0]]);
    assert_eq!(session.map().children(Some(second)), &[b[0], b[2], b[1]]);
    session.undo().unwrap();
    assert_eq!(session.map().children(Some(first)), &a[..]);
    assert_eq!(session.map().children(Some(second)), &b[..]);
}

#[test]
fn arrange_leaves_locked_nodes_alone() {
    let mut session = session(100, 100);
    let (group, s) = group_of_stamps(&mut session, 3);
    session.select(vec![s[0]]);
    session.set_selection_locked(true).unwrap();
    assert!(!session.can_arrange(Arrange::Front));
    assert!(!session.arrange(Arrange::Front).unwrap());
    session.select(vec![s[0], s[1]]);
    assert!(session.arrange(Arrange::Front).unwrap());
    assert_eq!(session.map().children(Some(group)), &[s[0], s[2], s[1]]);
    // Inside a locked Group nothing moves.
    session.select(vec![s[1]]);
    session.undo().unwrap();
    session.select(vec![group]);
    session.set_selection_locked(true).unwrap();
    session.select(vec![s[1]]);
    assert!(!session.can_arrange(Arrange::Back));
}
