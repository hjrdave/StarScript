//! Adding a pack folder to the library: an Asset pack is installed as it is, and a Wonderdraft
//! pack (a folder with no `pack.toml` that holds a `sprites` folder, issue 602) is imported
//! first. The importer writes it as an Asset pack in a [`StagingDir`], its Silhouettes are made
//! there by the caller (drawing them needs `render`), and that folder is then installed like any
//! other. What the importer could not carry over, such as the license, comes back as warnings.
//!
//! Importing a Wonderdraft pack that is already installed replaces it when the caller passes a
//! Trash ([`PackLibrary::installed_import`] says when to ask the user first): the fresh import
//! goes in under the same id, so Stamps keep finding their Assets.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use thiserror::Error;

use super::{
    InstallError, InstallProgress, PACK_MANIFEST, Pack, PackLibrary, PackRoots, TrashError,
    WonderdraftError, WonderdraftImport, plan_import, wonderdraft_pack_id,
};

/// What [`PackLibrary::add_pack`] is doing, as it reports its progress.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AddStep {
    /// Turning a Wonderdraft pack into an Asset pack.
    Importing,
    /// Making an imported pack's Silhouettes; the progress counts Assets.
    Silhouettes,
    /// Copying the pack into the user packs folder; the progress counts bytes.
    Copying,
}

/// A pack [`PackLibrary::add_pack`] added.
#[derive(Clone, PartialEq, Debug)]
pub struct AddedPack {
    /// The installed pack.
    pub pack: Pack,
    /// For an imported Wonderdraft pack, what the importer could not carry over.
    pub warnings: Option<Vec<String>>,
    /// Whether it replaced an installed copy.
    pub replaced: bool,
}

/// Why [`PackLibrary::add_pack`] did not add a pack.
#[derive(Debug, Error)]
pub enum AddPackError {
    /// The folder is a Wonderdraft pack and importing it failed.
    #[error("couldn't import the Wonderdraft pack: {0}")]
    Import(ImportError),
    /// The folder is taken for an Asset pack and installing it failed.
    #[error("couldn't add the pack: {0}")]
    Install(InstallError),
}

/// Why importing a Wonderdraft pack failed.
#[derive(Debug, Error)]
pub enum ImportError {
    /// The importer could not read or write the pack.
    #[error(transparent)]
    Wonderdraft(#[from] WonderdraftError),
    /// The imported pack could not be installed.
    #[error(transparent)]
    Install(#[from] InstallError),
    /// The temporary folder to import into could not be made.
    #[error(transparent)]
    Staging(std::io::Error),
    /// The caller could not make the imported pack's Silhouettes.
    #[error("its Silhouettes could not be made: {0}")]
    Silhouettes(Box<dyn std::error::Error + Send + Sync>),
}

/// What makes an imported pack's Silhouettes: called with the pack folder and a closure to call
/// once per Asset done. Drawing Silhouettes needs `render`, so the caller supplies it.
pub type MakeSilhouettes<'a> =
    &'a mut dyn FnMut(
        &Path,
        &mut dyn FnMut(),
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>>;

/// What moves an installed pack's folder to the Trash when it is replaced.
pub type TrashPack<'a> = &'a dyn Fn(&Path) -> Result<(), TrashError>;

impl PackLibrary {
    /// Adds the folder `source`: imports it first if it is a Wonderdraft pack, with
    /// `silhouettes` making its Silhouettes, and installs it as it is otherwise. With `replace`,
    /// an installed copy of an imported pack is replaced and its folder handed to `replace`.
    /// `progress` is called as the work advances.
    pub fn add_pack(
        &mut self,
        source: &Path,
        roots: &PackRoots,
        replace: Option<TrashPack<'_>>,
        silhouettes: MakeSilhouettes<'_>,
        mut progress: impl FnMut(AddStep, Option<InstallProgress>),
    ) -> Result<AddedPack, AddPackError> {
        match wonderdraft_plan(source) {
            Some(plan) => {
                progress(AddStep::Importing, None);
                let plan = plan.map_err(|err| AddPackError::Import(err.into()))?;
                let replaced = replace.is_some() && self.pack(&plan.pack_id).is_some();
                self.import(&plan, roots, replace, silhouettes, progress)
                    .map(|pack| AddedPack {
                        pack,
                        warnings: Some(plan.warnings.clone()),
                        replaced,
                    })
                    .map_err(AddPackError::Import)
            }
            None => self
                .install_pack(source, roots, |copied| {
                    progress(AddStep::Copying, Some(copied));
                })
                .map(|pack| AddedPack {
                    pack,
                    warnings: None,
                    replaced: false,
                })
                .map_err(AddPackError::Install),
        }
    }

    /// The id of the Wonderdraft pack in `source` if that pack is installed and adding `source`
    /// again would replace it: the app asks first. `None` for an Asset pack folder, a pack that
    /// is not installed, or one built into the app (which is refused as a duplicate instead).
    pub fn installed_import(&self, source: &Path, roots: &PackRoots) -> Option<String> {
        if !source.is_dir() || source.join(PACK_MANIFEST).is_file() {
            return None;
        }
        let id = wonderdraft_pack_id(source).ok()?;
        self.can_delete(&id, roots).then_some(id)
    }

    /// Writes `plan` to a temporary folder, makes its Silhouettes there, and installs it, in
    /// place of an installed copy with `replace`.
    fn import(
        &mut self,
        plan: &WonderdraftImport,
        roots: &PackRoots,
        replace: Option<TrashPack<'_>>,
        silhouettes: MakeSilhouettes<'_>,
        mut progress: impl FnMut(AddStep, Option<InstallProgress>),
    ) -> Result<Pack, ImportError> {
        // Refuse a pack that is already in before doing the work, unless it is to be replaced.
        if replace.is_none()
            && let Some(existing) = self.pack(&plan.pack_id)
        {
            return Err(InstallError::DuplicateId {
                id: plan.pack_id.clone(),
                existing: existing.dir.clone(),
            }
            .into());
        }
        let staging = StagingDir::new(&plan.pack_id).map_err(ImportError::Staging)?;
        plan.write(staging.path())?;
        let total = plan.files.len() as u64;
        let mut done = 0;
        progress(
            AddStep::Silhouettes,
            Some(InstallProgress { copied: 0, total }),
        );
        silhouettes(staging.path(), &mut || {
            done += 1;
            progress(
                AddStep::Silhouettes,
                Some(InstallProgress {
                    copied: done,
                    total,
                }),
            );
        })
        .map_err(ImportError::Silhouettes)?;
        let copying = |copied| progress(AddStep::Copying, Some(copied));
        Ok(match replace {
            Some(trash) => self.replace_pack(staging.path(), roots, trash, copying),
            None => self.install_pack(staging.path(), roots, copying),
        }?)
    }
}

/// The import of `source` if it is a Wonderdraft pack rather than an Asset pack: it has no
/// `pack.toml`, and holds a `sprites` folder or a folder that does. `None` for any other folder,
/// which is installed (or refused) as an Asset pack.
fn wonderdraft_plan(source: &Path) -> Option<Result<WonderdraftImport, WonderdraftError>> {
    if !source.is_dir() || source.join(PACK_MANIFEST).is_file() {
        return None;
    }
    match plan_import(source) {
        Err(WonderdraftError::NotAPack { .. }) => None,
        plan => Some(plan),
    }
}

/// A temporary folder a pack is written or unpacked to before it is installed, removed when
/// dropped. It is outside the user packs folder, so a half-written pack is never loaded. Each
/// one gets its own folder, so two imports of the same pack at once don't share one.
#[derive(Debug)]
pub struct StagingDir(PathBuf);

/// Numbers this process's staging folders.
static NEXT_STAGING: AtomicU64 = AtomicU64::new(0);

impl StagingDir {
    /// A new, empty staging folder in the system temporary folder, named after `label`.
    pub fn new(label: &str) -> std::io::Result<Self> {
        Self::in_dir(&std::env::temp_dir(), label)
    }

    /// A staging folder in `parent`: `starscript-import-<process>-<n>-<label>`.
    fn in_dir(parent: &Path, label: &str) -> std::io::Result<Self> {
        let n = NEXT_STAGING.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(
            "starscript-import-{}-{n}-{label}",
            std::process::id()
        ));
        // Left over from an import that was cut short.
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    /// The folder.
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for StagingDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_folder_without_a_manifest_is_taken_for_a_wonderdraft_pack() {
        let dir = tempfile::tempdir().unwrap();
        // An Asset pack, even one that also has a `sprites` folder, is installed as it is.
        let pack = dir.path().join("asset-pack");
        std::fs::create_dir_all(pack.join("sprites/trees")).unwrap();
        std::fs::write(pack.join(PACK_MANIFEST), "").unwrap();
        assert!(wonderdraft_plan(&pack).is_none());
        // A folder that is neither is left to the install to refuse.
        let other = dir.path().join("other");
        std::fs::create_dir_all(&other).unwrap();
        assert!(wonderdraft_plan(&other).is_none());
        assert!(wonderdraft_plan(&dir.path().join("missing")).is_none());
        // A Wonderdraft pack is imported, and its errors are the importer's.
        let wonderdraft = dir.path().join("Wonderdraft Pack");
        std::fs::create_dir_all(wonderdraft.join("sprites/trees")).unwrap();
        assert!(matches!(
            wonderdraft_plan(&wonderdraft),
            Some(Err(WonderdraftError::NoArt { .. }))
        ));
    }

    #[test]
    fn two_stagings_of_one_pack_get_their_own_folders() {
        let dir = tempfile::tempdir().unwrap();
        let first = StagingDir::in_dir(dir.path(), "lapis").unwrap();
        let second = StagingDir::in_dir(dir.path(), "lapis").unwrap();
        assert_ne!(first.path(), second.path());
        std::fs::write(first.path().join("art.png"), "").unwrap();
        drop(second);
        // Dropping one leaves the other's files alone.
        assert!(first.path().join("art.png").is_file());
        let path = first.path().to_path_buf();
        drop(first);
        assert!(!path.exists());
    }
}
