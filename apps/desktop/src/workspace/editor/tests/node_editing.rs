//! Node-edit mode.

use super::*;

/// [`editor_with_square`] with a Lake instead: Landmasses have no node-edit mode.
fn editor_with_square_lake() -> (Editor, Id) {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    let id = Id::new();
    editor
        .run(Command::CreateLake {
            id,
            parent: Some(group),
            index: None,
            geometry: square(0.0, 10.0),
            fill: None,
        })
        .unwrap();
    (editor, id)
}

#[test]
fn a_landmass_has_no_node_edit_mode() {
    let (mut editor, id) = editor_with_square();
    editor.select(Vec::new());
    assert!(!editor.enter_node_edit(id));
    assert!(editor.node_edit().is_none());
    // Refused outright: the Selection is untouched.
    assert!(editor.selection().is_empty());
}

fn node(index: usize) -> NodeRef {
    NodeRef {
        part: 0,
        ring: 0,
        index,
    }
}

#[test]
fn node_edit_mode_follows_the_selection_and_edits_undo_cleanly() {
    let (mut editor, id) = editor_with_square_lake();
    assert!(editor.enter_node_edit(id));
    assert_eq!(editor.selection(), &[id]);

    // A drag is one gesture and one Undo step, however many frames it takes.
    editor.select_nodes(vec![node(2)]);
    let gesture = editor.begin_gesture("Move Points");
    for step in 1..=5 {
        editor.gesture_replace(
            &gesture,
            Command::MoveNodes {
                id,
                nodes: vec![node(2)],
                offset: [f64::from(step), 0.0],
            },
        );
    }
    editor.end_gesture(gesture);
    assert_eq!(
        editor.edited_outline().unwrap().node(node(2)),
        Some([15.0, 10.0])
    );
    editor.undo();
    assert_eq!(
        editor.edited_outline().unwrap().node(node(2)),
        Some([10.0, 10.0])
    );
    assert!(editor.node_edit().is_some_and(|edit| edit.nodes.is_empty()));

    editor.insert_node(node(0), [5.0, -2.0]);
    assert_eq!(editor.node_edit().unwrap().nodes, vec![node(1)]);
    assert_eq!(editor.edited_shape(), vec![5]);
    editor.delete_selected_nodes();
    assert_eq!(editor.edited_shape(), vec![4]);

    // Leaving, or selecting something else, ends the mode.
    editor.select(Vec::new());
    assert!(editor.node_edit().is_none());
}

#[test]
fn deleting_nodes_offers_an_undo() {
    let (mut editor, id) = editor_with_square_lake();
    assert!(editor.enter_node_edit(id));
    editor.select_nodes(vec![node(0)]);
    editor.delete_selected_nodes();
    let toast = editor.notice().expect("a toast");
    assert_eq!(toast.text, "Deleted 1 point");
    assert!(toast.action.is_some());
}

#[test]
fn deleting_nodes_that_would_leave_fewer_than_three_is_refused() {
    let (mut editor, id) = editor_with_square_lake();
    assert!(editor.enter_node_edit(id));
    editor.select_nodes(vec![node(0), node(1)]);
    editor.delete_selected_nodes();
    assert_eq!(editor.edited_shape(), vec![4]);
    assert!(editor.notice().is_some_and(|notice| notice.is_error()));
}
