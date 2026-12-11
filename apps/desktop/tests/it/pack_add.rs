//! Adding a pack from the Asset packs page: the folder dialog button, drag and drop, progress
//! and the result message, and importing a Wonderdraft pack (no window needed).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use starscript_core::asset::{PackRoots, TODO_LICENSE};
use starscript_core::{Canvas, Command, DistanceUnit, Id, Scale, Stamp};
use starscript_desktop::DesktopApp;
use starscript_desktop::pack_install::Status;
use tempfile::TempDir;

/// A dropped file, as winit hands one to egui.
#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        fs::read(&self.0).map_err(|err| err.to_string())
    }
}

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

/// A made-up Wonderdraft pack, `assets/<name>/sprites/trees/Oak Trees/` with two oaks, as a
/// Wonderdraft zip unpacks. The art is the test pack's own well. Returns the `assets` folder.
/// Tests run at once in one process, so each gives its pack its own name.
fn wonderdraft_pack(root: &Path, name: &str) -> PathBuf {
    let set = root
        .join("assets")
        .join(name)
        .join("sprites/trees/Oak Trees");
    fs::create_dir_all(&set).unwrap();
    let well = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/core/tests/it/packs/test-pack/art/well.png");
    fs::copy(&well, set.join("oak1.png")).unwrap();
    fs::copy(&well, set.join("oak2.png")).unwrap();
    fs::write(
        set.join(".wonderdraft_symbols"),
        r#"{"name": "Oak Trees", "radius": 55, "offset_x": 0, "offset_y": 0, "draw_mode": "sample_color"}"#,
    )
    .unwrap();
    root.join("assets")
}

/// Zips every file under `src` into `zip`, with `prefix` in front of each name.
fn zip_dir(src: &Path, prefix: &str, zip: &Path) {
    let mut writer = zip::ZipWriter::new(fs::File::create(zip).unwrap());
    let mut stack = vec![src.to_owned()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let name = path.strip_prefix(src).unwrap().to_string_lossy();
            writer
                .start_file(
                    format!("{prefix}{name}"),
                    zip::write::SimpleFileOptions::default(),
                )
                .unwrap();
            writer.write_all(&fs::read(&path).unwrap()).unwrap();
        }
    }
    writer.finish().unwrap();
}

struct Fixture {
    harness: Harness<'static, DesktopApp>,
    /// A valid pack folder to add.
    pack: PathBuf,
    user: PathBuf,
    _dir: TempDir,
}

/// The app on its Asset packs page, with no packs installed and an empty user packs folder.
fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let pack = dir.path().join("downloads/test-pack");
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/core/tests/it/packs/test-pack");
    copy_dir(&source, &pack);
    let user = dir.path().join("user-packs");
    fs::create_dir_all(&user).unwrap();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_eframe(|cc| DesktopApp::with_recovery_dir(cc, None));
    harness.state_mut().set_pack_roots(PackRoots {
        built_in: dir.path().join("no-built-in-packs"),
        user: Some(user.clone()),
    });
    harness.state_mut().reload_packs(&PackRoots {
        built_in: dir.path().join("no-built-in-packs"),
        user: Some(user.clone()),
    });
    harness.run();
    harness.get_by_label_contains("Asset packs").click();
    harness.run();
    Fixture {
        harness,
        pack,
        user,
        _dir: dir,
    }
}

impl Fixture {
    fn drop_folder(&mut self, folder: &Path) {
        self.harness
            .input_mut()
            .dropped_files
            .push(std::sync::Arc::new(Dropped(folder.to_path_buf())));
        self.harness.step();
    }

    /// Runs frames until the install has finished.
    fn finish(&mut self) -> Status {
        for _ in 0..500 {
            self.harness.step();
            let state = self.harness.state();
            if let Some(status) = state.pack_install_status()
                && !matches!(status, Status::Installing { .. })
            {
                return status.clone();
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the install did not finish");
    }

    fn installed(&self, id: &str) -> bool {
        self.harness.state().sprites().library().pack(id).is_some()
    }
}

#[test]
fn add_pack_opens_the_folder_dialog() {
    let mut f = fixture();
    assert!(!f.harness.state().pack_dialog_open());
    f.harness.get_by_label("Add pack…").click();
    f.harness.run();
    assert!(f.harness.state().pack_dialog_open());
}

#[test]
fn a_pack_folder_is_added_and_shows_up() {
    let mut f = fixture();
    assert!(!f.installed("test-pack"));
    let ctx = f.harness.ctx.clone();
    let folder = f.pack.clone();
    f.harness.state_mut().add_pack(&ctx, folder);
    match f.finish() {
        Status::Done(message) => assert!(message.contains("Added"), "{message}"),
        other => panic!("unexpected {other:?}"),
    }
    assert!(f.installed("test-pack"));
    assert!(f.user.join("test-pack/pack.toml").is_file());
    // The page lists the new pack, and the message can be dismissed.
    f.harness.run();
    f.harness.get_by_label_contains("Open Test pack");
    f.harness.get_by_label("Dismiss").click();
    f.harness.run();
    assert!(f.harness.state().pack_install_status().is_none());
}

#[test]
fn an_invalid_folder_is_refused_with_the_reason() {
    let mut f = fixture();
    let empty = f.user.parent().unwrap().join("empty");
    fs::create_dir_all(&empty).unwrap();
    f.drop_folder(&empty);
    match f.finish() {
        Status::Failed(message) => {
            assert!(message.starts_with("Couldn’t add the pack"), "{message}");
            assert!(message.contains("pack.toml"), "{message}");
        }
        other => panic!("unexpected {other:?}"),
    }
    assert!(fs::read_dir(&f.user).unwrap().next().is_none());
}

#[test]
fn a_pack_that_is_already_installed_is_refused() {
    let mut f = fixture();
    f.drop_folder(&f.pack.clone());
    assert!(matches!(f.finish(), Status::Done(_)));
    f.harness.get_by_label("Dismiss").click();
    f.harness.run();
    f.drop_folder(&f.pack.clone());
    match f.finish() {
        Status::Failed(message) => assert!(message.contains("already installed"), "{message}"),
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn dropping_a_folder_on_the_page_adds_it() {
    let mut f = fixture();
    f.drop_folder(&f.pack.clone());
    assert!(matches!(f.finish(), Status::Done(_)));
    assert!(f.installed("test-pack"));
}

#[test]
fn a_dropped_file_that_is_not_a_folder_is_ignored() {
    let mut f = fixture();
    let file = f.pack.join("pack.toml");
    f.drop_folder(&file);
    f.harness.run();
    assert!(f.harness.state().pack_install_status().is_none());
}

#[test]
fn a_zipped_pack_is_unpacked_and_added() {
    let mut f = fixture();
    let zip = f.user.parent().unwrap().join("test-pack.zip");
    zip_dir(&f.pack, "test-pack/", &zip);
    f.drop_folder(&zip);
    match f.finish() {
        Status::Done(message) => assert!(message.contains("Added"), "{message}"),
        other => panic!("unexpected {other:?}"),
    }
    assert!(f.installed("test-pack"));
    assert!(f.user.join("test-pack/pack.toml").is_file());
    let entries: Vec<_> = fs::read_dir(&f.user).unwrap().collect();
    assert_eq!(entries.len(), 1);
}

#[test]
fn a_zip_that_points_outside_itself_is_refused_and_writes_nothing() {
    let mut f = fixture();
    let downloads = f.user.parent().unwrap().to_owned();
    let zip = downloads.join("Bad Pack.zip");
    let mut writer = zip::ZipWriter::new(fs::File::create(&zip).unwrap());
    for name in ["Bad Pack/pack.toml", "../../user-packs/evil.txt"] {
        writer
            .start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"x").unwrap();
    }
    writer.finish().unwrap();
    let ctx = f.harness.ctx.clone();
    f.harness.state_mut().add_pack(&ctx, zip);
    match f.finish() {
        Status::Failed(message) => {
            assert!(message.starts_with("Couldn’t add the pack"), "{message}");
            assert!(message.contains("points outside"), "{message}");
        }
        other => panic!("unexpected {other:?}"),
    }
    assert!(fs::read_dir(&f.user).unwrap().next().is_none());
}

#[test]
fn a_zipped_wonderdraft_pack_is_imported_as_its_folder_is() {
    let mut f = fixture();
    let root = f.user.parent().unwrap().join("wonderdraft-zip");
    wonderdraft_pack(&root, "Test Pack 4");
    let zip = f.user.parent().unwrap().join("TestPack4_v1.zip");
    zip_dir(&root, "", &zip);
    f.drop_folder(&zip);
    match f.finish() {
        Status::Imported {
            message, manifest, ..
        } => {
            assert!(message.contains("Test Pack 4"), "{message}");
            assert!(message.contains("2 Assets"), "{message}");
            assert_eq!(manifest, f.user.join("test-pack-4/pack.toml"));
        }
        other => panic!("unexpected {other:?}"),
    }
    let library = f.harness.state().sprites().library();
    let pack = library.pack("test-pack-4").expect("the pack is installed");
    assert!(pack.assets.iter().all(|asset| asset.silhouette.is_some()));
}

#[test]
fn a_zipped_wonderdraft_pack_that_is_installed_asks_before_replacing() {
    let mut f = fixture();
    let source = import_old_style(&mut f, "Test Pack 5");
    let zip = f.user.parent().unwrap().join("Test Pack 5.zip");
    // `source` is the `assets` folder, zipped as Wonderdraft packs ship.
    zip_dir(&source, "assets/", &zip);
    f.drop_folder(&zip);
    for _ in 0..500 {
        f.harness.step();
        if f.harness.state().pack_replace_prompt_open() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    f.harness.run();
    assert!(f.harness.state().pack_replace_prompt_open());
    f.harness.get_by_label_contains("Replace “Test Pack 5”?");
    f.harness.get_by_label("Replace").click();
    f.harness.step();
    match f.finish() {
        Status::Imported { message, .. } => {
            assert!(message.contains("Imported again"), "{message}");
        }
        other => panic!("unexpected {other:?}"),
    }
    let library = f.harness.state().sprites().library();
    let pack = library.pack("test-pack-5").expect("still installed");
    assert!(pack.assets.iter().all(|asset| asset.tint_from_fill));
}

#[test]
fn import_wonderdraft_opens_the_folder_dialog() {
    let mut f = fixture();
    f.harness.get_by_label("Import Wonderdraft pack…").click();
    f.harness.run();
    assert!(f.harness.state().pack_dialog_open());
}

#[test]
fn a_wonderdraft_pack_is_imported_with_its_silhouettes() {
    let mut f = fixture();
    let source = wonderdraft_pack(f.user.parent().unwrap(), "Test Pack 1");
    f.drop_folder(&source);
    let manifest = match f.finish() {
        Status::Imported {
            message,
            manifest,
            warnings,
        } => {
            assert!(message.contains("Test Pack 1"), "{message}");
            assert!(message.contains("2 Assets"), "{message}");
            assert!(
                warnings.iter().any(|w| w.contains(TODO_LICENSE)),
                "{warnings:?}"
            );
            // `sample_color` coloring is carried over, so it is not warned about.
            assert!(
                !warnings.iter().any(|w| w.contains("Oak Trees")),
                "{warnings:?}"
            );
            manifest
        }
        other => panic!("unexpected {other:?}"),
    };
    assert_eq!(manifest, f.user.join("test-pack-1/pack.toml"));
    assert!(manifest.is_file());
    let library = f.harness.state().sprites().library();
    let pack = library.pack("test-pack-1").expect("the pack is installed");
    assert_eq!(pack.license, TODO_LICENSE);
    assert_eq!(pack.assets.len(), 2);
    for asset in &pack.assets {
        let silhouette = asset
            .silhouette
            .as_ref()
            .expect("every Asset has a Silhouette");
        assert!(pack.dir.join(silhouette).is_file(), "{}", asset.id);
        assert!(
            asset.tint_from_fill,
            "{} takes its color from the fill",
            asset.id
        );
    }
    // The temporary folder it was made in is gone, and the user packs folder holds only it.
    let prefix = format!("starscript-import-{}-", std::process::id());
    let left: Vec<_> = fs::read_dir(std::env::temp_dir())
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.starts_with(&prefix) && name.ends_with("-test-pack-1"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    let entries: Vec<_> = fs::read_dir(&f.user).unwrap().collect();
    assert_eq!(entries.len(), 1);
    // The page lists what to fill in by hand.
    f.harness.run();
    f.harness.get_by_label("Show pack.toml");
    f.harness.get_by_label_contains(TODO_LICENSE);
}

/// Stands in for the Trash: moves the folder to `trash/` beside the user packs folder.
fn test_trash(dir: &Path) -> Result<(), starscript_core::asset::TrashError> {
    let bin = dir.parent().unwrap().parent().unwrap().join("trash");
    fs::create_dir_all(&bin)?;
    fs::rename(dir, bin.join(dir.file_name().unwrap()))?;
    Ok(())
}

/// Imports the Wonderdraft pack `name` as a build from before `tint_from_fill` did: the
/// installed manifest has none. Returns the Wonderdraft folder.
fn import_old_style(f: &mut Fixture, name: &str) -> PathBuf {
    let source = wonderdraft_pack(f.user.parent().unwrap(), name);
    f.drop_folder(&source);
    assert!(matches!(f.finish(), Status::Imported { .. }));
    f.harness.get_by_label("Dismiss").click();
    f.harness.run();
    let id = starscript_core::asset::wonderdraft_pack_id(&source).unwrap();
    let manifest = f.user.join(&id).join("pack.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    fs::write(&manifest, text.replace("tint_from_fill = true\n", "")).unwrap();
    let roots = PackRoots {
        built_in: f.user.parent().unwrap().join("no-built-in-packs"),
        user: Some(f.user.clone()),
    };
    f.harness.state_mut().reload_packs(&roots);
    f.harness.state_mut().set_pack_trash(test_trash);
    assert!(
        !f.harness
            .state()
            .sprites()
            .library()
            .pack(&id)
            .unwrap()
            .assets[0]
            .tint_from_fill
    );
    source
}

/// Whether the active Map's embedded copy of `asset` takes its color from the fill.
fn embedded_tint(f: &mut Fixture, asset: &str) -> bool {
    let editor = f.harness.state_mut().active_editor_mut().unwrap();
    editor.map().embedded().assets[&asset.parse().unwrap()].tint_from_fill
}

#[test]
fn importing_an_installed_wonderdraft_pack_again_replaces_it_and_updates_open_maps() {
    let mut f = fixture();
    let source = import_old_style(&mut f, "Test Pack 2");
    // An open Map places one of its Assets and keeps its own copy, from the old import.
    let state = f.harness.state_mut();
    state.new_map(Canvas::new(100, 100, Scale::new(1.0, DistanceUnit::Miles)));
    let store = state.sprites().clone();
    let editor = state.active_editor_mut().unwrap();
    editor.set_sprites(store);
    editor
        .run(Command::CreateStamp {
            id: Id::new(),
            parent: None,
            index: None,
            stamp: Box::new(Stamp::new(
                "test-pack-2/oak1".parse().unwrap(),
                [50.0, 50.0],
            )),
        })
        .unwrap();
    assert!(editor.embed_used_assets());
    assert!(!embedded_tint(&mut f, "test-pack-2/oak1"));

    // Adding it again asks first, and nothing is installed yet.
    let ctx = f.harness.ctx.clone();
    f.harness.state_mut().add_pack(&ctx, source);
    f.harness.run();
    assert!(f.harness.state().pack_replace_prompt_open());
    assert!(f.harness.state().pack_install_status().is_none());
    f.harness.get_by_label_contains("Replace “Test Pack 2”?");
    f.harness
        .get_by_label_contains("1 Stamp in the open Maps uses it");
    // Updating the open Map is offered, and on.
    f.harness.get_by_label_contains("Also update the open Map");
    f.harness.get_by_label("Replace").click();
    f.harness.step();
    assert!(!f.harness.state().pack_replace_prompt_open());
    match f.finish() {
        Status::Imported { message, .. } => {
            assert!(message.contains("Imported again"), "{message}");
        }
        other => panic!("unexpected {other:?}"),
    }

    // The fresh import is in, under the same id; the old one went to the Trash.
    let library = f.harness.state().sprites().library();
    let pack = library.pack("test-pack-2").expect("still installed");
    assert!(pack.assets.iter().all(|asset| asset.tint_from_fill));
    let bin = f.user.parent().unwrap().join("trash/test-pack-2/pack.toml");
    assert!(!fs::read_to_string(bin).unwrap().contains("tint_from_fill"));
    let entries: Vec<_> = fs::read_dir(&f.user).unwrap().collect();
    assert_eq!(entries.len(), 1, "no staging folder is left");

    // The open Map took the new copy, as one Undo step.
    assert!(embedded_tint(&mut f, "test-pack-2/oak1"));
    f.harness.state_mut().active_editor_mut().unwrap().undo();
    assert!(!embedded_tint(&mut f, "test-pack-2/oak1"));
}

#[test]
fn canceling_the_replace_leaves_the_installed_pack_alone() {
    let mut f = fixture();
    let source = import_old_style(&mut f, "Test Pack 3");
    let before = fs::read_to_string(f.user.join("test-pack-3/pack.toml")).unwrap();
    f.drop_folder(&source);
    f.harness.run();
    assert!(f.harness.state().pack_replace_prompt_open());
    f.harness.get_by_label("Cancel").click();
    f.harness.run();
    assert!(!f.harness.state().pack_replace_prompt_open());
    assert!(f.harness.state().pack_install_status().is_none());
    let after = fs::read_to_string(f.user.join("test-pack-3/pack.toml")).unwrap();
    assert_eq!(before, after);
    assert!(!f.user.parent().unwrap().join("trash").exists());
}

#[test]
fn a_wonderdraft_pack_without_art_is_refused_with_the_reason() {
    let mut f = fixture();
    let source = f.user.parent().unwrap().join("Empty Pack");
    fs::create_dir_all(source.join("sprites/trees")).unwrap();
    f.drop_folder(&source);
    match f.finish() {
        Status::Failed(message) => {
            assert!(
                message.starts_with("Couldn’t import the Wonderdraft pack"),
                "{message}"
            );
            assert!(message.contains("no PNG art"), "{message}");
        }
        other => panic!("unexpected {other:?}"),
    }
    assert!(fs::read_dir(&f.user).unwrap().next().is_none());
}
