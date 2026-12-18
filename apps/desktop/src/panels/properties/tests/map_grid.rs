use super::*;
use starscript_core::{Grid, GridDraws, GridShape};

fn grid(harness: &Harness<'static, Fixture>) -> Option<Grid> {
    harness.state().editor.map().grid().cloned()
}

fn steps(harness: &Harness<'static, Fixture>) -> usize {
    harness.state().editor.history_steps().0.len()
}

fn grid_tab() -> Harness<'static, Fixture> {
    let mut harness = map_harness(parchment_fixture());
    click(&mut harness, "Grid");
    harness
}

fn centered(harness: &Harness<'static, Fixture>) -> Grid {
    Grid::centered_on(harness.state().editor.map().canvas())
}

#[test]
fn show_grid_adds_the_grid_in_one_undo_step_and_unticking_hides_it_keeping_its_settings() {
    let mut harness = grid_tab();
    assert_eq!(grid(&harness), None);
    assert!(harness.query_by_label("Cell size").is_none());

    click(&mut harness, "Show Grid");
    assert_eq!(grid(&harness), Some(centered(&harness)));
    let before = steps(&harness);
    click(&mut harness, "Flat hex");
    assert_eq!(steps(&harness), before + 1);

    click(&mut harness, "Show Grid");
    let hidden = grid(&harness).expect("a hidden Grid");
    assert!(!hidden.shown);
    assert_eq!(hidden.shape, GridShape::FlatHex);
    // Its settings stay on show while it is hidden.
    harness.get_by_label("Cell size");

    harness.state_mut().editor.undo();
    assert!(grid(&harness).is_some_and(|grid| grid.shown));
    harness.state_mut().editor.undo();
    harness.state_mut().editor.undo();
    assert_eq!(grid(&harness), None);
}

#[test]
fn shape_and_draws_change_the_grid_each_as_one_step() {
    let mut harness = grid_tab();
    click(&mut harness, "Show Grid");
    let before = steps(&harness);
    click(&mut harness, "Pointy hex");
    click(&mut harness, "Under Stamps");
    let now = grid(&harness).expect("a Grid");
    assert_eq!(now.shape, GridShape::PointyHex);
    assert_eq!(now.draws, GridDraws::UnderStamps);
    assert_eq!(steps(&harness), before + 2);
    harness.state_mut().editor.undo();
    assert_eq!(
        grid(&harness).map(|grid| grid.draws),
        Some(GridDraws::UnderLabels)
    );
}

#[test]
fn a_slider_drag_changes_the_grid_live_and_is_one_undo_step() {
    let mut harness = grid_tab();
    click(&mut harness, "Show Grid");
    let start_size = grid(&harness).map(|grid| grid.cell_size);
    let before = steps(&harness);
    let track = harness
        .get_by_role_and_label(egui::accesskit::Role::Slider, "Cell size")
        .rect();
    let start = track.center();
    harness.event(egui::Event::PointerMoved(start));
    harness.run();
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    harness.event(button(start, true));
    harness.run();
    let mut sizes = Vec::new();
    for step in 1..=4 {
        harness.event(egui::Event::PointerMoved(
            start + egui::vec2(step as f32 * 8.0, 0.0),
        ));
        harness.run();
        sizes.push(grid(&harness).map(|grid| grid.cell_size));
    }
    harness.event(button(start + egui::vec2(32.0, 0.0), false));
    harness.run();
    // Live: each move changed the Grid, and the whole drag is one step.
    sizes.dedup();
    assert!(sizes.len() > 1, "{sizes:?}");
    assert_ne!(grid(&harness).map(|grid| grid.cell_size), start_size);
    assert_eq!(steps(&harness), before + 1);
    harness.state_mut().editor.undo();
    assert_eq!(grid(&harness).map(|grid| grid.cell_size), start_size);
}

#[test]
fn center_puts_the_origin_back_on_the_canvas_s_center() {
    let mut harness = grid_tab();
    click(&mut harness, "Show Grid");
    let center = centered(&harness).origin;
    let moved = Grid {
        origin: [center[0] + 30.0, center[1] - 12.0],
        ..centered(&harness)
    };
    let _ = harness.state_mut().editor.run(Command::SetGrid {
        grid: Some(Box::new(moved)),
    });
    harness.run();
    // The origin reads as the offset from the Canvas's center.
    harness.get_by_value("30");
    harness.get_by_value("-12");

    let before = steps(&harness);
    click(&mut harness, "Center");
    assert_eq!(grid(&harness).map(|grid| grid.origin), Some(center));
    assert_eq!(steps(&harness), before + 1);
    // Center on a centered Grid makes no step.
    click(&mut harness, "Center");
    assert_eq!(steps(&harness), before + 1);
}

/// Reads one setting of a Grid.
type Setting = fn(&Grid) -> f64;

#[test]
fn each_typed_setting_changes_the_grid_as_one_step() {
    let mut harness = grid_tab();
    click(&mut harness, "Show Grid");
    let center = centered(&harness).origin;
    // The box showing the default, what is typed, the setting and what it becomes. The origin
    // boxes show the offset from the Canvas's center.
    let cases: [(&str, &str, Setting, f64); 6] = [
        ("64u", "100", |grid| grid.cell_size, 100.0),
        ("0°", "30", |grid| grid.rotation, 30.0),
        ("2.0u", "5", |grid| grid.thickness, 5.0),
        ("50%", "25", |grid| f64::from(grid.opacity), 0.25),
        ("0", "40", |grid| grid.origin[0], center[0] + 40.0),
        ("0", "-8", |grid| grid.origin[1], center[1] - 8.0),
    ];
    for (shown, typed, read, expected) in cases {
        let before = steps(&harness);
        type_into_nth(&mut harness, shown, 0, typed);
        let now = read(&grid(&harness).expect("a Grid"));
        assert!((now - expected).abs() < 1e-6, "{shown} -> {typed}: {now}");
        assert_eq!(steps(&harness), before + 1, "{shown}");
    }
}
