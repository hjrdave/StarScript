//! Undo and Redo, refusals, the Undo toast, and gestures.

use super::*;

#[test]
fn undo_restores_the_selection_and_redo_reapplies() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    editor.undo();
    assert!(!editor.map().contains(group));
    assert!(editor.selection().is_empty());
    assert_eq!(editor.active_group(), None);
    editor.redo();
    assert_eq!(editor.selection(), &[group]);
}

#[test]
fn refusals_show_a_message_and_change_nothing() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    editor
        .run(Command::SetLocked {
            id: group,
            locked: true,
        })
        .unwrap();
    let before = editor.map().view();
    assert_eq!(
        editor.run(Command::RenameGroup {
            id: group,
            name: "Nope".into(),
        }),
        Err(ExecuteError::Command(CommandError::Locked(group)))
    );
    assert_eq!(editor.map().view(), before);
    let notice = editor.notice().expect("a visible message");
    assert!(notice.is_error());
    assert_eq!(notice.text, "“Group 001” is locked");
}

#[test]
fn a_gesture_is_one_undo_step_and_cancel_restores() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    let gesture = editor.begin_gesture("Change Opacity");
    for opacity in [0.8, 0.5, 0.2] {
        editor.gesture(&gesture, Command::SetOpacity { id: group, opacity });
    }
    editor.end_gesture(gesture);
    assert_eq!(editor.undo_label(), Some("Change Opacity"));
    editor.undo();
    assert_eq!(opacity(&editor, group), 1.0);

    let gesture = editor.begin_gesture("Change Opacity");
    editor.gesture(
        &gesture,
        Command::SetOpacity {
            id: group,
            opacity: 0.3,
        },
    );
    editor.cancel_gesture(gesture);
    assert_eq!(opacity(&editor, group), 1.0);
    assert_eq!(editor.redo_label(), Some("Change Opacity"));
}

fn opacity(editor: &Editor, id: Id) -> f32 {
    match editor.map().node(id) {
        Some(Node::Group(group)) => group.opacity,
        _ => panic!("a Layer"),
    }
}

#[test]
fn deleting_offers_an_undo_that_undoes_it() {
    let (mut editor, id) = editor_with_square();
    editor.select(vec![id]);
    let before = editor.map().view();
    editor.delete_selection();
    assert_ne!(editor.map().view(), before);
    let toast = editor.notice().expect("a toast").clone();
    assert!(!toast.is_error());
    let action = toast.action.expect("an Undo action");
    editor.drop_stale_toast_actions();
    let live = editor.toasts.items()[0].action.clone();
    assert_eq!(live, Some(action.clone()));
    editor.run_toast_action(action);
    assert_eq!(editor.map().view(), before);
}

#[test]
fn the_undo_action_goes_once_the_history_moves_on() {
    let (mut editor, id) = editor_with_square();
    editor.select(vec![id]);
    editor.delete_selection();
    let action = editor.notice().unwrap().action.clone().unwrap();
    editor.new_empty_group();
    editor.drop_stale_toast_actions();
    assert!(editor.toasts.items()[0].action.is_none());
    let after = editor.map().view();
    editor.run_toast_action(action);
    assert_eq!(editor.map().view(), after);
}

fn create_stamp(group: Id) -> (Id, Command) {
    let id = Id::new();
    let command = Command::CreateStamp {
        id,
        parent: Some(group),
        index: None,
        stamp: Box::new(Stamp::new("pack/asset".parse().unwrap(), [1.0, 2.0])),
    };
    (id, command)
}

#[test]
fn a_gesture_commits_one_undo_step() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    let undo_steps = editor.session().undo_len();
    let id = editor.begin_gesture("Two Stamps");
    assert!(editor.gesture_open());
    let (a, first) = create_stamp(group);
    let (b, second) = create_stamp(group);
    assert!(editor.gesture(&id, first));
    assert!(editor.gesture(&id, second));
    assert!(editor.end_gesture(id));
    assert!(!editor.gesture_open());
    assert_eq!(editor.session().undo_len(), undo_steps + 1);
    assert_eq!(editor.undo_label(), Some("Two Stamps"));
    editor.undo();
    assert!(editor.stamp(a).is_none() && editor.stamp(b).is_none());
}

#[test]
fn canceling_a_gesture_rolls_it_back() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    let undo_steps = editor.session().undo_len();
    let selection = editor.selection().to_vec();
    let id = editor.begin_gesture("Stamp");
    let (stamp, command) = create_stamp(group);
    assert!(editor.gesture(&id, command));
    editor.select(vec![stamp]);
    assert!(editor.cancel_gesture(id));
    assert!(editor.stamp(stamp).is_none());
    assert_eq!(editor.selection(), &selection[..]);
    assert_eq!(editor.session().undo_len(), undo_steps);
}

#[test]
fn replacing_in_a_gesture_keeps_one_commands_worth() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    let id = editor.begin_gesture("Stamp");
    let (first, command) = create_stamp(group);
    assert!(editor.gesture(&id, command));
    let (second, command) = create_stamp(group);
    assert!(editor.gesture_replace(&id, command));
    assert!(editor.end_gesture(id));
    assert!(editor.stamp(first).is_none());
    assert!(editor.stamp(second).is_some());
}

#[test]
fn a_stale_token_is_a_no_op() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    let old = editor.begin_gesture("First");
    assert!(editor.cancel_open_gesture());
    let current = editor.begin_gesture("Second");
    let (stamp, command) = create_stamp(group);
    assert!(!editor.gesture(&old, command.clone()));
    assert!(!editor.gesture_replace(&old, command));
    assert!(editor.stamp(stamp).is_none());
    assert!(!editor.end_gesture(old));
    assert!(editor.gesture_open());
    assert!(editor.end_gesture(current));
    // Stale again once its own gesture is over, and so is a foreign Editor's token.
    // Both Editors issue the same number of tokens, so per-Editor counters would collide.
    let mut other = super::editor();
    for label in ["One", "Two"] {
        let token = other.begin_gesture(label);
        assert!(other.end_gesture(token));
    }
    let foreign = other.begin_gesture("Three");
    let own = editor.begin_gesture("Third");
    assert!(!editor.cancel_gesture(foreign));
    assert!(editor.gesture_open());
    assert!(editor.cancel_gesture(own));
    assert!(other.cancel_open_gesture());
}

#[test]
fn cancel_open_gesture_invalidates_the_token() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    assert!(!editor.cancel_open_gesture());
    let id = editor.begin_gesture("Stamp");
    let (stamp, command) = create_stamp(group);
    assert!(editor.gesture(&id, command));
    assert!(editor.cancel_open_gesture());
    assert!(!editor.gesture_open());
    assert!(editor.stamp(stamp).is_none());
    let (_, command) = create_stamp(group);
    assert!(!editor.gesture(&id, command));
    assert!(!editor.end_gesture(id));
}

#[test]
fn in_gesture_commits_on_ok_and_rolls_back_on_err() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    let undo_steps = editor.session().undo_len();
    let (kept, command) = create_stamp(group);
    let result = editor.in_gesture("Keep", |g| {
        assert!(g.run(command));
        Ok::<_, &str>(7)
    });
    assert_eq!(result, Some(Ok(7)));
    assert!(editor.stamp(kept).is_some());
    assert_eq!(editor.session().undo_len(), undo_steps + 1);

    let (dropped, command) = create_stamp(group);
    let result = editor.in_gesture("Drop", |g| {
        assert!(g.run(command));
        Err::<(), _>("nope")
    });
    assert_eq!(result, Some(Err("nope")));
    assert!(editor.stamp(dropped).is_none());
    assert!(!editor.gesture_open());
    assert_eq!(editor.session().undo_len(), undo_steps + 1);
}

#[test]
fn in_gesture_does_not_open_inside_another_gesture() {
    let mut editor = editor();
    let outer = editor.begin_gesture("Outer");
    assert!(editor.in_gesture("Inner", |_| Ok::<(), ()>(())).is_none());
    assert!(editor.gesture_open());
    editor.cancel_gesture(outer);
}

#[test]
fn history_begin_refuses_while_a_transaction_is_open() {
    let mut editor = editor();
    let id = editor.begin_gesture("Open");
    assert_eq!(
        editor.session_mut().begin_step("Second"),
        Err(starscript_core::HistoryError::TransactionOpen)
    );
    // The editor shows a refusal instead of panicking, and the first gesture survives.
    let second = editor.begin_gesture("Second");
    assert!(!editor.end_gesture(second));
    assert!(editor.end_gesture(id));
}
