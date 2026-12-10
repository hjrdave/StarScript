//! The Label's properties are inset from the panel's edges, like the other kinds' sections.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use starscript_core::{Canvas, DistanceUnit, Scale};
use starscript_desktop::DesktopApp;
use starscript_desktop::theme::{PANEL_INSET_X, metrics};

#[test]
fn label_properties_are_inset_from_both_panel_edges() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 1200.0))
        .build_eframe(|cc| DesktopApp::with_recovery_dir(cc, None));
    harness.run();
    harness.state_mut().new_map(Canvas::new(
        4096,
        3072,
        Scale::new(0.25, DistanceUnit::Miles),
    ));
    harness.run();
    let editor = harness.state_mut().active_editor_mut().unwrap();
    let (id, gesture) = editor.place_label([1000.0, 1000.0]).unwrap();
    editor.end_gesture(gesture);
    editor.select(vec![id]);
    harness.run();
    harness.run();
    harness.get_by_label("Customize Default").click();
    harness.run();
    // Properties has a fixed width at the window's right edge (issue 941).
    let panel_right = 1280.0;
    let panel_left = panel_right - metrics::PROPERTIES_PANEL_WIDTH;
    for name in ["Weight", "Size", "Line height", "Opacity"] {
        let left = harness.get_by_label(name).rect().left();
        assert!(
            left >= panel_left + PANEL_INSET_X - 0.5,
            "{name} starts at {left}, panel at {panel_left}"
        );
    }
    // Full width, so it reaches the inset at the right.
    let fill = harness.get_by_label("Fill").rect();
    assert!(
        fill.right() <= panel_right - PANEL_INSET_X + 0.5,
        "{fill:?}"
    );
}
