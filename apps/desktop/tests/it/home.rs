//! The Home tab in the real app: it is where the app starts, and where Maps are found and
//! opened (no window needed).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use starscript_core::file::MapFile;
use starscript_core::{Canvas, DistanceUnit, Map, Scale};
use starscript_desktop::DesktopApp;

fn app() -> Harness<'static, DesktopApp> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_eframe(|cc| DesktopApp::with_recovery_dir(cc, None));
    harness.run();
    harness
}

/// Runs until the screen is idle. Recent cards are read on a worker thread and repaint every
/// 50 ms until done, so on a slow machine a plain `run` can hit its step limit first.
fn settle(harness: &mut Harness<'static, DesktopApp>) {
    let started = Instant::now();
    while harness.try_run().is_err() {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the screen never settled"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn saved_map(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    let canvas = Canvas::new(100, 100, Scale::new(1.0, DistanceUnit::Miles));
    MapFile::create(&path, &Map::new(canvas), None).unwrap();
    path
}

#[test]
fn launching_with_no_arguments_shows_home_and_no_map_tab() {
    let harness = app();
    assert!(harness.state().home_active());
    assert!(harness.state().tabs().is_empty());
    // The New Map card, the Open… button and the rail's lists are there.
    harness.get_by_label("New Map: blank or from template");
    harness.get_by_label("Open…");
    // "All maps" is both a rail row and the title of the list it shows.
    assert_eq!(harness.get_all_by_label("All maps").count(), 2);
    harness.get_by_label("Recent");
    harness.get_by_label("Open in tabs");
    harness.get_by_label("Credits & licenses");
    assert!(harness.query_by_label("New Group").is_none());
}

#[test]
fn launching_with_a_file_opens_it_in_a_tab_and_focuses_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = saved_map(dir.path(), "first.ssmap");
    let mut harness = app();
    // What `main` does with a file argument.
    assert!(harness.state_mut().open_path(&path));
    harness.run();
    assert_eq!(harness.state().tabs().len(), 1);
    assert!(!harness.state().home_active());
}

#[test]
fn clicking_a_map_card_opens_it_and_an_open_map_is_focused_not_reopened() {
    let dir = tempfile::tempdir().unwrap();
    let path = saved_map(dir.path(), "first.ssmap");
    let mut harness = app();
    harness.state_mut().open_path(&path);
    harness.state_mut().close_tab(0);
    settle(&mut harness);
    assert!(harness.state().home_active());
    assert!(harness.state().tabs().is_empty());

    harness.get_by_label("Open first").click();
    harness.run();
    assert_eq!(harness.state().tabs().len(), 1);
    assert!(!harness.state().home_active());

    // Back on Home the Map is still listed; clicking it shows its tab again.
    harness.get_by_label("Home").click();
    settle(&mut harness);
    assert!(harness.state().home_active());
    harness.get_by_label("Open first").click();
    harness.run();
    assert_eq!(harness.state().tabs().len(), 1);
    assert!(!harness.state().home_active());
}

#[test]
fn the_new_map_card_opens_the_new_map_dialog() {
    let mut harness = app();
    harness
        .get_by_label("New Map: blank or from template")
        .click();
    harness.run();
    harness.get_by_label("Cancel");
}

#[test]
fn a_new_tab_shows_a_start_page_that_is_not_a_map() {
    let mut harness = app();
    harness.state_mut().new_blank_tab();
    harness.run();
    assert_eq!(harness.state().tabs().len(), 1);
    assert!(harness.state().tabs()[0].is_blank());
    assert!(!harness.state().home_active());
    harness.get_by_label("New Map");
    harness.get_by_label("Open…");
    harness.get_by_label("Asset packs");
    harness.get_by_label("Recents");
    // Neither the rail nor the Map's panels.
    assert!(harness.query_by_label("Credits & licenses").is_none());
    assert!(harness.query_by_label("New Group").is_none());
    // Nothing to save, so closing asks nothing.
    harness.state_mut().close_tab(0);
    settle(&mut harness);
    assert!(harness.state().tabs().is_empty());
}

#[test]
fn the_start_pages_search_lists_only_matching_maps_and_enter_opens_the_top_one() {
    let dir = tempfile::tempdir().unwrap();
    let eldoria = saved_map(dir.path(), "Eldoria.ssmap");
    let coast = saved_map(dir.path(), "Coast.ssmap");
    let mut harness = app();
    harness.state_mut().open_path(&eldoria);
    harness.state_mut().open_path(&coast);
    harness.state_mut().close_tab(1);
    harness.state_mut().close_tab(0);
    harness.state_mut().new_blank_tab();
    settle(&mut harness);

    // Focusing the field opens the results over the Recents: each Map appears twice.
    harness
        .get_by_role(egui::accesskit::Role::TextInput)
        .click();
    settle(&mut harness);
    assert_eq!(harness.get_all_by_label("Open Eldoria").count(), 2);
    assert_eq!(harness.get_all_by_label("Open Coast").count(), 2);

    // A query leaves only the matching Map in the results.
    harness
        .get_by_role(egui::accesskit::Role::TextInput)
        .type_text("eld");
    settle(&mut harness);
    assert_eq!(harness.get_all_by_label("Open Eldoria").count(), 2);
    assert_eq!(harness.get_all_by_label("Open Coast").count(), 1);

    // Enter opens the top result in the blank tab.
    harness.key_press(egui::Key::Enter);
    settle(&mut harness);
    assert_eq!(harness.state().tabs().len(), 1);
    assert_eq!(harness.state().tabs()[0].document().name(), "Eldoria.ssmap");
}

#[test]
fn escape_closes_the_start_pages_search_results() {
    let dir = tempfile::tempdir().unwrap();
    let path = saved_map(dir.path(), "Eldoria.ssmap");
    let mut harness = app();
    harness.state_mut().open_path(&path);
    harness.state_mut().close_tab(0);
    harness.state_mut().new_blank_tab();
    settle(&mut harness);
    harness
        .get_by_role(egui::accesskit::Role::TextInput)
        .click();
    settle(&mut harness);
    assert_eq!(harness.get_all_by_label("Open Eldoria").count(), 2);
    harness.key_press(egui::Key::Escape);
    settle(&mut harness);
    assert_eq!(harness.get_all_by_label("Open Eldoria").count(), 1);
}

#[test]
fn the_start_page_links_to_home_and_the_asset_packs() {
    let mut harness = app();
    harness.state_mut().new_blank_tab();
    harness.run();
    harness.get_by_label("Browse all maps").click();
    harness.run();
    assert!(harness.state().home_active());

    harness.state_mut().new_blank_tab();
    harness.run();
    harness.get_by_label("Asset packs").click();
    harness.run();
    assert!(harness.state().home_active());
}

#[test]
fn command_t_opens_a_blank_tab() {
    let mut harness = app();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::T);
    harness.run();
    assert_eq!(harness.state().tabs().len(), 1);
    assert!(harness.state().tabs()[0].is_blank());
}

#[test]
fn a_recent_map_opens_in_the_blank_tab_and_an_open_one_is_focused() {
    let dir = tempfile::tempdir().unwrap();
    let first = saved_map(dir.path(), "first.ssmap");
    let second = saved_map(dir.path(), "second.ssmap");
    let mut harness = app();
    harness.state_mut().open_path(&first);
    harness.state_mut().open_path(&second);
    harness.state_mut().close_tab(1);
    harness.state_mut().new_blank_tab();
    settle(&mut harness);
    assert_eq!(harness.state().tabs().len(), 2);

    harness.get_by_label("Open second").click();
    settle(&mut harness);
    assert_eq!(harness.state().tabs().len(), 2);
    assert!(!harness.state().tabs()[1].is_blank());
    assert_eq!(harness.state().tabs()[1].document().name(), "second.ssmap");
    assert_eq!(harness.state().active_tab(), 1);

    // Already open elsewhere: that tab is focused and the blank one stays.
    harness.state_mut().new_blank_tab();
    settle(&mut harness);
    assert_eq!(harness.state().tabs().len(), 3);
    harness.get_by_label("Open first").click();
    settle(&mut harness);
    assert_eq!(harness.state().tabs().len(), 3);
    assert_eq!(harness.state().active_tab(), 0);
    assert!(harness.state().tabs()[2].is_blank());
}

#[test]
fn a_map_created_from_the_start_page_opens_in_that_tab() {
    let mut harness = app();
    harness.state_mut().new_blank_tab();
    harness.run();
    harness.get_by_label("New Map").click();
    harness.run();
    harness.get_by_label("Create").click();
    harness.run();
    assert_eq!(harness.state().tabs().len(), 1);
    assert!(!harness.state().tabs()[0].is_blank());
}

#[test]
fn a_missing_file_can_be_removed_from_the_list() {
    let dir = tempfile::tempdir().unwrap();
    let path = saved_map(dir.path(), "gone.ssmap");
    let mut harness = app();
    harness.state_mut().open_path(&path);
    harness.state_mut().close_tab(0);
    std::fs::remove_file(&path).unwrap();
    // The card keeps requesting repaints while its file loads, so `run` can hit its step cap.
    settle(&mut harness);
    assert_eq!(harness.state().recent_files().len(), 1);

    // The file is read on a worker thread, so the card learns it is missing a little later.
    let started = Instant::now();
    while harness.query_by_label("Remove from list").is_none() {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the card never showed the file as missing"
        );
        std::thread::sleep(Duration::from_millis(20));
        harness.step();
    }
    harness.get_by_label("Remove from list").click();
    harness.run();
    assert!(harness.state().recent_files().is_empty());
}

#[test]
fn delete_from_a_cards_menu_asks_first_and_cancel_keeps_the_map() {
    let dir = tempfile::tempdir().unwrap();
    let path = saved_map(dir.path(), "Isle.ssmap");
    let mut harness = app();
    harness.state_mut().open_path(&path);
    harness.state_mut().close_tab(0);
    settle(&mut harness);

    harness.get_by_label("Open Isle").click_secondary();
    harness.run();
    harness.get_by_label("Delete…").click();
    harness.run();
    harness.get_by_label("Delete “Isle”?");
    harness.get_by_label("Delete");

    harness.get_by_label("Cancel").click();
    harness.run();
    assert!(harness.query_by_label("Delete “Isle”?").is_none());
    assert!(path.exists());
    assert_eq!(harness.state().recent_files().len(), 1);
}

#[test]
fn the_card_menu_offers_show_in_the_file_manager() {
    let dir = tempfile::tempdir().unwrap();
    let path = saved_map(dir.path(), "Isle.ssmap");
    let mut harness = app();
    harness.state_mut().open_path(&path);
    harness.state_mut().close_tab(0);
    settle(&mut harness);

    harness.get_by_label("Open Isle").click_secondary();
    harness.run();
    harness.get_by_label_contains("Show in ");
}

#[test]
fn the_version_links_to_whats_new_in_it() {
    let mut harness = app();
    settle(&mut harness);
    let version = env!("CARGO_PKG_VERSION");
    harness.get_by_label(&format!("Version {version} ·"));
    let link = harness.get_by_label("What’s new");
    assert_eq!(link.accesskit_node().role(), egui::accesskit::Role::Link);
}

/// A folder holding two Map files, Coast and Isle, and a file that is not a Map.
fn folder_of_maps(dir: &Path) -> PathBuf {
    let folder = dir.join("Maps");
    std::fs::create_dir(&folder).unwrap();
    saved_map(&folder, "Coast.ssmap");
    saved_map(&folder, "Isle.ssmap");
    std::fs::write(folder.join("notes.txt"), b"not a Map").unwrap();
    folder
}

/// The note beside the folder row named `name`: its count of Map files, or "Missing".
fn folder_note(harness: &Harness<'static, DesktopApp>, name: &str) -> Option<String> {
    folder_row(harness, name).value()
}

/// Runs until the folder row named `name` shows what its scan found. The scan runs on a
/// worker thread, which a plain `run` doesn't wait for.
fn scanned(harness: &mut Harness<'static, DesktopApp>, name: &str) {
    let started = Instant::now();
    loop {
        settle(harness);
        if harness
            .query_by_role_and_label(egui::accesskit::Role::Button, name)
            .is_some_and(|row| row.value().is_some())
        {
            return;
        }
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the folder was never scanned"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The folder's row in the rail (its name is also the title of the list it shows).
fn folder_row<'a>(
    harness: &'a Harness<'static, DesktopApp>,
    name: &'a str,
) -> egui_kittest::Node<'a> {
    harness.get_by_role_and_label(egui::accesskit::Role::Button, name)
}

#[test]
fn add_folder_opens_the_folder_dialog() {
    let mut harness = app();
    harness.get_by_label("FOLDERS");
    harness.get_by_label("Add folder…").click();
    harness.run();
    assert!(harness.state().folder_dialog_open());
}

#[test]
fn an_added_folder_lists_its_two_map_files_and_counts_them() {
    let dir = tempfile::tempdir().unwrap();
    let folder = folder_of_maps(dir.path());
    let mut harness = app();
    harness.state_mut().add_home_folder(&folder);
    scanned(&mut harness, "Maps");
    assert_eq!(folder_note(&harness, "Maps").as_deref(), Some("2"));
    // The folder shows at once, titled with its name, with a card for each Map.
    harness.get_by_label("Open Coast");
    harness.get_by_label("Open Isle");
    assert!(harness.query_by_label_contains("notes").is_none());

    // A card opens its Map like any other.
    harness.get_by_label("Open Isle").click();
    harness.run();
    assert_eq!(harness.state().tabs().len(), 1);
}

#[test]
fn all_maps_lists_a_folders_map_once_even_when_it_is_also_recent() {
    let dir = tempfile::tempdir().unwrap();
    let folder = folder_of_maps(dir.path());
    let mut harness = app();
    harness.state_mut().open_path(&folder.join("Isle.ssmap"));
    harness.state_mut().close_tab(0);
    harness.state_mut().add_home_folder(&folder);
    scanned(&mut harness, "Maps");

    harness.get_all_by_label("All maps").next().unwrap().click();
    settle(&mut harness);
    assert_eq!(harness.get_all_by_label("Open Isle").count(), 1);
    assert_eq!(harness.get_all_by_label("Open Coast").count(), 1);
    // Recent still has only the Map that was opened.
    harness.get_by_label("Recent").click();
    settle(&mut harness);
    assert!(harness.query_by_label("Open Coast").is_none());
    harness.get_by_label("Open Isle");
}

#[test]
fn remove_from_home_forgets_the_folder_and_deletes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let folder = folder_of_maps(dir.path());
    let mut harness = app();
    harness.state_mut().add_home_folder(&folder);
    scanned(&mut harness, "Maps");

    folder_row(&harness, "Maps").click_secondary();
    harness.run();
    harness.get_by_label_contains("Show in ");
    harness.get_by_label("Remove from Home").click();
    settle(&mut harness);
    assert!(harness.state().home_folders().is_empty());
    assert!(
        harness
            .query_by_role_and_label(egui::accesskit::Role::Button, "Maps")
            .is_none()
    );
    assert!(harness.query_by_label("Open Isle").is_none());
    for name in ["Coast.ssmap", "Isle.ssmap", "notes.txt"] {
        assert!(folder.join(name).exists(), "{name}");
    }
}

#[test]
fn a_missing_folder_shows_as_missing_and_can_still_be_removed() {
    let dir = tempfile::tempdir().unwrap();
    let gone = dir.path().join("Gone");
    let mut harness = app();
    harness.state_mut().add_home_folder(&gone);
    scanned(&mut harness, "Gone");
    assert_eq!(folder_note(&harness, "Gone").as_deref(), Some("Missing"));
    harness.get_by_label_contains("can’t be found");

    harness.get_by_label("Remove from Home").click();
    settle(&mut harness);
    assert!(harness.state().home_folders().is_empty());
}
