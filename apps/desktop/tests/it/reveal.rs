//! Show in Finder for the open Map's file, from the File menu and the tab's right-click menu
//! (issue 902). A stand-in for the file manager records what it was asked to show.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use crate::common;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use starscript_core::{Canvas, DistanceUnit, Scale};
use starscript_desktop::DesktopApp;

/// What the platform calls it, as the app does.
const REVEAL: &str = if cfg!(target_os = "macos") {
    "Show in Finder"
} else if cfg!(target_os = "windows") {
    "Show in File Explorer"
} else {
    "Show in File Manager"
};

/// The files each test's stand-in was asked to show. Tests run in parallel, so each looks
/// only for its own file's path.
static REVEALED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn record(path: &Path) -> Result<(), String> {
    REVEALED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(path.to_path_buf());
    Ok(())
}

fn revealed(path: &Path) -> usize {
    REVEALED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter(|p| *p == path)
        .count()
}

fn app() -> Harness<'static, DesktopApp> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_eframe(|cc| DesktopApp::with_recovery_dir(cc, None));
    harness.run();
    harness.state_mut().set_reveal(record);
    harness
        .state_mut()
        .new_map(Canvas::new(100, 100, Scale::new(1.0, DistanceUnit::Miles)));
    harness.run();
    harness
}

/// The app with its Map saved as `coast.ssmap` in `dir`. Returns the file's path.
fn saved(harness: &mut Harness<'static, DesktopApp>, dir: &Path) -> PathBuf {
    let file = dir.join("coast.ssmap");
    assert!(harness.state_mut().save_as_path(&file));
    harness.run();
    file
}

#[test]
fn file_show_in_finder_reveals_the_saved_maps_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut harness = app();
    let file = saved(&mut harness, dir.path());
    common::open_menu(&mut harness, "File");
    let item = harness.get_by_label(REVEAL);
    assert!(!item.accesskit_node().is_disabled());
    item.click();
    harness.run();
    assert_eq!(revealed(&file), 1);
}

#[test]
fn the_tabs_right_click_menu_reveals_its_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut harness = app();
    let file = saved(&mut harness, dir.path());
    harness.get_by_label("coast.ssmap").click_secondary();
    harness.run();
    harness.get_by_label(REVEAL).click();
    harness.run();
    assert_eq!(revealed(&file), 1);
}

#[test]
fn it_is_disabled_for_an_untitled_map() {
    let mut harness = app();
    common::open_menu(&mut harness, "File");
    assert!(harness.get_by_label(REVEAL).accesskit_node().is_disabled());
    harness.key_press(egui::Key::Escape);
    harness.run();
    let tab = harness.state().tabs()[0].name().to_owned();
    harness.get_by_label(&tab).click_secondary();
    harness.run();
    assert!(harness.get_by_label(REVEAL).accesskit_node().is_disabled());
}

#[test]
fn a_failure_shows_as_a_toast() {
    let dir = tempfile::tempdir().unwrap();
    let mut harness = app();
    saved(&mut harness, dir.path());
    harness
        .state_mut()
        .set_reveal(|_| Err("no file manager".to_owned()));
    common::open_menu(&mut harness, "File");
    harness.get_by_label(REVEAL).click();
    harness.run();
    let notice = harness.state().editor().notice().expect("a toast says why");
    assert_eq!(notice.text, "Couldn’t show the file: no file manager");
}
