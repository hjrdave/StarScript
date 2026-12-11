//! Unpacking Asset packs shared as `.zip` files (issue 870): a zipped pack installs as its
//! folder does, and a zip that could write outside its folder is refused whole.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use starscript_core::asset::{PackLibrary, PackRoots, UnzipError, unzip_pack};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

fn test_pack() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/packs/test-pack")
}

/// Zips every file under `src` into `zip`, with `prefix` in front of each name.
fn zip_dir(src: &Path, prefix: &str, zip: &Path) {
    let mut writer = ZipWriter::new(File::create(zip).unwrap());
    add_dir(&mut writer, src, src, prefix);
    writer.finish().unwrap();
}

fn add_dir(writer: &mut ZipWriter<File>, root: &Path, dir: &Path, prefix: &str) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            add_dir(writer, root, &path, prefix);
            continue;
        }
        let name = path.strip_prefix(root).unwrap().to_string_lossy();
        writer
            .start_file(format!("{prefix}{name}"), SimpleFileOptions::default())
            .unwrap();
        writer.write_all(&fs::read(&path).unwrap()).unwrap();
    }
}

/// A zip holding the entries written by `build`.
fn zip_with(dir: &Path, build: impl FnOnce(&mut ZipWriter<File>)) -> PathBuf {
    let path = dir.join("Bad Pack.zip");
    let mut writer = ZipWriter::new(File::create(&path).unwrap());
    build(&mut writer);
    writer.finish().unwrap();
    path
}

fn file(writer: &mut ZipWriter<File>, name: &str) {
    writer
        .start_file(name, SimpleFileOptions::default())
        .unwrap();
    writer.write_all(b"x").unwrap();
}

/// Every file under `dir`, relative to it, with its bytes.
fn tree(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    collect(dir, dir, &mut out);
    out.sort();
    out
}

fn collect(root: &Path, dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect(root, &path, out);
        } else {
            let relative = path.strip_prefix(root).unwrap().to_owned();
            out.push((relative, fs::read(&path).unwrap()));
        }
    }
}

fn install(source: &Path, user: &Path) -> starscript_core::asset::Pack {
    let empty = tempfile::tempdir().unwrap();
    let roots = PackRoots {
        built_in: empty.path().join("builtin"),
        user: Some(user.to_owned()),
    };
    let (mut library, _) = PackLibrary::load(&roots);
    library.install_pack(source, &roots, |_| {}).unwrap()
}

#[test]
fn a_zipped_pack_installs_as_its_folder_does() {
    let tmp = tempfile::tempdir().unwrap();
    // Zipped as packs usually are: one folder holding the pack.
    let zip = tmp.path().join("test-pack.zip");
    zip_dir(&test_pack(), "test-pack/", &zip);
    let staging = tmp.path().join("staging");
    fs::create_dir(&staging).unwrap();
    let folder = unzip_pack(&zip, &staging).unwrap();
    assert_eq!(folder, staging.join("test-pack/test-pack"));

    let from_zip = install(&folder, &tmp.path().join("user-zip"));
    let from_folder = install(&test_pack(), &tmp.path().join("user-folder"));
    assert_eq!(from_zip.id, from_folder.id);
    assert_eq!(from_zip.assets, from_folder.assets);
    assert_eq!(from_zip.textures, from_folder.textures);
    assert_eq!(tree(&from_zip.dir), tree(&from_folder.dir));
}

#[test]
fn a_pack_zipped_without_its_folder_unpacks_into_one_named_after_the_zip() {
    let tmp = tempfile::tempdir().unwrap();
    let zip = tmp.path().join("Test Pack.zip");
    zip_dir(&test_pack(), "", &zip);
    let folder = unzip_pack(&zip, tmp.path()).unwrap();
    assert_eq!(folder, tmp.path().join("Test Pack"));
    assert!(folder.join("pack.toml").is_file());
}

#[test]
fn macos_metadata_is_left_out() {
    let tmp = tempfile::tempdir().unwrap();
    let zip = zip_with(tmp.path(), |w| {
        file(w, "pack/a.txt");
        file(w, "__MACOSX/pack/._a.txt");
    });
    let folder = unzip_pack(&zip, tmp.path()).unwrap();
    assert!(folder.join("pack/a.txt").is_file());
    assert!(!folder.join("__MACOSX").exists());
}

#[test]
fn a_zip_that_points_outside_itself_is_refused_and_writes_nothing() {
    for name in ["../evil.txt", "pack/../../evil.txt", "/tmp/evil.txt"] {
        let tmp = tempfile::tempdir().unwrap();
        let into = tmp.path().join("into");
        fs::create_dir(&into).unwrap();
        let zip = zip_with(tmp.path(), |w| {
            file(w, "pack/pack.toml");
            file(w, name);
        });
        assert!(
            matches!(unzip_pack(&zip, &into), Err(UnzipError::UnsafePath(_))),
            "{name}"
        );
        assert_eq!(fs::read_dir(&into).unwrap().count(), 0, "{name}");
        assert!(!tmp.path().join("evil.txt").exists());
    }
}

#[test]
fn a_zip_holding_a_link_is_refused_and_writes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let into = tmp.path().join("into");
    fs::create_dir(&into).unwrap();
    let zip = zip_with(tmp.path(), |w| {
        file(w, "pack/pack.toml");
        w.add_symlink("pack/art", "/etc", SimpleFileOptions::default())
            .unwrap();
    });
    assert!(matches!(unzip_pack(&zip, &into), Err(UnzipError::Link(_))));
    assert_eq!(fs::read_dir(&into).unwrap().count(), 0);
}

#[test]
fn a_file_that_is_not_a_zip_is_unreadable() {
    let tmp = tempfile::tempdir().unwrap();
    let zip = tmp.path().join("Pack.zip");
    fs::write(&zip, "not a zip").unwrap();
    let into = tmp.path().join("into");
    fs::create_dir(&into).unwrap();
    assert!(matches!(
        unzip_pack(&zip, &into),
        Err(UnzipError::Unreadable { .. })
    ));
    assert_eq!(fs::read_dir(&into).unwrap().count(), 0);
}
