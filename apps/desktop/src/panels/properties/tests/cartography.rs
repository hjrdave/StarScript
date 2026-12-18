//! #1198: the Cartography tool's settings sections, under its hint: the settings for the next
//! Windrose or Scale bar with none selected, the selected one's when there is one.

use super::*;
use crate::editor::CartographyMode;

/// The Properties panel with the Cartography tool in `mode` and nothing selected.
fn cartography_harness(mode: CartographyMode) -> Harness<'static, Fixture> {
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::Cartography;
    fixture.editor.cartography_mode = mode;
    closed_harness(fixture)
}

fn steps(harness: &Harness<'static, Fixture>) -> usize {
    harness.state().editor.history_steps().0.len()
}

#[test]
fn with_none_selected_a_windrose_field_changes_what_the_next_click_places() {
    let mut harness = cartography_harness(CartographyMode::Windrose);
    for label in ["Size", "Rotation", "Rose", "Rhumb Lines", "8 points"] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    let before = steps(&harness);
    type_into(&mut harness, "100u", "240");
    assert_eq!(harness.state().editor.cartography_windrose.size, 240.0);
    assert_eq!(
        steps(&harness),
        before,
        "the next one's settings are no edit"
    );

    let editor = &mut harness.state_mut().editor;
    let id = editor
        .place_windrose([30.0, 30.0])
        .expect("a Windrose is placed");
    let placed = super::super::windrose::windrose_of(editor.map(), id).expect("a Windrose");
    assert_eq!((placed.center, placed.size), ([30.0, 30.0], 240.0));
}

#[test]
fn after_placing_the_panel_edits_it_and_the_next_one_starts_from_its_settings() {
    let mut harness = cartography_harness(CartographyMode::Windrose);
    let id = harness
        .state_mut()
        .editor
        .place_windrose([30.0, 30.0])
        .expect("a Windrose is placed");
    harness.run();
    let before = steps(&harness);
    type_into(&mut harness, "0°", "45");
    let editor = &harness.state().editor;
    let placed = super::super::windrose::windrose_of(editor.map(), id).expect("a Windrose");
    assert_eq!(placed.rotation, 45.0);
    assert_eq!(steps(&harness), before + 1);
    assert_eq!(editor.cartography_windrose.rotation, 45.0);

    let editor = &mut harness.state_mut().editor;
    let next = editor
        .place_windrose([60.0, 60.0])
        .expect("a Windrose is placed");
    let next = super::super::windrose::windrose_of(editor.map(), next).expect("a Windrose");
    assert_eq!(next.rotation, 45.0);
}

#[test]
fn with_none_selected_a_scale_bar_field_changes_what_the_next_click_places() {
    let mut harness = cartography_harness(CartographyMode::ScaleBar);
    for label in ["Length", "Miles", "Style", "Numbers", "Blocks"] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    let before = steps(&harness);
    type_into_nth(&mut harness, "100mi", 0, "20");
    harness
        .get_by_role_and_label(egui::accesskit::Role::RadioButton, "Ticks")
        .click();
    harness.run();
    let settings = &harness.state().editor.cartography_scale_bar;
    assert_eq!(settings.length, 20.0);
    assert_eq!(settings.style, starscript_core::ScaleBarStyle::Ticks);
    assert_eq!(steps(&harness), before);
    let editor = &mut harness.state_mut().editor;
    let id = editor
        .place_scale_bar([50.0, 50.0])
        .expect("a Scale bar is placed");
    let placed = editor.scale_bar(id).expect("a Scale bar");
    assert_eq!(placed.length, 20.0);
    assert_eq!(placed.style, starscript_core::ScaleBarStyle::Ticks);
}

#[test]
fn select_mode_shows_the_sections_of_the_selected_kind_only() {
    let mut harness = cartography_harness(CartographyMode::Select);
    assert!(harness.query_by_label("Size").is_none());
    assert!(harness.query_by_label("Length").is_none());
    let editor = &mut harness.state_mut().editor;
    editor.cartography_mode = CartographyMode::ScaleBar;
    editor
        .place_scale_bar([50.0, 50.0])
        .expect("a Scale bar is placed");
    editor.cartography_mode = CartographyMode::Select;
    harness.run();
    assert!(harness.query_by_label("Length").is_some());
    assert!(harness.query_by_label("Size").is_none());
}

#[test]
fn with_none_selected_use_an_asset_gives_the_next_windrose_the_pick() {
    let mut harness = cartography_harness(CartographyMode::Windrose);
    harness
        .get_by_role_and_label(egui::accesskit::Role::RadioButton, "8 points")
        .click();
    harness.run();
    click(&mut harness, "Use an Asset…");
    assert!(harness.state_mut().panel.take_pick_asset());
    let asset: starscript_core::AssetRef = "test-pack/tree".parse().expect("an Asset ref");
    let before = steps(&harness);
    let Fixture { editor, panel, .. } = harness.state_mut();
    panel.use_picked_asset(editor, asset.clone());
    assert_eq!(
        harness.state().editor.cartography_windrose.rose,
        starscript_core::RoseStyle::Asset { asset }
    );
    assert_eq!(steps(&harness), before);
}

#[test]
fn a_selected_windrose_turned_on_the_canvas_is_what_the_next_one_starts_from() {
    let mut harness = cartography_harness(CartographyMode::Windrose);
    let editor = &mut harness.state_mut().editor;
    let id = editor
        .place_windrose([30.0, 30.0])
        .expect("a Windrose is placed");
    let turned = starscript_core::Windrose {
        rotation: 30.0,
        ..editor.windrose(id).expect("a Windrose").clone()
    };
    editor
        .run(Command::SetWindrose {
            id,
            windrose: Box::new(turned),
        })
        .expect("the Windrose turns");
    harness.run();
    assert_eq!(harness.state().editor.cartography_windrose.rotation, 30.0);
}
