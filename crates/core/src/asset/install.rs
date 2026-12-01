//! Where packs live on disk. This is the one place that knows the install layout, so
//! packaging and the app agree on it.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The manifest file inside every pack folder.
pub const PACK_MANIFEST: &str = "pack.toml";

/// Overrides [`assets_dir`] when set and non-empty.
const ASSETS_DIR_ENV: &str = "SSMAP_ASSETS_DIR";

/// The application name the per-user data folder is derived from.
const APP_NAME: &str = "StarScript Map Maker";

/// The read-only folder of built-in packs and bundled fonts.
///
/// The first of these that exists, else the last:
///
/// 1. [`ASSETS_DIR_ENV`].
/// 2. `assets/` beside the executable (the Windows installer and portable builds).
/// 3. `../Resources/assets/` from the executable (a macOS app bundle).
/// 4. `../lib/starscript-map-maker/assets/` from the executable (Linux `.deb` and AppImage).
/// 5. The repository's `assets/`, for development builds, and for a release build only while
///    the executable is inside the repository (`cargo run --release`). A packaged binary never
///    looks there: the path is the build machine's, which another user may be able to create.
pub fn assets_dir() -> PathBuf {
    let exe = std::env::current_exe().ok();
    resolve_assets_dir(
        std::env::var_os(ASSETS_DIR_ENV),
        exe.as_deref(),
        Path::is_dir,
    )
}

/// The folder holding one folder per built-in pack.
pub(crate) fn built_in_packs_dir() -> PathBuf {
    assets_dir().join("packs")
}

/// The per-user packs folder, such as `~/.local/share/starscriptmapmaker/packs` on Linux.
/// Unsupported in v1, but packs there load. `None` when the platform reports no home folder.
pub(crate) fn user_packs_dir() -> Option<PathBuf> {
    user_data_dir().map(|dir| dir.join("packs"))
}

/// The per-user data folder, which holds the user packs and templates.
pub(crate) fn user_data_dir() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", APP_NAME).map(|dirs| dirs.data_dir().to_path_buf())
}

fn resolve_assets_dir(
    env: Option<OsString>,
    exe: Option<&Path>,
    exists: impl Fn(&Path) -> bool,
) -> PathBuf {
    if let Some(dir) = env.filter(|dir| !dir.is_empty()) {
        return PathBuf::from(dir);
    }
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let development = workspace.join("assets");
    let beside_exe: Vec<PathBuf> = exe
        .and_then(Path::parent)
        .into_iter()
        .flat_map(|bin| {
            [
                bin.join("assets"),
                bin.join("../Resources/assets"),
                bin.join("../lib/starscript-map-maker/assets"),
            ]
        })
        .collect();
    if !uses_repo_assets(cfg!(debug_assertions), exe, &workspace) {
        let first = beside_exe.first().cloned().unwrap_or_default();
        return beside_exe
            .into_iter()
            .find(|dir| exists(dir))
            .unwrap_or(first);
    }
    beside_exe
        .into_iter()
        .chain(std::iter::once(development.clone()))
        .find(|dir| exists(dir))
        .unwrap_or(development)
}

/// Whether the repository's `assets/` may be used: in a debug build, or when the executable
/// sits inside the repository at `workspace`.
fn uses_repo_assets(debug: bool, exe: Option<&Path>, workspace: &Path) -> bool {
    debug
        || exe.is_some_and(|exe| {
            let canonical = |path: &Path| std::fs::canonicalize(path).ok();
            matches!(
                (canonical(exe), canonical(workspace)),
                (Some(exe), Some(workspace)) if exe.starts_with(&workspace)
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_environment_wins() {
        let dir = resolve_assets_dir(Some("/opt/packs".into()), None, |_| true);
        assert_eq!(dir, PathBuf::from("/opt/packs"));
    }

    #[test]
    fn an_empty_environment_value_is_ignored() {
        let exe = Path::new("/app/bin/ssmap");
        let dir = resolve_assets_dir(Some("".into()), Some(exe), |_| true);
        assert_eq!(dir, PathBuf::from("/app/bin/assets"));
    }

    #[test]
    fn a_mac_bundle_uses_its_resources() {
        let exe = Path::new("/Applications/S.app/Contents/MacOS/s");
        let dir = resolve_assets_dir(None, Some(exe), |dir| dir.ends_with("Resources/assets"));
        assert_eq!(
            dir,
            PathBuf::from("/Applications/S.app/Contents/MacOS/../Resources/assets")
        );
    }

    #[test]
    fn a_release_build_uses_the_repo_only_from_inside_it() {
        let repo = tempfile::tempdir().unwrap();
        let exe = repo.path().join("target/release/ssmap");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, "").unwrap();
        assert!(uses_repo_assets(false, Some(&exe), repo.path()));

        let elsewhere = tempfile::tempdir().unwrap();
        let installed = elsewhere.path().join("ssmap");
        std::fs::write(&installed, "").unwrap();
        assert!(!uses_repo_assets(false, Some(&installed), repo.path()));
        assert!(!uses_repo_assets(false, None, repo.path()));
        // A workspace that doesn't exist on this machine, as on a user's, is never used.
        assert!(!uses_repo_assets(
            false,
            Some(&installed),
            &repo.path().join("missing")
        ));
        assert!(uses_repo_assets(true, Some(&installed), repo.path()));
    }

    #[test]
    fn development_builds_fall_back_to_the_repo() {
        let exe = Path::new("/repo/target/debug/ssmap");
        let dir = resolve_assets_dir(None, Some(exe), |_| false);
        assert!(dir.ends_with("../../assets"), "{}", dir.display());
        assert!(dir.join("README.md").is_file(), "{}", dir.display());
    }
}
