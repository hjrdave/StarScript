//! #1205: the Path tool's panel: its header with the mode chip, the Select, Draw and Edit
//! Points buttons with their hints, an empty state that follows the mode, and the Edit Points
//! button a Path selected with the Select tool shows.

use super::*;
use crate::editor::PathMode;
use egui::accesskit::Role;
use starscript_core::{Path, PathPattern, PathPoint, PathStyle};

/// Adds a level Path to the fixture's Map and returns it.
fn add_path(fixture: &mut Fixture) -> Id {
    let id = Id::new();
    fixture
        .editor
        .run(Command::CreatePath {
            id,
            parent: None,
            index: None,
            path: Box::new(Path::new(vec![
                PathPoint::new([10.0, 10.0]),
                PathPoint::new([60.0, 10.0]),
            ])),
        })
        .unwrap();
    id
}

#[test]
fn the_path_panel_shows_its_modes_and_an_empty_state_that_follows_them() {
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::Path;
    let mut harness = harness(fixture);
    // The tool opens in Draw, with its key list.
    harness.get_by_label("Path");
    harness.get_by_label("Draw");
    for mode in ["Select", "Draw", "Edit Points"] {
        harness.get_by_role_and_label(Role::RadioButton, mode);
    }
    harness.get_by_label("Click the Canvas to start a Path.");
    harness.get_by_label_contains("Click the first point to close the Path.");
    harness.get_by_label("Shift");
    harness.get_by_label("Straight segment to the next point");
    harness.get_by_label("Snap the segment's angle to 15°");
    assert!(
        harness
            .get_by_label_contains("Hide")
            .accesskit_node()
            .is_disabled()
    );

    harness
        .get_by_role_and_label(Role::RadioButton, "Select")
        .click();
    harness.run();
    assert_eq!(harness.state().editor.path_mode, PathMode::Select);
    harness.get_by_label("Click a Path to select it.");
    harness.get_by_label_contains("Double-click a Path to edit its points.");
    assert!(harness.query_by_label("Shift").is_none());

    harness
        .get_by_role_and_label(Role::RadioButton, "Edit Points")
        .click();
    harness.run();
    assert_eq!(harness.state().editor.path_mode, PathMode::EditPoints);
    harness.get_by_label("Click a Path to edit its points.");
    harness.get_by_label_contains("Drag a point to move it.");
}

#[test]
fn a_selected_path_is_the_layer_the_section_shows() {
    let (mut fixture, _, _) = fixture();
    let id = add_path(&mut fixture);
    fixture.editor.active_tool = ToolId::Path;
    fixture.editor.path_mode = PathMode::Select;
    fixture.editor.select(vec![id]);
    let name = crate::layer_tree::node_name(fixture.editor.map(), id);
    let harness = harness(fixture);
    assert!(
        harness
            .query_by_label("Click a Path to select it.")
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

#[test]
fn select_and_edit_points_show_the_selected_path_s_style_sections_and_draw_does_not() {
    let (mut fixture, _, _) = fixture();
    let id = add_path(&mut fixture);
    fixture.editor.active_tool = ToolId::Path;
    fixture.editor.path_mode = PathMode::Select;
    fixture.editor.select(vec![id]);
    let mut harness = harness(fixture);
    harness.get_by_label("Style");
    harness.get_by_label_contains("Closed");
    // Picking a preset restyles the selected Path as one undo step.
    let steps = harness.state().editor.history_steps().0.len();
    harness.get_by_label("Road").click();
    harness.run();
    let editor = &harness.state().editor;
    assert_eq!(
        editor.path(id).unwrap().style.preset.as_deref(),
        Some("Road")
    );
    assert_eq!(editor.history_steps().0.len(), steps + 1);

    harness
        .get_by_role_and_label(Role::RadioButton, "Edit Points")
        .click();
    harness.run();
    harness.get_by_label("Style");
    // Draw shows the style for the next Path, without the Closed switch.
    harness
        .get_by_role_and_label(Role::RadioButton, "Draw")
        .click();
    harness.run();
    harness.get_by_label("Style");
    assert!(harness.query_by_label_contains("Closed").is_none());
}

#[test]
fn in_draw_a_preset_or_a_field_sets_the_next_path_s_style_without_an_undo_step() {
    let (mut fixture, _, _) = fixture();
    let id = add_path(&mut fixture);
    fixture.editor.active_tool = ToolId::Path;
    fixture.editor.path_mode = PathMode::Draw;
    // A selected Path is not what Draw's sections edit.
    fixture.editor.select(vec![id]);
    let mut harness = harness(fixture);
    let steps = harness.state().editor.history_steps().0.len();
    assert!(preset_picked(&harness, "Trail"), "the default style");

    pick_preset(&mut harness, "Border");
    let border = PathStyle::picked("Border").unwrap();
    assert_eq!(harness.state().editor.path_style, border);
    assert!(preset_picked(&harness, "Border"));

    // Clicking the ringed preset opens Customize Style.
    pick_preset(&mut harness, "Border");
    harness.get_by_label("Dotted").click();
    harness.run();
    let editor = &harness.state().editor;
    assert_eq!(editor.path_style.pattern, PathPattern::Dotted);
    assert_eq!(editor.path_style.preset.as_deref(), Some("Border"));
    harness.get_by_label("Customized");
    let editor = &harness.state().editor;
    assert_eq!(editor.history_steps().0.len(), steps, "no Undo step");
    assert_eq!(editor.path(id).unwrap().style, PathStyle::default());
}

#[test]
fn after_finishing_a_path_the_next_starts_from_its_style() {
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::Path;
    fixture.editor.path_mode = PathMode::Draw;
    let mut harness = harness(fixture);
    pick_preset(&mut harness, "Sea Route");
    let points = [[10.0, 10.0], [60.0, 10.0]].map(PathPoint::new);
    let first = harness
        .state_mut()
        .editor
        .finish_path(&points, false)
        .expect("a Path");
    harness.run();
    let sea_route = PathStyle::picked("Sea Route").unwrap();
    let editor = &harness.state().editor;
    assert_eq!(editor.path(first).unwrap().style, sea_route);
    // The finished Path is selected, but Draw still shows the next Path's style.
    assert_eq!(editor.selection(), [first]);
    assert_eq!(editor.path_style, sea_route);
    assert!(preset_picked(&harness, "Sea Route"));
    assert!(harness.query_by_label_contains("Closed").is_none());
    let second = harness
        .state_mut()
        .editor
        .finish_path(&points, false)
        .expect("a Path");
    assert_eq!(
        harness.state().editor.path(second).unwrap().style,
        sea_route
    );
}

#[test]
fn a_path_selected_with_the_select_tool_has_an_edit_points_button() {
    let (mut fixture, _, _) = fixture();
    let id = add_path(&mut fixture);
    fixture.editor.active_tool = ToolId::Select;
    fixture.editor.select(vec![id]);
    let mut harness = harness(fixture);
    harness.get_by_label("Or double-click the Path.");
    harness.get_by_label("Edit Points").click();
    harness.run();
    let editor = &harness.state().editor;
    assert_eq!(editor.active_tool, ToolId::Path);
    assert_eq!(editor.path_mode, PathMode::EditPoints);
    assert_eq!(editor.node_edit().map(|edit| edit.id), Some(id));
}
