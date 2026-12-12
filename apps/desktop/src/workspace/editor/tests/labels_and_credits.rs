//! Placing and picking Labels, and the credits Label.

use super::*;

#[test]
fn placing_a_label_creates_a_group_and_is_one_undo_step() {
    let mut editor = editor();
    let (id, gesture) = editor.place_label([50.0, 50.0]).unwrap();
    let mut label = editor.label(id).unwrap().clone();
    label.text = "Thule".into();
    editor.gesture(
        &gesture,
        Command::SetLabel {
            id,
            label: Box::new(label),
        },
    );
    editor.end_gesture(gesture);
    assert_eq!(editor.selection(), &[id]);
    assert_eq!(editor.label(id).unwrap().text, "Thule");
    assert_eq!(editor.undo_label(), Some("Add Label"));
    editor.undo();
    assert!(editor.map().children(None).is_empty());
    assert!(editor.selection().is_empty());
}

#[test]
fn canceling_a_placement_restores_the_selection() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    let (_, gesture) = editor.place_label([50.0, 50.0]).unwrap();
    editor.cancel_gesture(gesture);
    assert_eq!(editor.map().children(Some(group)).len(), 0);
    assert_eq!(editor.selection(), &[group]);
}

#[test]
fn picking_finds_the_topmost_unlocked_visible_label() {
    let mut editor = editor();
    editor.new_empty_group().unwrap();
    let (below, gesture) = editor.place_label([50.0, 50.0]).unwrap();
    editor.end_gesture(gesture);
    let (above, gesture) = editor.place_label([52.0, 50.0]).unwrap();
    editor.end_gesture(gesture);
    assert_eq!(editor.pick([50.0, 50.0]), Some(above));
    assert_eq!(editor.pick([-500.0, 50.0]), None);
    editor
        .run(Command::SetLocked {
            id: above,
            locked: true,
        })
        .unwrap();
    assert_eq!(editor.pick([50.0, 50.0]), Some(below));
    let group = editor.map().parent(below).unwrap();
    editor
        .run(Command::SetVisible {
            id: group,
            visible: false,
        })
        .unwrap();
    assert_eq!(editor.pick([50.0, 50.0]), None);
}

/// An Editor whose only pack asks for attribution, with one Stamp of it placed.
fn editor_using_credited_asset() -> Editor {
    use starscript_core::asset::{PackLibrary, PackSource, parse_manifest};
    let manifest = "[pack]\nid = \"icons\"\nname = \"Icons\"\nlicense = \"CC-BY-3.0\"\n\
                    credits = \"Icons made by Lorc.\"\nattribution_required = true\n\
                    modified = \"2026-01-01\"\n\n[[asset]]\nid = \"sword\"\nname = \"Sword\"\n\
                    category = \"c\"\nfile = \"sword.svg\"\nanchor = [0.5, 0.5]\nwidth = 8\n\
                    author = \"Lorc\"\n";
    let pack = parse_manifest(
        std::path::Path::new("icons/pack.toml"),
        manifest,
        PackSource::BuiltIn,
    )
    .unwrap();
    let mut library = PackLibrary::default();
    library.add(pack, &mut Vec::new());
    let mut editor = editor();
    editor.set_sprites(SpriteStore::new(Arc::new(library)));
    editor.selected_asset = Some(asset("icons/sword"));
    editor.place_stamp([40.0, 50.0]).unwrap();
    editor
}

#[test]
fn a_map_without_credited_assets_has_no_credit_lines() {
    let mut editor = editor_with_assets();
    editor.selected_asset = Some(asset("test-pack/castle"));
    editor.place_stamp([40.0, 50.0]).unwrap();
    assert!(editor.credit_lines().is_empty());
    assert_eq!(editor.credit_required_asset_count(), 0);
    assert_eq!(editor.add_credits_label(), None);
}

#[test]
fn the_credited_asset_count_leaves_out_the_pack_credit_line() {
    let editor = editor_using_credited_asset();
    // A line for the Sword, then the pack's own credit line.
    assert_eq!(editor.credit_lines().len(), 2);
    assert_eq!(editor.credit_required_asset_count(), 1);
}

#[test]
fn adding_the_credits_as_a_label_is_one_undo_step() {
    let mut editor = editor_using_credited_asset();
    let lines = editor.credit_lines();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].starts_with("Sword by Lorc, Icons (CC-BY-3.0)"));

    let id = editor.add_credits_label().unwrap();
    assert_eq!(editor.label(id).unwrap().text, lines.join("\n"));
    assert_eq!(editor.undo_label(), Some("Add Credits Label"));
    editor.undo();
    assert!(!editor.map().contains(id));
    editor.redo();
    assert!(editor.map().contains(id));
}
