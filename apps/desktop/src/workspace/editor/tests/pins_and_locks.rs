//! Pin to Canvas and locked Objects.

use super::*;

#[test]
fn pinning_the_selection_is_one_named_undo_step_and_a_lock_refuses_it() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    let a = add_stamp(&mut editor, group, 10.0, 10.0);
    let b = add_stamp(&mut editor, group, 30.0, 20.0);
    let pinned = |editor: &Editor, id: Id| matches!(editor.map().node(id), Some(Node::Object(o)) if o.move_locked);
    editor.select(vec![a, b]);
    editor.set_selection_pinned(true);
    assert!(pinned(&editor, a) && pinned(&editor, b));
    assert_eq!(editor.undo_label(), Some("Pin to Canvas"));
    editor.undo();
    assert!(!pinned(&editor, a) && !pinned(&editor, b));

    // A locked Object refuses every Command, the pin included, and nothing is half done.
    editor.select(vec![b]);
    editor.set_selection_locked(true);
    editor.select(vec![a, b]);
    editor.set_selection_pinned(true);
    assert!(!pinned(&editor, a) && !pinned(&editor, b));

    editor.set_selection_locked(false);
    assert_eq!(editor.undo_label(), Some("Unlock"));
}

#[test]
fn a_refused_move_of_a_pinned_object_shows_no_toast() {
    let (mut editor, land) = editor_with_square();
    editor
        .run(Command::SetMoveLocked {
            id: land,
            locked: true,
        })
        .unwrap();
    let err = editor
        .run(Command::Translate {
            ids: vec![land],
            offset: [1.0, 1.0],
        })
        .unwrap_err();
    assert!(matches!(
        err,
        ExecuteError::Command(CommandError::MoveLocked(_))
    ));
    assert!(err.to_string().contains("is pinned to the Canvas"));
    assert!(editor.toasts.items().is_empty());
}

#[test]
fn a_refused_drag_of_a_locked_object_shows_no_toast() {
    let (mut editor, land) = editor_with_square();
    editor
        .run(Command::SetLocked {
            id: land,
            locked: true,
        })
        .unwrap();
    let gesture = editor.begin_gesture("Move");
    for step in 1..=3 {
        let offset = [f64::from(step); 2];
        assert!(!editor.gesture(
            &gesture,
            Command::Translate {
                ids: vec![land],
                offset,
            },
        ));
    }
    editor.cancel_gesture(gesture);
    assert!(editor.toasts.items().is_empty());
}
