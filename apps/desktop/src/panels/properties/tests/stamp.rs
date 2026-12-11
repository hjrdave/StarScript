use super::*;

#[test]
fn shuffle_variant_in_properties_stays_within_the_variant_group() {
    use starscript_core::asset::{AssetRef, PackLibrary, PackRoots};
    use starscript_render::SpriteStore;
    let roots = PackRoots {
        built_in: std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/core/tests/it/packs"),
        user: None,
    };
    let (library, problems) = PackLibrary::load(&roots);
    assert!(problems.is_empty(), "{problems:?}");
    let (mut fixture, _, _) = fixture();
    fixture
        .editor
        .set_sprites(SpriteStore::new(std::sync::Arc::new(library)));
    fixture.editor.selected_asset = Some("test-pack/mountain-1".parse().unwrap());
    let stamp = fixture
        .editor
        .place_stamp([10.0, 10.0])
        .expect("a Stamp is placed");
    fixture.editor.select(vec![stamp]);
    // Placing picks any Asset of the Variant group.
    let before = fixture.editor.stamp(stamp).expect("a Stamp").asset.clone();
    let (name, variant) = fixture.editor.asset_card(&before);
    assert_eq!(name, "Mountain");
    assert!(variant == "Variant 1 of 2" || variant == "Variant 2 of 2");
    let mut harness = harness(fixture);
    assert!(harness.query_by_label(&variant).is_some());

    // The pick is random and may repeat the same Variant, so click until it changes.
    let group: Vec<AssetRef> = ["test-pack/mountain-1", "test-pack/mountain-2"]
        .iter()
        .map(|s| s.parse().unwrap())
        .collect();
    let mut asset = before.clone();
    for _ in 0..64 {
        harness.get_by_label("Shuffle variant").click();
        harness.run();
        asset = harness
            .state()
            .editor
            .stamp(stamp)
            .expect("a Stamp")
            .asset
            .clone();
        assert!(group.contains(&asset));
        if asset != before {
            break;
        }
    }
    assert_ne!(asset, before);
    assert_eq!(harness.state().editor.undo_label(), Some("Shuffle Variant"));
}

fn stamp_of(harness: &Harness<'_, Fixture>, id: Id) -> starscript_core::Stamp {
    harness.state().editor.stamp(id).expect("a Stamp").clone()
}

#[test]
fn a_selected_stamp_shows_the_header_transform_and_appearance_only() {
    let (mut fixture, group, _) = fixture();
    install_test_pack(&mut fixture.editor, false);
    let stamp = add_stamp(&mut fixture, group, 10.0);
    fixture.editor.select(vec![stamp]);
    let mut harness = harness(fixture);
    for label in [
        "Tree",
        "Lock Stamp",
        "Shuffle variant",
        "Replace Asset",
        "Transform",
        "X",
        "Y",
        "Scale",
        "Rotation",
        "Flip horizontal",
        "Flip vertical",
        "Appearance",
        "Original",
        "Tint",
        "Fill",
        "Opacity",
    ] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    assert_no_board_row(&harness);
    // The old fields are gone: the lock is an icon and the colors hide until chosen.
    for label in [
        "Locked",
        "Position X",
        "Tint color",
        "Fill color",
        "Own color",
    ] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }

    harness.get_by_label("Lock Stamp").click();
    harness.run();
    assert!(harness.query_by_label("Unlock Stamp").is_some());
    assert_eq!(harness.state().editor.undo_label(), Some("Lock"));

    assert!(!harness.state_mut().panel.take_open_assets());
    harness.get_by_label("Replace Asset").click();
    harness.run();
    assert!(harness.state_mut().panel.take_open_assets());
}

#[test]
fn the_color_control_reveals_the_color_of_the_option_chosen() {
    let (mut fixture, group, _) = fixture();
    let stamp = add_stamp(&mut fixture, group, 10.0);
    fixture.editor.select(vec![stamp]);
    let mut harness = harness(fixture);

    harness.get_by_label("Tint").click();
    harness.run();
    let placed = stamp_of(&harness, stamp);
    assert!(placed.tint.is_some() && placed.fill.is_none());
    assert!(harness.query_by_label("Tint color").is_some());
    assert!(harness.query_by_label("Fill color").is_none());

    harness.get_by_label("Fill").click();
    harness.run();
    let placed = stamp_of(&harness, stamp);
    assert!(placed.tint.is_none() && placed.fill.is_some());
    assert!(harness.query_by_label("Fill color").is_some());
    assert!(harness.query_by_label("Tint color").is_none());

    harness.get_by_label("Original").click();
    harness.run();
    let placed = stamp_of(&harness, stamp);
    assert!(placed.tint.is_none() && placed.fill.is_none());
    assert_eq!(harness.state().editor.undo_label(), Some("Edit Stamp"));
}

#[test]
fn the_flip_buttons_mirror_the_stamp_each_in_one_undo_step() {
    let (mut fixture, group, _) = fixture();
    let stamp = add_stamp(&mut fixture, group, 10.0);
    fixture.editor.select(vec![stamp]);
    let mut harness = harness(fixture);

    harness.get_by_label("Flip horizontal").click();
    harness.run();
    assert!(stamp_of(&harness, stamp).flip);
    harness.get_by_label("Flip horizontal").click();
    harness.run();
    assert!(!stamp_of(&harness, stamp).flip);

    harness.get_by_label("Flip vertical").click();
    harness.run();
    let placed = stamp_of(&harness, stamp);
    assert!(placed.flip);
    assert_eq!(placed.rotation, 180.0);
    harness.state_mut().editor.undo();
    let placed = stamp_of(&harness, stamp);
    assert!(!placed.flip);
    assert_eq!(placed.rotation, 0.0);
}

#[test]
fn several_stamps_share_one_section_with_mixed_fields_and_one_undo_step() {
    let (mut fixture, group, _) = fixture();
    let a = add_stamp(&mut fixture, group, 10.0);
    let b = add_stamp(&mut fixture, group, 30.0);
    fixture.editor.select(vec![a, b]);
    let mut harness = harness(fixture);
    assert!(harness.query_all_by_label("2 Stamps").next().is_some());
    assert!(harness.query_by_label("Lock Stamps").is_some());
    // No Asset card for several Stamps.
    assert!(harness.query_by_label("Replace Asset").is_none());
    // X differs, Y does not.
    let mixed = harness
        .query_all(egui_kittest::kittest::by().value(prop_widgets::MIXED))
        .count();
    assert_eq!(mixed, 1);

    harness.get_by_label("Flip horizontal").click();
    harness.run();
    assert!(stamp_of(&harness, a).flip && stamp_of(&harness, b).flip);
    harness.state_mut().editor.undo();
    assert!(!stamp_of(&harness, a).flip && !stamp_of(&harness, b).flip);
}
