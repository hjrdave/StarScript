//! The arrow keys nudge the selection with the Select tool: by one Canvas unit, or ten with
//! Shift, every kind of Object and whatever is linked to it, as one Undo step (#769).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use eframe::egui;
use egui_kittest::Harness;
use starscript_core::{
    Canvas, Command, DistanceUnit, Id, Label, MultiPolygon, Node, Polygon, Scale, Stamp,
};
use starscript_desktop::DesktopApp;
use starscript_desktop::tools::ToolId;

fn app() -> Harness<'static, DesktopApp> {
    let mut harness = Harness::builder()
        .with_step_dt(0.25)
        .with_size(egui::vec2(1280.0, 800.0))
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

fn square(x: f64, y: f64, size: f64) -> MultiPolygon {
    MultiPolygon(vec![Polygon {
        exterior: vec![[x, y], [x + size, y], [x + size, y + size], [x, y + size]],
        holes: Vec::new(),
    }])
}

/// A Landmass, a Label and a Stamp at the top level, all selected.
fn three_objects(harness: &mut Harness<'static, DesktopApp>) -> [Id; 3] {
    let editor = harness.state_mut().active_editor_mut().unwrap();
    let (land, label, stamp) = (Id::new(), Id::new(), Id::new());
    for command in [
        Command::CreateLandmass {
            id: land,
            parent: None,
            index: None,
            geometry: square(100.0, 100.0, 200.0),
            fill: None,
        },
        Command::SetMoveLocked {
            id: land,
            locked: false,
        },
        Command::CreateLabel {
            id: label,
            parent: None,
            index: None,
            label: Box::new(Label {
                text: "Thule".into(),
                position: [500.0, 500.0],
                ..Label::default()
            }),
        },
        Command::CreateStamp {
            id: stamp,
            parent: None,
            index: None,
            stamp: Box::new(Stamp::new("base/tree".parse().unwrap(), [800.0, 800.0])),
        },
    ] {
        editor.run(command).unwrap();
    }
    editor.select(vec![land, label, stamp]);
    editor.active_tool = ToolId::Select;
    harness.run();
    [land, label, stamp]
}

/// Where each of the three Objects is: the Landmass's first vertex, the Label's and the
/// Stamp's positions.
fn positions(
    harness: &Harness<'static, DesktopApp>,
    [land, label, stamp]: [Id; 3],
) -> [[f64; 2]; 3] {
    let map = harness.state().editor().map();
    let object = |id| match map.node(id) {
        Some(Node::Object(object)) => &object.kind,
        _ => panic!("an Object"),
    };
    [
        object(land).geometry().unwrap().0[0].exterior[0],
        harness.state().editor().label(label).unwrap().position,
        harness.state().editor().stamp(stamp).unwrap().position,
    ]
}

fn moved(from: [[f64; 2]; 3], by: [f64; 2]) -> [[f64; 2]; 3] {
    from.map(|[x, y]| [x + by[0], y + by[1]])
}

#[test]
fn arrows_nudge_every_kind_and_one_undo_takes_back_the_run() {
    let mut harness = app();
    let ids = three_objects(&mut harness);
    let start = positions(&harness, ids);
    let steps_before = harness.state().editor().history_steps().1;

    harness.key_press(egui::Key::ArrowRight);
    harness.run();
    assert_eq!(positions(&harness, ids), moved(start, [1.0, 0.0]));
    harness.key_press(egui::Key::ArrowRight);
    harness.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::ArrowDown);
    harness.key_press(egui::Key::ArrowUp);
    harness.run();
    assert_eq!(positions(&harness, ids), moved(start, [2.0, 9.0]));

    // Quick presses are one Undo step.
    let editor = harness.state_mut().active_editor_mut().unwrap();
    assert_eq!(editor.undo_label(), Some("Nudge"));
    assert_eq!(editor.history_steps().1, steps_before + 1);
    editor.undo();
    harness.run();
    assert_eq!(positions(&harness, ids), start);
    assert_eq!(harness.state().editor().selection(), ids);
}

#[test]
fn a_linked_object_moves_along() {
    let mut harness = app();
    let [land, label, stamp] = three_objects(&mut harness);
    let editor = harness.state_mut().active_editor_mut().unwrap();
    editor
        .run(Command::Link {
            id: Id::new(),
            ids: vec![land, stamp],
        })
        .unwrap();
    editor.select(vec![land]);
    harness.run();
    let start = positions(&harness, [land, label, stamp]);
    harness.key_press(egui::Key::ArrowLeft);
    harness.run();
    let [l, t, s] = positions(&harness, [land, label, stamp]);
    assert_eq!(l, moved(start, [-1.0, 0.0])[0]);
    assert_eq!(t, start[1], "the Label is neither selected nor linked");
    assert_eq!(s, moved(start, [-1.0, 0.0])[2]);
}

#[test]
fn a_locked_object_stays_put_and_says_why() {
    let mut harness = app();
    let ids = three_objects(&mut harness);
    let editor = harness.state_mut().active_editor_mut().unwrap();
    editor
        .run(Command::SetLocked {
            id: ids[1],
            locked: true,
        })
        .unwrap();
    editor.select(ids.to_vec());
    harness.run();
    let start = positions(&harness, ids);
    let undo = harness.state().editor().undo_label().map(str::to_owned);
    harness.key_press(egui::Key::ArrowRight);
    harness.run();
    assert_eq!(positions(&harness, ids), start);
    assert_eq!(
        harness.state().editor().undo_label().map(str::to_owned),
        undo
    );
    let notice = harness.state().editor().notice().expect("a toast says why");
    assert!(notice.text.contains("is locked"), "{}", notice.text);
}

#[test]
fn arrows_do_nothing_with_another_tool() {
    let mut harness = app();
    let ids = three_objects(&mut harness);
    harness.state_mut().active_editor_mut().unwrap().active_tool = ToolId::LandBrush;
    harness.run();
    let start = positions(&harness, ids);
    harness.key_press(egui::Key::ArrowRight);
    harness.run();
    assert_eq!(positions(&harness, ids), start);
}
