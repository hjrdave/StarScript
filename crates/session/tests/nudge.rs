//! Nudging the Selection through the Session.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{bounds, group, label, land, rect, run, session, stamp};
use starscript_core::{Command, Node};
use starscript_session::{EditError, NUDGE};

#[test]
fn a_nudge_moves_every_kind_selected_and_what_is_linked_in_one_undo_step() {
    let mut session = session(200, 200);
    let layer = group(&mut session);
    let island = land(&mut session, layer, rect(10.0, 10.0, 20.0, 20.0));
    let name = label(&mut session, layer, [100.0, 100.0]);
    let tower = stamp(&mut session, layer, 50.0, 50.0);
    run(
        &mut session,
        Command::SetMoveLocked {
            id: tower,
            locked: false,
        },
    );
    session.select(vec![island, tower]);
    assert!(session.link_selection().unwrap());
    session.select(vec![island, name]);
    assert!(session.nudge([1.0, -2.0]).unwrap());
    assert_eq!(bounds(&session, island).min, [11.0, 8.0]);
    assert_eq!(bounds(&session, name).min, [81.0, 93.0]);
    let Some(Node::Object(object)) = session.map().node(tower) else {
        panic!("a Stamp");
    };
    let starscript_core::ObjectKind::Stamp(placed) = &object.kind else {
        panic!("a Stamp");
    };
    assert_eq!(placed.position, [51.0, 48.0], "the linked Stamp came along");
    assert_eq!(session.undo_label(), Some(NUDGE));
    session.undo().unwrap();
    assert_eq!(bounds(&session, island).min, [10.0, 10.0]);
}

#[test]
fn a_locked_or_pinned_object_refuses_the_nudge_and_nothing_moves() {
    let mut session = session(200, 200);
    let layer = group(&mut session);
    let a = land(&mut session, layer, rect(10.0, 10.0, 20.0, 20.0));
    let b = land(&mut session, layer, rect(50.0, 10.0, 20.0, 20.0));
    run(
        &mut session,
        Command::SetMoveLocked {
            id: b,
            locked: true,
        },
    );
    session.select(vec![a, b]);
    let steps = session.undo_len();
    assert!(matches!(session.nudge([1.0, 0.0]), Err(EditError::Pinned(id)) if id == b));
    run(
        &mut session,
        Command::SetLocked {
            id: b,
            locked: true,
        },
    );
    assert!(matches!(session.nudge([1.0, 0.0]), Err(EditError::Locked(id)) if id == b));
    assert_eq!(bounds(&session, a).min, [10.0, 10.0]);
    assert_eq!(session.undo_len(), steps + 1, "only the lock was a step");
}

#[test]
fn with_nothing_selected_a_nudge_does_nothing() {
    let mut session = session(200, 200);
    assert!(!session.nudge([1.0, 0.0]).unwrap());
    assert_eq!(session.undo_len(), 0);
}
