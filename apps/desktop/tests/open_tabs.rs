//! The Map tabs open at quit come back at the next launch: saved Maps only, in their order, with
//! the one that was showing shown again.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use std::path::{Path, PathBuf};

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use starscript_core::{Canvas, DistanceUnit, Scale};
use starscript_desktop::DesktopApp;
use starscript_desktop::open_tabs::OpenTabs;

fn app() -> Harness<'static, DesktopApp> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_eframe(|cc| DesktopApp::with_recovery_dir(cc, None));
    harness.run();
    harness
}

fn canvas() -> Canvas {
    Canvas::new(400, 300, Scale::new(1.0, DistanceUnit::Miles))
}

/// Opens a new Map and saves it as `name` in `dir`, returning the file.
fn saved_map(harness: &mut Harness<'static, DesktopApp>, dir: &Path, name: &str) -> PathBuf {
    harness.state_mut().new_map(canvas());
    harness.run();
    assert!(harness.state_mut().save_as_path(&dir.join(name)));
    harness.run();
    dir.join(format!("{name}.ssmap"))
}

/// The files of the open tabs, in order; every tab must have one.
fn tab_files(harness: &Harness<'static, DesktopApp>) -> Vec<PathBuf> {
    let files = harness.state().open_tabs().paths;
    assert_eq!(
        files.len(),
        harness.state().tabs().len(),
        "a tab without a file"
    );
    files
}

#[test]
fn the_saved_tabs_come_back_in_order_with_the_same_one_showing() {
    let dir = tempfile::tempdir().unwrap();
    let mut before = app();
    let a = saved_map(&mut before, dir.path(), "a");
    let b = saved_map(&mut before, dir.path(), "b");
    // An untitled Map has no file to reopen.
    before.state_mut().new_map(canvas());
    before.run();
    before.state_mut().focus_tab(1);
    before.run();
    let tabs = before.state().open_tabs();
    assert_eq!(
        tabs,
        OpenTabs {
            paths: vec![a.clone(), b.clone()],
            active: Some(1),
        }
    );

    let mut after = app();
    after.state_mut().restore_tabs(&tabs);
    after.run();
    assert_eq!(tab_files(&after), [a, b]);
    assert_eq!(after.state().active_tab(), 1);
    assert!(!after.state().home_active());
}

#[test]
fn home_showing_at_quit_shows_home_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut before = app();
    let a = saved_map(&mut before, dir.path(), "a");
    before.get_by_label("Home").click();
    before.run();
    assert!(before.state().home_active());
    let tabs = before.state().open_tabs();
    assert_eq!(tabs.active, None);

    let mut after = app();
    after.state_mut().restore_tabs(&tabs);
    after.run();
    assert_eq!(tab_files(&after), [a]);
    assert!(after.state().home_active());
}

#[test]
fn a_deleted_file_is_skipped_quietly_and_a_broken_one_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let mut before = app();
    let a = saved_map(&mut before, dir.path(), "a");
    let gone = saved_map(&mut before, dir.path(), "gone");
    let b = saved_map(&mut before, dir.path(), "b");
    let broken = dir.path().join("broken.ssmap");
    std::fs::write(&broken, "plain text ".repeat(100)).unwrap();
    std::fs::remove_file(&gone).unwrap();
    let tabs = OpenTabs {
        paths: vec![a.clone(), gone, broken, b.clone()],
        active: Some(3),
    };

    let mut after = app();
    after.state_mut().restore_tabs(&tabs);
    after.run();
    assert_eq!(tab_files(&after), [a, b]);
    assert_eq!(after.state().active_tab(), 1);
    // The broken file's error shows on the tab that is showing; the deleted one has none.
    let message = "Couldn’t open “broken.ssmap”: this is not a StarScript Map file";
    after.get_by_label(&format!("Error: {message}"));
    assert!(
        after
            .query_all_by_label_contains("gone.ssmap")
            .next()
            .is_none()
    );
}

#[test]
fn nothing_to_restore_without_stored_tabs() {
    let mut harness = app();
    harness.state_mut().restore_last_tabs();
    harness.run();
    assert!(harness.state().tabs().is_empty());
    assert!(harness.state().home_active());
}
