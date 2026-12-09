//! Managing installed packs: installing a pack folder, replacing or deleting a user pack,
//! editing a user pack's license, author and credits, and counting how many Stamps in a Map
//! use a pack. Built-in packs are protected here, not only in the UI.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::map::Map;
use crate::node::{Node, ObjectKind};

use super::install::PACK_MANIFEST;
use super::library::{PackLibrary, PackRoots};
use super::manifest::{ManifestErrors, parse_manifest, read_pack};
use super::{AssetRef, Pack, PackSource, TODO_LICENSE};

/// Why a pack could not be installed.
#[derive(Debug, Error)]
pub enum InstallError {
    /// The platform reports no per-user packs folder.
    #[error("this system has no folder for user packs")]
    NoUserFolder,
    /// The chosen path is not a folder. A zip is unpacked first, with [`unzip_pack`].
    ///
    /// [`unzip_pack`]: super::unzip_pack
    #[error("{} is not a pack folder or a .zip file", .0.display())]
    UnsupportedFormat(PathBuf),
    /// The folder has no `pack.toml`.
    #[error("{} has no {PACK_MANIFEST}", .0.display())]
    MissingManifest(PathBuf),
    /// The manifest is invalid, or names files that are missing.
    #[error("invalid pack: {0}")]
    InvalidManifest(ManifestErrors),
    /// A loaded pack already uses this id.
    #[error("a pack named `{id}` is already installed ({})", existing.display())]
    DuplicateId {
        /// The id the pack has.
        id: String,
        /// The folder of the pack that already uses it.
        existing: PathBuf,
    },
    /// The pack's files are bigger than [`MAX_PACK_BYTES`] in all.
    #[error("the pack is {bytes} bytes; the most a pack can be is {MAX_PACK_BYTES}")]
    TooLarge {
        /// The size of the files the pack would copy.
        bytes: u64,
    },
    /// The pack folder holds more than [`MAX_PACK_FILES`] files to copy.
    #[error("the pack has more than {MAX_PACK_FILES} files")]
    TooManyFiles,
    /// The pack to replace is built in, or lives outside the user packs folder.
    #[error("`{0}` is built into the app and cannot be replaced")]
    BuiltIn(String),
    /// Moving the pack being replaced to the Trash failed. It is still installed, unchanged.
    #[error("cannot move the installed pack to the Trash: {0}")]
    Trash(TrashError),
    /// Copying failed. Nothing is left half-installed.
    #[error("cannot install the pack: {0}")]
    Io(#[from] std::io::Error),
}

/// The most bytes an installed pack may copy, so picking the wrong folder can't fill the disk.
pub const MAX_PACK_BYTES: u64 = 1 << 30;
/// The most files an installed pack may copy.
pub const MAX_PACK_FILES: usize = 10_000;

/// Progress of an install, in bytes of pack files copied.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct InstallProgress {
    /// The bytes copied so far.
    pub copied: u64,
    /// The bytes to copy in all.
    pub total: u64,
}

/// Why a pack could not be deleted.
#[derive(Debug, Error)]
pub enum DeleteError {
    /// No loaded pack has this id.
    #[error("no pack named `{0}` is installed")]
    NotFound(String),
    /// The pack ships with the app (or lives outside the user packs folder).
    #[error("`{0}` is built into the app and cannot be deleted")]
    BuiltIn(String),
    /// Moving the pack to the Trash failed.
    #[error("cannot move the pack to the Trash: {0}")]
    Trash(TrashError),
}

/// Why a pack's details could not be edited. The pack is left as it was.
#[derive(Debug, Error)]
pub enum EditError {
    /// No loaded pack has this id.
    #[error("no pack named `{0}` is installed")]
    NotFound(String),
    /// The pack ships with the app (or lives outside the user packs folder).
    #[error("`{0}` is built into the app and cannot be edited")]
    BuiltIn(String),
    /// The pack's `pack.toml` can't be edited as TOML.
    #[error("its {PACK_MANIFEST} is not valid TOML: {0}")]
    Unreadable(String),
    /// The edited manifest would not load, for example because a field is empty.
    #[error("{0}")]
    Invalid(ManifestErrors),
    /// Reading or writing `pack.toml` failed.
    #[error("cannot save the pack: {0}")]
    Io(#[from] std::io::Error),
}

/// The fields of a pack's `[pack]` table that the Asset packs page edits.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct PackDetails {
    /// The pack's license.
    pub license: String,
    /// The author every Asset without its own takes. Empty leaves it out of `pack.toml`.
    pub author: String,
    /// Free-form credits text shown wherever the pack is credited.
    pub credits: String,
}

/// What a `trash` closure passed to [`PackLibrary::delete_pack`] returns on failure.
pub type TrashError = Box<dyn std::error::Error + Send + Sync>;

impl Pack {
    /// Whether the pack ships with the app. Decided by where it was found, never by its manifest.
    pub fn is_built_in(&self) -> bool {
        self.source == PackSource::BuiltIn
    }

    /// How many Assets the pack has.
    pub fn asset_count(&self) -> usize {
        self.assets.len()
    }

    /// The pack's license, author and credits, as [`PackLibrary::edit_pack_details`] takes them.
    pub fn details(&self) -> PackDetails {
        PackDetails {
            license: self.license.clone(),
            author: self.author.clone().unwrap_or_default(),
            credits: self.credits.clone(),
        }
    }

    /// Whether the pack's license or author is still the [`TODO_LICENSE`] placeholder a
    /// Wonderdraft import writes, for the user to fill in.
    pub fn needs_details(&self) -> bool {
        self.license.trim() == TODO_LICENSE
            || self.author.as_deref().map(str::trim) == Some(TODO_LICENSE)
    }
}

impl PackLibrary {
    /// How many Stamps in `map` place an Asset of pack `pack_id`, hidden and locked ones included.
    pub fn pack_usage(&self, map: &Map, pack_id: &str) -> usize {
        stamp_refs(map)
            .into_iter()
            .filter(|reference| reference.pack == pack_id)
            .count()
    }

    /// The distinct Assets of pack `pack_id` that `map` places, sorted.
    pub fn pack_assets_used(&self, map: &Map, pack_id: &str) -> Vec<AssetRef> {
        stamp_refs(map)
            .into_iter()
            .filter(|reference| reference.pack == pack_id)
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// Whether `id` names a loaded pack that may be deleted.
    pub fn can_delete(&self, id: &str, roots: &PackRoots) -> bool {
        self.pack(id).is_some_and(|pack| deletable(pack, roots))
    }

    /// Installs the pack folder `source` into the user packs folder and adds it to the library.
    /// `progress` is called as files are copied. On failure nothing is left behind.
    pub fn install_pack(
        &mut self,
        source: &Path,
        roots: &PackRoots,
        mut progress: impl FnMut(InstallProgress),
    ) -> Result<Pack, InstallError> {
        let user_root = roots.user.as_deref().ok_or(InstallError::NoUserFolder)?;
        if !source.is_dir() {
            return Err(InstallError::UnsupportedFormat(source.to_path_buf()));
        }
        if !source.join(PACK_MANIFEST).is_file() {
            return Err(InstallError::MissingManifest(source.to_path_buf()));
        }
        let candidate =
            read_pack(source, PackSource::User).map_err(InstallError::InvalidManifest)?;
        if let Some(existing) = self.pack(&candidate.id) {
            return Err(InstallError::DuplicateId {
                id: candidate.id,
                existing: existing.dir.clone(),
            });
        }
        let target = user_root.join(&candidate.id);
        if target.exists() {
            return Err(InstallError::DuplicateId {
                id: candidate.id,
                existing: target,
            });
        }
        let staging = copy_to_staging(source, &candidate, user_root, &mut progress)?;
        let installed = move_into_place(&staging, &target)?;
        self.add_installed(installed.clone());
        Ok(installed)
    }

    /// Installs the pack folder `source` in place of the installed user pack with the same id,
    /// whose folder is handed to `trash` (which should move it to the Trash) once the new copy
    /// is ready beside it. Stamps keep referring to the pack by its id. With no pack of that id
    /// installed, it installs as [`install_pack`](Self::install_pack) does. Refuses to replace a
    /// built-in pack. If it fails before the old pack is trashed, nothing changes; after, the old
    /// pack is in the Trash and no longer in the library.
    pub fn replace_pack(
        &mut self,
        source: &Path,
        roots: &PackRoots,
        trash: impl FnOnce(&Path) -> Result<(), TrashError>,
        mut progress: impl FnMut(InstallProgress),
    ) -> Result<Pack, InstallError> {
        let user_root = roots.user.as_deref().ok_or(InstallError::NoUserFolder)?;
        if !source.is_dir() {
            return Err(InstallError::UnsupportedFormat(source.to_path_buf()));
        }
        if !source.join(PACK_MANIFEST).is_file() {
            return Err(InstallError::MissingManifest(source.to_path_buf()));
        }
        let candidate =
            read_pack(source, PackSource::User).map_err(InstallError::InvalidManifest)?;
        let Some(existing) = self.pack(&candidate.id) else {
            return self.install_pack(source, roots, progress);
        };
        if !deletable(existing, roots) {
            return Err(InstallError::BuiltIn(candidate.id));
        }
        let old_dir = existing.dir.clone();
        let target = user_root.join(&candidate.id);
        let staging = copy_to_staging(source, &candidate, user_root, &mut progress)?;
        if let Err(err) = trash(&old_dir) {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(InstallError::Trash(err));
        }
        self.remove(&candidate.id);
        // The old folder may have had another name; whatever holds the id's folder now is not
        // a loaded pack, and is left alone.
        if target.exists() {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(InstallError::DuplicateId {
                id: candidate.id,
                existing: target,
            });
        }
        let installed = move_into_place(&staging, &target)?;
        self.add_installed(installed.clone());
        Ok(installed)
    }

    /// Deletes a user pack by handing its folder to `trash` (which should move it to the Trash),
    /// then removes it from the library. Refuses built-in packs and anything outside the user
    /// packs folder, whatever the caller's UI allowed.
    pub fn delete_pack(
        &mut self,
        id: &str,
        roots: &PackRoots,
        trash: impl FnOnce(&Path) -> Result<(), TrashError>,
    ) -> Result<Pack, DeleteError> {
        let pack = self
            .pack(id)
            .ok_or_else(|| DeleteError::NotFound(id.to_owned()))?;
        if !deletable(pack, roots) {
            return Err(DeleteError::BuiltIn(id.to_owned()));
        }
        trash(&pack.dir).map_err(DeleteError::Trash)?;
        self.remove(id)
            .ok_or_else(|| DeleteError::NotFound(id.to_owned()))
    }
}

impl PackLibrary {
    /// Rewrites the license, author and credits in the `[pack]` table of user pack `id`'s
    /// `pack.toml`, keeping everything else in the file as it was (comments and order
    /// included), and loads the pack again in its place. Values are trimmed; an empty author
    /// leaves it out. Refuses built-in packs and anything outside the user packs folder, and
    /// changes nothing if the edited manifest would not load. Maps that embed the pack's
    /// Assets keep their own credits.
    pub fn edit_pack_details(
        &mut self,
        id: &str,
        details: &PackDetails,
        roots: &PackRoots,
    ) -> Result<Pack, EditError> {
        let pack = self
            .pack(id)
            .ok_or_else(|| EditError::NotFound(id.to_owned()))?;
        if !deletable(pack, roots) {
            return Err(EditError::BuiltIn(id.to_owned()));
        }
        let file = pack.dir.join(PACK_MANIFEST);
        let text = std::fs::read_to_string(&file)?;
        let edited = with_details(&text, details)?;
        // Check before writing, so a bad edit never reaches the file.
        parse_manifest(&file, &edited, PackSource::User).map_err(EditError::Invalid)?;
        let staging = file.with_extension("toml.editing");
        std::fs::write(&staging, &edited)?;
        if let Err(err) = std::fs::rename(&staging, &file) {
            let _ = std::fs::remove_file(&staging);
            return Err(err.into());
        }
        let dir = pack.dir.clone();
        let reloaded = match read_pack(&dir, PackSource::User) {
            Ok(reloaded) => reloaded,
            Err(errors) => {
                // Put the old manifest back, so the pack still loads as it did.
                std::fs::write(&file, &text)?;
                return Err(EditError::Invalid(errors));
            }
        };
        self.replace_loaded(reloaded.clone());
        Ok(reloaded)
    }
}

/// `text`, a `pack.toml`, with `details` written into its `[pack]` table and nothing else
/// changed.
fn with_details(text: &str, details: &PackDetails) -> Result<String, EditError> {
    let mut document: toml_edit::DocumentMut = text
        .parse()
        .map_err(|err: toml_edit::TomlError| EditError::Unreadable(err.to_string()))?;
    let Some(section) = document
        .get_mut("pack")
        .and_then(toml_edit::Item::as_table_like_mut)
    else {
        return Err(EditError::Unreadable("it has no [pack] table".to_owned()));
    };
    let mut set = |key: &str, value: &str| match section.get_mut(key) {
        // Keep the key where it is, with its comments; only the value changes.
        Some(item) if item.is_value() => {
            let decor = item.as_value().map(|old| old.decor().clone());
            let mut new = toml_edit::Value::from(value);
            if let Some(decor) = decor {
                *new.decor_mut() = decor;
            }
            *item = toml_edit::Item::Value(new);
        }
        _ => {
            section.insert(key, toml_edit::value(value));
        }
    };
    set("license", details.license.trim());
    set("credits", details.credits.trim());
    match details.author.trim() {
        "" => {
            section.remove("author");
        }
        author => set("author", author),
    }
    Ok(document.to_string())
}

/// A pack may be deleted only if it was found in the user packs folder and its folder is a
/// direct child of that folder (compared after resolving links, so `..` and symlinks can't
/// point the delete at a built-in pack).
fn deletable(pack: &Pack, roots: &PackRoots) -> bool {
    if pack.is_built_in() {
        return false;
    }
    let Some(user_root) = roots.user.as_deref() else {
        return false;
    };
    let (Ok(dir), Ok(user_root)) = (pack.dir.canonicalize(), user_root.canonicalize()) else {
        return false;
    };
    if dir.parent() != Some(user_root.as_path()) {
        return false;
    }
    match roots.built_in.canonicalize() {
        Ok(built_in) => !dir.starts_with(built_in),
        Err(_) => true,
    }
}

/// Copies the files of `pack` from `source` into a staging folder in `user_root`, beside where
/// it will go, so the final rename can't leave a half-installed pack. Removed again on failure.
fn copy_to_staging(
    source: &Path,
    pack: &Pack,
    user_root: &Path,
    progress: &mut impl FnMut(InstallProgress),
) -> Result<PathBuf, InstallError> {
    let files = pack_files(source, pack)?;
    if files.len() > MAX_PACK_FILES {
        return Err(InstallError::TooManyFiles);
    }
    let total = files.iter().map(|(_, size)| size).sum();
    if total > MAX_PACK_BYTES {
        return Err(InstallError::TooLarge { bytes: total });
    }
    let mut state = InstallProgress { copied: 0, total };
    progress(state);

    let staging = user_root.join(format!(".installing-{}", pack.id));
    let _ = std::fs::remove_dir_all(&staging);
    let copied = (|| {
        std::fs::create_dir_all(&staging)?;
        for (relative, size) in &files {
            let to = staging.join(relative);
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(source.join(relative), &to)?;
            state.copied += size;
            progress(state);
        }
        Ok::<_, std::io::Error>(())
    })();
    if let Err(err) = copied {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(err.into());
    }
    Ok(staging)
}

/// Renames the copied pack `staging` to `target` and reads it back.
fn move_into_place(staging: &Path, target: &Path) -> Result<Pack, InstallError> {
    if let Err(err) = std::fs::rename(staging, target) {
        let _ = std::fs::remove_dir_all(staging);
        return Err(err.into());
    }
    read_pack(target, PackSource::User).map_err(|errors| {
        let _ = std::fs::remove_dir_all(target);
        InstallError::InvalidManifest(errors)
    })
}

fn stamp_refs(map: &Map) -> Vec<&AssetRef> {
    map.ids()
        .filter_map(|id| match map.node(id)? {
            Node::Object(object) => match &object.kind {
                ObjectKind::Stamp(stamp) => Some(&stamp.asset),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// The files to copy from the pack folder `source`, relative to it, with their sizes: the
/// manifest, every file it names, and the plain files beside the manifest (a license or
/// readme). Nothing else in the folder is copied, and links are skipped.
fn pack_files(source: &Path, pack: &Pack) -> std::io::Result<Vec<(PathBuf, u64)>> {
    let mut names: BTreeSet<PathBuf> = pack
        .textures
        .iter()
        .map(|texture| texture.file.clone())
        .chain(
            pack.assets
                .iter()
                .flat_map(|asset| std::iter::once(&asset.file).chain(&asset.silhouette))
                .cloned(),
        )
        .collect();
    names.insert(PathBuf::from(PACK_MANIFEST));
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            names.insert(PathBuf::from(entry.file_name()));
        }
        if names.len() > MAX_PACK_FILES {
            break;
        }
    }
    names
        .into_iter()
        .map(|name| {
            let size = std::fs::symlink_metadata(source.join(&name))?.len();
            Ok((name, size))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::io::ErrorKind;

    use super::*;

    #[test]
    fn io_error_is_the_source_of_install_error() {
        let err = InstallError::from(std::io::Error::from(ErrorKind::PermissionDenied));
        let source = err
            .source()
            .and_then(|source| source.downcast_ref::<std::io::Error>());
        assert_eq!(
            source.map(std::io::Error::kind),
            Some(ErrorKind::PermissionDenied)
        );
        assert!(err.to_string().starts_with("cannot install the pack: "));
    }
}
