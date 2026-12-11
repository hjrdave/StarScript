//! Adding a pack folder with `PackLibrary::add_pack`: Asset packs install as they are, and
//! Wonderdraft packs are imported, given Silhouettes and installed, or replace their old copy.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};

use starscript_core::asset::{
    AddPackError, AddStep, ImportError, InstallError, PackLibrary, PackRoots, TrashError,
};

fn put(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

/// The start of a PNG `width` by 100: enough for the importer, which reads only the header.
fn png(width: u32) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    bytes.extend(width.to_be_bytes());
    bytes.extend(100u32.to_be_bytes());
    bytes.extend([8, 6, 0, 0, 0]);
    bytes
}

/// An Asset pack with one Asset, in `dir`.
fn asset_pack(dir: &Path, id: &str) {
    let manifest = format!(
        "[pack]\nid = \"{id}\"\nname = \"Pack {id}\"\nlicense = \"CC0-1.0\"\ncredits = \"Test credits\"\n\
         modified = \"2026-01-01\"\nauthor = \"A\"\n\n[[asset]]\nid = \"one\"\nname = \"One\"\n\
         category = \"c\"\nfile = \"art/one.svg\"\nanchor = [0.5, 0.5]\nwidth = 8\n"
    );
    put(&dir.join("pack.toml"), manifest.as_bytes());
    put(&dir.join("art/one.svg"), b"<svg/>");
}

/// A Wonderdraft pack `Test Pack` with two tree sprites, in `root`.
fn wonderdraft_pack(root: &Path) -> PathBuf {
    let pack = root.join("Test Pack");
    let set = pack.join("sprites/trees/Oak Trees");
    put(
        &set.join(".wonderdraft_symbols"),
        br#"{"name": "Oak Trees", "radius": 55, "offset_x": 0, "offset_y": 0, "draw_mode": "normal"}"#,
    );
    put(&set.join("oak1.png"), &png(62));
    put(&set.join("oak2.png"), &png(65));
    pack
}

struct Setup {
    tmp: tempfile::TempDir,
    roots: PackRoots,
}

fn setup() -> (Setup, PackLibrary) {
    let tmp = tempfile::tempdir().unwrap();
    let built_in = tmp.path().join("builtin");
    asset_pack(&built_in.join("core"), "core");
    let roots = PackRoots {
        built_in,
        user: Some(tmp.path().join("user")),
    };
    let (library, problems) = PackLibrary::load(&roots);
    assert_eq!(problems, []);
    (Setup { tmp, roots }, library)
}

/// Silhouettes that are only counted, one per Asset.
fn count_silhouettes(
    made: &RefCell<Vec<PathBuf>>,
) -> impl FnMut(&Path, &mut dyn FnMut()) -> Result<(), TrashError> + '_ {
    move |dir, done| {
        let manifest = fs::read_to_string(dir.join("pack.toml")).unwrap();
        for _ in 0..manifest.matches("[[asset]]").count() {
            made.borrow_mut().push(dir.to_path_buf());
            done();
        }
        Ok(())
    }
}

#[test]
fn an_asset_pack_is_installed_as_it_is() {
    let (s, mut library) = setup();
    let incoming = s.tmp.path().join("incoming");
    asset_pack(&incoming, "mine");
    let made = RefCell::new(Vec::new());
    let steps = RefCell::new(Vec::new());
    let added = library
        .add_pack(
            &incoming,
            &s.roots,
            None,
            &mut count_silhouettes(&made),
            |step, _| steps.borrow_mut().push(step),
        )
        .unwrap();
    assert_eq!(added.pack.id, "mine");
    assert_eq!(added.warnings, None);
    assert!(!added.replaced);
    assert!(
        made.borrow().is_empty(),
        "an Asset pack has its Silhouettes"
    );
    assert!(steps.borrow().iter().all(|&step| step == AddStep::Copying));
    assert!(
        s.roots
            .user
            .as_ref()
            .unwrap()
            .join("mine/pack.toml")
            .is_file()
    );
    assert!(library.pack("mine").is_some());
    assert_eq!(library.installed_import(&incoming, &s.roots), None);
}

#[test]
fn a_wonderdraft_pack_is_imported_with_silhouettes_and_installed() {
    let (s, mut library) = setup();
    let source = wonderdraft_pack(s.tmp.path());
    assert_eq!(library.installed_import(&source, &s.roots), None);
    let made = RefCell::new(Vec::new());
    let steps = RefCell::new(Vec::new());
    let added = library
        .add_pack(
            &source,
            &s.roots,
            None,
            &mut count_silhouettes(&made),
            |step, progress| steps.borrow_mut().push((step, progress.map(|p| p.copied))),
        )
        .unwrap();
    assert_eq!(added.pack.id, "test-pack");
    assert_eq!(added.pack.asset_count(), 2);
    assert!(!added.replaced);
    let warnings = added.warnings.unwrap().join("\n");
    assert!(warnings.contains("no license"), "{warnings}");
    // The Silhouettes are made in a staging folder, which is gone once the pack is in.
    let made = made.into_inner();
    assert_eq!(made.len(), 2);
    assert!(!made[0].exists());
    let steps = steps.into_inner();
    assert_eq!(steps[0], (AddStep::Importing, None));
    assert!(steps.contains(&(AddStep::Silhouettes, Some(2))));
    assert_eq!(steps.last().unwrap().0, AddStep::Copying);
    assert!(
        s.roots
            .user
            .as_ref()
            .unwrap()
            .join("test-pack/pack.toml")
            .is_file()
    );
    // Adding it again asks first, and is refused without a Trash.
    assert_eq!(
        library.installed_import(&source, &s.roots).as_deref(),
        Some("test-pack")
    );
    let again = library.add_pack(&source, &s.roots, None, &mut |_, _| Ok(()), |_, _| {});
    assert!(matches!(
        again,
        Err(AddPackError::Import(ImportError::Install(
            InstallError::DuplicateId { .. }
        )))
    ));
}

#[test]
fn importing_again_with_a_trash_replaces_the_old_copy() {
    let (s, mut library) = setup();
    let source = wonderdraft_pack(s.tmp.path());
    library
        .add_pack(&source, &s.roots, None, &mut |_, _| Ok(()), |_, _| {})
        .unwrap();
    let user = s.roots.user.clone().unwrap();
    put(&user.join("test-pack/notes.txt"), b"old");
    let trashed = RefCell::new(Vec::new());
    let trash = |dir: &Path| -> Result<(), TrashError> {
        trashed.borrow_mut().push(dir.to_path_buf());
        fs::remove_dir_all(dir)?;
        Ok(())
    };
    let added = library
        .add_pack(
            &source,
            &s.roots,
            Some(&trash),
            &mut |_, _| Ok(()),
            |_, _| {},
        )
        .unwrap();
    assert!(added.replaced);
    assert_eq!(trashed.into_inner(), [user.join("test-pack")]);
    assert!(user.join("test-pack/pack.toml").is_file());
    assert!(!user.join("test-pack/notes.txt").exists());
}

#[test]
fn a_failed_silhouette_step_installs_nothing() {
    let (s, mut library) = setup();
    let source = wonderdraft_pack(s.tmp.path());
    let result = library.add_pack(
        &source,
        &s.roots,
        None,
        &mut |_, _| Err("no GPU".into()),
        |_, _| {},
    );
    let err = result.unwrap_err();
    assert!(matches!(
        err,
        AddPackError::Import(ImportError::Silhouettes(_))
    ));
    assert_eq!(
        err.to_string(),
        "couldn't import the Wonderdraft pack: its Silhouettes could not be made: no GPU"
    );
    assert!(library.pack("test-pack").is_none());
    assert!(!s.roots.user.unwrap().join("test-pack").exists());
}

#[test]
fn a_folder_that_is_no_pack_is_refused_as_an_asset_pack() {
    let (s, mut library) = setup();
    let empty = s.tmp.path().join("empty");
    fs::create_dir_all(&empty).unwrap();
    let result = library.add_pack(&empty, &s.roots, None, &mut |_, _| Ok(()), |_, _| {});
    assert!(matches!(
        result,
        Err(AddPackError::Install(InstallError::MissingManifest(_)))
    ));
}
