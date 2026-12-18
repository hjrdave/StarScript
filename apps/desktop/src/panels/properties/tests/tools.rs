use super::*;

#[test]
fn the_land_brush_s_select_mode_fits_the_panel() {
    use crate::editor::LandMode;
    const WIDTH: f32 = theme::metrics::PROPERTIES_PANEL_WIDTH;
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    fixture.editor.active_tool = ToolId::LandBrush;
    fixture.editor.set_land_mode(LandMode::Select);
    let mut harness = Harness::builder()
        .with_size(egui::vec2(WIDTH, 1600.0))
        .build_ui_state(
            |ui, fixture: &mut Fixture| {
                theme::install(&ui.ctx().clone());
                fixture
                    .panel
                    .show(ui, &mut fixture.editor, &mut fixture.show_bounds);
            },
            fixture,
        );
    harness.run();
    // The hint is the widest line here: it wraps rather than pushing the panel wider.
    harness.get_by_label_contains("Drag the box to move this Landmass");
    let clipped: Vec<_> = harness
        .root()
        .children_recursive()
        .filter(|node| node.accesskit_node().bounding_box().is_some())
        .map(|node| node.rect())
        .filter(|rect| rect.right() > WIDTH + 0.5 || rect.left() < -0.5)
        .collect();
    assert!(clipped.is_empty(), "outside the panel: {clipped:?}");
}

/// The test pack installed in the Editor, optionally flagged `attribution_required`.
#[test]
fn stamp_shows_its_asset_and_scatter_settings_and_select_shows_no_tool_section() {
    let (mut fixture, group, _) = fixture();
    install_test_pack(&mut fixture.editor, false);
    fixture.editor.active_tool = ToolId::Stamp;
    let group_name = crate::layer_tree::node_name(fixture.editor.map(), group);
    let mut harness = harness(fixture);
    // The layer row names the Group new Stamps go into.
    assert!(
        harness
            .query_all_by_label_contains(&group_name)
            .next()
            .is_some()
    );
    for label in [
        "Stamp",
        "Scatter",
        "Randomize",
        "None chosen",
        "Choose Asset",
        "Scale",
        "Size",
        "Tilt jitter",
        "Place on",
        "Direction",
        "Variant",
        "Cycle",
        "Fixed",
        "Density",
        "Spacing",
        "Size jitter",
    ] {
        assert!(
            harness.query_all_by_label(label).next().is_some(),
            "{label}"
        );
    }
    // US spelling, and Direction replaces the random Flip (#1007).
    for label in ["Randomise", "Scatter size", "Flip", "Any"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
    // "Random" is only a Variant mode now.
    assert_eq!(harness.query_all_by_label("Random").count(), 1);
    // Top to bottom: the modes, the Asset card, then the Stamp, Scatter and Randomize groups.
    let top = |label: &str| harness.get_by_label(label).rect().top();
    let erase = harness
        .get_by_role_and_label(egui::accesskit::Role::RadioButton, "Erase")
        .rect()
        .top();
    assert!(erase < top("Choose Asset"));
    assert!(top("Choose Asset") < top("Place on"));
    assert!(top("Place on") < top("Direction"));
    assert!(top("Direction") < top("Density"));
    assert!(top("Density") < top("Tilt jitter"));
    // The picker itself is the Assets section of the sidebar.
    assert!(harness.query_by_label("Tree (test-pack/tree)").is_none());

    // With none chosen the card has an empty thumbnail; choosing one loads its art once.
    assert!(harness.state().panel.stamp_thumb.is_none());
    let tree: starscript_core::AssetRef = "test-pack/tree".parse().unwrap();
    harness.state_mut().editor.selected_asset = Some(tree.clone());
    harness.run();
    let shown = harness.state().panel.stamp_thumb.as_ref();
    assert_eq!(shown.map(|(asset, _)| asset), Some(&tree));

    harness.state_mut().editor.active_tool = ToolId::Select;
    harness.run();
    for label in ["Density", "Choose Asset"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
}

#[test]
fn a_tool_with_settings_hides_the_selection_s_properties() {
    // With the Stamp tool erasing, a selected Landmass's properties stay out of the way.
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    fixture.editor.active_tool = ToolId::Stamp;
    fixture
        .editor
        .set_stamp_mode(crate::editor::StampMode::Erase);
    let mut harness = harness(fixture);
    harness.get_by_label("Size");
    for label in ["Fill", "Shore", "Outline width"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
    // The Water Brush shows its own settings, with no "Brush" heading, and its tabs are for
    // the next Lake: the Landmass has no Fill style, so no "Finish".
    harness.state_mut().editor.active_tool = ToolId::WaterBrush;
    harness.run();
    for label in ["Size", "Lake", "Erase", "River"] {
        assert!(
            harness.query_all_by_label(label).next().is_some(),
            "{label}"
        );
    }
    assert!(harness.query_by_label("Brush").is_none());
    assert!(harness.query_by_label("Finish").is_none());
    // The Select tool shows the selection's, and not the brush's.
    harness.state_mut().editor.active_tool = ToolId::Select;
    harness.run();
    for label in ["Fill", "Shore", "Outline width"] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    assert!(harness.query_by_label("Irregularity").is_none());
}

#[test]
fn the_land_brush_edits_the_landmass_it_paints_into() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    fixture.editor.active_tool = ToolId::LandBrush;
    let mut harness = harness(fixture);
    // The Landmass's name row, then the brush's settings, then the land's tabs, with no
    // preview.
    let name = node_name(harness.state().editor.map(), island);
    let header = harness.get_by_label_contains(&name).rect();
    let size = harness.get_by_label("Irregularity").rect();
    let tabs = harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Fill")
        .rect();
    assert!(header.bottom() <= size.top(), "{header:?} above {size:?}");
    assert!(size.bottom() <= tabs.top(), "{size:?} above {tabs:?}");
    assert!(harness.query_by_label("Land preview").is_none());
    open_tab(&mut harness, "Fill");
    harness.get_by_label("Aged").click();
    harness.run();
    let editor = &harness.state().editor;
    assert!(fill_style_of(editor, island).mottle.is_some());
    assert_eq!(editor.undo_label(), Some("Change Fill Style"));
    // Still painting, with the Landmass still the one a stroke adds to.
    assert_eq!(editor.active_tool, ToolId::LandBrush);
    assert_eq!(editor.land_brush_target(), Some(island));

    open_tab(&mut harness, "Shore");
    harness.get_by_label("Inked").click();
    harness.run();
    let editor = &harness.state().editor;
    assert_eq!(editor.undo_label(), Some("Change Shore Style"));
    assert_eq!(
        editor.map().shore(island).and_then(|s| s.preset.as_deref()),
        Some("Inked")
    );
    // One Undo step each.
    harness.state_mut().editor.undo();
    assert_eq!(
        harness.state().editor.undo_label(),
        Some("Change Fill Style")
    );
}

#[test]
fn the_land_brush_shore_tab_has_roughness_but_not_the_selection_s_actions() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    fixture.editor.active_tool = ToolId::LandBrush;
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Shore");
    harness.get_by_label("Amount");
    for label in ["Union", "Subtract", "Split Apart"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
}

#[test]
fn the_land_brush_with_no_landmass_selected_shows_the_new_landmass_tabs() {
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::LandBrush;
    let harness = harness(fixture);
    harness.get_by_label("Irregularity");
    assert!(harness.query_by_label("Land preview").is_none());
    assert!(
        harness
            .query_by_label_contains("The Landmass you paint into shows here")
            .is_none()
    );
    for label in ["Fill", "Shore"] {
        harness.get_by_role_and_label(egui::accesskit::Role::Button, label);
    }
}

#[test]
fn the_stamp_tool_shows_its_settings_and_asset_whatever_is_selected() {
    let (mut fixture, group, _) = fixture();
    install_test_pack(&mut fixture.editor, false);
    fixture.editor.active_tool = ToolId::Stamp;
    let stamp = add_stamp(&mut fixture, group, 10.0);
    fixture.editor.select(vec![stamp]);
    let harness = harness(fixture);
    for label in ["Choose Asset", "Density", "Tilt jitter"] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    // The selected Stamp's own sections wait for the Select tool.
    for label in ["Transform", "Appearance"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
}

#[test]
fn the_stamp_section_names_the_chosen_asset_and_asks_for_the_assets_section() {
    let (mut fixture, _, _) = fixture();
    install_test_pack(&mut fixture.editor, false);
    fixture.editor.active_tool = ToolId::Stamp;
    fixture.editor.selected_asset = Some("test-pack/tree".parse().unwrap());
    let mut harness = harness(fixture);
    harness.get_by_label("Tree");
    assert!(!harness.state_mut().panel.take_open_assets());
    harness.get_by_label("Choose Asset: Tree").click();
    harness.run();
    assert!(harness.state_mut().panel.take_open_assets());
    assert!(!harness.state_mut().panel.take_open_assets());
}

#[test]
fn the_land_brush_mode_is_three_icon_buttons_that_set_the_mode() {
    use crate::editor::LandMode;
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::LandBrush;
    let mut harness = harness(fixture);
    assert!(harness.query_by_label("Size").is_some());
    // The old Draw and Behavior sections are gone.
    for label in ["Draw", "Behavior", "Draw mode", "Mode"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }

    harness.get_by_label("Erase").click();
    harness.run();
    assert_eq!(harness.state().editor.land_mode(), LandMode::Erase);
    assert!(harness.state().editor.erase_default);
    harness.get_by_label("Paint Lasso").click();
    harness.run();
    assert_eq!(harness.state().editor.land_mode(), LandMode::PaintLasso);
    assert!(!harness.state().editor.erase_default);
    // The lasso hides the Brush section, as before.
    assert!(harness.query_by_label("Irregularity").is_none());
    harness.get_by_label("Paint").click();
    harness.run();
    assert_eq!(harness.state().editor.land_mode(), LandMode::Paint);
    assert!(harness.query_by_label("Irregularity").is_some());
}

#[test]
fn the_land_brush_has_raise_and_lower_modes_with_their_own_settings() {
    use crate::editor::LandMode;
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::LandBrush;
    let mut harness = harness(fixture);
    assert!(harness.query_by_label("Strength").is_none());
    harness.get_by_label("Raise").click();
    harness.run();
    assert_eq!(harness.state().editor.land_mode(), LandMode::Raise);
    for label in ["Size", "Strength", "Irregularity"] {
        harness.get_by_label(label);
    }
    harness.get_by_label("Lower").click();
    harness.run();
    assert_eq!(harness.state().editor.land_mode(), LandMode::Lower);
    assert!(harness.state().editor.erase_default);
    // Holding the erase modifier gives the other of the two, as the header chip says.
    let editor = &harness.state().editor;
    let chip = |alt| crate::tool_section::tool_header(editor, alt).chip;
    assert_eq!(chip(false), Some(("Lower", true)));
    assert_eq!(chip(true), Some(("Raise", false)));
    harness.get_by_label("Paint").click();
    harness.run();
    assert_eq!(harness.state().editor.land_mode(), LandMode::Paint);
    assert!(harness.query_by_label("Strength").is_none());
}

#[test]
fn the_land_brush_s_select_mode_comes_first_with_its_own_badge_and_hint() {
    use crate::editor::LandMode;
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    fixture.editor.active_tool = ToolId::LandBrush;
    let mut harness = harness(fixture);
    // Select is the first mode button, left of Paint and the other painting modes.
    let left = |label: &str| harness.get_by_label(label).rect().left();
    let order = ["Select", "Paint", "Paint Lasso", "Erase", "Raise", "Lower"].map(left);
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
    // Picking the Land Brush still starts in Paint.
    harness.get_by_label("Mode: Paint");

    harness.get_by_label("Select").click();
    harness.run();
    assert_eq!(harness.state().editor.land_mode(), LandMode::Select);
    harness.get_by_label("Mode: Select");
    harness.get_by_label_contains("Drag the box to move this Landmass");
    assert!(
        harness
            .query_by_label_contains("to get the other mode")
            .is_none()
    );
    // Nothing to paint, so no brush settings.
    assert!(harness.query_by_label("Size").is_none());

    harness.get_by_label("Paint").click();
    harness.run();
    assert_eq!(harness.state().editor.land_mode(), LandMode::Paint);
    harness.get_by_label("Mode: Paint");
    harness.get_by_label("Size");
}

#[test]
fn the_water_brush_has_lake_erase_and_river_and_the_stamp_shows_its_asset_first() {
    use crate::editor::WaterMode;
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::WaterBrush;
    let mut harness = harness(fixture);
    harness.get_by_label("Lake");
    harness.get_by_label("Erase");
    harness.get_by_label("River");
    assert!(harness.query_by_label("Paint Lasso").is_none());
    harness.get_by_label("Erase").click();
    harness.run();
    assert_eq!(harness.state().editor.water_mode(), WaterMode::Erase);
    assert!(harness.state().editor.erase_default);
    // River mode has the River's Width and Bends, and no Lake shape.
    harness.get_by_label("River").click();
    harness.run();
    assert_eq!(harness.state().editor.water_mode(), WaterMode::River);
    assert!(harness.state().editor.drawing_river());
    harness.get_by_label("Width");
    harness.get_by_label("Bends");
    for label in ["Size", "Irregularity", "Detail"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
    // The River tool's old "Shape" section is gone.
    assert!(harness.query_by_label("Shape").is_none());
    harness.get_by_label("Lake").click();
    harness.run();
    assert_eq!(harness.state().editor.water_mode(), WaterMode::Lake);

    // The Stamp tool's Asset card comes first, then Place on in the Stamp group (#1007).
    harness.state_mut().editor.active_tool = ToolId::Stamp;
    harness.run();
    let place = harness.get_by_label("Place on").rect().top();
    let asset = harness.get_by_label("Choose Asset").rect().top();
    assert!(asset < place);
}

#[test]
fn the_land_brush_and_the_lake_brush_s_paint_mode_have_irregularity() {
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::LandBrush;
    let mut harness = harness(fixture);
    assert!(harness.query_by_label("Irregularity").is_some());
    // Only the Water Brush has Detail.
    assert!(harness.query_by_label("Detail").is_none());
    harness.state_mut().editor.active_tool = ToolId::WaterBrush;
    harness.run();
    for label in ["Size", "Irregularity", "Detail"] {
        harness.get_by_label(label);
    }
    // Erasing is round: only Size.
    harness.get_by_label("Erase").click();
    harness.run();
    harness.get_by_label("Size");
    for label in ["Irregularity", "Detail"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
}

#[test]
fn the_lake_brush_s_erase_modifier_shows_only_size() {
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::WaterBrush;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(320.0, 1500.0))
        .build_ui_state(
            |ui, fixture: &mut Fixture| {
                theme::install(&ui.ctx().clone());
                crate::tool_section::tool_sections(ui, &mut fixture.editor, true);
            },
            fixture,
        );
    harness.run();
    harness.get_by_label("Size");
    for label in ["Irregularity", "Detail"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
}

#[test]
fn the_lake_brush_s_irregularity_and_detail_write_its_brush_settings() {
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::WaterBrush;
    {
        let settings = fixture.editor.brush_settings_mut();
        settings.water_irregularity = 0.0;
        settings.water_detail = 1;
    }
    let mut harness = harness(fixture);
    let undo = harness.state().editor.undo_label().map(str::to_owned);
    // A click on the middle of a track sets the value halfway along it.
    harness.get_by_label("Irregularity").click();
    harness.run();
    harness.get_by_label("Detail").click();
    harness.run();
    let settings = &harness.state().editor.map().brush_settings;
    assert!(
        (settings.water_irregularity - 0.5).abs() < 0.02,
        "{}",
        settings.water_irregularity
    );
    assert_eq!(settings.water_detail, 2);
    // Neither is an Undo step (ADR 0020).
    assert_eq!(harness.state().editor.undo_label(), undo.as_deref());
}

#[test]
fn tools_without_settings_have_no_section_and_stamp_erase_has_only_size() {
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::Stamp;
    fixture
        .editor
        .set_stamp_mode(crate::editor::StampMode::Erase);
    let mut harness = harness(fixture);
    assert!(harness.query_by_label("Size").is_some());
    // Erase hides the Asset card and the Stamp, Scatter and Randomize groups.
    for label in [
        "Density",
        "Choose Asset",
        "Scatter",
        "Randomize",
        "Direction",
    ] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
    for tool in [
        ToolId::Select,
        ToolId::Pan,
        ToolId::Label,
        ToolId::ExportRegion,
    ] {
        harness.state_mut().editor.active_tool = tool;
        harness.run();
        // The header names the tool; the body has no section.
        assert!(harness.query_by_label(tool.label()).is_some(), "{tool:?}");
        for section in ["Size", "Density", "Eraser", "Brush"] {
            assert!(
                harness.query_by_label(section).is_none(),
                "{tool:?} {section}"
            );
        }
    }
}

#[test]
fn the_header_names_the_tool_and_a_chip_names_its_mode() {
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::LandBrush;
    let mut harness = harness(fixture);
    harness.get_by_label("Land Brush");
    harness.get_by_label("Mode: Paint");

    // The lasso and the erase default change the chip, as the stroke would change.
    harness.state_mut().editor.draw_mode = crate::editor::DrawMode::Lasso;
    harness.run();
    harness.get_by_label("Mode: Paint Lasso");
    harness.state_mut().editor.erase_default = true;
    harness.run();
    harness.get_by_label("Mode: Erase Lasso");

    // The Water Brush has no lasso: its chip is Lake, Erase or River. The Stamp's chip is
    // where it places.
    harness.state_mut().editor.active_tool = ToolId::WaterBrush;
    harness.run();
    harness.get_by_label("Water Brush");
    harness.get_by_label("Mode: Erase");
    harness.state_mut().editor.erase_default = false;
    harness.run();
    harness.get_by_label("Mode: Lake");
    harness
        .state_mut()
        .editor
        .set_water_mode(crate::editor::WaterMode::River);
    harness.run();
    harness.get_by_label("Mode: River");
    // The Stamp tool's chip is its mode, Stamp or Erase (#1007).
    harness.state_mut().editor.active_tool = ToolId::Stamp;
    harness.run();
    harness.get_by_label("Mode: Stamp");
    harness
        .state_mut()
        .editor
        .set_stamp_mode(crate::editor::StampMode::Erase);
    harness.run();
    harness.get_by_label("Mode: Erase");

    // Pan has no modes, so no chip.
    harness.state_mut().editor.active_tool = ToolId::Pan;
    harness.run();
    harness.get_by_label("Pan");
    assert!(harness.query_by_label_contains("Mode: ").is_none());
}

/// The fixture with a Lake and a River in its Group, and their ids.
fn water_fixture() -> (Fixture, Id, Id) {
    let (mut fixture, group, _) = fixture();
    let lake = Id::new();
    let river = Id::new();
    for command in [
        Command::CreateLake {
            id: lake,
            parent: Some(group),
            index: None,
            geometry: square(50.0, 10.0),
            fill: None,
        },
        Command::CreateRiver {
            id: river,
            parent: Some(group),
            index: None,
            river: Box::new(starscript_core::River::new(vec![
                starscript_core::RiverPoint::new([0.0, 80.0], 4.0),
                starscript_core::RiverPoint::new([90.0, 80.0], 4.0),
            ])),
        },
    ] {
        fixture.editor.run(command).unwrap();
    }
    fixture.editor.select(Vec::new());
    fixture.editor.active_tool = ToolId::WaterBrush;
    (fixture, lake, river)
}

#[test]
fn the_water_brush_layer_row_follows_its_mode() {
    use crate::editor::WaterMode;
    let (fixture, lake, river) = water_fixture();
    let lake_name = crate::layer_tree::node_name(fixture.editor.map(), lake);
    let river_name = crate::layer_tree::node_name(fixture.editor.map(), river);
    let mut harness = docked_harness(fixture);
    let set = |harness: &mut Harness<'static, (Fixture, egui::Rect)>,
               mode: WaterMode,
               selection: Vec<Id>| {
        let editor = &mut harness.state_mut().0.editor;
        editor.set_water_mode(mode);
        editor.select(selection);
        harness.run();
    };
    let shows = |harness: &Harness<'static, (Fixture, egui::Rect)>, text: &str| {
        harness.query_all_by_label_contains(text).next().is_some()
    };

    // With nothing selected, each mode says what a click does, and the actions are off.
    for (mode, text) in [
        (WaterMode::Lake, "Click the Canvas to create a Lake."),
        (WaterMode::River, "Click the Canvas to create a River."),
        (
            WaterMode::Erase,
            "Erase cuts every Lake and River it touches.",
        ),
    ] {
        set(&mut harness, mode, Vec::new());
        harness.get_by_label(text);
        assert!(
            harness
                .get_by_label_contains("Hide")
                .accesskit_node()
                .is_disabled(),
            "{mode:?}"
        );
    }

    // Lake mode shows the selected Lake, not the River; River mode the other way round.
    set(&mut harness, WaterMode::Lake, vec![river, lake]);
    assert!(shows(&harness, &lake_name));
    assert!(!shows(&harness, &river_name));
    set(&mut harness, WaterMode::River, vec![lake, river]);
    assert!(shows(&harness, &river_name));
    assert!(!shows(&harness, &lake_name));
    // A River's tabs have Fill and Shore, and no Roughness.
    harness.get_by_label("Fill");
    harness.get_by_label("Shore");
    // Erase shows whichever was selected last.
    set(&mut harness, WaterMode::Erase, vec![river, lake]);
    assert!(shows(&harness, &lake_name));
    set(&mut harness, WaterMode::Erase, vec![lake, river]);
    assert!(shows(&harness, &river_name));
    // A Lake selected in River mode isn't the River's Layer.
    set(&mut harness, WaterMode::River, vec![lake]);
    harness.get_by_label("Click the Canvas to create a River.");
}

#[test]
fn with_nothing_selected_the_water_brush_tabs_set_the_next_lake_and_river() {
    use crate::editor::{DraftKind, WaterMode};
    let (mut fixture, _, _) = water_fixture();
    let blue = starscript_core::Color::rgb(10, 20, 200);
    for kind in [DraftKind::Lake, DraftKind::River] {
        let id = fixture.editor.new_object(kind).id();
        // What the Fill tab's swatch runs: a draft edit, not a Map edit.
        let revision = fixture.editor.map().revision();
        assert!(fixture.editor.edit_draft(&[Command::SetFill {
            ids: vec![id],
            fill: blue,
        }]));
        assert_eq!(fixture.editor.map().revision(), revision);
        assert_eq!(fixture.editor.new_object(kind).fill, Some(blue));
    }
    // The Landmass draft is untouched.
    assert_eq!(fixture.editor.new_landmass().fill, None);

    // A new River takes the "new River" fill.
    fixture.editor.set_water_mode(WaterMode::River);
    let path = [
        starscript_core::RiverPoint::new([0.0, 20.0], 4.0),
        starscript_core::RiverPoint::new([40.0, 20.0], 4.0),
    ];
    let river = fixture.editor.planned_river(&path, 0);
    assert_eq!(river.fill(), blue);

    // The panel shows the draft's tabs, Fill first when picked.
    let mut harness = docked_harness(fixture);
    harness.get_by_label("Fill").click();
    harness.run();
    harness.get_by_label("Fill color");
}

#[test]
fn the_stamp_layer_row_waits_for_the_first_stamp_then_names_where_they_went() {
    let mut editor = Editor::new(Map::new(Canvas::new(
        100,
        100,
        Scale::new(1.0, DistanceUnit::Miles),
    )));
    install_test_pack(&mut editor, false);
    editor.active_tool = ToolId::Stamp;
    let fixture = Fixture {
        editor,
        panel: PropertiesPanel::default(),
        show_bounds: false,
    };
    let mut harness = docked_harness(fixture);
    // No Group to place into and nothing placed yet.
    harness.get_by_label("Click the Canvas to place Stamps.");
    assert!(
        harness
            .get_by_label_contains("Hide")
            .accesskit_node()
            .is_disabled()
    );
    // A Stamp placed at the top level is the Layer the row shows.
    let editor = &mut harness.state_mut().0.editor;
    editor.selected_asset = Some("test-pack/tree".parse().unwrap());
    let id = editor.place_stamp([50.0, 50.0]).unwrap();
    let name = crate::layer_tree::node_name(editor.map(), id);
    harness.run();
    assert!(
        harness
            .query_by_label("Click the Canvas to place Stamps.")
            .is_none()
    );
    assert!(harness.query_all_by_label_contains(&name).next().is_some());
}

/// #1194: the Cartography tool's panel: its header with the mode chip, the mode buttons with
/// their hint, and a Selected Layer section whose empty text follows the mode.
#[test]
fn the_cartography_panel_shows_its_modes_and_an_empty_state_that_follows_them() {
    use crate::editor::CartographyMode;
    use egui::accesskit::Role;
    let (mut fixture, _, _) = fixture();
    fixture.editor.select(Vec::new());
    fixture.editor.active_tool = ToolId::Cartography;
    let mut harness = harness(fixture);
    harness.get_by_label("Cartography");
    for mode in ["Select", "Windrose", "Scale Bar"] {
        harness.get_by_role_and_label(Role::RadioButton, mode);
    }
    harness.get_by_label("Drag the box to move it, or a handle to resize or turn it.");
    harness.get_by_label("Click a Windrose or Scale Bar to select it.");
    assert!(
        harness
            .get_by_label_contains("Hide")
            .accesskit_node()
            .is_disabled()
    );
    harness
        .get_by_role_and_label(Role::RadioButton, "Windrose")
        .click();
    harness.run();
    assert_eq!(
        harness.state().editor.cartography_mode,
        CartographyMode::Windrose
    );
    harness.get_by_label("Click the Canvas to place a Windrose.");
    harness.get_by_label_contains("Its rhumb lines run to the edge of the Canvas.");
    harness
        .get_by_role_and_label(Role::RadioButton, "Scale Bar")
        .click();
    harness.run();
    harness.get_by_label("Click the Canvas to place a Scale Bar.");
    harness.get_by_label_contains("Its length follows the Map's scale.");

    // A selected Windrose is the Layer the section shows, with its actions on.
    let id = Id::new();
    let editor = &mut harness.state_mut().editor;
    editor
        .run(Command::CreateWindrose {
            id,
            parent: None,
            index: None,
            windrose: Box::default(),
        })
        .unwrap();
    editor.cartography_mode = CartographyMode::Select;
    editor.select(vec![id]);
    let name = crate::layer_tree::node_name(editor.map(), id);
    harness.run();
    assert!(
        harness
            .query_by_label("Click a Windrose or Scale Bar to select it.")
            .is_none()
    );
    assert!(harness.query_all_by_label_contains(&name).next().is_some());
    assert!(
        !harness
            .get_by_label_contains("Hide")
            .accesskit_node()
            .is_disabled()
    );
}
