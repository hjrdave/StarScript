//! Copy and Paste, within a Map and into another one.

use super::*;

fn stamp_position(editor: &Editor, id: Id) -> [f64; 2] {
    editor.stamp(id).unwrap().position
}

#[test]
fn a_paste_puts_the_middle_of_the_copied_objects_under_the_point() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    let a = add_stamp(&mut editor, group, 10.0, 10.0);
    let b = add_stamp(&mut editor, group, 30.0, 20.0);
    editor.select(vec![a, b]);
    assert!(editor.copy_selection());
    // The middle of the two Stamps is (20, 15).
    let pasted = editor.paste([100.0, 200.0]).unwrap();
    assert_eq!(pasted.len(), 2);
    assert_eq!(stamp_position(&editor, pasted[0]), [90.0, 195.0]);
    assert_eq!(stamp_position(&editor, pasted[1]), [110.0, 205.0]);
    assert_eq!(editor.selection(), &pasted[..]);
    // The originals stay where they were, and one undo removes the paste.
    assert_eq!(stamp_position(&editor, a), [10.0, 10.0]);
    assert_eq!(editor.undo_label(), Some("Paste"));
    editor.undo();
    assert_eq!(editor.map().children(Some(group)), &[a, b]);
}

fn add_label(editor: &mut Editor, group: Id, mut label: Label) -> Id {
    label.text = "Hello".into();
    let id = Id::new();
    assert!(
        editor
            .run(Command::CreateLabel {
                id,
                parent: Some(group),
                index: None,
                label: Box::new(label),
            })
            .is_ok()
    );
    id
}

/// Copies `ids` in one Map and hands the copy to a second, empty one.
fn copy_into_another_map(from: &mut Editor, ids: Vec<Id>) -> (Editor, Id) {
    from.select(ids);
    assert!(from.copy_selection());
    let text = from.take_clipboard_text().unwrap();
    let mut to = editor();
    let group = to.new_empty_group().unwrap();
    to.set_clipboard(Clipboard::from_text(&text).unwrap());
    (to, group)
}

#[test]
fn pasting_into_another_map_needs_nothing_when_it_has_it_all() {
    let mut from = editor();
    let group = from.new_empty_group().unwrap();
    let label = add_label(&mut from, group, Label::default());
    let (mut to, target) = copy_into_another_map(&mut from, vec![label]);
    assert_eq!(to.paste_gaps(), Some(PasteGaps::default()));
    let pasted = to.paste([5.0, 5.0]).unwrap();
    assert_eq!(to.map().parent(pasted[0]), Some(target));
    // Canceling the popup is not pasting: the Map is as it was.
    assert_eq!(to.undo_label(), Some("Paste"));
    to.undo();
    assert!(to.map().children(Some(target)).is_empty());
}

#[test]
fn an_asset_the_other_map_lacks_pastes_as_a_placeholder_and_cancel_pastes_nothing() {
    let mut from = editor();
    let group = from.new_empty_group().unwrap();
    let stamp = add_stamp(&mut from, group, 1.0, 1.0);
    let (mut to, target) = copy_into_another_map(&mut from, vec![stamp]);
    // No pack is installed here, and nothing is embedded.
    to.set_sprites(SpriteStore::new(Arc::new(
        starscript_core::asset::PackLibrary::default(),
    )));
    let gaps = to.paste_gaps().unwrap();
    assert_eq!(gaps.assets, vec!["pack/asset".parse::<AssetRef>().unwrap()]);
    // Canceling the popup never reaches paste: the Map is untouched.
    assert!(to.map().children(Some(target)).is_empty());
    assert_ne!(to.undo_label(), Some("Paste"));
    // Pasting anyway keeps the Stamp, which draws as a placeholder.
    let pasted = to.paste([0.0, 0.0]).unwrap();
    assert_eq!(
        to.stamp(pasted[0]).unwrap().asset,
        "pack/asset".parse::<AssetRef>().unwrap()
    );
    assert_eq!(to.undo_label(), Some("Paste"));
}

#[test]
fn a_paste_with_nothing_copied_does_nothing() {
    let mut editor = editor();
    editor.new_empty_group().unwrap();
    assert!(editor.paste([0.0, 0.0]).is_none());
    editor.deselect();
    assert!(!editor.copy_selection());
}
