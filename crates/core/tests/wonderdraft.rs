//! Importing a Wonderdraft asset pack (issue 602), on a made-up pack laid out like a real one.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use std::fs;
use std::io::Write;
use std::path::Path;

use starscript_core::asset::{
    PackSource, TODO_LICENCE, WonderdraftError, plan_import, read_pack, unzip_pack,
    wonderdraft_pack_id,
};

/// The start of a PNG `width` by `height`: enough for the importer, which reads only the
/// header. The tests' own art, not a real pack's.
fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    bytes.extend([8, 6, 0, 0, 0]);
    bytes
}

fn put(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

/// `assets/Test Pack 1/sprites/…` as a Wonderdraft zip unpacks: two tree sets and one
/// mountain set, one colourable and one with an offset, and a `textures` folder.
fn wonderdraft_pack(root: &Path) -> std::path::PathBuf {
    let pack = root.join("assets/Test Pack 1");
    let sprites = pack.join("sprites");
    for (set, symbols, files) in [
        (
            "trees/Oak Trees",
            r#"{"name": "Oak Trees", "radius": 55, "offset_x": 0, "offset_y": 0, "draw_mode": "sample_color"}"#,
            vec![("oak1.png", 62), ("oak2.png", 65), ("oak10.png", 70)],
        ),
        (
            "trees/Birch Trees (Autumn)",
            r#"{"name": "Birch Trees (Autumn)", "radius": 38, "offset_x": 0, "offset_y": -23, "draw_mode": "normal"}"#,
            vec![("birch1.png", 50)],
        ),
        (
            "mountains/High Mountains",
            r#"{"name": "High Mountains", "radius": 94, "offset_x": 0, "offset_y": 0, "draw_mode": "normal"}"#,
            vec![("mountain1.png", 130)],
        ),
    ] {
        put(
            &sprites.join(set).join(".wonderdraft_symbols"),
            symbols.as_bytes(),
        );
        for (file, width) in files {
            put(&sprites.join(set).join(file), &png(width, 100));
        }
    }
    put(&pack.join("textures/paper.png"), &png(256, 256));
    pack
}

#[test]
fn a_pack_becomes_an_asset_pack_that_loads() {
    let src = tempfile::tempdir().unwrap();
    wonderdraft_pack(src.path());
    let import = plan_import(src.path()).unwrap();
    assert_eq!(import.pack_id, "test-pack-1");
    assert_eq!(import.name, "Test Pack 1");
    assert_eq!(import.files.len(), 5);

    let dest = tempfile::tempdir().unwrap();
    let out = dest.path().join("test-pack-1");
    import.write(&out).unwrap();
    let pack = read_pack(&out, PackSource::User).unwrap();
    assert_eq!(pack.id, "test-pack-1");
    assert_eq!(pack.licence, TODO_LICENCE);
    assert_eq!(pack.assets[0].author, TODO_LICENCE);
    // The day the made-up art was written: today.
    assert!(
        pack.assets[0].modified.starts_with("20"),
        "{}",
        pack.assets[0].modified
    );
    // By folder, then by number: mountains, then the trees, oak2 before oak10.
    let ids: Vec<&str> = pack.assets.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["mountain1", "birch1", "oak1", "oak2", "oak10"]);
    let oak = pack.asset("oak2").unwrap();
    assert_eq!(oak.name, "Oak Trees");
    assert_eq!(oak.category, "trees");
    assert_eq!(oak.variant_group.as_deref(), Some("oak-trees"));
    assert_eq!(oak.anchor, [0.5, 1.0]);
    assert_eq!(oak.width, 65.0);
    assert_eq!(pack.variant_group("oak-trees").count(), 3);
    let birch = pack.asset("birch1").unwrap();
    assert_eq!(birch.variant_group.as_deref(), Some("birch-trees-autumn"));
    // `sample_color` sets take the map's colour; `normal` ones keep the art's.
    assert!(oak.tint_from_fill);
    assert!(!birch.tint_from_fill);
    assert!(!pack.asset("mountain1").unwrap().tint_from_fill);
    assert_eq!(pack.asset("mountain1").unwrap().category, "mountains");
    // The art was copied as it is.
    for asset in &pack.assets {
        assert!(pack.path(&asset.file).is_file(), "{}", asset.file.display());
    }
    assert_eq!(fs::read(pack.path(&oak.file)).unwrap(), png(65, 100));
}

#[test]
fn what_is_not_carried_over_is_warned_about() {
    let src = tempfile::tempdir().unwrap();
    wonderdraft_pack(src.path());
    let warnings = plan_import(src.path()).unwrap().warnings.join("\n");
    assert!(warnings.contains("no licence"), "{warnings}");
    // `sample_color` is carried over as `tint_from_fill`, so it is not warned about.
    assert!(!warnings.contains("Oak Trees"), "{warnings}");
    assert!(
        warnings.contains("`trees/Birch Trees (Autumn)` [0.0, -23.0]"),
        "{warnings}"
    );
    assert!(warnings.contains("`textures` was skipped"), "{warnings}");
}

#[test]
fn the_pack_id_is_known_without_planning_the_import() {
    let src = tempfile::tempdir().unwrap();
    let pack = wonderdraft_pack(src.path());
    for folder in [src.path().to_path_buf(), pack, src.path().join("assets")] {
        assert_eq!(wonderdraft_pack_id(&folder).unwrap(), "test-pack-1");
    }
    let empty = tempfile::tempdir().unwrap();
    assert!(matches!(
        wonderdraft_pack_id(empty.path()),
        Err(WonderdraftError::NotAPack { .. })
    ));
}

#[test]
fn the_pack_folder_or_the_unzipped_folder_above_it_will_do() {
    let src = tempfile::tempdir().unwrap();
    let pack = wonderdraft_pack(src.path());
    let from_root = plan_import(src.path()).unwrap();
    assert_eq!(plan_import(&pack).unwrap(), from_root);
    assert_eq!(plan_import(&src.path().join("assets")).unwrap(), from_root);
}

/// Zips every file under `src` into `zip`, names relative to `src`.
fn zip_dir(src: &Path, zip: &Path) {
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
                .start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(&fs::read(&path).unwrap()).unwrap();
        }
    }
    writer.finish().unwrap();
}

#[test]
fn a_zipped_pack_imports_as_its_folder_does() {
    let src = tempfile::tempdir().unwrap();
    wonderdraft_pack(src.path());
    let from_folder = plan_import(src.path()).unwrap();
    // As Wonderdraft packs ship: `assets/Test Pack 1/sprites/…` in a zip of another name.
    let tmp = tempfile::tempdir().unwrap();
    let zip = tmp.path().join("TestPack1_v2.zip");
    zip_dir(src.path(), &zip);
    let unzipped = unzip_pack(&zip, tmp.path()).unwrap();
    let from_zip = plan_import(&unzipped).unwrap();
    assert_eq!(from_zip.pack_id, from_folder.pack_id);
    assert_eq!(from_zip.name, from_folder.name);
    assert_eq!(from_zip.manifest, from_folder.manifest);
    assert_eq!(from_zip.warnings, from_folder.warnings);
    let targets = |import: &starscript_core::asset::WonderdraftImport| {
        import
            .files
            .iter()
            .map(|(_, to)| to.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(targets(&from_zip), targets(&from_folder));
    for (from, _) in &from_zip.files {
        assert!(from.starts_with(&unzipped), "{}", from.display());
    }
}

#[test]
fn the_same_pack_imports_the_same_way_every_time() {
    let src = tempfile::tempdir().unwrap();
    wonderdraft_pack(src.path());
    assert_eq!(
        plan_import(src.path()).unwrap(),
        plan_import(src.path()).unwrap()
    );
}

#[test]
fn a_set_without_settings_takes_its_folder_name() {
    let src = tempfile::tempdir().unwrap();
    let sprites = src.path().join("Bare/sprites");
    put(&sprites.join("rocks/Grey Rocks/rock.png"), &png(20, 20));
    put(
        &sprites.join("rocks/Grey Rocks/.wonderdraft_symbols"),
        b"not json",
    );
    put(&sprites.join("loose.png"), &[1, 2, 3]);
    let import = plan_import(src.path()).unwrap();
    let dest = tempfile::tempdir().unwrap();
    import.write(&dest.path().join("bare")).unwrap();
    let pack = read_pack(&dest.path().join("bare"), PackSource::User).unwrap();
    let rock = pack.asset("rock").unwrap();
    assert_eq!(
        (rock.name.as_str(), rock.category.as_str()),
        ("Grey Rocks", "rocks")
    );
    // A PNG straight under `sprites` has no category folder, and an unreadable header gets the
    // default width.
    let loose = pack.asset("loose").unwrap();
    assert_eq!((loose.category.as_str(), loose.width), ("sprites", 64.0));
}

#[test]
fn ids_that_clash_are_numbered() {
    let src = tempfile::tempdir().unwrap();
    let sprites = src.path().join("Clash/sprites");
    put(&sprites.join("trees/Oak/tree.png"), &png(10, 10));
    put(&sprites.join("trees/Elm/tree.png"), &png(10, 10));
    let import = plan_import(src.path()).unwrap();
    let dest = tempfile::tempdir().unwrap();
    import.write(&dest.path().join("clash")).unwrap();
    let pack = read_pack(&dest.path().join("clash"), PackSource::User).unwrap();
    let ids: Vec<&str> = pack.assets.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["tree", "tree-2"]);
}

#[test]
fn a_folder_without_a_pack_is_an_error() {
    let src = tempfile::tempdir().unwrap();
    fs::create_dir_all(src.path().join("nothing here")).unwrap();
    assert!(matches!(
        plan_import(src.path()),
        Err(WonderdraftError::NotAPack { .. })
    ));
    let empty = src.path().join("Empty");
    fs::create_dir_all(empty.join("sprites/trees")).unwrap();
    assert!(matches!(
        plan_import(&empty),
        Err(WonderdraftError::NoArt { .. })
    ));
    let bad = src.path().join("!!!");
    put(&bad.join("sprites/a.png"), &png(1, 1));
    assert!(matches!(
        plan_import(&bad),
        Err(WonderdraftError::NoId { .. })
    ));
}

#[test]
fn it_will_not_write_over_a_folder_that_holds_something() {
    let src = tempfile::tempdir().unwrap();
    wonderdraft_pack(src.path());
    let import = plan_import(src.path()).unwrap();
    let dest = tempfile::tempdir().unwrap();
    fs::write(dest.path().join("keep.txt"), "mine").unwrap();
    assert!(matches!(
        import.write(dest.path()),
        Err(WonderdraftError::NotEmpty { .. })
    ));
    assert_eq!(
        fs::read_to_string(dest.path().join("keep.txt")).unwrap(),
        "mine"
    );
    // An empty folder is fine.
    let empty = tempfile::tempdir().unwrap();
    import.write(empty.path()).unwrap();
}

/// A Wonderdraft folder is as untrusted as a pack folder (#637 finding 12): the import must
/// not read or copy a file from outside it through a link.
#[cfg(unix)]
mod links {
    use super::*;
    use std::os::unix::fs::symlink;

    fn refused_as_link(src: &Path) {
        assert!(
            matches!(plan_import(src), Err(WonderdraftError::Link { .. })),
            "{:?}",
            plan_import(src)
        );
    }

    #[test]
    fn a_linked_png_is_refused() {
        let src = tempfile::tempdir().unwrap();
        let pack = wonderdraft_pack(src.path());
        let outside = tempfile::tempdir().unwrap();
        put(&outside.path().join("secret.png"), &png(10, 10));
        symlink(
            outside.path().join("secret.png"),
            pack.join("sprites/trees/Oak Trees/oak3.png"),
        )
        .unwrap();
        refused_as_link(src.path());
    }

    #[test]
    fn a_linked_folder_is_refused_without_walking_it() {
        let src = tempfile::tempdir().unwrap();
        let pack = wonderdraft_pack(src.path());
        // Two links back up: walking them would branch without end.
        let sprites = pack.join("sprites");
        symlink(&sprites, sprites.join("trees/loop-a")).unwrap();
        symlink(&sprites, sprites.join("trees/loop-b")).unwrap();
        refused_as_link(src.path());
    }

    #[test]
    fn a_sprites_folder_elsewhere_is_refused() {
        let src = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let real = wonderdraft_pack(elsewhere.path());
        let pack = src.path().join("Linked Pack");
        fs::create_dir(&pack).unwrap();
        symlink(real.join("sprites"), pack.join("sprites")).unwrap();
        refused_as_link(&pack);
    }

    #[test]
    fn a_linked_settings_file_is_refused() {
        let src = tempfile::tempdir().unwrap();
        let pack = wonderdraft_pack(src.path());
        let outside = tempfile::tempdir().unwrap();
        put(&outside.path().join("x"), b"{}");
        let symbols = pack.join("sprites/mountains/High Mountains/.wonderdraft_symbols");
        fs::remove_file(&symbols).unwrap();
        symlink(outside.path().join("x"), &symbols).unwrap();
        refused_as_link(src.path());
    }

    #[test]
    fn a_png_swapped_for_a_link_after_planning_is_not_copied() {
        let src = tempfile::tempdir().unwrap();
        let pack = wonderdraft_pack(src.path());
        let import = plan_import(src.path()).unwrap();
        let outside = tempfile::tempdir().unwrap();
        put(&outside.path().join("secret.png"), &png(10, 10));
        let oak = pack.join("sprites/trees/Oak Trees/oak1.png");
        fs::remove_file(&oak).unwrap();
        symlink(outside.path().join("secret.png"), &oak).unwrap();
        let dest = tempfile::tempdir().unwrap();
        assert!(matches!(
            import.write(dest.path()),
            Err(WonderdraftError::Link { .. })
        ));
    }
}
