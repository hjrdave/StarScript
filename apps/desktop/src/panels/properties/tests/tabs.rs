use super::*;

#[test]
fn a_landmass_opens_on_the_shore_tab_and_each_tab_holds_its_settings() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    for tab in ["Fill", "Shore"] {
        harness.get_by_role_and_label(egui::accesskit::Role::Button, tab);
    }
    // Shore: Roughness, the Shore style fields and Combine, and nothing from the Fill tab.
    for label in ["Roughness", "Outline width", "Union"] {
        harness.get_by_label(label);
    }
    for label in ["Fill color", "Flat", "Board"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }

    open_tab(&mut harness, "Fill");
    for label in ["Fill color", "Flat", "Aged"] {
        harness.get_by_label(label);
    }
    assert!(harness.query_by_label("Grain").is_none());
    assert!(harness.query_by_label("Outline width").is_none());

    open_tab(&mut harness, "Shore");
    for label in ["Roughness", "Amount", "Combine", "Union"] {
        harness.get_by_label(label);
    }
    assert_no_board_row(&harness);
    assert!(harness.query_by_label("Fill color").is_none());
}

#[test]
fn the_chosen_tab_is_kept_when_another_landmass_or_lake_is_selected() {
    let (mut fixture, group, island) = fixture();
    let lake = add_lake(&mut fixture, group);
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Shore");
    harness.state_mut().editor.select(vec![lake]);
    harness.run();
    harness.get_by_label("Roughness");
    harness.state_mut().editor.select(Vec::new());
    harness.run();
    harness.state_mut().editor.select(vec![island]);
    harness.run();
    harness.get_by_label("Roughness");
    assert!(harness.query_by_label("Fill color").is_none());
}

#[test]
fn a_multi_selection_and_a_river_have_no_tabs() {
    let (mut fixture, group, island) = fixture();
    let lake = add_lake(&mut fixture, group);
    fixture.editor.select(vec![island, lake]);
    let mut harness = harness(fixture);
    for label in ["Roughness", "Shore style", "Combine"] {
        harness.get_by_label(label);
    }
    assert_no_board_row(&harness);
    assert!(harness.query_by_label("Shape").is_none());

    let river = Id::new();
    let points = vec![
        starscript_core::RiverPoint::new([0.0, 0.0], 6.0),
        starscript_core::RiverPoint::new([100.0, 0.0], 6.0),
    ];
    let state = harness.state_mut();
    assert!(
        state
            .editor
            .run(Command::CreateRiver {
                id: river,
                parent: Some(group),
                index: None,
                river: Box::new(starscript_core::River::new(points)),
            })
            .is_ok()
    );
    state.editor.select(vec![river]);
    harness.run();
    for label in ["Appearance", "Shore style"] {
        harness.get_by_label(label);
    }
    assert!(harness.query_by_label("Shape").is_none());
}

/// Whether a button named `name` shows.
fn has_button(harness: &Harness<'static, Fixture>, name: &str) -> bool {
    harness
        .query_by_role_and_label(egui::accesskit::Role::Button, name)
        .is_some()
}

#[test]
fn select_and_the_land_brush_show_the_same_tabs_and_shore_sections_for_one_landmass() {
    let mut shown = Vec::new();
    for tool in [ToolId::Select, ToolId::LandBrush] {
        let (mut fixture, _, island) = fixture();
        fixture.editor.select(vec![island]);
        fixture.editor.active_tool = tool;
        let mut harness = harness(fixture);
        for tab in ["Fill", "Shore"] {
            assert!(has_button(&harness, tab), "{tool:?} {tab}");
        }
        open_tab(&mut harness, "Shore");
        for label in ["Roughness", "Style"] {
            harness.get_by_label(label);
        }
        shown.push(harness.query_by_label("Union").is_some());
    }
    // Combine is the selection's action alone.
    assert_eq!(shown, [true, false]);
}

#[test]
fn the_shore_tab_has_roughness_above_style_and_combine_below_it() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Shore");
    let roughness = harness.get_by_label("Roughness").rect();
    let shore = harness.get_by_label("Style").rect();
    let combine = harness.get_by_label("Combine").rect();
    assert!(roughness.bottom() <= shore.top(), "{roughness:?} {shore:?}");
    assert!(shore.bottom() <= combine.top(), "{shore:?} {combine:?}");
}

#[test]
fn a_lake_s_shore_tab_has_roughness_and_no_combine() {
    let (mut fixture, group, _) = fixture();
    let lake = add_lake(&mut fixture, group);
    fixture.editor.select(vec![lake]);
    let mut harness = harness(fixture);
    assert!(harness.query_by_label("Lock Lake").is_some());
    for tab in ["Fill", "Shore"] {
        assert!(has_button(&harness, tab), "{tab}");
    }
    harness.get_by_label("Outline width");
    open_tab(&mut harness, "Shore");
    for label in ["Roughness", "Amount", "Style"] {
        harness.get_by_label(label);
    }
    assert_no_board_row(&harness);
    for label in ["Combine", "Union", "Subtract", "Split Apart"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
}

#[test]
fn a_multi_selection_and_a_river_have_no_fill_or_shore_tab_buttons() {
    let (mut fixture, group, island) = fixture();
    let lake = add_lake(&mut fixture, group);
    fixture.editor.select(vec![island, lake]);
    let mut harness = harness(fixture);
    for tab in ["Fill", "Shore"] {
        assert!(!has_button(&harness, tab), "multi {tab}");
    }
    let river = Id::new();
    let points = vec![
        starscript_core::RiverPoint::new([0.0, 0.0], 6.0),
        starscript_core::RiverPoint::new([100.0, 0.0], 6.0),
    ];
    let state = harness.state_mut();
    assert!(
        state
            .editor
            .run(Command::CreateRiver {
                id: river,
                parent: Some(group),
                index: None,
                river: Box::new(starscript_core::River::new(points)),
            })
            .is_ok()
    );
    state.editor.select(vec![river]);
    harness.run();
    for tab in ["Fill", "Shore"] {
        assert!(!has_button(&harness, tab), "river {tab}");
    }
}

#[test]
fn the_land_brush_names_its_landmass_above_the_brush_settings() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    fixture.editor.active_tool = ToolId::LandBrush;
    let harness = harness(fixture);
    let name = node_name(harness.state().editor.map(), island);
    let header = harness.get_by_label_contains(&name).rect();
    let irregularity = harness.get_by_label("Irregularity").rect();
    assert!(header.bottom() <= irregularity.top());
    let mode = harness
        .get_by_role_and_label(egui::accesskit::Role::RadioButton, "Raise")
        .rect();
    assert!(header.bottom() <= mode.top(), "{header:?} {mode:?}");
}

#[test]
fn with_nothing_selected_the_land_brush_s_tabs_edit_the_new_landmass_without_history() {
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::LandBrush;
    let mut harness = harness(fixture);
    for tab in ["Fill", "Shore"] {
        assert!(has_button(&harness, tab), "{tab}");
    }
    // No Landmass name row for the draft.
    assert!(
        harness
            .query_by_label_contains("The Landmass you paint into shows here")
            .is_none()
    );
    let revision = harness.state().editor.map().revision();
    let undo_before = harness.state().editor.undo_label().map(str::to_owned);
    assert_eq!(harness.state().editor.new_landmass().roughness, None);

    open_tab(&mut harness, "Shore");
    pick_preset(&mut harness, "Rugged");
    let rough = harness.state().editor.new_landmass().roughness.clone();
    assert_eq!(rough.map(|r| (r.amount, r.scale)), Some((12.0, 18.0)));

    pick_preset(&mut harness, "Inked");
    let editor = &harness.state().editor;
    assert_eq!(
        editor
            .new_landmass()
            .shore
            .as_ref()
            .and_then(|s| s.preset.as_deref()),
        Some("Inked")
    );
    assert_eq!(editor.map().revision(), revision);
    assert_eq!(editor.undo_label().map(str::to_owned), undo_before);
}
