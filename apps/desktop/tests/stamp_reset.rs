//! The Reset buttons for Stamps: the one in the selected Stamps' header puts their Transform and
//! Appearance back to the defaults as one Undo step; the one in the Stamp tool's header puts the
//! tool's settings back, with no Undo step.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use starscript_core::asset::{PackLibrary, PackRoots};
use starscript_core::scatter::{Placement, ScatterBrush, VariantMode};
use starscript_core::{
    Canvas, Color, Command, DEFAULT_BRUSH_SIZE, DistanceUnit, Id, Node, ObjectKind, Scale, Stamp,
};
use starscript_desktop::DesktopApp;
use starscript_desktop::editor::{DEFAULT_STAMP_SCALE, Editor};
use starscript_desktop::tools::ToolId;
use starscript_render::SpriteStore;

/// A new Map with the test pack installed and its mountain chosen.
fn app() -> Harness<'static, DesktopApp> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 1000.0))
        .build_eframe(|cc| DesktopApp::with_recovery_dir(cc, None));
    harness.run();
    harness
        .state_mut()
        .new_map(Canvas::new(400, 400, Scale::new(1.0, DistanceUnit::Miles)));
    harness.run();
    let roots = PackRoots {
        built_in: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/core/tests/packs"),
        user: None,
    };
    let (library, problems) = PackLibrary::load(&roots);
    assert!(problems.is_empty(), "{problems:?}");
    let editor = editor(&mut harness);
    editor.set_sprites(SpriteStore::new(Arc::new(library)));
    editor.selected_asset = Some("test-pack/mountain-1".parse().unwrap());
    harness
}

fn editor<'h>(harness: &'h mut Harness<'static, DesktopApp>) -> &'h mut Editor {
    harness.state_mut().active_editor_mut().unwrap()
}

fn stamp(harness: &Harness<'static, DesktopApp>, id: Id) -> Stamp {
    match harness.state().editor().map().node(id) {
        Some(Node::Object(object)) => match &object.kind {
            ObjectKind::Stamp(stamp) => stamp.clone(),
            other => panic!("{other:?} is not a Stamp"),
        },
        other => panic!("{other:?} is not an Object"),
    }
}

/// Places a Stamp at `position` and gives it settings away from every default.
fn edited_stamp(harness: &mut Harness<'static, DesktopApp>, position: [f64; 2]) -> Id {
    let editor = editor(harness);
    let id = editor.place_stamp(position).expect("a Stamp is placed");
    let stamp = match editor.map().node(id) {
        Some(Node::Object(object)) => match &object.kind {
            ObjectKind::Stamp(stamp) => stamp.clone(),
            _ => unreachable!(),
        },
        _ => unreachable!(),
    };
    let edited = Stamp {
        scale: 2.0,
        rotation: 30.0,
        flip: true,
        fill: Some(Color::rgb(10, 20, 30)),
        opacity: 0.5,
        ..stamp
    };
    editor
        .run(Command::SetStamp {
            id,
            stamp: Box::new(edited),
        })
        .unwrap();
    id
}

fn is_disabled(harness: &Harness<'static, DesktopApp>, label: &str) -> bool {
    harness.get_by_label(label).accesskit_node().is_disabled()
}

fn assert_reset(before: &Stamp, after: &Stamp) {
    assert_eq!(
        after,
        &Stamp {
            asset: before.asset.clone(),
            position: before.position,
            extra: before.extra.clone(),
            ..Stamp::default()
        }
    );
}

#[test]
fn reset_puts_one_stamp_back_to_its_defaults_as_one_undo_step() {
    let mut harness = app();
    let id = edited_stamp(&mut harness, [100.0, 100.0]);
    editor(&mut harness).select(vec![id]);
    harness.run();
    let before = stamp(&harness, id);
    let parent = harness.state().editor().map().parent(id);

    harness.get_by_label("Reset Stamp").click();
    harness.run();
    harness.run();
    assert_reset(&before, &stamp(&harness, id));
    assert_eq!(harness.state().editor().map().parent(id), parent);
    assert_eq!(harness.state().editor().undo_label(), Some("Reset Stamp"));
    assert!(is_disabled(&harness, "Reset Stamp"));

    editor(&mut harness).undo();
    harness.run();
    assert_eq!(stamp(&harness, id), before);
}

#[test]
fn reset_puts_every_selected_stamp_back_as_one_undo_step() {
    let mut harness = app();
    let a = edited_stamp(&mut harness, [100.0, 100.0]);
    let b = edited_stamp(&mut harness, [250.0, 200.0]);
    editor(&mut harness).select(vec![a, b]);
    harness.run();
    let (before_a, before_b) = (stamp(&harness, a), stamp(&harness, b));

    harness.get_by_label("Reset Stamps").click();
    harness.run();
    harness.run();
    assert_reset(&before_a, &stamp(&harness, a));
    assert_reset(&before_b, &stamp(&harness, b));

    editor(&mut harness).undo();
    harness.run();
    assert_eq!(
        (stamp(&harness, a), stamp(&harness, b)),
        (before_a, before_b)
    );
}

#[test]
fn the_stamp_reset_is_disabled_at_the_defaults_and_while_locked() {
    let mut harness = app();
    editor(&mut harness).place_stamp([100.0, 100.0]).unwrap();
    harness.run();
    assert!(is_disabled(&harness, "Reset Stamp"));

    let edited = edited_stamp(&mut harness, [200.0, 200.0]);
    editor(&mut harness).select(vec![edited]);
    harness.run();
    assert!(!is_disabled(&harness, "Reset Stamp"));
    editor(&mut harness)
        .run(Command::SetLocked {
            id: edited,
            locked: true,
        })
        .unwrap();
    harness.run();
    assert!(is_disabled(&harness, "Reset Stamp"));
}

const TOOL_RESET: &str = "Reset Stamp tool settings";

fn stamp_tool(harness: &mut Harness<'static, DesktopApp>) {
    editor(harness).active_tool = ToolId::Stamp;
    harness.run();
}

#[test]
fn the_tool_reset_restores_every_stamp_tool_setting_and_keeps_the_asset() {
    let mut harness = app();
    stamp_tool(&mut harness);
    assert!(is_disabled(&harness, TOOL_RESET));

    let editor_ref = editor(&mut harness);
    editor_ref.brush_size = DEFAULT_BRUSH_SIZE * 3.0;
    editor_ref.stamp_scale = 2.0;
    editor_ref.scatter = ScatterBrush {
        density: 40.0,
        spacing: 90.0,
        size_jitter: 0.6,
        random_flip: false,
        variant: VariantMode::Cycle,
        rotation_jitter: 45.0,
        placement: Placement::Water,
    };
    let undo = editor_ref.undo_label().map(str::to_owned);
    harness.run();
    assert!(!is_disabled(&harness, TOOL_RESET));

    harness.get_by_label(TOOL_RESET).click();
    harness.run();
    let editor = harness.state().editor();
    assert_eq!(editor.brush_size, DEFAULT_BRUSH_SIZE);
    assert_eq!(editor.stamp_scale, DEFAULT_STAMP_SCALE);
    assert_eq!(
        editor.scatter,
        ScatterBrush {
            placement: Placement::Water,
            ..ScatterBrush::default()
        }
    );
    assert_eq!(
        editor.selected_asset,
        Some("test-pack/mountain-1".parse().unwrap())
    );
    assert_eq!(editor.undo_label().map(str::to_owned), undo);
    harness.run();
    assert!(is_disabled(&harness, TOOL_RESET));
}

#[test]
fn the_variant_control_switches_modes_with_no_undo_step_and_reset_returns_it_to_random() {
    let mut harness = app();
    stamp_tool(&mut harness);
    let undo = editor(&mut harness).undo_label().map(str::to_owned);
    assert_eq!(editor(&mut harness).scatter.variant, VariantMode::Random);
    for (label, mode) in [
        ("Cycle", VariantMode::Cycle),
        ("Fixed", VariantMode::Fixed),
        ("Random", VariantMode::Random),
        ("Cycle", VariantMode::Cycle),
    ] {
        harness
            .get_by_role_and_label(egui::accesskit::Role::RadioButton, label)
            .click();
        harness.run();
        assert_eq!(harness.state().editor().scatter.variant, mode, "{label}");
        assert_eq!(
            harness.state().editor().undo_label().map(str::to_owned),
            undo
        );
    }
    harness.get_by_label(TOOL_RESET).click();
    harness.run();
    assert_eq!(
        harness.state().editor().scatter.variant,
        VariantMode::Random
    );
}
