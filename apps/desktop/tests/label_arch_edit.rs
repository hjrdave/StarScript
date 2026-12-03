//! An arched Label's text is typed in place on the Canvas, never in a box under it. The real
//! app, driven headlessly.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use eframe::egui;
use egui_kittest::Harness;
use starscript_core::{Canvas, Command, DistanceUnit, Id, Label, Scale};
use starscript_desktop::DesktopApp;
use starscript_desktop::tools::ToolId;

const LABEL_AT: [f64; 2] = [1500.0, 1200.0];

fn app(arch: f64) -> (Harness<'static, DesktopApp>, Id) {
    let mut harness = Harness::builder()
        // Frames a few milliseconds apart, so two clicks make a double click.
        .with_step_dt(0.01)
        .with_size(egui::vec2(1280.0, 800.0))
        .build_eframe(|cc| DesktopApp::with_recovery_dir(cc, None));
    harness.run();
    harness.state_mut().new_map(Canvas::new(
        4096,
        3072,
        Scale::new(0.25, DistanceUnit::Miles),
    ));
    harness.run();
    let editor = harness.state_mut().active_editor_mut().unwrap();
    let (id, gesture) = editor.place_label(LABEL_AT).expect("a Label is placed");
    let label = editor.label(id).cloned().unwrap();
    editor.gesture(
        &gesture,
        Command::SetLabel {
            id,
            label: Box::new(Label {
                text: "Sea of Storms".into(),
                arch: Some(arch),
                size: Some(120.0),
                ..label
            }),
        },
    );
    editor.end_gesture(gesture);
    editor.select(vec![id]);
    editor.active_tool = ToolId::Select;
    harness.run();
    (harness, id)
}

fn double_click(harness: &mut Harness<'static, DesktopApp>, at: egui::Pos2) {
    harness.hover_at(at);
    harness.run();
    for _ in 0..2 {
        harness.drag_at(at);
        harness.step();
        harness.drop_at(at);
        harness.step();
    }
    harness.run();
}

#[test]
fn editing_a_label_never_opens_a_box_under_it() {
    for arch in [0.0, 0.5, -0.5] {
        let (mut harness, id) = app(arch);
        let at = harness.state().canvas_to_screen(LABEL_AT).unwrap();
        double_click(&mut harness, at);
        assert!(harness.state().editing_label_text(), "arch {arch}");
        // The editor sits over the Label's own bounds, not 6 px under them.
        let editor = harness.state_mut().active_editor_mut().unwrap();
        let (shown, layout) = editor.label_layout(id).unwrap();
        let bounds = layout.corners(&shown);
        let top = bounds.iter().map(|c| c[1]).fold(f64::INFINITY, f64::min);
        let left = bounds.iter().map(|c| c[0]).fold(f64::INFINITY, f64::min);
        let corner = harness.state().canvas_to_screen([left, top]).unwrap();
        let area = harness
            .ctx
            .memory(|m| m.area_rect(egui::Id::unique("label_text_box")))
            .expect("the editor is open");
        assert!(
            (area.min - corner).length() < 2.0,
            "arch {arch}: editor at {:?}, Label at {corner:?}",
            area.min
        );
        // Escape commits, so no gesture is left open.
        harness.key_press(egui::Key::Escape);
        harness.run();
        assert!(!harness.state().editing_label_text(), "arch {arch}");
    }
}
