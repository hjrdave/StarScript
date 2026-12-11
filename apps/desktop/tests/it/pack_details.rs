//! Editing a user pack's license, author and credits from the Asset packs page (issue 871):
//! the action, the dialog, the "TODO" warning, and built-in packs without it (no window
//! needed).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use std::fs;
use std::path::{Path, PathBuf};

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use starscript_core::asset::PackRoots;
use starscript_core::{Canvas, DistanceUnit, Scale};
use starscript_desktop::DesktopApp;
use tempfile::TempDir;

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn test_packs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/core/tests/it/packs")
}

struct Fixture {
    harness: Harness<'static, DesktopApp>,
    manifest: PathBuf,
    _dir: TempDir,
}

/// How `test-pack` is installed.
#[derive(Clone, Copy, PartialEq)]
enum Install {
    BuiltIn,
    User,
    /// A user pack whose license and author are "TODO", as a Wonderdraft import leaves them.
    UserTodo,
}

/// The app on its Asset packs page, with `test-pack` installed as `install` says.
fn fixture(install: Install) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let user = dir.path().join("user-packs");
    fs::create_dir_all(&user).unwrap();
    let (roots, manifest) = if install == Install::BuiltIn {
        let roots = PackRoots {
            built_in: test_packs(),
            user: Some(user),
        };
        (roots, test_packs().join("test-pack/pack.toml"))
    } else {
        copy_dir(&test_packs().join("test-pack"), &user.join("test-pack"));
        let manifest = user.join("test-pack/pack.toml");
        if install == Install::UserTodo {
            let text = fs::read_to_string(&manifest)
                .unwrap()
                .replace("license = \"CC0-1.0\"", "license = \"TODO\"")
                .replace("author = \"StarScript contributors\"", "author = \"TODO\"");
            fs::write(&manifest, text).unwrap();
        }
        let roots = PackRoots {
            built_in: dir.path().join("no-built-in-packs"),
            user: Some(user),
        };
        (roots, manifest)
    };
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_eframe(|cc| DesktopApp::with_recovery_dir(cc, None));
    let state = harness.state_mut();
    state.set_pack_roots(roots.clone());
    let problems = state.reload_packs(&roots);
    assert!(problems.is_empty(), "{problems:?}");
    state.new_map(Canvas::new(100, 100, Scale::new(1.0, DistanceUnit::Miles)));
    harness.run();
    harness.get_by_label("Home").click();
    harness.run();
    harness.get_by_label_contains("Asset packs").click();
    harness.run();
    Fixture {
        harness,
        manifest,
        _dir: dir,
    }
}

impl Fixture {
    fn open_card_menu(&mut self) {
        self.harness.get_by_label("Pack menu").click();
        self.harness.run();
    }

    fn license(&self) -> String {
        let library = self.harness.state().sprites().library();
        library.pack("test-pack").unwrap().license.clone()
    }

    /// Replaces the text of the dialog field labelled `label` with `text`.
    fn type_into(&mut self, label: &str, text: &str) {
        let is_text = |role| {
            matches!(
                role,
                egui::accesskit::Role::TextInput | egui::accesskit::Role::MultilineTextInput
            )
        };
        self.harness
            .get_by(|n| is_text(n.role()) && n.label().as_deref() == Some(label))
            .click();
        self.harness.run();
        self.harness
            .key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        self.harness.run();
        if text.is_empty() {
            self.harness.key_press(egui::Key::Backspace);
        } else {
            self.harness
                .get_by(|n| is_text(n.role()) && n.is_focused())
                .type_text(text);
        }
        self.harness.run();
    }
}

#[test]
fn editing_a_user_pack_s_license_rewrites_pack_toml_and_updates_the_page() {
    let mut f = fixture(Install::User);
    assert!(f.harness.query_by_label_contains("Needs details").is_none());
    f.open_card_menu();
    f.harness.get_by_label("Edit details…").click();
    f.harness.run();
    assert!(f.harness.state().pack_details_prompt_open());
    f.harness.get_by_label("Edit details of “Test pack”");

    f.type_into("License", "CC-BY-4.0");
    f.type_into("Credits", "Art by the test suite, edited.");
    f.harness.get_by_label("Save").click();
    f.harness.run();

    assert!(!f.harness.state().pack_details_prompt_open());
    assert_eq!(f.license(), "CC-BY-4.0");
    let file = fs::read_to_string(&f.manifest).unwrap();
    assert!(file.contains("license = \"CC-BY-4.0\""), "{file}");
    assert!(file.contains("credits = \"Art by the test suite, edited.\""));
    // The rest of the file is kept: its comment header, the author and the Assets.
    assert!(file.starts_with("# A small pack for tests"), "{file}");
    assert!(file.contains("author = \"StarScript contributors\""));
    assert!(file.contains("id = \"mountain-1\""));
    // The opened pack shows the new license.
    f.harness.get_by_label_contains("Open Test pack").click();
    f.harness.run();
    f.harness.get_by_label_contains("CC-BY-4.0");
    // And so does Credits & licenses.
    f.harness
        .get_all_by_label("Credits & licenses")
        .next()
        .unwrap()
        .click();
    f.harness.run();
    f.harness
        .get_by_label_contains("Art by the test suite, edited.");
}

#[test]
fn cancel_keeps_the_pack_as_it_was() {
    let mut f = fixture(Install::User);
    let before = fs::read_to_string(&f.manifest).unwrap();
    f.open_card_menu();
    f.harness.get_by_label("Edit details…").click();
    f.harness.run();
    f.type_into("License", "MIT");
    f.harness.get_by_label("Cancel").click();
    f.harness.run();
    assert!(!f.harness.state().pack_details_prompt_open());
    assert_eq!(f.license(), "CC0-1.0");
    assert_eq!(fs::read_to_string(&f.manifest).unwrap(), before);
}

#[test]
fn a_built_in_pack_has_no_edit_details() {
    let mut f = fixture(Install::BuiltIn);
    f.open_card_menu();
    assert!(f.harness.query_by_label("Edit details…").is_none());
    f.harness.key_press(egui::Key::Escape);
    f.harness.run();
    // Nor does its opened page.
    f.harness.get_by_label_contains("Open Test pack").click();
    f.harness.run();
    assert!(f.harness.query_by_label("Edit details…").is_none());
}

#[test]
fn a_todo_pack_shows_a_warning_that_opens_edit_details() {
    let mut f = fixture(Install::UserTodo);
    f.harness
        .get_by_label("Needs details: edit details")
        .click();
    f.harness.run();
    assert!(f.harness.state().pack_details_prompt_open());
    f.type_into("License", "CC0-1.0");
    f.type_into("Author", "Ada");
    f.harness.get_by_label("Save").click();
    f.harness.run();
    assert!(!f.harness.state().pack_details_prompt_open());
    assert!(f.harness.query_by_label_contains("Needs details").is_none());
    let library = f.harness.state().sprites().library();
    let pack = library.pack("test-pack").unwrap();
    assert_eq!(pack.author.as_deref(), Some("Ada"));
    assert!(!pack.needs_details());
}

#[test]
fn an_opened_todo_pack_says_so_and_offers_edit_details() {
    let mut f = fixture(Install::UserTodo);
    f.harness.get_by_label_contains("Open Test pack").click();
    f.harness.run();
    f.harness
        .get_by_label_contains("License or author is still “TODO”");
    f.harness.get_by_label("Edit details…").click();
    f.harness.run();
    assert!(f.harness.state().pack_details_prompt_open());
}

#[test]
fn a_save_that_would_not_load_keeps_the_dialog_open_and_says_why() {
    let mut f = fixture(Install::User);
    let before = fs::read_to_string(&f.manifest).unwrap();
    f.open_card_menu();
    f.harness.get_by_label("Edit details…").click();
    f.harness.run();
    // Some Assets take the pack's author, so it can't be left empty.
    f.type_into("Author", "");
    f.harness.get_by_label("Save").click();
    f.harness.run();
    assert!(f.harness.state().pack_details_prompt_open());
    f.harness.get_by_label_contains("Couldn’t save");
    assert_eq!(fs::read_to_string(&f.manifest).unwrap(), before);
}
