//! The floating tool dock: clicking selects a tool, S is Stamp, C Cartography and P Path, and the
//! dock stays inside the Canvas when Layers collapses.

use crate::common;

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use starscript_core::{Canvas, DistanceUnit, Scale};
use starscript_desktop::DesktopApp;
use starscript_desktop::tools::ToolId;

const WIDTH: f32 = 1280.0;

fn app(size: egui::Vec2) -> Harness<'static, DesktopApp> {
    let mut harness = Harness::builder()
        .with_step_dt(0.25)
        .with_size(size)
        .build_eframe(|cc| DesktopApp::with_recovery_dir(cc, None));
    harness.run();
    harness.state_mut().new_map(Canvas::new(
        4096,
        3072,
        Scale::new(0.25, DistanceUnit::Miles),
    ));
    harness.run();
    common::expand_layers(&mut harness);
    harness
}

fn button_label(tool: ToolId) -> String {
    format!("{} ({})", tool.label(), tool.shortcut_text())
}

/// The dock's extent: the left edge of the first button and the right edge of the last.
fn dock_span(harness: &Harness<'static, DesktopApp>) -> (f32, f32) {
    let left = harness
        .get_by_label(&button_label(ToolId::Select))
        .rect()
        .min
        .x;
    let right = harness
        .get_by_label(&button_label(ToolId::Canvas))
        .rect()
        .max
        .x;
    (left, right)
}

#[test]
fn clicking_a_dock_button_sets_the_active_tool() {
    let mut harness = app(egui::vec2(WIDTH, 800.0));
    for tool in ToolId::ALL {
        harness.get_by_label(&button_label(tool)).click();
        harness.run();
        assert_eq!(harness.state().editor().active_tool, tool);
    }
}

#[test]
fn s_selects_stamp_and_c_selects_cartography() {
    let mut harness = app(egui::vec2(WIDTH, 800.0));
    harness.key_press(egui::Key::V);
    harness.run();
    assert_eq!(harness.state().editor().active_tool, ToolId::Select);
    harness.key_press(egui::Key::C);
    harness.run();
    assert_eq!(harness.state().editor().active_tool, ToolId::Cartography);
    harness.key_press(egui::Key::S);
    harness.run();
    assert_eq!(harness.state().editor().active_tool, ToolId::Stamp);
}

/// #1194: the Cartography tool comes right after Stamp, before the Canvas tool.
#[test]
fn cartography_comes_after_stamp() {
    let harness = app(egui::vec2(WIDTH, 800.0));
    assert_eq!(button_label(ToolId::Cartography), "Cartography (C)");
    let x = |tool| harness.get_by_label(&button_label(tool)).rect().center().x;
    let (stamp, cartography, canvas) =
        (x(ToolId::Stamp), x(ToolId::Cartography), x(ToolId::Canvas));
    assert!(stamp < cartography && cartography < canvas);
}

/// #1205: the Path tool sits between Water Brush and Label, and P chooses it in Draw mode.
#[test]
fn path_comes_between_water_brush_and_label_and_p_chooses_it_drawing() {
    let mut harness = app(egui::vec2(WIDTH, 800.0));
    assert!(harness.query_by_label("Paint (P)").is_none());
    assert_eq!(button_label(ToolId::Path), "Path (P)");
    let x = |tool| harness.get_by_label(&button_label(tool)).rect().center().x;
    let (water, path, label) = (x(ToolId::WaterBrush), x(ToolId::Path), x(ToolId::Label));
    assert!(water < path && path < label);
    harness.state_mut().active_editor_mut().unwrap().path_mode =
        starscript_desktop::editor::PathMode::Select;
    harness.key_press(egui::Key::V);
    harness.run();
    harness.key_press(egui::Key::P);
    harness.run();
    let editor = harness.state().editor();
    assert_eq!(editor.active_tool, ToolId::Path);
    assert_eq!(editor.path_mode, starscript_desktop::editor::PathMode::Draw);
}

#[test]
fn the_crop_button_is_the_canvas_tool_on_a_and_export_region_is_not_in_the_dock() {
    let mut harness = app(egui::vec2(WIDTH, 800.0));
    assert_eq!(button_label(ToolId::Canvas), "Canvas (A)");
    harness.key_press(egui::Key::A);
    harness.run();
    assert_eq!(harness.state().editor().active_tool, ToolId::Canvas);
    harness.key_press(egui::Key::V);
    harness.run();
    harness.key_press(egui::Key::X);
    harness.run();
    assert_eq!(harness.state().editor().active_tool, ToolId::Select);
    assert!(harness.query_by_label_contains("Export Region").is_none());
}

#[test]
fn every_tool_shows_at_the_minimum_window_size() {
    let harness = app(egui::vec2(1024.0, 640.0));
    for tool in ToolId::ALL {
        assert!(harness.query_by_label(&button_label(tool)).is_some());
    }
}

#[test]
fn the_dock_stays_inside_the_canvas_and_recenters_when_layers_collapses() {
    let mut harness = app(egui::vec2(WIDTH, 800.0));
    // The left edge of the Canvas: the rail, and beside it the panel when that is open.
    let sidebar = |harness: &Harness<'static, DesktopApp>| {
        let layout = harness.state().shell().current_layout();
        WIDTH - layout.properties.width() - layout.canvas_width(WIDTH)
    };
    let properties = harness
        .state()
        .shell()
        .width(starscript_desktop::shell::Side::Right);
    let (left, right) = dock_span(&harness);
    let open = sidebar(&harness);
    assert!(left >= open && right <= WIDTH - properties);
    let before = (left + right) / 2.0;

    // The Layers icon is the open section's, so it closes the panel; the rail stays.
    harness.get_by_label("Layers (⌘⌥1)").click();
    harness.run();
    let closed = sidebar(&harness);
    assert!(closed < open && closed < 100.0);
    let (left, right) = dock_span(&harness);
    assert!(left >= closed && right <= WIDTH - properties);
    assert!(((left + right) / 2.0 - before).abs() > 1.0);
}

#[test]
fn l_is_paint_lasso_and_b_goes_back_to_the_last_stroke_mode() {
    use starscript_desktop::editor::LandMode;
    let mut harness = app(egui::vec2(WIDTH, 800.0));
    harness
        .state_mut()
        .active_editor_mut()
        .unwrap()
        .set_land_mode(LandMode::Erase);
    harness.key_press(egui::Key::L);
    harness.run();
    let editor = harness.state().editor();
    assert_eq!(editor.active_tool, ToolId::LandBrush);
    assert_eq!(editor.land_mode(), LandMode::PaintLasso);

    harness.key_press(egui::Key::B);
    harness.run();
    let editor = harness.state().editor();
    assert_eq!(editor.active_tool, ToolId::LandBrush);
    assert_eq!(editor.land_mode(), LandMode::Erase);
}

#[test]
fn r_is_the_water_brush_drawing_rivers_and_w_goes_back_to_lakes() {
    use starscript_desktop::editor::WaterMode;
    let mut harness = app(egui::vec2(WIDTH, 800.0));
    // There is no River tool in the dock: the Water Brush draws them (#1005).
    assert!(harness.query_by_label_contains("River (").is_none());
    harness.get_by_label("Water Brush (W)");

    harness.key_press(egui::Key::R);
    harness.run();
    let editor = harness.state().editor();
    assert_eq!(editor.active_tool, ToolId::WaterBrush);
    assert_eq!(editor.water_mode(), WaterMode::River);
    assert!(editor.drawing_river());

    harness.key_press(egui::Key::W);
    harness.run();
    let editor = harness.state().editor();
    assert_eq!(editor.active_tool, ToolId::WaterBrush);
    assert_eq!(editor.water_mode(), WaterMode::Lake);
}

#[test]
fn e_is_the_stamp_tool_erasing_and_s_goes_back_to_stamping() {
    use starscript_desktop::editor::StampMode;
    let mut harness = app(egui::vec2(WIDTH, 800.0));
    // There is no Stamp Eraser in the dock: it is the Stamp tool's Erase mode (#1007).
    assert!(harness.query_by_label_contains("Stamp Eraser").is_none());
    harness.key_press(egui::Key::E);
    harness.run();
    let editor = harness.state().editor();
    assert_eq!(editor.active_tool, ToolId::Stamp);
    assert_eq!(editor.stamp_mode(), StampMode::Erase);

    harness.key_press(egui::Key::S);
    harness.run();
    let editor = harness.state().editor();
    assert_eq!(editor.active_tool, ToolId::Stamp);
    assert_eq!(editor.stamp_mode(), StampMode::Stamp);
}
