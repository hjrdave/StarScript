//! Numbered names for Groups and Stamps, and Variant choice.

use super::*;

/// The names of the Stamps directly in `group`, in Stacking order.
fn stamp_names_in(editor: &Editor, group: Id) -> Vec<String> {
    editor
        .map()
        .children(Some(group))
        .iter()
        .filter(|&&id| editor.stamp(id).is_some())
        .map(|&id| name_of(editor, id))
        .collect()
}

#[test]
fn each_scatter_stroke_puts_its_stamps_in_a_new_group_named_after_the_asset() {
    let (mut editor, group) = editor_with_island();
    let before = editor.map().children(Some(group)).len();
    assert!(editor.scatter_stamps(&[[20.0, 100.0], [180.0, 100.0]]));
    assert!(editor.scatter_stamps(&[[20.0, 50.0], [180.0, 50.0]]));
    let children = editor.map().children(Some(group));
    assert_eq!(children.len(), before + 2);
    let (first, second) = (children[before], children[before + 1]);
    assert_eq!(name_of(&editor, first), "Mountain-1");
    assert_eq!(name_of(&editor, second), "Mountain-2");
    // Stamps count on their own, from 1, and the second stroke carries on from the first.
    let in_first = stamp_names_in(&editor, first);
    let in_second = stamp_names_in(&editor, second);
    assert!(!in_first.is_empty() && !in_second.is_empty());
    let expected: Vec<String> = (1..=in_first.len() + in_second.len())
        .map(|n| format!("Mountain-{n}"))
        .collect();
    assert_eq!([in_first, in_second].concat(), expected);
    for id in [first, second] {
        assert!(matches!(editor.map().node(id), Some(Node::Group(_))));
    }
    editor.undo();
    assert_eq!(editor.map().children(Some(group)).len(), before + 1);
    // Undo took the second stroke's names away with it, so the next stroke reuses them.
    assert!(editor.scatter_stamps(&[[20.0, 50.0], [180.0, 50.0]]));
    let again = editor.map().children(Some(group))[before + 1];
    assert_eq!(name_of(&editor, again), "Mountain-2");
    let next = stamp_names_in(&editor, first).len() + 1;
    assert_eq!(
        stamp_names_in(&editor, again).first().map(String::as_str),
        Some(format!("Mountain-{next}").as_str())
    );
}

#[test]
fn each_asset_counts_on_its_own_and_a_click_names_its_stamp_too() {
    let mut editor = editor_with_assets();
    editor.selected_asset = Some(asset("test-pack/castle"));
    let castles: Vec<Id> = (0..2)
        .map(|i| editor.place_stamp([f64::from(i), 0.0]).unwrap())
        .collect();
    editor.selected_asset = Some(asset("test-pack/tree"));
    let tree = editor.place_stamp([5.0, 0.0]).unwrap();
    editor.selected_asset = Some(asset("test-pack/castle"));
    let third = editor.place_stamp([6.0, 0.0]).unwrap();
    assert_eq!(name_of(&editor, castles[0]), "Castle-1");
    assert_eq!(name_of(&editor, castles[1]), "Castle-2");
    assert_eq!(name_of(&editor, tree), "Tree-1");
    assert_eq!(name_of(&editor, third), "Castle-3");
    // The name is part of the one "Add Stamp" step.
    assert_eq!(editor.undo_label(), Some("Add Stamp"));
    editor.undo();
    assert!(!editor.map().contains(third));
    editor.redo();
    assert_eq!(name_of(&editor, third), "Castle-3");
}

#[test]
fn the_count_goes_on_from_the_highest_left_after_a_gap_or_a_deletion() {
    let mut editor = editor_with_assets();
    editor.selected_asset = Some(asset("test-pack/castle"));
    let ids: Vec<Id> = (0..3)
        .map(|i| editor.place_stamp([f64::from(i), 0.0]).unwrap())
        .collect();
    // Deleting a middle one leaves a gap that is not refilled.
    editor.run(Command::Delete { ids: vec![ids[1]] }).unwrap();
    let fourth = editor.place_stamp([4.0, 0.0]).unwrap();
    assert_eq!(name_of(&editor, fourth), "Castle-4");
    // Deleting the highest lets its number be used again.
    editor.run(Command::Delete { ids: vec![fourth] }).unwrap();
    let again = editor.place_stamp([4.0, 0.0]).unwrap();
    assert_eq!(name_of(&editor, again), "Castle-4");
    // A name the user gave that reads as a count counts too.
    editor
        .run(Command::RenameObject {
            id: ids[0],
            name: "Castle-10".into(),
        })
        .unwrap();
    let next = editor.place_stamp([5.0, 0.0]).unwrap();
    assert_eq!(name_of(&editor, next), "Castle-11");
}

/// An Editor whose only pack has a Variant group with differently named members.
fn editor_with_named_variants() -> Editor {
    use starscript_core::asset::{PackLibrary, PackSource, parse_manifest};
    let entry = |id: &str, name: &str| {
        format!(
            "[[asset]]\nid = \"{id}\"\nname = \"{name}\"\ncategory = \"forests\"\n\
             file = \"{id}.svg\"\nanchor = [0.5, 0.9]\nwidth = 16\nvariant_group = \"pines\"\n"
        )
    };
    let manifest = format!(
        "[pack]\nid = \"woods\"\nname = \"Woods\"\nlicense = \"CC0-1.0\"\n\
         credits = \"Test art.\"\nauthor = \"Tests\"\nmodified = \"2026-01-01\"\n\n{}\n{}",
        entry("pine", "Pine Tree"),
        entry("pine-tall", "Tall Pine"),
    );
    let pack = parse_manifest(
        std::path::Path::new("woods/pack.toml"),
        &manifest,
        PackSource::BuiltIn,
    )
    .unwrap();
    let mut library = PackLibrary::default();
    library.add(pack, &mut Vec::new());
    let mut editor = editor();
    editor.set_sprites(SpriteStore::new(Arc::new(library)));
    editor.selected_asset = Some(asset("woods/pine"));
    editor
}

#[test]
fn with_random_variants_the_name_is_the_picked_assets() {
    let mut editor = editor_with_named_variants();
    let mut seen = std::collections::HashSet::new();
    for i in 0..40 {
        let id = editor.place_stamp([f64::from(i), 0.0]).unwrap();
        seen.insert(editor.stamp(id).unwrap().asset.to_string());
        assert_eq!(name_of(&editor, id), format!("Pine Tree-{}", i + 1));
    }
    assert_eq!(seen.len(), 2, "both variants turn up in 40 tries");

    let group = editor.new_empty_group().unwrap();
    editor.scatter.variant = VariantMode::Random;
    editor.scatter.placement = starscript_core::scatter::Placement::Anywhere;
    editor.scatter.density = 40.0;
    editor.scatter.spacing = 0.0;
    editor.brush_size = 400.0;
    assert!(editor.scatter_stamps(&[[100.0, 100.0], [300.0, 100.0]]));
    let stroke = *editor.map().children(Some(group)).last().unwrap();
    assert_eq!(name_of(&editor, stroke), "Pine Tree-1");
    let names = stamp_names_in(&editor, stroke);
    assert!(names.len() > 1, "{names:?}");
    let expected: Vec<String> = (41..41 + names.len())
        .map(|n| format!("Pine Tree-{n}"))
        .collect();
    assert_eq!(names, expected);
}

#[test]
fn a_single_click_takes_the_chosen_asset_in_cycle_and_fixed() {
    for mode in [VariantMode::Cycle, VariantMode::Fixed] {
        let mut editor = editor_with_named_variants();
        editor.scatter.variant = mode;
        for i in 0..20 {
            let id = editor.place_stamp([f64::from(i), 0.0]).unwrap();
            assert_eq!(
                editor.stamp(id).unwrap().asset,
                asset("woods/pine"),
                "{mode:?}"
            );
        }
    }
}

#[test]
fn a_cycle_stroke_alternates_the_group_and_a_fixed_one_keeps_the_chosen_asset() {
    for (mode, chosen) in [
        (VariantMode::Cycle, "woods/pine-tall"),
        (VariantMode::Fixed, "woods/pine-tall"),
    ] {
        let mut editor = editor_with_named_variants();
        editor.selected_asset = Some(asset(chosen));
        let group = editor.new_empty_group().unwrap();
        editor.scatter.variant = mode;
        editor.scatter.placement = starscript_core::scatter::Placement::Anywhere;
        editor.scatter.density = 40.0;
        editor.scatter.spacing = 0.0;
        editor.brush_size = 400.0;
        assert!(editor.scatter_stamps(&[[100.0, 100.0], [300.0, 100.0]]));
        let stroke = *editor.map().children(Some(group)).last().unwrap();
        let assets: Vec<AssetRef> = editor
            .map()
            .children(Some(stroke))
            .iter()
            .map(|&id| editor.stamp(id).unwrap().asset.clone())
            .collect();
        assert!(assets.len() > 2);
        let expected: Vec<AssetRef> = match mode {
            VariantMode::Cycle => ["woods/pine-tall", "woods/pine"]
                .iter()
                .cycle()
                .take(assets.len())
                .map(|a| asset(a))
                .collect(),
            _ => vec![asset(chosen); assets.len()],
        };
        assert_eq!(assets, expected, "{mode:?}");
    }
}

#[test]
fn empty_groups_groups_and_stamps_get_numbered_names() {
    let mut editor = editor_with_assets();
    let first = editor.new_empty_group().unwrap();
    let second = editor.new_empty_group().unwrap();
    assert_eq!(node_name(editor.map(), first), "Group 001");
    assert_eq!(node_name(editor.map(), second), "Group 002");
    let group = editor.new_group().unwrap();
    assert_eq!(node_name(editor.map(), group), "Group 003");
    // A Stamp placed in the active Group is named after its Asset: "Mountain-1", then
    // "Mountain-2".
    editor.selected_asset = Some(asset("test-pack/mountain-1"));
    editor.select(vec![first]);
    let a = editor.place_stamp([1.0, 1.0]).unwrap();
    let b = editor.place_stamp([2.0, 2.0]).unwrap();
    assert_eq!(node_name(editor.map(), a), "Mountain-1");
    assert_eq!(node_name(editor.map(), b), "Mountain-2");
}
