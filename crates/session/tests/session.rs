//! The Session through its public API: the calls a CLI or MCP server would make.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use starscript_core::{Canvas, Command, DistanceUnit, ExecuteError, HistoryError, Id, Map, Scale};
use starscript_session::Session;

fn session() -> Session {
    Session::new(Map::new(Canvas::new(
        100,
        100,
        Scale::new(1.0, DistanceUnit::Miles),
    )))
}

fn create_group(id: Id, parent: Option<Id>) -> Command {
    Command::CreateEmptyGroup {
        id,
        parent,
        index: None,
        name: "Group".to_owned(),
    }
}

#[test]
fn a_command_is_one_undo_step_and_selects_what_it_was_given() {
    let mut session = session();
    let group = Id::new();
    session
        .run(&create_group(group, None), vec![group])
        .unwrap();

    assert!(session.map().contains(group));
    assert_eq!(session.selection(), [group]);
    assert_eq!(session.undo_label(), Some("Create Group"));
    assert!(session.can_undo());
}

#[test]
fn undo_and_redo_restore_the_map_and_the_selection() {
    let mut session = session();
    let group = Id::new();
    session
        .run(&create_group(group, None), vec![group])
        .unwrap();

    assert!(session.undo().unwrap());
    assert!(!session.map().contains(group));
    assert!(session.selection().is_empty());
    assert!(session.can_redo());

    assert!(session.redo().unwrap());
    assert!(session.map().contains(group));
    assert_eq!(session.selection(), [group]);
}

#[test]
fn undo_with_nothing_to_undo_returns_false() {
    let mut session = session();
    assert!(!session.undo().unwrap());
    assert!(!session.redo().unwrap());
}

#[test]
fn a_refused_command_changes_nothing() {
    let mut session = session();
    let refused = session.run(
        &Command::RenameGroup {
            id: Id::new(),
            name: "Missing".to_owned(),
        },
        Vec::new(),
    );

    assert!(matches!(refused, Err(ExecuteError::Command(_))));
    assert!(!session.can_undo());
}

#[test]
fn the_active_group_follows_the_selection() {
    let mut session = session();
    let outer = Id::new();
    let inner = Id::new();
    session.run(&create_group(outer, None), Vec::new()).unwrap();
    session
        .run(&create_group(inner, Some(outer)), Vec::new())
        .unwrap();

    session.select(vec![inner]);
    assert_eq!(session.active_group(), Some(inner));

    // An empty Selection keeps the active Group.
    session.select(Vec::new());
    assert_eq!(session.active_group(), Some(inner));
}

#[test]
fn undo_forgets_an_active_group_that_is_gone() {
    let mut session = session();
    let group = Id::new();
    session
        .run(&create_group(group, None), vec![group])
        .unwrap();
    assert_eq!(session.active_group(), Some(group));

    session.undo().unwrap();
    assert_eq!(session.active_group(), None);
}

#[test]
fn commands_in_an_open_step_undo_together() {
    let mut session = session();
    let (a, b) = (Id::new(), Id::new());
    session.begin_step("Make Groups").unwrap();
    assert!(session.step_open());
    assert!(!session.can_undo());
    session.run(&create_group(a, None), Vec::new()).unwrap();
    session.execute(&create_group(b, None)).unwrap();
    session.select(vec![b]);
    session.commit_step().unwrap();

    assert!(!session.step_open());
    assert_eq!(session.history_steps(), (vec!["Make Groups".to_owned()], 1));
    session.undo().unwrap();
    assert!(!session.map().contains(a) && !session.map().contains(b));
    session.redo().unwrap();
    assert_eq!(session.selection(), [b]);
}

#[test]
fn rolling_back_a_step_restores_the_map_and_the_selection_it_began_with() {
    let mut session = session();
    let kept = Id::new();
    session.run(&create_group(kept, None), vec![kept]).unwrap();

    let dropped = Id::new();
    session.begin_step("Drag").unwrap();
    session.execute(&create_group(dropped, None)).unwrap();
    session.select(vec![dropped]);
    session.rollback_step().unwrap();

    assert!(!session.map().contains(dropped));
    assert_eq!(session.selection(), [kept]);
    assert_eq!(session.undo_len(), 1);
}

#[test]
fn rewinding_a_step_undoes_its_commands_but_keeps_it_open() {
    let mut session = session();
    let first = Id::new();
    session.begin_step("Drag").unwrap();
    session.execute(&create_group(first, None)).unwrap();
    session.rewind_step().unwrap();

    assert!(!session.map().contains(first));
    assert!(session.step_open());
    session.commit_step().unwrap();
}

#[test]
fn a_second_step_cannot_open_while_one_is_open() {
    let mut session = session();
    session.begin_step("One").unwrap();
    assert_eq!(
        session.begin_step("Two"),
        Err(HistoryError::TransactionOpen)
    );
    session.commit_step().unwrap();
}

#[test]
fn merge_last_folds_two_steps_into_one() {
    let mut session = session();
    session
        .run(&create_group(Id::new(), None), Vec::new())
        .unwrap();
    session
        .run(&create_group(Id::new(), None), Vec::new())
        .unwrap();

    assert!(session.merge_last().unwrap());
    assert_eq!(session.undo_len(), 1);
}

#[test]
fn committed_ops_are_recorded_for_the_recovery_journal() {
    let mut session = session();
    session
        .run(&create_group(Id::new(), None), Vec::new())
        .unwrap();

    assert!(!session.take_applied().is_empty());
    assert!(session.take_applied().is_empty());
}
