//! A Label's text is edited only on the Canvas (issue 1006): the Label tool places a Label and
//! starts typing, and Enter on one selected Label opens its text again. Each edit is one Undo
//! step. The real app, driven headlessly.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use starscript_core::{Canvas, DistanceUnit, Id, Scale};
use starscript_desktop::DesktopApp;

fn app() -> Harness<'static, DesktopApp> {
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
    harness
}

fn text(harness: &Harness<'static, DesktopApp>, id: Id) -> String {
    harness.state().editor().label(id).unwrap().text.clone()
}

/// Types `text` into the open Label, then Escape commits it.
fn type_and_commit(harness: &mut Harness<'static, DesktopApp>, text: &str) {
    assert!(harness.state().editing_label_text());
    harness.event(egui::Event::Text(text.into()));
    harness.run();
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(!harness.state().editing_label_text());
}

/// Places a Label with the Label tool, types its text and leaves it selected.
fn place_label(harness: &mut Harness<'static, DesktopApp>) -> Id {
    harness.key_press(egui::Key::T);
    harness.run();
    let canvas = egui::pos2(640.0, 400.0);
    harness.event(egui::Event::PointerMoved(canvas));
    harness.run();
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: canvas,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
    }
    type_and_commit(harness, "Ærendál");
    let [id] = harness.state().editor().selection() else {
        panic!("the new Label is selected")
    };
    *id
}

#[test]
fn the_label_tool_places_a_label_and_types_its_text_on_the_canvas() {
    let mut harness = app();
    let id = place_label(&mut harness);
    assert_eq!(text(&harness, id), "Ærendál");
    assert_eq!(harness.state().editor().undo_label(), Some("Add Label"));
    // The Properties panel has no text box for it.
    assert!(
        harness
            .query_by(|node| node.role() == egui::accesskit::Role::MultilineTextInput)
            .is_none()
    );
}

#[test]
fn enter_on_a_selected_label_opens_its_text_and_the_edit_is_one_undo_step() {
    let mut harness = app();
    let id = place_label(&mut harness);
    harness.key_press(egui::Key::Enter);
    harness.run();
    harness.run();
    // The whole text is selected, so typing replaces it.
    type_and_commit(&mut harness, "Varn");
    assert_eq!(text(&harness, id), "Varn");
    assert_eq!(harness.state().editor().undo_label(), Some("Edit Label"));
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run();
    assert_eq!(text(&harness, id), "Ærendál");
}

#[test]
fn enter_with_nothing_selected_opens_no_text() {
    let mut harness = app();
    place_label(&mut harness);
    harness
        .state_mut()
        .active_editor_mut()
        .unwrap()
        .select(Vec::new());
    harness.run();
    harness.key_press(egui::Key::Enter);
    harness.run();
    assert!(!harness.state().editing_label_text());
}
