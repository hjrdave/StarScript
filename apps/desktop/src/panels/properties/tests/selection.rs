use super::*;

#[test]
fn layer_name_visibility_and_lock_are_managed_in_the_layers_panel() {
    let (fixture, _, _) = fixture();
    let harness = harness(fixture);
    for label in ["Name", "Visible", "Locked"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
}

#[test]
fn nothing_selected_shows_no_map_settings() {
    let (fixture, _, _) = fixture();
    let harness = harness(fixture);
    // The Group's fields are in the Layers panel.
    for label in ["Depth sort", "Opacity", "Clip to"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
    // The Map's fields are in the Map section of the left sidebar, not here.
    for label in ["Map", "Canvas width", "Amount"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
}

#[test]
fn choosing_select_after_the_land_brush_shows_nothing_selected() {
    let (fixture, _, island) = fixture();
    let mut harness = harness(fixture);
    harness.state_mut().editor.pick_selection(vec![island]);
    harness.run();
    assert_eq!(harness.state().editor.active_tool, ToolId::LandBrush);
    assert!(
        harness
            .query_by_label_contains("Nothing selected")
            .is_none()
    );
    harness.state_mut().editor.choose_tool(ToolId::Select);
    harness.run();
    assert!(
        harness
            .query_by_label_contains("Nothing selected")
            .is_some()
    );
    assert!(harness.query_by_label("Fill").is_none());
}

#[test]
fn a_selected_group_shows_no_map_section_and_no_group_section() {
    let (mut fixture, group, _) = fixture();
    fixture.editor.select(vec![group]);
    let harness = harness(fixture);
    for label in ["Depth sort", "Opacity", "Clip to", "Group"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
    assert!(harness.query_by_label("Map").is_none());
}

#[test]
fn combine_is_disabled_with_one_landmass() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Shore");
    assert!(harness.get_by_label("Union").accesskit_node().is_disabled());
    assert!(
        harness
            .get_by_label("Subtract")
            .accesskit_node()
            .is_disabled()
    );
    assert!(
        harness
            .query_by_label("Subtract removes the top Landmass from the one below it.")
            .is_some()
    );
}

#[test]
fn a_multi_selection_is_summarised_and_can_be_combined() {
    let (mut fixture, group, island) = fixture();
    let other = Id::new();
    assert!(
        fixture
            .editor
            .run(Command::CreateLandmass {
                id: other,
                parent: Some(group),
                index: None,
                geometry: square(10.0, 50.0),
                fill: None,
            })
            .is_ok()
    );
    fixture.editor.select(vec![island, other]);
    let mut harness = harness(fixture);
    // In the title and in the breadcrumb row.
    assert!(harness.query_all_by_label("2 Landmasses").next().is_some());
    assert!(!harness.get_by_label("Union").accesskit_node().is_disabled());

    harness.get_by_label("Union").click();
    harness.run();
    assert_eq!(harness.state().editor.undo_label(), Some("Union"));
}

#[test]
fn sections_do_not_collapse() {
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::Stamp;
    let mut harness = harness(fixture);
    // Clicking a heading changes nothing: the group's rows stay.
    harness.get_by_label("Scatter").click();
    harness.run();
    assert!(harness.query_by_label("Density").is_some());
}

#[test]
fn the_summary_counts_each_kind() {
    let (fixture, group, island) = fixture();
    let map = &fixture.editor.map();
    assert_eq!(selection_summary(map, &[island]), "1 Landmass");
    assert_eq!(
        selection_summary(map, &[island, group]),
        "1 Group + 1 Landmass"
    );
    assert_eq!(selection_summary(map, &[]), "");
}

#[test]
fn properties_follow_the_select_tool_and_its_selection() {
    let (mut fixture, group, island) = fixture();
    fixture.editor.active_tool = ToolId::Select;
    fixture.editor.select(vec![island]);
    let name = crate::layer_tree::node_name(fixture.editor.map(), island);
    let group_name = crate::layer_tree::node_name(fixture.editor.map(), group);
    let mut harness = harness(fixture);
    assert!(harness.query_all_by_label(&name).next().is_some());
    harness.get_by_label("Outline width");

    // Picking the Group in the Layers panel changes the title.
    harness.state_mut().editor.select(vec![group]);
    harness.run();
    assert!(harness.query_all_by_label(&group_name).next().is_some());
    harness.state_mut().editor.select(vec![island]);
    harness.run();

    // Other tools hide the selection's properties and title, and keep the selection.
    // The Land Brush shows the Landmass it paints into (issue 756), and the Water Brush the
    // Fill and Shore tabs of the next Lake (#1005), so they are not here.
    for tool in [ToolId::Stamp, ToolId::Pan, ToolId::Label] {
        harness.state_mut().editor.active_tool = tool;
        harness.run();
        assert!(harness.query_by_label(&name).is_none(), "{tool:?}");
        assert!(
            harness.query_by_label("Outline width").is_none(),
            "{tool:?}"
        );
        assert_eq!(harness.state().editor.selection(), [island], "{tool:?}");
    }

    // Back to Select: the same selection and properties.
    harness.state_mut().editor.active_tool = ToolId::Select;
    harness.run();
    assert!(harness.query_all_by_label(&name).next().is_some());
    harness.get_by_label("Outline width");
}
