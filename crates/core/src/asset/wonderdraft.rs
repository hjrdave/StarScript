//! Importing a Wonderdraft asset pack as an Asset pack (issue 602).
//!
//! A Wonderdraft pack is a folder of PNGs, usually shipped as `assets/<Pack name>/`:
//!
//! ```text
//! <Pack name>/
//!   sprites/
//!     <category>/          e.g. trees
//!       <symbol set>/      e.g. Oak Trees: the variants of one symbol
//!         .wonderdraft_symbols
//!         oak1.png …
//! ```
//!
//! `.wonderdraft_symbols` is a small JSON file: the set's `name`, its `radius`, `offset_x` and
//! `offset_y`, and a `draw_mode`, where `sample_color` means Wonderdraft colours the art from
//! the map: its Assets are imported with `tint_from_fill`, so a Stamp multiplies the art by
//! its fill colour. A pack has no licence or credit file. The `radius` (how far apart Wonderdraft
//! scatters the set) has no Asset equivalent and is not read.
//!
//! [`plan_import`] reads such a folder and works out the `pack.toml` and the files to copy;
//! [`WonderdraftImport::write`] writes them. Each PNG becomes one Asset, and each symbol set a
//! Variant group. What can't be carried over (the licence, offsets, other folders) is listed
//! in [`WonderdraftImport::warnings`] for the author to finish by hand.
//!
//! A Wonderdraft folder is as untrusted as a pack folder (#637 finding 12): the import refuses
//! a link anywhere in it, so it never reads or copies a file from outside the folder, and the
//! art may be no more than [`MAX_PACK_FILES`] files or [`MAX_PACK_BYTES`] in all.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::manage::{MAX_PACK_BYTES, MAX_PACK_FILES};
use super::{PACK_MANIFEST, is_valid_id};

/// The licence written for a pack whose licence isn't known, for the author to replace.
pub const TODO_LICENCE: &str = "TODO";

/// The settings file in each Wonderdraft symbol set folder.
const SYMBOLS_FILE: &str = ".wonderdraft_symbols";

/// The Wonderdraft folder whose art is imported.
const SPRITES: &str = "sprites";

/// The largest `.wonderdraft_symbols` read. Real ones are a line of JSON; a bigger one is read
/// as having no settings.
const MAX_SYMBOLS_BYTES: u64 = 64 * 1024;

/// The most art an import may copy.
#[derive(Clone, Copy)]
struct Limits {
    bytes: u64,
    files: usize,
}

const LIMITS: Limits = Limits {
    bytes: MAX_PACK_BYTES,
    files: MAX_PACK_FILES,
};

/// Why a Wonderdraft pack could not be imported.
#[derive(Debug, Error)]
pub enum WonderdraftError {
    /// A file or folder could not be read or written.
    #[error("{}: {source}", path.display())]
    Io {
        /// The file or folder.
        path: PathBuf,
        /// What went wrong.
        source: std::io::Error,
    },
    /// The folder is not a Wonderdraft pack, nor a folder holding exactly one.
    #[error("{} has no Wonderdraft `sprites` folder", path.display())]
    NotAPack {
        /// The folder given.
        path: PathBuf,
    },
    /// The pack has no PNG art under `sprites`.
    #[error("{} has no PNG art under `sprites`", path.display())]
    NoArt {
        /// The pack folder.
        path: PathBuf,
    },
    /// The pack's name gives no usable pack id.
    #[error("no pack id can be made from the name `{name}`")]
    NoId {
        /// The pack's name.
        name: String,
    },
    /// The folder to write to already holds something.
    #[error("{} already exists and is not empty", path.display())]
    NotEmpty {
        /// The folder.
        path: PathBuf,
    },
    /// A file or folder in the pack is a link, or the `sprites` folder is outside the folder
    /// given. A link could make the import copy a file from anywhere on disk into the pack.
    #[error("{} is a link; a Wonderdraft pack must hold its files itself", path.display())]
    Link {
        /// The link.
        path: PathBuf,
    },
    /// The art is bigger than [`MAX_PACK_BYTES`] in all.
    #[error("the pack's art is more than {MAX_PACK_BYTES} bytes, the most a pack can be")]
    TooLarge,
    /// The pack has more than [`MAX_PACK_FILES`] PNGs.
    #[error("the pack has more than {MAX_PACK_FILES} PNGs")]
    TooManyFiles,
    /// The manifest could not be written as TOML.
    #[error("the pack.toml could not be written: {0}")]
    Toml(#[from] toml::ser::Error),
}

impl WonderdraftError {
    fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Self + '_ {
        move |source| Self::Io {
            path: path.to_owned(),
            source,
        }
    }
}

/// A Wonderdraft pack worked out as an Asset pack, ready to [`write`](Self::write).
#[derive(Clone, PartialEq, Debug)]
pub struct WonderdraftImport {
    /// The new pack's id, from the Wonderdraft pack's name.
    pub pack_id: String,
    /// The Wonderdraft pack's name.
    pub name: String,
    /// The text of the new `pack.toml`.
    pub manifest: String,
    /// Each PNG to copy: from its place in the Wonderdraft pack to its place in the new one.
    pub files: Vec<(PathBuf, PathBuf)>,
    /// What the author still has to do by hand, such as fill in the licence.
    pub warnings: Vec<String>,
}

impl WonderdraftImport {
    /// Writes the pack into `dest`: `pack.toml` and the art under `art/`. `dest` must not
    /// exist yet, or be empty.
    pub fn write(&self, dest: &Path) -> Result<(), WonderdraftError> {
        if dest.exists() {
            let mut entries = fs::read_dir(dest).map_err(WonderdraftError::io(dest))?;
            if entries.next().is_some() {
                return Err(WonderdraftError::NotEmpty {
                    path: dest.to_owned(),
                });
            }
        }
        for (from, to) in &self.files {
            // Checked again: the file may have been swapped for a link since the plan.
            if is_link(from)? {
                return Err(WonderdraftError::Link { path: from.clone() });
            }
            let to = dest.join(to);
            if let Some(folder) = to.parent() {
                fs::create_dir_all(folder).map_err(WonderdraftError::io(folder))?;
            }
            fs::copy(from, &to).map_err(WonderdraftError::io(from))?;
        }
        let manifest = dest.join(PACK_MANIFEST);
        fs::write(&manifest, &self.manifest).map_err(WonderdraftError::io(&manifest))
    }
}

/// A symbol set's `.wonderdraft_symbols`. Every field may be missing.
#[derive(Deserialize, Default)]
struct SymbolSet {
    name: Option<String>,
    offset_x: Option<f64>,
    offset_y: Option<f64>,
    draw_mode: Option<String>,
}

/// One PNG of the pack.
struct Art {
    /// Its path inside the Wonderdraft pack.
    from: PathBuf,
    /// Its file name without `.png`.
    stem: String,
    /// The folder under `sprites` it is in.
    category: String,
    /// The folder it is in: its symbol set.
    set: PathBuf,
}

#[derive(Serialize)]
struct Manifest {
    pack: PackSection,
    asset: Vec<AssetSection>,
}

#[derive(Serialize)]
struct PackSection {
    id: String,
    name: String,
    licence: String,
    credits: String,
    author: String,
    modified: String,
}

#[derive(Serialize)]
struct AssetSection {
    id: String,
    name: String,
    category: String,
    file: String,
    anchor: [f64; 2],
    width: f64,
    variant_group: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    tint_from_fill: bool,
}

/// Works out the Asset pack for the Wonderdraft pack in `src`: the pack folder itself (the one
/// holding `sprites`), or a folder holding exactly one, such as an unzipped `assets/`.
pub fn plan_import(src: &Path) -> Result<WonderdraftImport, WonderdraftError> {
    plan_within(src, LIMITS)
}

fn plan_within(src: &Path, limits: Limits) -> Result<WonderdraftImport, WonderdraftError> {
    let root = pack_root(src)?;
    let (pack_id, name) = id_and_name(&root)?;
    let mut warnings = vec![format!(
        "Wonderdraft packs have no licence: `licence` and `author` are \"{TODO_LICENCE}\". \
         Check the pack's licence before using or sharing it, then fill in its licence, \
         author and credits with Edit details on its card."
    )];
    for entry in sorted_entries(&root)? {
        let folder = entry.file_name().map(|n| n.to_string_lossy().into_owned());
        if entry.is_dir() && folder.as_deref() != Some(SPRITES) {
            warnings.push(format!(
                "`{}` was skipped: only `sprites` is imported.",
                folder.unwrap_or_default()
            ));
        }
    }
    let sprites = root.join(SPRITES);
    check_inside(src, &sprites)?;
    let mut art = Vec::new();
    let mut bytes = 0;
    collect_art(&sprites, &sprites, &mut art, &mut bytes, limits)?;
    if art.is_empty() {
        return Err(WonderdraftError::NoArt { path: root });
    }

    let mut sets: BTreeMap<PathBuf, SymbolSet> = BTreeMap::new();
    for piece in &art {
        if !sets.contains_key(&piece.set) {
            let set = read_symbol_set(&sprites.join(&piece.set))?;
            sets.insert(piece.set.clone(), set);
        }
    }
    let mut offsets = Vec::new();
    for (folder, set) in &sets {
        let shown = folder.display();
        let offset = [set.offset_x.unwrap_or(0.0), set.offset_y.unwrap_or(0.0)];
        if offset != [0.0, 0.0] {
            offsets.push(format!("`{shown}` {offset:?}"));
        }
    }
    if !offsets.is_empty() {
        warnings.push(format!(
            "These sets have a Wonderdraft offset, but every anchor is the bottom centre, so \
             adjust `anchor` where one sits wrong: {}.",
            offsets.join(", ")
        ));
    }

    let mut ids: BTreeMap<String, usize> = BTreeMap::new();
    let mut groups: BTreeMap<PathBuf, String> = BTreeMap::new();
    let mut assets = Vec::with_capacity(art.len());
    let mut files = Vec::with_capacity(art.len());
    for piece in &art {
        let set = &sets[&piece.set];
        let set_name = set_name(set, &piece.set);
        let group = match groups.get(&piece.set) {
            Some(group) => group.clone(),
            None => {
                let group = unique(&mut ids, &slug(&set_name), "set");
                groups.insert(piece.set.clone(), group.clone());
                group
            }
        };
        let id = unique(&mut ids, &slug(&piece.stem), "asset");
        let file = format!("art/{group}/{id}.png");
        let width = png_width(&piece.from)?;
        assets.push(AssetSection {
            id,
            name: set_name,
            category: piece.category.clone(),
            file: file.clone(),
            anchor: [0.5, 1.0],
            width,
            variant_group: group,
            tint_from_fill: set.draw_mode.as_deref() == Some("sample_color"),
        });
        files.push((piece.from.clone(), PathBuf::from(file)));
    }
    let manifest = toml::to_string(&Manifest {
        pack: PackSection {
            id: pack_id.clone(),
            name: name.clone(),
            licence: TODO_LICENCE.to_owned(),
            credits: format!("TODO: who made {name}, from the Wonderdraft pack."),
            author: TODO_LICENCE.to_owned(),
            modified: newest_date(&art),
        },
        asset: assets,
    })?;
    let header = format!(
        "# Imported from the Wonderdraft pack \"{name}\". Fill in `licence`, `author` and \
         `credits` before using it.\n\n"
    );
    Ok(WonderdraftImport {
        pack_id,
        name,
        manifest: header + &manifest,
        files,
        warnings,
    })
}

/// The id [`plan_import`] gives the Wonderdraft pack in `src`, found without reading its art,
/// so the app can tell before importing whether the pack is already installed.
pub fn pack_id(src: &Path) -> Result<String, WonderdraftError> {
    id_and_name(&pack_root(src)?).map(|(id, _)| id)
}

/// The new pack's id and the Wonderdraft pack's name, both from the pack folder `root`'s name.
fn id_and_name(root: &Path) -> Result<(String, String), WonderdraftError> {
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().trim().to_owned())
        .unwrap_or_default();
    let pack_id = slug(&name);
    if !is_valid_id(&pack_id) {
        return Err(WonderdraftError::NoId { name });
    }
    Ok((pack_id, name))
}

/// The pack folder: `src` if it holds `sprites`, or the one folder under `src` (or under its
/// `assets`) that does.
fn pack_root(src: &Path) -> Result<PathBuf, WonderdraftError> {
    if src.join(SPRITES).is_dir() {
        return Ok(src.to_owned());
    }
    for under in [src.join("assets"), src.to_owned()] {
        if !under.is_dir() {
            continue;
        }
        let packs: Vec<PathBuf> = sorted_entries(&under)?
            .into_iter()
            .filter(|path| path.join(SPRITES).is_dir())
            .collect();
        if let [pack] = packs.as_slice() {
            return Ok(pack.clone());
        }
    }
    Err(WonderdraftError::NotAPack {
        path: src.to_owned(),
    })
}

/// The entries of `folder`, sorted by name, so an import comes out the same every time.
fn sorted_entries(folder: &Path) -> Result<Vec<PathBuf>, WonderdraftError> {
    let mut paths = fs::read_dir(folder)
        .map_err(WonderdraftError::io(folder))?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(WonderdraftError::io(folder))?;
    paths.sort_by_key(|path| natural_key(&path.to_string_lossy()));
    Ok(paths)
}

/// A sort key that orders numbers in `text` by value, so `oak2` comes before `oak10`.
fn natural_key(text: &str) -> Vec<(String, u64)> {
    let mut key = Vec::new();
    let mut words = String::new();
    let mut digits = String::new();
    for c in text.chars() {
        if c.is_ascii_digit() {
            digits.push(c);
        } else {
            if !digits.is_empty() {
                key.push((
                    std::mem::take(&mut words),
                    digits.parse().unwrap_or(u64::MAX),
                ));
                digits.clear();
            }
            words.push(c);
        }
    }
    let number = if digits.is_empty() {
        0
    } else {
        digits.parse().unwrap_or(u64::MAX)
    };
    key.push((words, number));
    key
}

/// Whether `path` is a symbolic link (not following it).
fn is_link(path: &Path) -> Result<bool, WonderdraftError> {
    let meta = fs::symlink_metadata(path).map_err(WonderdraftError::io(path))?;
    Ok(meta.file_type().is_symlink())
}

/// Refuses `sprites` unless it is a real folder inside `src` once links are resolved, so a
/// pack folder or `sprites` folder that links elsewhere is not read.
fn check_inside(src: &Path, sprites: &Path) -> Result<(), WonderdraftError> {
    let base = src.canonicalize().map_err(WonderdraftError::io(src))?;
    let real = sprites
        .canonicalize()
        .map_err(WonderdraftError::io(sprites))?;
    if is_link(sprites)? || !real.starts_with(&base) {
        return Err(WonderdraftError::Link {
            path: sprites.to_owned(),
        });
    }
    Ok(())
}

/// Every PNG under `folder`, at any depth, with its category and symbol set. `bytes` adds up
/// their sizes against `limits`. A link anywhere refuses the import, and a PNG that is not a
/// plain file (a device or pipe) is skipped.
fn collect_art(
    sprites: &Path,
    folder: &Path,
    art: &mut Vec<Art>,
    bytes: &mut u64,
    limits: Limits,
) -> Result<(), WonderdraftError> {
    for path in sorted_entries(folder)? {
        let meta = fs::symlink_metadata(&path).map_err(WonderdraftError::io(&path))?;
        if meta.file_type().is_symlink() {
            return Err(WonderdraftError::Link { path });
        }
        if meta.is_dir() {
            collect_art(sprites, &path, art, bytes, limits)?;
            continue;
        }
        let png = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("png"));
        let (Ok(inside), true, true) = (path.strip_prefix(sprites), png, meta.is_file()) else {
            continue;
        };
        if art.len() == limits.files {
            return Err(WonderdraftError::TooManyFiles);
        }
        *bytes = bytes.saturating_add(meta.len());
        if *bytes > limits.bytes {
            return Err(WonderdraftError::TooLarge);
        }
        let set = inside.parent().map(Path::to_owned).unwrap_or_default();
        let category = inside
            .components()
            .next()
            .filter(|_| inside.components().count() > 1)
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .unwrap_or_else(|| "sprites".to_owned());
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        art.push(Art {
            from: path,
            stem,
            category,
            set,
        });
    }
    Ok(())
}

/// The `.wonderdraft_symbols` of `folder`, or defaults if it has none or it can't be read as
/// one.
fn read_symbol_set(folder: &Path) -> Result<SymbolSet, WonderdraftError> {
    let path = folder.join(SYMBOLS_FILE);
    let Ok(meta) = fs::symlink_metadata(&path) else {
        return Ok(SymbolSet::default());
    };
    if meta.file_type().is_symlink() {
        return Err(WonderdraftError::Link { path });
    }
    if !meta.is_file() || meta.len() > MAX_SYMBOLS_BYTES {
        return Ok(SymbolSet::default());
    }
    let mut text = String::new();
    fs::File::open(&path)
        .and_then(|file| file.take(MAX_SYMBOLS_BYTES).read_to_string(&mut text))
        .map_err(WonderdraftError::io(&path))?;
    Ok(serde_json::from_str(&text).unwrap_or_default())
}

/// What a set's Assets are called: its `name`, or else its folder's name.
fn set_name(set: &SymbolSet, folder: &Path) -> String {
    set.name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .or_else(|| folder.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "Sprite".to_owned())
}

/// `text` as an id: lowercase ASCII letters and digits, with `-` between words.
fn slug(text: &str) -> String {
    let mut id = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            id.push(c.to_ascii_lowercase());
        } else if !id.is_empty() && !id.ends_with('-') {
            id.push('-');
        }
    }
    id.trim_end_matches('-').to_owned()
}

/// `id`, or `fallback` if it is empty, made unique among those `taken` so far by a number.
fn unique(taken: &mut BTreeMap<String, usize>, id: &str, fallback: &str) -> String {
    let base = if id.is_empty() { fallback } else { id };
    let count = taken.entry(base.to_owned()).or_insert(0);
    *count += 1;
    let id = if *count == 1 {
        base.to_owned()
    } else {
        format!("{base}-{count}")
    };
    // A numbered id can collide with one that had the number already, so take it as well.
    if id != base {
        taken.entry(id.clone()).or_insert(1);
    }
    id
}

/// The day the newest of `art` was last changed, as `YYYY-MM-DD`, for `modified`. The start of
/// 1970 if no file says when.
fn newest_date(art: &[Art]) -> String {
    let newest = art
        .iter()
        .filter_map(|piece| fs::metadata(&piece.from).and_then(|m| m.modified()).ok())
        .max()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_secs() / 86_400);
    let [year, month, day] = civil_date(i64::try_from(newest).unwrap_or(0));
    format!("{year:04}-{month:02}-{day:02}")
}

/// The year, month and day `days` after 1 January 1970 (Howard Hinnant's `civil_from_days`).
fn civil_date(days: i64) -> [i64; 3] {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    [year, month, day]
}

/// The width of the PNG at `path`, from its header, in Canvas units: Wonderdraft draws a
/// symbol a pixel to a map pixel, and a Canvas unit is a pixel of the Map at 100%.
fn png_width(path: &Path) -> Result<f64, WonderdraftError> {
    // Only the header: the art is copied, not decoded, and may be large.
    let mut bytes = Vec::with_capacity(24);
    fs::File::open(path)
        .and_then(|file| file.take(24).read_to_end(&mut bytes))
        .map_err(WonderdraftError::io(path))?;
    // The signature, then the IHDR chunk's length and type, then the width.
    let width = bytes
        .get(16..20)
        .filter(|_| bytes.starts_with(b"\x89PNG\r\n\x1a\n"))
        .and_then(|b| <[u8; 4]>::try_from(b).ok())
        .map(u32::from_be_bytes)
        .filter(|&w| w > 0);
    Ok(width.map_or(64.0, f64::from))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-set Wonderdraft pack in `root` with `count` PNGs of `size` bytes each.
    fn pack_of(root: &Path, count: usize, size: usize) -> PathBuf {
        let pack = root.join("Small Pack");
        let set = pack.join("sprites/trees/Oak");
        fs::create_dir_all(&set).unwrap();
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x10\0\0\0\x10".to_vec();
        png.resize(size.max(png.len()), 0);
        for i in 0..count {
            fs::write(set.join(format!("oak{i}.png")), &png).unwrap();
        }
        pack
    }

    #[test]
    fn the_art_is_capped_by_count_and_by_size() {
        let dir = tempfile::tempdir().unwrap();
        let pack = pack_of(dir.path(), 3, 100);
        let fits = Limits {
            bytes: 300,
            files: 3,
        };
        assert_eq!(plan_within(&pack, fits).unwrap().files.len(), 3);
        let few = Limits { files: 2, ..fits };
        assert!(matches!(
            plan_within(&pack, few),
            Err(WonderdraftError::TooManyFiles)
        ));
        let small = Limits { bytes: 299, ..fits };
        assert!(matches!(
            plan_within(&pack, small),
            Err(WonderdraftError::TooLarge)
        ));
    }

    #[test]
    fn an_oversized_settings_file_is_read_as_none() {
        let dir = tempfile::tempdir().unwrap();
        let pack = pack_of(dir.path(), 1, 30);
        let mut big = br#"{"name": "Named"}"#.to_vec();
        big.resize(usize::try_from(MAX_SYMBOLS_BYTES).unwrap() + 1, b' ');
        let set = pack.join("sprites/trees/Oak");
        fs::write(set.join(SYMBOLS_FILE), &big).unwrap();
        assert_eq!(read_symbol_set(&set).unwrap().name, None);
        big.truncate(usize::try_from(MAX_SYMBOLS_BYTES).unwrap());
        fs::write(set.join(SYMBOLS_FILE), &big).unwrap();
        assert_eq!(
            read_symbol_set(&set).unwrap().name.as_deref(),
            Some("Named")
        );
    }

    #[test]
    fn the_width_comes_from_the_header_alone() {
        let dir = tempfile::tempdir().unwrap();
        let pack = pack_of(dir.path(), 1, 4096);
        let png = pack.join("sprites/trees/Oak/oak0.png");
        assert_eq!(png_width(&png).unwrap(), 16.0);
    }

    #[test]
    fn slugs_are_valid_ids() {
        assert_eq!(slug("Lapis Pack 1"), "lapis-pack-1");
        assert_eq!(slug("Birch Trees (Autumn)"), "birch-trees-autumn");
        assert_eq!(slug("  --oak1--  "), "oak1");
        assert_eq!(slug("Éclair"), "clair");
        assert_eq!(slug("!!!"), "");
        assert!(is_valid_id(&slug("Huge Mountains")));
    }

    #[test]
    fn days_become_dates() {
        assert_eq!(civil_date(0), [1970, 1, 1]);
        assert_eq!(civil_date(17_928), [2019, 2, 1]);
        assert_eq!(civil_date(11_016), [2000, 2, 29]);
        assert_eq!(civil_date(20_787), [2026, 11, 30]);
    }

    #[test]
    fn numbers_sort_by_value() {
        let mut names = vec!["oak10", "oak2", "oak1", "birch", "oak"];
        names.sort_by_key(|n| natural_key(n));
        assert_eq!(names, ["birch", "oak", "oak1", "oak2", "oak10"]);
    }

    #[test]
    fn ids_are_made_unique() {
        let mut taken = BTreeMap::new();
        assert_eq!(unique(&mut taken, "oak", "asset"), "oak");
        assert_eq!(unique(&mut taken, "oak", "asset"), "oak-2");
        assert_eq!(unique(&mut taken, "oak-2", "asset"), "oak-2-2");
        assert_eq!(unique(&mut taken, "", "asset"), "asset");
    }
}
