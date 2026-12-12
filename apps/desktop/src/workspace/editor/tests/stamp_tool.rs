//! Placing, picking and shuffling Stamps with the Stamp tool.

use super::*;

#[test]
fn the_stamp_tool_places_the_selected_asset_in_one_undo_step() {
    let mut editor = editor_with_assets();
    assert_eq!(editor.place_stamp([40.0, 50.0]), None, "no Asset chosen");
    assert!(
        editor.map().children(None).is_empty(),
        "and nothing was made"
    );

    editor.selected_asset = Some(asset("test-pack/castle"));
    let id = editor.place_stamp([40.0, 50.0]).unwrap();
    let stamp = editor.stamp(id).unwrap();
    assert_eq!(stamp.asset, asset("test-pack/castle"));
    assert_eq!(stamp.position, [40.0, 50.0]);
    assert_eq!(editor.selection(), &[id]);
    // With no Group, the Stamp sits at the top level.
    assert_eq!(editor.map().children(None), &[id]);
    assert_eq!(editor.undo_label(), Some("Add Stamp"));
    editor.undo();
    assert!(editor.map().children(None).is_empty());
}

#[test]
fn a_variant_group_gives_its_members_and_stamps_keep_what_they_got() {
    let mut editor = editor_with_assets();
    editor.selected_asset = Some(asset("test-pack/mountain-1"));
    let mut seen = std::collections::HashSet::new();
    for i in 0..60 {
        let id = editor.place_stamp([f64::from(i), 0.0]).unwrap();
        let got = editor.stamp(id).unwrap().asset.to_string();
        assert!(
            got == "test-pack/mountain-1" || got == "test-pack/mountain-2",
            "{got}"
        );
        seen.insert(got);
    }
    assert_eq!(seen.len(), 2, "both variants turn up in 60 tries");
}

#[test]
fn picking_goes_by_silhouette_and_the_topmost_stamp_wins() {
    let mut editor = editor_with_assets();
    editor.selected_asset = Some(asset("test-pack/castle"));
    let below = editor.place_stamp([200.0, 200.0]).unwrap();
    let above = editor.place_stamp([210.0, 200.0]).unwrap();
    // The Anchor is on the art, so a point just above it is inside the Silhouette.
    assert_eq!(editor.pick([205.0, 190.0]), Some(above));
    assert_eq!(editor.pick([-50.0, -50.0]), None);
    // The box's corner, outside the outline, finds nothing.
    let bounds = editor.stamp_bounds(below).unwrap();
    assert_eq!(
        editor.pick([bounds.min[0] + 0.1, bounds.min[1] + 0.1]),
        None
    );

    // A locked Stamp can't be picked there, so what's beneath is.
    editor
        .run(Command::SetLocked {
            id: above,
            locked: true,
        })
        .unwrap();
    assert_eq!(editor.pick([205.0, 190.0]), Some(below));
}

#[test]
fn a_click_places_a_stamp_at_the_stamp_tool_scale() {
    let mut editor = editor_with_assets();
    editor.selected_asset = Some(asset("test-pack/castle"));
    let id = editor.place_stamp([40.0, 50.0]).unwrap();
    assert_eq!(editor.stamp(id).unwrap().scale, DEFAULT_STAMP_SCALE);

    editor.stamp_scale = 2.5;
    let id = editor.place_stamp([60.0, 50.0]).unwrap();
    assert_eq!(editor.stamp(id).unwrap().scale, 2.5);
    // Scale changes only Stamps placed afterwards.
    let first = editor.map().children(None)[0];
    assert_eq!(editor.stamp(first).unwrap().scale, DEFAULT_STAMP_SCALE);
}

#[test]
fn shuffle_variant_is_one_undo_step() {
    let mut editor = editor_with_assets();
    editor.selected_asset = Some(asset("test-pack/mountain-1"));
    let ids: Vec<Id> = (0..20)
        .map(|i| editor.place_stamp([f64::from(i), 0.0]).unwrap())
        .collect();
    editor.select(ids.clone());
    let before: Vec<AssetRef> = ids
        .iter()
        .map(|&id| editor.stamp(id).unwrap().asset.clone())
        .collect();
    assert!(editor.can_shuffle());
    assert!(editor.shuffle_variants());
    assert_eq!(editor.undo_label(), Some("Shuffle Variant"));
    let after: Vec<AssetRef> = ids
        .iter()
        .map(|&id| editor.stamp(id).unwrap().asset.clone())
        .collect();
    assert_ne!(before, after);
    editor.undo();
    let restored: Vec<AssetRef> = ids
        .iter()
        .map(|&id| editor.stamp(id).unwrap().asset.clone())
        .collect();
    assert_eq!(before, restored);
    assert_ne!(editor.undo_label(), Some("Shuffle Variant"));
}
