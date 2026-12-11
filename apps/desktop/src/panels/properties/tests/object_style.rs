use super::*;

#[test]
fn an_overridden_roughness_resets_to_the_map_default() {
    let (mut fixture, _, island) = fixture();
    let default = fixture.editor.map().defaults().roughness.clone();
    let own = Roughness::new(default.amount + 5.0, default.scale, default.seed);
    assert!(
        fixture
            .editor
            .run(Command::SetRoughness {
                ids: vec![island],
                roughness: Some(own),
            })
            .is_ok()
    );
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Shore");

    harness.get_by_label("Reset Amount").click();
    harness.run();
    let editor = &harness.state().editor;
    let Some(Node::Object(object)) = editor.map().node(island) else {
        panic!("an Object")
    };
    assert_eq!(object.kind.roughness(), None);
    // Inherited again: no reset arrow.
    assert!(harness.query_by_label("Reset Amount").is_none());
}

#[test]
fn re_rolling_overrides_the_roughness_with_another_seed() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Shore");

    harness.get_by_label("Re-roll").click();
    harness.run();
    let editor = &harness.state().editor;
    let default = editor.map().defaults().roughness.clone();
    let Some(Node::Object(object)) = editor.map().node(island) else {
        panic!("an Object")
    };
    let own = object.kind.roughness().expect("an override");
    assert_eq!((own.amount, own.scale), (default.amount, default.scale));
    assert_ne!(own.seed, default.seed);
    assert_eq!(editor.undo_label(), Some("Change Roughness"));
}

#[test]
fn a_landmass_s_shore_tab_has_the_roughness_presets_and_a_pick_is_its_own() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    let mut harness = closed_harness(fixture);
    open_tab(&mut harness, "Shore");
    for preset in ["Smooth", "Gentle", "Rugged"] {
        harness.get_by_role_and_label(egui::accesskit::Role::RadioButton, preset);
    }
    assert!(!customize_open(&harness, "Customize Smooth"));
    assert!(harness.query_by_label("Amount").is_none());
    click(&mut harness, "Customize Smooth");
    harness.get_by_label("Amount");

    let default = harness.state().editor.map().defaults().roughness.clone();
    pick_preset(&mut harness, "Rugged");
    let editor = &harness.state().editor;
    let Some(Node::Object(object)) = editor.map().node(island) else {
        panic!("an Object")
    };
    let own = object.kind.roughness().expect("an override");
    assert_eq!(
        (own.amount, own.scale, own.seed),
        (12.0, 18.0, default.seed)
    );
    // The Map default is untouched.
    assert_eq!(editor.map().defaults().roughness, default);
    assert_eq!(editor.undo_label(), Some("Change Roughness"));
    assert!(preset_picked(&harness, "Rugged"));
    harness.state_mut().editor.undo();
    let Some(Node::Object(object)) = harness.state().editor.map().node(island) else {
        panic!("an Object")
    };
    assert_eq!(object.kind.roughness(), None);
}

#[test]
fn each_landmass_remembers_the_roughness_preset_its_own_values_came_from() {
    let (mut fixture, group, island) = fixture();
    let other = Id::new();
    for command in [
        Command::CreateLandmass {
            id: other,
            parent: Some(group),
            index: None,
            geometry: square(50.0, 20.0),
            fill: None,
        },
        // Near Smooth, but no preset matches it.
        Command::SetRoughness {
            ids: vec![other],
            roughness: Some(Roughness::new(1.0, 32.0, 1)),
        },
    ] {
        assert!(fixture.editor.run(command).is_ok());
    }
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Shore");
    pick_preset(&mut harness, "Rugged");
    // Then its Amount is tweaked, so no preset matches it either.
    let tweaked = Command::SetRoughness {
        ids: vec![island],
        roughness: Some(Roughness::new(13.0, 18.0, 1)),
    };
    assert!(harness.state_mut().editor.run(tweaked).is_ok());
    harness.run();
    harness.get_by_label("Customize Rugged");

    harness.state_mut().editor.select(vec![other]);
    harness.run();
    // The other Landmass's values came from Smooth, not the preset picked on the first.
    assert!(preset_picked(&harness, "Smooth"));
    assert!(!preset_picked(&harness, "Rugged"));
    harness.get_by_label("Customize Smooth");
    assert!(harness.query_by_label("Customize Rugged").is_none());
    click(&mut harness, "Reset Smooth");
    let Some(Node::Object(object)) = harness.state().editor.map().node(other) else {
        panic!("an Object")
    };
    let own = object.kind.roughness().expect("an override");
    assert_eq!((own.amount, own.scale), (0.0, 32.0));

    // The first still came from Rugged.
    harness.state_mut().editor.select(vec![island]);
    harness.run();
    harness.get_by_label("Customize Rugged");
}

#[test]
fn a_landmass_override_can_be_cleared_back_to_the_map_default() {
    let (mut fixture, _, island) = fixture();
    let mottled = starscript_core::FillStyle {
        mottle: Some(starscript_core::Mottle::DEFAULT),
        ..starscript_core::FillStyle::FLAT
    };
    assert!(
        fixture
            .editor
            .run(Command::SetDefaultFillStyle {
                style: mottled.clone()
            })
            .is_ok()
    );
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Fill");
    // Following the default: the default's mottle shows, and there is nothing to clear.
    harness.get_by_label("Mottle scale");
    assert!(harness.query_by_label("Use Map default").is_none());

    // Switching to Flat is an override, not a change to the default.
    harness.get_by_label("Flat").click();
    harness.run();
    let editor = &harness.state().editor;
    assert!(fill_style_of(editor, island).is_flat());
    assert_eq!(editor.map().defaults().fill_style, mottled);

    harness.get_by_label("Use Map default").click();
    harness.run();
    let editor = &harness.state().editor;
    assert_eq!(fill_style_of(editor, island), mottled);
    assert_eq!(editor.undo_label(), Some("Change Fill Style"));
    assert!(harness.query_by_label("Use Map default").is_none());
}

/// Whether the finish button `name` is ringed as the one picked.
fn finish_picked(harness: &Harness<'static, Fixture>, name: &str) -> bool {
    harness
        .get_by_role_and_label(egui::accesskit::Role::RadioButton, name)
        .accesskit_node()
        .toggled()
        == Some(egui::accesskit::Toggled::True)
}

/// Issue 915: the Finish row is Flat and Aged, with no Grain and no texture row.
#[test]
fn a_landmass_fill_finish_is_one_switch_of_flat_and_aged() {
    let (mut fixture, _, island) = fixture();
    install_test_pack(&mut fixture.editor, false);
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Fill");
    // Flat to begin with, and no fields.
    assert!(finish_picked(&harness, "Flat"));
    assert!(!finish_picked(&harness, "Aged"));
    assert!(harness.query_by_label("Mottle scale").is_none());
    // Grain and the installed pack's textures are not offered.
    for label in [
        "Grain",
        "Grain amount",
        "None",
        "Parchment",
        "Texture amount",
    ] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }

    harness.get_by_label("Aged").click();
    harness.run();
    let editor = &harness.state().editor;
    assert_eq!(
        fill_style_of(editor, island),
        starscript_core::FillStyle::AGED
    );
    assert_eq!(editor.undo_label(), Some("Change Fill Style"));
    assert!(finish_picked(&harness, "Aged"));
    harness.get_by_label("Mottle color");
    harness.get_by_label("Mottle scale");
    harness.get_by_label("Mottle contrast");
    harness.get_by_label("Mottle seed");
    harness.get_by_label("Re-roll mottle");

    harness.get_by_label("Flat").click();
    harness.run();
    assert!(fill_style_of(&harness.state().editor, island).is_flat());
    assert!(finish_picked(&harness, "Flat"));
    assert!(harness.query_by_label("Mottle scale").is_none());
}

#[test]
fn a_fill_with_both_grain_and_mottle_shows_aged_and_flat_clears_both() {
    let (mut fixture, _, island) = fixture();
    let mut grain = starscript_core::Grain::DEFAULT;
    grain.amount = 0.3;
    let both = starscript_core::FillStyle {
        grain: Some(grain),
        mottle: Some(starscript_core::Mottle::DEFAULT),
        texture: None,
    };
    assert!(
        fixture
            .editor
            .run(Command::SetFillStyle {
                ids: vec![island],
                style: Some(both),
            })
            .is_ok()
    );
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Fill");
    assert!(finish_picked(&harness, "Aged"));
    harness.get_by_label("Mottle scale");
    assert!(harness.query_by_label("Grain amount").is_none());

    harness.get_by_label("Flat").click();
    harness.run();
    assert!(fill_style_of(&harness.state().editor, island).is_flat());
}

/// A style saved with grain or a texture but no mottle (before issue 915) shows Flat, and
/// picking Aged replaces it with the Aged finish, clearing the texture.
#[test]
fn a_grain_or_texture_without_a_mottle_shows_flat_and_aged_replaces_it() {
    let asset: starscript_core::AssetRef = "test-pack/parchment".parse().unwrap();
    let old_styles = [
        starscript_core::FillStyle {
            grain: Some(starscript_core::Grain::DEFAULT),
            ..starscript_core::FillStyle::FLAT
        },
        starscript_core::FillStyle {
            texture: Some(starscript_core::FillTexture::new(asset)),
            ..starscript_core::FillStyle::FLAT
        },
    ];
    for old in old_styles {
        let (mut fixture, _, island) = fixture();
        install_test_pack(&mut fixture.editor, false);
        assert!(
            fixture
                .editor
                .run(Command::SetFillStyle {
                    ids: vec![island],
                    style: Some(old.clone()),
                })
                .is_ok()
        );
        fixture.editor.select(vec![island]);
        let mut harness = harness(fixture);
        open_tab(&mut harness, "Fill");
        assert!(finish_picked(&harness, "Flat"), "{old:?}");
        for label in ["Grain amount", "Texture amount", "Mottle scale"] {
            assert!(harness.query_by_label(label).is_none(), "{label}");
        }
        // Flat is already picked: clicking it leaves the old style as it was.
        harness.get_by_label("Flat").click();
        harness.run();
        assert_eq!(fill_style_of(&harness.state().editor, island), old);

        harness.get_by_label("Aged").click();
        harness.run();
        assert_eq!(
            fill_style_of(&harness.state().editor, island),
            starscript_core::FillStyle::AGED
        );
    }
}

#[test]
fn re_rolling_the_mottle_changes_only_its_seed() {
    let (mut fixture, _, island) = fixture();
    let before = starscript_core::FillStyle {
        grain: Some(starscript_core::Grain::DEFAULT),
        mottle: Some(starscript_core::Mottle::DEFAULT),
        texture: None,
    };
    assert!(
        fixture
            .editor
            .run(Command::SetFillStyle {
                ids: vec![island],
                style: Some(before.clone()),
            })
            .is_ok()
    );
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Fill");
    harness.get_by_label("Re-roll mottle").click();
    harness.run();
    let editor = &harness.state().editor;
    let after = fill_style_of(editor, island);
    assert_eq!(after.grain, before.grain);
    let (old, new) = (before.mottle.unwrap(), after.mottle.unwrap());
    assert_ne!(new.seed, old.seed);
    assert_eq!(
        (new.color, new.scale, new.contrast),
        (old.color, old.scale, old.contrast)
    );
    assert_eq!(editor.undo_label(), Some("Change Mottle"));
}

#[test]
fn clicking_the_finish_already_picked_changes_nothing() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Fill");
    let before = harness.state().editor.undo_label().map(str::to_owned);
    harness.get_by_label("Flat").click();
    harness.run();
    assert_eq!(
        harness.state().editor.undo_label().map(str::to_owned),
        before
    );
    assert!(fill_style_of(&harness.state().editor, island).is_flat());
}

/// A Map default from before issue 915 with a texture shows Flat; a Landmass's override drops
/// the texture, and going back to the Map default brings it back.
#[test]
fn a_landmass_override_drops_an_old_map_default_texture_until_reset() {
    let (mut fixture, _, island) = fixture();
    install_test_pack(&mut fixture.editor, false);
    let asset: starscript_core::AssetRef = "test-pack/parchment".parse().unwrap();
    let textured = starscript_core::FillStyle {
        texture: Some(starscript_core::FillTexture::new(asset)),
        ..starscript_core::FillStyle::FLAT
    };
    assert!(
        fixture
            .editor
            .run(Command::SetDefaultFillStyle {
                style: textured.clone()
            })
            .is_ok()
    );
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Fill");
    assert!(finish_picked(&harness, "Flat"));
    assert!(harness.query_by_label("Texture amount").is_none());
    assert!(harness.query_by_label("Use Map default").is_none());

    harness.get_by_label("Aged").click();
    harness.run();
    let own = fill_style_of(&harness.state().editor, island);
    assert!(own.mottle.is_some());
    assert_eq!(own.texture, None);
    assert_eq!(harness.state().editor.map().defaults().fill_style, textured);

    harness.get_by_label("Use Map default").click();
    harness.run();
    assert_eq!(fill_style_of(&harness.state().editor, island), textured);
}
