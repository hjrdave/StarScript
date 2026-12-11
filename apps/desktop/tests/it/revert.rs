//! File → Revert to Saved: it asks first, then reopens the Map file in the same tab, throwing
//! away the unsaved changes, the Undo history and their Recovery journal.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use std::path::Path;
use std::time::{Duration, Instant};

use crate::common;
use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable};

use starscript_core::file::{MapFile, recovery_path};
use starscript_core::{Canvas, DistanceUnit, Group, Id, Map, Node, Op, Scale, Subtree};
use starscript_desktop::DesktopApp;

fn app(recovery_dir: &Path) -> Harness<'static, DesktopApp> {
    let recovery_dir = recovery_dir.to_path_buf();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_eframe(move |cc| DesktopApp::with_recovery_dir(cc, Some(recovery_dir.clone())));
    harness.run();
    harness
}

/// A saved Map with one Group named "Base", opened in `harness` after a second tab.
fn open_saved(harness: &mut Harness<'_, DesktopApp>, file: &Path) {
    let mut map = Map::new(Canvas::new(100, 100, Scale::new(1.0, DistanceUnit::Miles)));
    map.apply(Op::Insert {
        parent: None,
        index: 0,
        subtree: Subtree {
            id: Id::new(),
            node: Node::Group(Group::new("Base")),
            children: Vec::new(),
        },
    })
    .unwrap();
    MapFile::create(file, &map, None).unwrap();
    harness
        .state_mut()
        .new_map(Canvas::new(100, 100, Scale::new(1.0, DistanceUnit::Miles)));
    assert!(harness.state_mut().open_path(file));
    harness.run();
}

fn group_names(map: &Map) -> Vec<String> {
    map.children(None)
        .iter()
        .map(|&id| match map.node(id) {
            Some(Node::Group(group)) => group.name.clone(),
            other => panic!("{other:?}"),
        })
        .collect()
}

/// Adds a Group and runs frames until it has reached the Recovery journal.
fn edit_and_journal(harness: &mut Harness<'_, DesktopApp>) {
    common::new_empty_group(harness);
    let started = Instant::now();
    while harness.state().has_unjournaled_changes() {
        harness.step();
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "never journaled"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn revert_enabled(harness: &mut Harness<'_, DesktopApp>) -> bool {
    common::open_menu(harness, "File");
    let enabled = !harness
        .get_by_label("Revert to Saved")
        .accesskit_node()
        .is_disabled();
    harness.key_press(egui::Key::Escape);
    harness.run();
    enabled
}

#[test]
fn revert_reopens_the_file_in_the_same_tab_and_drops_the_journal() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("coast.ssmap");
    let mut harness = app(dir.path());
    open_saved(&mut harness, &file);
    assert!(!revert_enabled(&mut harness), "nothing to revert yet");
    edit_and_journal(&mut harness);
    let journal = recovery_path(&file);
    assert!(journal.exists());
    let tab = harness.state().active_tab();
    assert!(revert_enabled(&mut harness));

    common::choose(&mut harness, "File", "Revert to Saved");
    harness.get_by_label("Your unsaved changes will be lost.");
    harness.get_by_label("Revert").click();
    harness.run();

    let state = harness.state();
    assert!(!state.revert_prompt_open());
    assert_eq!(state.active_tab(), tab, "the tab keeps its place");
    assert_eq!(state.tabs().len(), 2);
    assert_eq!(group_names(state.editor().map()), ["Base"]);
    assert!(!state.document().has_unsaved_changes(state.editor().map()));
    assert!(!state.editor().can_undo());
    assert!(!journal.exists(), "the journal is reset");
}

#[test]
fn cancel_keeps_the_changes() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("coast.ssmap");
    let mut harness = app(dir.path());
    open_saved(&mut harness, &file);
    edit_and_journal(&mut harness);

    harness.state_mut().request_revert();
    harness.run();
    harness.get_by_label("Cancel").click();
    harness.run();
    let state = harness.state();
    assert!(!state.revert_prompt_open());
    assert_eq!(group_names(state.editor().map()), ["Base", "Group 001"]);
    assert!(state.editor().can_undo());
    assert!(recovery_path(&file).exists());
}

#[test]
fn a_file_gone_since_saving_keeps_the_changes_and_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("coast.ssmap");
    let mut harness = app(dir.path());
    open_saved(&mut harness, &file);
    common::new_empty_group(&mut harness);
    std::fs::remove_file(&file).unwrap();

    harness.state_mut().request_revert();
    harness.run();
    harness.get_by_label("Revert").click();
    harness.run();
    let state = harness.state();
    assert_eq!(group_names(state.editor().map()), ["Base", "Group 001"]);
    assert!(state.document().has_unsaved_changes(state.editor().map()));
    assert!(state.editor().can_undo());
    harness.get_by_label_contains("Couldn’t revert “coast.ssmap”");
}

#[test]
fn an_untitled_map_has_nothing_to_revert_to() {
    let dir = tempfile::tempdir().unwrap();
    let mut harness = app(dir.path());
    harness
        .state_mut()
        .new_map(Canvas::new(100, 100, Scale::new(1.0, DistanceUnit::Miles)));
    harness.run();
    common::new_empty_group(&mut harness);
    assert!(!revert_enabled(&mut harness));
    harness.state_mut().request_revert();
    harness.run();
    assert!(!harness.state().revert_prompt_open());
}
