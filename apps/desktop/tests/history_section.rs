//! The History section of the left sidebar: it lists the undo history, a click jumps to a
//! step, and ⌘⌥5 shows it.

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use starscript_core::{Canvas, DistanceUnit, Scale};
use starscript_desktop::DesktopApp;
use starscript_desktop::shell::SidebarSection;

fn app() -> Harness<'static, DesktopApp> {
    let mut harness = Harness::builder()
        .with_step_dt(0.25)
        .with_size(egui::vec2(1440.0, 800.0))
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

const BOTH: egui::Modifiers = egui::Modifiers {
    alt: true,
    command: true,
    ctrl: false,
    shift: false,
    mac_cmd: false,
};

fn group_count(harness: &Harness<'_, DesktopApp>) -> usize {
    harness.state().tabs()[harness.state().active_tab()]
        .editor()
        .map()
        .children(None)
        .len()
}

fn show_history(harness: &mut Harness<'_, DesktopApp>) {
    harness.key_press_modifiers(BOTH, egui::Key::Num5);
    harness.run();
}

#[test]
fn the_shortcut_shows_the_history_section() {
    let mut harness = app();
    assert_eq!(
        harness.state().shell().sidebar_section(),
        SidebarSection::Layers
    );
    show_history(&mut harness);
    assert_eq!(
        harness.state().shell().sidebar_section(),
        SidebarSection::History
    );
    assert!(harness.query_by_label("Original").is_some());
    // Only one section shows at a time.
    assert!(harness.query_by_label("New Group (⇧⌘N)").is_none());
}

#[test]
fn the_shortcut_expands_a_collapsed_sidebar() {
    let mut harness = app();
    assert!(harness.state().shell().layers_collapsed());
    show_history(&mut harness);
    assert!(!harness.state().shell().layers_collapsed());
    assert!(harness.query_by_label("Original").is_some());
}

#[test]
fn the_section_lists_the_steps_and_a_click_jumps_to_one() {
    let mut harness = app();
    let before = group_count(&harness);
    for _ in 0..3 {
        harness
            .state_mut()
            .active_editor_mut()
            .unwrap()
            .new_empty_group();
    }
    harness.run();
    show_history(&mut harness);
    let (steps, applied) = harness.state().tabs()[0].editor().history_steps();
    assert_eq!((steps.len(), applied), (3, 3));
    let name = steps[0].clone();
    assert_eq!(harness.query_all_by_label(&name).count(), 3);
    assert_eq!(group_count(&harness), before + 3);

    // Jump back to the first step; the later two stay available to redo.
    harness.get_all_by_label(&name).next().unwrap().click();
    harness.run();
    assert_eq!(group_count(&harness), before + 1);
    let editor = harness.state().tabs()[0].editor();
    assert_eq!(editor.history_steps().1, 1);
    assert!(editor.can_redo());

    // And forward again.
    harness.get_all_by_label(&name).last().unwrap().click();
    harness.run();
    assert_eq!(group_count(&harness), before + 3);

    // Original is the point before every step.
    harness.get_by_label("Original").click();
    harness.run();
    assert_eq!(group_count(&harness), before);
    assert!(!harness.state().tabs()[0].editor().can_undo());
}

#[test]
fn step_back_and_step_forward_move_one_step_like_undo_and_redo() {
    let mut harness = app();
    let before = group_count(&harness);
    for _ in 0..2 {
        harness
            .state_mut()
            .active_editor_mut()
            .unwrap()
            .new_empty_group();
    }
    harness.run();
    show_history(&mut harness);

    let applied =
        |harness: &Harness<'_, DesktopApp>| harness.state().tabs()[0].editor().history_steps().1;
    harness.get_by_label_contains("Step Back").click();
    harness.run();
    assert_eq!((applied(&harness), group_count(&harness)), (1, before + 1));
    harness.get_by_label_contains("Step Forward").click();
    harness.run();
    assert_eq!((applied(&harness), group_count(&harness)), (2, before + 2));

    // On Original there is nothing to step back to: the button is disabled and does nothing.
    harness.get_by_label("Original").click();
    harness.run();
    harness.get_by_label_contains("Step Back").click();
    harness.run();
    assert_eq!(applied(&harness), 0);
}
