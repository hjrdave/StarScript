//! Selecting one Landmass, in the Layers panel or with the Select tool on the Canvas, makes the
//! Land Brush the active tool, so its panel shows and a stroke paints into that Landmass.
//! Lakes and multi-selections leave the tool alone, and Select chosen again stays chosen.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

mod common;

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use starscript_core::{Canvas, Command, DistanceUnit, Id, Map, MultiPolygon, Polygon, Scale};
use starscript_desktop::DesktopApp;
use starscript_desktop::tools::ToolId;

fn square(min: [f64; 2], size: f64) -> MultiPolygon {
    let [x, y] = min;
    MultiPolygon(vec![Polygon {
        exterior: vec![[x, y], [x + size, y], [x + size, y + size], [x, y + size]],
        holes: Vec::new(),
    }])
}

/// A 1000 square Canvas with two named Landmasses, West and East, and a Lake on West.
fn map() -> (Map, Id, Id, Id) {
    let mut map = Map::new(Canvas::new(
        1000,
        1000,
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    let (group, west, east, lake) = (Id::new(), Id::new(), Id::new(), Id::new());
    let commands = [
        Command::CreateEmptyGroup {
            id: group,
            parent: None,
            index: None,
            name: "Land".into(),
        },
        Command::CreateLandmass {
            id: west,
            parent: Some(group),
            index: None,
            geometry: square([100.0, 300.0], 300.0),
            fill: None,
        },
        Command::CreateLandmass {
            id: east,
            parent: Some(group),
            index: None,
            geometry: square([600.0, 300.0], 300.0),
            fill: None,
        },
        Command::CreateLake {
            id: lake,
            parent: Some(group),
            index: Some(0),
            geometry: square([150.0, 350.0], 80.0),
            fill: None,
        },
    ];
    for command in commands {
        map.execute(&command).unwrap();
    }
    for (id, name) in [(west, "Westland"), (east, "Eastland"), (lake, "Mere")] {
        map.execute(&Command::RenameObject {
            id,
            name: name.into(),
        })
        .unwrap();
    }
    (map, west, east, lake)
}

fn app() -> (Harness<'static, DesktopApp>, Id, Id, Id) {
    let (map, west, east, lake) = map();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .build_eframe(|cc| DesktopApp::with_map(cc, map, None));
    harness.run();
    common::expand_layers(&mut harness);
    assert_eq!(harness.state().editor().active_tool, ToolId::Select);
    (harness, west, east, lake)
}

/// Clicks the Layers panel row named `name`, the first match (the Properties header may name
/// the selection too).
fn click_row(harness: &mut Harness<'static, DesktopApp>, name: &str) {
    harness
        .get_all_by_label(name)
        .next()
        .expect("the Layers row")
        .click();
    harness.run();
    harness.run();
}

/// A press and release at the Canvas point `point`.
fn click_canvas(harness: &mut Harness<'static, DesktopApp>, point: [f64; 2]) {
    let at = harness.state().canvas_to_screen(point).expect("drawn");
    harness.hover_at(at);
    harness.run();
    harness.drag_at(at);
    harness.drop_at(at);
    harness.run();
    harness.run();
}

fn choose_select(harness: &mut Harness<'static, DesktopApp>) {
    let tool = ToolId::Select;
    harness
        .get_by_label(&format!("{} ({})", tool.label(), tool.shortcut_text()))
        .click();
    harness.run();
    harness.run();
}

/// The Land Brush is active and its panel shows for `id`, named `name`: the title, the
/// modes, the Brush section, the name row and the Fill / Shore tabs. Nothing was undoable.
fn assert_land_brush_for(harness: &Harness<'static, DesktopApp>, id: Id, name: &str) {
    let editor = harness.state().editor();
    assert_eq!(editor.active_tool, ToolId::LandBrush);
    assert_eq!(editor.selection(), [id]);
    assert_eq!(editor.land_brush_target(), Some(id));
    // Switching tools is not a Map edit.
    assert_eq!(editor.undo_label(), None);
    harness.get_by_label("Land Brush");
    // Not the Select tool's panel: the only "Select" is the Land Brush's mode button.
    harness.get_by_role_and_label(egui::accesskit::Role::RadioButton, "Select");
    assert_eq!(harness.query_all_by_label("Select").count(), 1);
    for label in ["Raise", "Lower", "Irregularity"] {
        harness.get_by_label(label);
    }
    for tab in ["Fill", "Shore"] {
        harness.get_by_role_and_label(egui::accesskit::Role::Button, tab);
    }
    // The Layers row and the panel's name row.
    assert!(harness.get_all_by_label(name).count() >= 2, "{name}");
}

#[test]
fn selecting_a_landmass_in_the_layers_panel_makes_the_land_brush_active() {
    let (mut harness, west, _, _) = app();
    click_row(&mut harness, "Westland");
    assert_land_brush_for(&harness, west, "Westland");
}

#[test]
fn clicking_a_landmass_with_the_select_tool_makes_the_land_brush_active() {
    let (mut harness, _, east, _) = app();
    click_canvas(&mut harness, [750.0, 450.0]);
    assert_land_brush_for(&harness, east, "Eastland");
}

#[test]
fn a_lake_or_two_landmasses_keep_the_select_tool() {
    let (mut harness, west, east, lake) = app();
    click_row(&mut harness, "Mere");
    assert_eq!(harness.state().editor().selection(), [lake]);
    assert_eq!(harness.state().editor().active_tool, ToolId::Select);
    click_canvas(&mut harness, [190.0, 390.0]);
    assert_eq!(harness.state().editor().selection(), [lake]);
    assert_eq!(harness.state().editor().active_tool, ToolId::Select);

    // Both Landmasses at once.
    harness
        .state_mut()
        .active_editor_mut()
        .unwrap()
        .select(vec![west]);
    harness.run();
    harness
        .get_all_by_label("Eastland")
        .next()
        .expect("the Layers row")
        .click_modifiers(egui::Modifiers::COMMAND);
    harness.run();
    let mut selected = harness.state().editor().selection().to_vec();
    selected.sort();
    let mut both = vec![west, east];
    both.sort();
    assert_eq!(selected, both);
    assert_eq!(harness.state().editor().active_tool, ToolId::Select);
}

#[test]
fn choosing_select_with_the_landmass_still_selected_stays_on_select() {
    let (mut harness, west, _, _) = app();
    click_row(&mut harness, "Westland");
    assert_eq!(harness.state().editor().active_tool, ToolId::LandBrush);
    choose_select(&mut harness);
    assert_eq!(harness.state().editor().active_tool, ToolId::Select);
    assert_eq!(harness.state().editor().selection(), [west]);
    // Clicking it again, in the Layers panel or on the Canvas, changes nothing.
    click_row(&mut harness, "Westland");
    click_canvas(&mut harness, [350.0, 550.0]);
    assert_eq!(harness.state().editor().active_tool, ToolId::Select);
    assert_eq!(harness.state().editor().selection(), [west]);
    // The next change into a Landmass switches again.
    click_canvas(&mut harness, [500.0, 100.0]);
    assert!(harness.state().editor().selection().is_empty());
    click_canvas(&mut harness, [350.0, 550.0]);
    assert_eq!(harness.state().editor().active_tool, ToolId::LandBrush);
    assert_eq!(harness.state().editor().selection(), [west]);
}

#[test]
fn selecting_a_landmass_puts_the_land_brush_in_paint() {
    use egui::accesskit::{Role, Toggled};
    use egui_kittest::kittest::NodeT as _;
    use starscript_desktop::editor::LandMode;
    for last in [LandMode::Erase, LandMode::Raise, LandMode::PaintLasso] {
        let (mut harness, west, _, _) = app();
        harness
            .state_mut()
            .active_editor_mut()
            .unwrap()
            .set_land_mode(last);
        click_row(&mut harness, "Westland");
        assert_land_brush_for(&harness, west, "Westland");
        assert_eq!(harness.state().editor().land_mode(), LandMode::Paint);
        let toggled = |label| {
            harness
                .get_by_role_and_label(Role::RadioButton, label)
                .accesskit_node()
                .toggled()
        };
        assert_eq!(toggled("Paint"), Some(Toggled::True), "{last:?}");
        assert_eq!(toggled("Erase"), Some(Toggled::False), "{last:?}");
    }
}

#[test]
fn picking_another_landmass_with_the_land_brush_active_keeps_its_mode() {
    use starscript_desktop::editor::LandMode;
    for mode in [
        LandMode::Erase,
        LandMode::Raise,
        LandMode::Lower,
        LandMode::PaintLasso,
    ] {
        let (mut harness, west, east, _) = app();
        click_row(&mut harness, "Westland");
        assert_land_brush_for(&harness, west, "Westland");
        harness
            .state_mut()
            .active_editor_mut()
            .unwrap()
            .set_land_mode(mode);
        harness.run();
        click_row(&mut harness, "Eastland");
        // The panel's rows depend on the mode, so check the editor rather than the panel.
        let editor = harness.state().editor();
        assert_eq!(editor.active_tool, ToolId::LandBrush, "{mode:?}");
        assert_eq!(editor.selection(), [east], "{mode:?}");
        assert_eq!(editor.land_brush_target(), Some(east), "{mode:?}");
        assert_eq!(editor.land_mode(), mode, "{mode:?}");
        assert_eq!(editor.undo_label(), None, "{mode:?}");
    }
}
