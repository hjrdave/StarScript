//! The `import-wonderdraft` tool (issue 602), run on a made-up pack laid out like a real one.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use starscript_core::asset::{PackSource, TODO_LICENSE, read_pack};

/// A `size`-pixel square ring of ink: the tests' own art, not a real pack's.
fn ring(path: &Path, size: u32) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut pixels = Vec::new();
    for y in 0..size {
        for x in 0..size {
            let edge = x == 0 || y == 0 || x == size - 1 || y == size - 1;
            pixels.extend([0, 0, 0, if edge { 255 } else { 0 }]);
        }
    }
    image::save_buffer(path, &pixels, size, size, image::ExtendedColorType::Rgba8).unwrap();
}

/// `assets/Test Pack 1/sprites/trees/Oak Trees/` with two oaks, as a Wonderdraft zip unpacks.
fn wonderdraft_pack(root: &Path) -> std::path::PathBuf {
    let set = root.join("assets/Test Pack 1/sprites/trees/Oak Trees");
    ring(&set.join("oak1.png"), 12);
    ring(&set.join("oak2.png"), 16);
    fs::write(
        set.join(".wonderdraft_symbols"),
        r#"{"name": "Oak Trees", "radius": 55, "offset_x": 0, "offset_y": 0, "draw_mode": "normal"}"#,
    )
    .unwrap();
    root.join("assets")
}

fn import(args: &[&Path], flags: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_import-wonderdraft"))
        .args(args)
        .args(flags)
        .output()
        .unwrap()
}

#[test]
fn imports_the_pack_with_its_silhouettes() {
    let dir = tempfile::tempdir().unwrap();
    let src = wonderdraft_pack(dir.path());
    let dest = dir.path().join("test-pack-1");
    let out = import(&[&src, &dest], &[]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stdout}\n{stderr}");

    let pack = read_pack(&dest, PackSource::User).unwrap();
    assert_eq!(pack.license, TODO_LICENSE);
    assert_eq!(pack.assets.len(), 2);
    for asset in &pack.assets {
        let silhouette = asset
            .silhouette
            .as_ref()
            .expect("every Asset has a Silhouette");
        let mask = image::open(dest.join(silhouette)).unwrap();
        assert_eq!(mask.width(), asset.width as u32, "{}", asset.id);
    }
    assert!(stdout.contains("2 Assets"), "{stdout}");
    assert!(
        stderr.contains("warning:") && stderr.contains(TODO_LICENSE),
        "{stderr}"
    );
}

#[test]
fn no_silhouettes_leaves_them_out() {
    let dir = tempfile::tempdir().unwrap();
    let src = wonderdraft_pack(dir.path());
    let dest = dir.path().join("out");
    assert!(
        import(&[&src, &dest], &["--no-silhouettes"])
            .status
            .success()
    );
    let pack = read_pack(&dest, PackSource::User).unwrap();
    assert!(pack.assets.iter().all(|asset| asset.silhouette.is_none()));
    assert!(!dest.join("silhouettes").exists());
}

#[test]
fn refuses_a_folder_that_is_not_empty_and_a_missing_argument() {
    let dir = tempfile::tempdir().unwrap();
    let src = wonderdraft_pack(dir.path());
    let dest = dir.path().join("out");
    fs::create_dir_all(&dest).unwrap();
    fs::write(dest.join("keep.txt"), "mine").unwrap();
    let out = import(&[&src, &dest], &[]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("not empty"));
    assert_eq!(fs::read_to_string(dest.join("keep.txt")).unwrap(), "mine");

    let out = import(&[&src], &[]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("usage:"));
}
