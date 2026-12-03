//! Unpacking an Asset pack or Wonderdraft pack shared as a `.zip` file (issue 870).
//!
//! A zip is as untrusted as a pack folder (#637 finding 12, #774). Every entry is checked
//! before anything is written: the whole zip is refused if one has an absolute path or `..`,
//! is a link, or if the files are more than [`MAX_PACK_FILES`] or [`MAX_PACK_BYTES`] in all.
//! While writing, no entry may come out bigger than the zip said it was. A zip that fails
//! part way leaves nothing behind.
//!
//! What comes out is a plain folder, which installs or imports as any other pack folder does.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

use thiserror::Error;
use zip::ZipArchive;

use super::PACK_MANIFEST;
use super::manage::{MAX_PACK_BYTES, MAX_PACK_FILES};

/// The folder macOS's Archive Utility adds to a zip for file metadata. It is not part of the
/// pack and is not unpacked.
const MACOS_METADATA: &str = "__MACOSX";

/// Why a pack zip could not be unpacked. Nothing is left behind.
#[derive(Debug, Error)]
pub enum UnzipError {
    /// The file is not a zip, or uses a feature that isn't read (such as encryption).
    #[error("{} can’t be read as a zip: {reason}", path.display())]
    Unreadable {
        /// The zip file.
        path: PathBuf,
        /// What the zip reader said.
        reason: String,
    },
    /// An entry has an absolute path or climbs out of the zip with `..`.
    #[error("the zip has an entry that points outside it: `{0}`")]
    UnsafePath(String),
    /// An entry is a symbolic link.
    #[error("the zip holds a link, `{0}`; a pack can’t contain links")]
    Link(String),
    /// The files are bigger than [`MAX_PACK_BYTES`] in all, or one is bigger than the zip says.
    #[error("the zip unpacks to more than {MAX_PACK_BYTES} bytes, the most a pack can be")]
    TooLarge,
    /// The zip holds more than [`MAX_PACK_FILES`] files.
    #[error("the zip has more than {MAX_PACK_FILES} files")]
    TooManyFiles,
    /// Writing the unpacked files failed.
    #[error("cannot unpack the zip: {0}")]
    Io(#[from] io::Error),
}

/// Whether `path` names a zip file, by its extension.
pub fn is_zip(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
}

/// The most a zip may unpack to.
#[derive(Clone, Copy)]
struct Limits {
    bytes: u64,
    files: usize,
}

const LIMITS: Limits = Limits {
    bytes: MAX_PACK_BYTES,
    files: MAX_PACK_FILES,
};

/// One file to unpack: where it goes, relative to the output folder, and its size.
struct Entry {
    index: usize,
    to: PathBuf,
    size: u64,
}

/// Unpacks the pack zip `zip` into a new folder in `into`, named after the zip, and returns the
/// pack folder: the one holding `pack.toml` if the zip has a single folder that does, else the
/// new folder itself (where a Wonderdraft pack's own detection takes over). `into` must exist.
/// On any error, nothing is left in `into`.
pub fn unzip_pack(zip: &Path, into: &Path) -> Result<PathBuf, UnzipError> {
    unzip_within(zip, into, LIMITS)
}

fn unzip_within(zip: &Path, into: &Path, limits: Limits) -> Result<PathBuf, UnzipError> {
    let unreadable = |reason: String| UnzipError::Unreadable {
        path: zip.to_owned(),
        reason,
    };
    let mut archive = ZipArchive::new(File::open(zip)?).map_err(|e| unreadable(e.to_string()))?;
    let entries = checked_entries(&mut archive, limits).map_err(|err| match err {
        Checked::Refused(err) => err,
        Checked::Zip(reason) => unreadable(reason),
    })?;

    let name = zip
        .file_stem()
        .map(|stem| stem.to_string_lossy().trim().to_owned())
        .filter(|stem| !stem.is_empty() && !stem.starts_with('.'))
        .unwrap_or_else(|| "pack".to_owned());
    let out = into.join(name);
    fs::create_dir(&out)?;
    if let Err(err) = write_entries(&mut archive, &entries, &out) {
        let _ = fs::remove_dir_all(&out);
        return Err(match err {
            Checked::Refused(err) => err,
            Checked::Zip(reason) => unreadable(reason),
        });
    }
    pack_folder(&out).inspect_err(|_| {
        let _ = fs::remove_dir_all(&out);
    })
}

/// Why checking or writing the entries stopped.
enum Checked {
    Refused(UnzipError),
    /// The zip reader failed on an entry.
    Zip(String),
}

impl From<io::Error> for Checked {
    fn from(err: io::Error) -> Self {
        Self::Refused(UnzipError::Io(err))
    }
}

/// The files to unpack, after checking every entry of the zip. Writes nothing.
fn checked_entries(archive: &mut ZipArchive<File>, limits: Limits) -> Result<Vec<Entry>, Checked> {
    let mut entries = Vec::new();
    let mut total: u64 = 0;
    for index in 0..archive.len() {
        let file = archive
            .by_index_raw(index)
            .map_err(|e| Checked::Zip(e.to_string()))?;
        let name = file.name().map_err(|e| Checked::Zip(e.to_string()))?;
        let to = safe_path(&name)
            .ok_or_else(|| Checked::Refused(UnzipError::UnsafePath(name.to_string())))?;
        if file.is_symlink() {
            return Err(Checked::Refused(UnzipError::Link(name.into_owned())));
        }
        let skipped = to
            .components()
            .next()
            .is_some_and(|first| first.as_os_str() == MACOS_METADATA);
        if file.is_dir() || skipped || to.as_os_str().is_empty() {
            continue;
        }
        total = total.saturating_add(file.size());
        if total > limits.bytes {
            return Err(Checked::Refused(UnzipError::TooLarge));
        }
        if entries.len() == limits.files {
            return Err(Checked::Refused(UnzipError::TooManyFiles));
        }
        entries.push(Entry {
            index,
            to,
            size: file.size(),
        });
    }
    Ok(entries)
}

/// The entry name `name` as a relative path, or `None` if it is absolute or climbs out with
/// `..`. Both `/` and `\` separate folders, as zips made on Windows may use either.
fn safe_path(name: &str) -> Option<PathBuf> {
    if name.starts_with(['/', '\\']) || name.contains(':') || name.contains('\0') {
        return None;
    }
    let mut path = PathBuf::new();
    for part in name.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => return None,
            part => {
                // A part a platform reads as more than a plain name (a drive, a root) is refused.
                let mut components = Path::new(part).components();
                match (components.next(), components.next()) {
                    (Some(Component::Normal(_)), None) => path.push(part),
                    _ => return None,
                }
            }
        }
    }
    Some(path)
}

/// Writes `entries` under `out`, refusing any that comes out bigger than the zip said.
fn write_entries(
    archive: &mut ZipArchive<File>,
    entries: &[Entry],
    out: &Path,
) -> Result<(), Checked> {
    for entry in entries {
        let to = out.join(&entry.to);
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = archive
            .by_index(entry.index)
            .map_err(|e| Checked::Zip(e.to_string()))?;
        // `create_new`: two entries with one name are refused, never merged.
        let mut written = OpenOptions::new().write(true).create_new(true).open(&to)?;
        let copied = io::copy(&mut (&mut file).take(entry.size + 1), &mut written)
            .map_err(|e| Checked::Zip(e.to_string()))?;
        if copied > entry.size {
            return Err(Checked::Refused(UnzipError::TooLarge));
        }
        written.flush()?;
    }
    Ok(())
}

/// The pack folder in the unpacked `out`: `out` if it holds `pack.toml`, the one folder in it
/// if that is the only thing there (hidden files aside) and holds `pack.toml`, else `out`.
fn pack_folder(out: &Path) -> Result<PathBuf, UnzipError> {
    if out.join(PACK_MANIFEST).is_file() {
        return Ok(out.to_owned());
    }
    let mut shown = Vec::new();
    for entry in fs::read_dir(out)? {
        let entry = entry?;
        if !entry.file_name().to_string_lossy().starts_with('.') {
            shown.push(entry.path());
        }
    }
    match shown.as_slice() {
        [only] if only.join(PACK_MANIFEST).is_file() => Ok(only.clone()),
        _ => Ok(out.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_names_are_kept_and_escapes_are_refused() {
        assert_eq!(
            safe_path("pack/art/a.png"),
            Some(PathBuf::from("pack/art/a.png"))
        );
        assert_eq!(
            safe_path("pack\\art\\a.png"),
            Some(PathBuf::from("pack/art/a.png"))
        );
        assert_eq!(safe_path("./pack/a.png"), Some(PathBuf::from("pack/a.png")));
        for bad in [
            "/etc/passwd",
            "\\x",
            "../a",
            "pack/../../a",
            "C:\\a",
            "c:a",
            "a\0b",
        ] {
            assert_eq!(safe_path(bad), None, "{bad}");
        }
    }

    fn zip_of(files: &[(&str, &[u8])]) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Pack.zip");
        let mut writer = zip::ZipWriter::new(File::create(&path).unwrap());
        for (name, bytes) in files {
            writer
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap();
        (dir, path)
    }

    #[test]
    fn a_zip_over_a_limit_is_refused_before_anything_is_written() {
        let (_dir, zip) = zip_of(&[("a.txt", b"12345"), ("b.txt", b"12345")]);
        let into = tempfile::tempdir().unwrap();
        let bytes = Limits {
            bytes: 9,
            files: 10,
        };
        assert!(matches!(
            unzip_within(&zip, into.path(), bytes),
            Err(UnzipError::TooLarge)
        ));
        let files = Limits {
            bytes: 100,
            files: 1,
        };
        assert!(matches!(
            unzip_within(&zip, into.path(), files),
            Err(UnzipError::TooManyFiles)
        ));
        assert_eq!(fs::read_dir(into.path()).unwrap().count(), 0);
        // At the limits, it unpacks.
        let exact = Limits {
            bytes: 10,
            files: 2,
        };
        assert!(unzip_within(&zip, into.path(), exact).is_ok());
    }

    #[test]
    fn zip_files_are_told_by_their_extension() {
        assert!(is_zip(Path::new("/x/Pack.zip")));
        assert!(is_zip(Path::new("/x/Pack.ZIP")));
        assert!(!is_zip(Path::new("/x/Pack")));
        assert!(!is_zip(Path::new("/x/zip")));
    }
}
