use super::*;

#[test]
fn the_shore_style_has_glow_and_water_lines_and_an_inked_preset() {
    use starscript_core::{ShoreKind, ShoreStyle};
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    // The default style has neither: their groups are one line each, with a box to turn
    // them on.
    let default = ShoreStyle::landmass_waves();
    assert_eq!(harness.state().editor.map().shore(island), Some(&default));
    for group in ["Outer glow", "Water lines", "Wave marks"] {
        assert!(!is_on(&harness, group), "{group} is off");
    }
    for label in ["Glow width", "Water line length", "Wave mark density"] {
        assert!(
            harness.query_by_label(label).is_none(),
            "{label} is folded away"
        );
    }

    pick_preset(&mut harness, "Inked");
    let editor = &harness.state().editor;
    assert_eq!(
        editor.map().shore(island),
        ShoreStyle::picked(ShoreKind::Landmass, "Inked").as_ref()
    );
    assert_eq!(editor.undo_label(), Some("Change Shore Style"));
    for label in [
        "Glow width",
        "Glow color",
        "Glow opacity",
        "Water line length",
        "Water line spacing",
        "Water line width",
        "Water line taper",
        "Water line variation",
        "Water line seed",
        "Water line color",
        "Water line opacity",
    ] {
        harness.get_by_label(label);
    }

    pick_preset(&mut harness, "Waves");
    assert_eq!(
        harness.state().editor.map().shore(island),
        ShoreStyle::picked(ShoreKind::Landmass, "Waves").as_ref()
    );
}

#[test]
fn only_the_shore_fields_that_override_the_map_default_show_a_reset_arrow() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    // Following the default: no field shows a reset arrow.
    harness.get_by_label("Outline width");
    for label in [
        "Reset Outline width",
        "Reset Ripple count",
        "Reset Shade color",
    ] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }

    let mut own = starscript_core::ShoreStyle::landmass_waves();
    own.outline.width += 2.0;
    set_shore(harness.state_mut(), island, Some(own));
    harness.run();
    // Only the changed field shows one.
    harness.get_by_label("Reset Outline width");
    for label in [
        "Reset Ripple count",
        "Reset Shade color",
        "Reset Outline color",
    ] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }

    // Resetting it leaves the style the same as the default, so it follows the default again.
    click(&mut harness, "Reset Outline width");
    let editor = &harness.state().editor;
    let Some(Node::Object(object)) = editor.map().node(island) else {
        panic!("an Object")
    };
    assert_eq!(object.kind.shore(), None);
    assert_eq!(editor.undo_label(), Some("Change Shore Style"));
    assert!(harness.query_by_label("Reset Outline width").is_none());
}

#[test]
fn a_shore_group_turns_on_with_a_width_and_folds_to_one_line_when_off() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    let shore = |harness: &Harness<'static, Fixture>| {
        harness
            .state()
            .editor
            .map()
            .shore(island)
            .cloned()
            .expect("a Shore style")
    };
    assert!(!is_on(&harness, "Outer glow"));

    click(&mut harness, "Outer glow");
    assert!(is_on(&harness, "Outer glow"));
    assert!(shore(&harness).glow.width > 0.0);
    for label in ["Glow width", "Glow falloff", "Glow color", "Glow opacity"] {
        harness.get_by_label(label);
    }
    assert_eq!(
        harness.state().editor.undo_label(),
        Some("Change Shore Style")
    );
    // The Falloff starts at the fade the glow had before it existed, shown as a percentage.
    assert_eq!(shore(&harness).glow.falloff, 0.25);
    type_into(&mut harness, "25%", "80");
    assert!((shore(&harness).glow.falloff - 0.8).abs() < 1e-9);

    click(&mut harness, "Outer glow");
    assert!(!is_on(&harness, "Outer glow"));
    assert_eq!(shore(&harness).glow.width, 0.0);
    assert!(harness.query_by_label("Glow width").is_none());
    // Every other group kept its settings.
    let mut expected = starscript_core::ShoreStyle::landmass_waves();
    expected.glow.width = 0.0;
    expected.glow.falloff = 0.8;
    assert!(shore(&harness).same_look(&expected));
}

#[test]
fn an_edited_landmass_shore_shows_the_pencil_and_its_reset_goes_back_to_the_preset_last_picked() {
    use starscript_core::{ShoreKind, ShoreStyle};
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    pick_preset(&mut harness, "Inked");
    // Just picked: nothing to go back to.
    assert!(harness.query_by_label("Customized").is_none());
    assert!(harness.query_by_label("Reset Inked").is_none());

    let mut edited = ShoreStyle::picked(ShoreKind::Landmass, "Inked").expect("a preset");
    edited.outline.width += 3.0;
    set_shore(harness.state_mut(), island, Some(edited));
    harness.run();
    // Still ringed, as the preset it came from, with the pencil on it.
    assert!(preset_picked(&harness, "Inked"));
    harness.get_by_label("Customized");

    click(&mut harness, "Reset Inked");
    let editor = &harness.state().editor;
    assert_eq!(
        editor.map().shore(island),
        ShoreStyle::picked(ShoreKind::Landmass, "Inked").as_ref()
    );
    assert_eq!(editor.undo_label(), Some("Change Shore Style"));
    assert!(harness.query_by_label("Customized").is_none());
    assert!(harness.query_by_label("Reset Inked").is_none());
}

#[test]
fn an_edited_landmass_style_saved_as_classic_is_marked_as_changed_from_waves() {
    use starscript_core::{ShoreKind, ShoreStyle};
    let (mut fixture, _, island) = fixture();
    // As a Map saved before issue 916 has it: picked as "Classic", then edited.
    let mut saved = ShoreStyle::landmass_waves();
    saved.preset = Some("Classic".into());
    saved.outline.width += 3.0;
    set_shore(&mut fixture, island, Some(saved));
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    assert!(preset_picked(&harness, "Waves"));
    harness.get_by_label("Customized");
    click(&mut harness, "Reset Waves");
    assert_eq!(
        harness.state().editor.map().shore(island),
        ShoreStyle::picked(ShoreKind::Landmass, "Waves").as_ref()
    );
    assert!(preset_picked(&harness, "Waves"));
}

#[test]
fn a_new_maps_landmasses_are_inked_with_its_thumbnail_ringed() {
    use starscript_core::ShoreStyle;
    let mut editor = Editor::new(Map::new(Canvas::new(
        100,
        100,
        Scale::new(1.0, DistanceUnit::Miles),
    )));
    let group = editor.new_empty_group().expect("a Layer");
    let island = Id::new();
    assert!(
        editor
            .run(Command::CreateLandmass {
                id: island,
                parent: Some(group),
                index: None,
                geometry: square(0.0, 40.0),
                fill: None,
            })
            .is_ok()
    );
    assert_eq!(
        editor.map().shore(island),
        Some(&ShoreStyle::landmass_default())
    );
    editor.select(vec![island]);
    let panel = PropertiesPanel::default();
    let harness = harness(Fixture {
        editor,
        panel,
        show_bounds: false,
    });
    assert!(preset_picked(&harness, "Inked"));
    assert!(!preset_picked(&harness, "Waves"));
    assert!(harness.query_by_label("Custom").is_none());
}

/// Whether the group box named `group` is ticked.
fn is_on(harness: &Harness<'static, Fixture>, group: &str) -> bool {
    harness.get_by_label(group).accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
}

#[test]
fn the_shore_preset_picker_rings_no_preset_when_none_matches() {
    let (mut fixture, _, island) = fixture();
    let mut custom = starscript_core::ShoreStyle::landmass_waves();
    custom.outline.width = 7.0;
    assert!(
        fixture
            .editor
            .run(Command::SetShore {
                ids: vec![island],
                shore: Some(custom),
            })
            .is_ok()
    );
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    // No preset is ringed. The Shore tab has no "Preset" caption to say "Custom".
    for name in ["Waves", "Inked"] {
        assert!(!preset_picked(&harness, name), "{name}");
    }
    pick_preset(&mut harness, "Inked");
    assert_eq!(
        harness.state().editor.map().shore(island),
        starscript_core::ShoreStyle::picked(starscript_core::ShoreKind::Landmass, "Inked").as_ref()
    );
    // The row now rings the preset.
    assert!(preset_picked(&harness, "Inked"));
    assert!(!preset_picked(&harness, "Waves"));
    assert!(harness.query_by_label("Custom").is_none());
}

#[test]
fn a_lake_s_shore_tab_offers_only_what_lakes_draw() {
    let (mut fixture, group, island) = fixture();
    let lake = add_lake(&mut fixture, group);
    fixture.editor.select(vec![lake]);
    let mut harness = harness(fixture);
    // A Lake draws an outer glow, the shadow on the land around it (#947).
    for group in ["Outline", "Ripples", "Inner shade", "Outer glow"] {
        harness.get_by_label(group);
    }
    for group in LANDMASS_ONLY_GROUPS {
        assert!(harness.query_by_label(group).is_none(), "{group}");
    }
    // A Landmass still has them.
    harness.state_mut().editor.select(vec![island]);
    harness.run();
    for group in LANDMASS_ONLY_GROUPS {
        harness.get_by_label(group);
    }
}

#[test]
fn a_river_s_shore_offers_no_outer_glow() {
    let (mut fixture, group, _) = fixture();
    let river = Id::new();
    let points = vec![
        starscript_core::RiverPoint::new([0.0, 0.0], 6.0),
        starscript_core::RiverPoint::new([100.0, 0.0], 6.0),
    ];
    assert!(
        fixture
            .editor
            .run(Command::CreateRiver {
                id: river,
                parent: Some(group),
                index: None,
                river: Box::new(starscript_core::River::new(points)),
            })
            .is_ok()
    );
    fixture.editor.select(vec![river]);
    let harness = harness(fixture);
    harness.get_by_label("Ripples");
    // Rivers draw no glow, though they share the Lakes' Shore kind.
    for group in ["Outer glow", "Water lines", "Wave marks"] {
        assert!(harness.query_by_label(group).is_none(), "{group}");
    }
}

#[test]
fn the_default_lake_shore_offers_only_what_lakes_draw() {
    let mut harness = map_harness(parchment_fixture());
    click(&mut harness, "Shores");
    open_customize(&mut harness);
    // Both shores are open: the groups they share show twice, the Landmass-only ones once. A
    // Lake draws an outer glow, so it is shared too (#947).
    for group in ["Outline", "Ripples", "Inner shade", "Outer glow"] {
        assert_eq!(harness.get_all_by_label(group).count(), 2, "{group}");
    }
    for group in LANDMASS_ONLY_GROUPS {
        assert_eq!(harness.get_all_by_label(group).count(), 1, "{group}");
    }
}

#[test]
fn a_lake_has_no_fill_style() {
    let (mut fixture, group, _) = fixture();
    let lake = Id::new();
    assert!(
        fixture
            .editor
            .run(Command::CreateLake {
                id: lake,
                parent: Some(group),
                index: None,
                geometry: square(50.0, 20.0),
                fill: None,
            })
            .is_ok()
    );
    fixture.editor.select(vec![lake]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Fill");
    harness.get_by_label("Fill color");
    for label in ["Flat", "Aged"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
}
