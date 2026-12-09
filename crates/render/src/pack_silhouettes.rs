//! Generating the Silhouettes of a whole Asset pack on disk (ADR 0003).
//!
//! For each Asset without a hand-authored Silhouette, [`generate_for_pack`] rasterises its art
//! with the longer side [`Options::size`] pixels (PNG art keeps its own size), fills it inward
//! from the outer edge ([`crate::silhouette::generate`]), writes `silhouettes/<asset-id>.png`,
//! and sets the Asset's `silhouette` field in `pack.toml`, keeping the rest of the file as
//! written. A `silhouette` naming any other file is hand-authored and left alone. Existing
//! generated files are kept unless [`Options::force`] is set.
//!
//! The `silhouettes` and `import-wonderdraft` tools both run it.

use std::path::{Path, PathBuf};

use starscript_core::asset::{ManifestErrors, PACK_MANIFEST, PackSource, parse_manifest};

use crate::raster::{Art, ArtError, Raster};
use crate::silhouette;

/// How Silhouettes are generated.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Pixels on the longer side of SVG art when rasterised.
    pub size: u32,
    /// The widest break in an outline, in pixels, that still counts as closed.
    pub gap: u32,
    /// Regenerate Silhouettes whose file already exists.
    pub force: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            size: 512,
            gap: 2,
            force: false,
        }
    }
}

/// What happened to one Asset's Silhouette.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// The Asset names a Silhouette that wasn't generated, so it was left alone.
    HandAuthored,
    /// The generated Silhouette already exists and [`Options::force`] is off.
    UpToDate,
    /// A Silhouette was written to `path` (relative to the pack folder).
    Written {
        /// The file, such as `silhouettes/oak-1.png`.
        path: PathBuf,
        /// Its width in pixels.
        width: u32,
        /// Its height in pixels.
        height: u32,
    },
}

impl std::fmt::Display for Outcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::HandAuthored => f.write_str("hand-authored Silhouette, skipped"),
            Self::UpToDate => f.write_str("up to date"),
            Self::Written {
                path,
                width,
                height,
            } => write!(f, "wrote {} ({width}x{height})", path.display()),
        }
    }
}

/// Why a pack's Silhouettes could not be generated.
#[derive(Debug, thiserror::Error)]
pub enum PackSilhouettesError {
    /// A file could not be read or written.
    #[error("{}: {source}", path.display())]
    Io {
        /// The file or folder.
        path: PathBuf,
        /// What went wrong.
        source: std::io::Error,
    },
    /// `pack.toml` is not a valid manifest.
    #[error(transparent)]
    Manifest(#[from] ManifestErrors),
    /// `pack.toml` could not be edited.
    #[error("{}: {source}", path.display())]
    Toml {
        /// The manifest.
        path: PathBuf,
        /// What went wrong.
        source: toml_edit::TomlError,
    },
    /// An Asset's art could not be loaded.
    #[error("{id}: {}", chain(source))]
    Art {
        /// The Asset's id.
        id: String,
        /// What went wrong.
        source: ArtError,
    },
    /// A Silhouette could not be written.
    #[error("{}: cannot be written: {source}", path.display())]
    Png {
        /// The file.
        path: PathBuf,
        /// What went wrong.
        source: image::ImageError,
    },
}

/// `err` and every error beneath it, joined with `: `.
fn chain(err: &dyn std::error::Error) -> String {
    let mut message = err.to_string();
    let mut cause = err.source();
    while let Some(inner) = cause {
        message.push_str(&format!(": {inner}"));
        cause = inner.source();
    }
    message
}

/// Generates the Silhouettes of the pack in `pack` (the folder holding `pack.toml`), calling
/// `report` after each Asset. Returns whether `pack.toml` was changed.
pub fn generate_for_pack(
    pack: &Path,
    options: Options,
    mut report: impl FnMut(&str, &Outcome),
) -> Result<bool, PackSilhouettesError> {
    let manifest_path = pack.join(PACK_MANIFEST);
    let text =
        std::fs::read_to_string(&manifest_path).map_err(|source| PackSilhouettesError::Io {
            path: manifest_path.clone(),
            source,
        })?;
    let parsed = parse_manifest(&manifest_path, &text, PackSource::User)?;
    let mut document: toml_edit::DocumentMut =
        text.parse().map_err(|source| PackSilhouettesError::Toml {
            path: manifest_path.clone(),
            source,
        })?;

    let mut edited = false;
    for asset in &parsed.assets {
        let generated = PathBuf::from(format!("silhouettes/{}.png", asset.id));
        let outcome = match &asset.silhouette {
            Some(path) if *path != generated => Outcome::HandAuthored,
            Some(_) if !options.force && pack.join(&generated).is_file() => Outcome::UpToDate,
            _ => {
                let art = Art::load(&parsed.path(&asset.file)).map_err(|source| {
                    PackSilhouettesError::Art {
                        id: asset.id.clone(),
                        source,
                    }
                })?;
                let mask = silhouette::generate(&art.rasterise_fit(options.size), options.gap);
                write_png(&pack.join(&generated), &mask)?;
                if asset.silhouette.is_none() {
                    edited |= set_silhouette(&mut document, &asset.id, &generated);
                }
                Outcome::Written {
                    path: generated,
                    width: mask.width,
                    height: mask.height,
                }
            }
        };
        report(&asset.id, &outcome);
    }
    if edited {
        std::fs::write(&manifest_path, document.to_string()).map_err(|source| {
            PackSilhouettesError::Io {
                path: manifest_path,
                source,
            }
        })?;
    }
    Ok(edited)
}

fn write_png(path: &Path, mask: &Raster) -> Result<(), PackSilhouettesError> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|source| PackSilhouettesError::Io {
            path: dir.to_owned(),
            source,
        })?;
    }
    image::save_buffer(
        path,
        &mask.unpremultiplied(),
        mask.width,
        mask.height,
        image::ExtendedColorType::Rgba8,
    )
    .map_err(|source| PackSilhouettesError::Png {
        path: path.to_owned(),
        source,
    })
}

/// Sets the `silhouette` of the Asset `id` in `document` to `path`. Returns whether it was
/// found.
fn set_silhouette(document: &mut toml_edit::DocumentMut, id: &str, path: &Path) -> bool {
    let Some(assets) = document
        .get_mut("asset")
        .and_then(toml_edit::Item::as_array_of_tables_mut)
    else {
        return false;
    };
    let value = path.to_string_lossy().replace('\\', "/");
    let mut found = false;
    for table in assets.iter_mut() {
        if table.get("id").and_then(toml_edit::Item::as_str) == Some(id) {
            table.insert("silhouette", toml_edit::value(value.clone()));
            found = true;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 4x4 PNG of solid ink.
    fn write_art(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        image::save_buffer(
            path,
            &[0, 0, 0, 255].repeat(16),
            4,
            4,
            image::ExtendedColorType::Rgba8,
        )
        .unwrap();
    }

    fn pack(dir: &Path, silhouette: Option<&str>) {
        write_art(&dir.join("art/oak.png"));
        let silhouette = silhouette.map_or(String::new(), |s| format!("silhouette = \"{s}\"\n"));
        std::fs::write(
            dir.join(PACK_MANIFEST),
            format!(
                "# kept\n[pack]\nid = \"p\"\nname = \"P\"\nlicense = \"CC0-1.0\"\ncredits = \"A\"\nauthor = \"A\"\n\
                 modified = \"2026-01-01\"\n\n[[asset]]\nid = \"oak\"\nname = \"Oak\"\n\
                 category = \"trees\"\nfile = \"art/oak.png\"\nanchor = [0.5, 1.0]\n\
                 width = 4.0\n{silhouette}"
            ),
        )
        .unwrap();
    }

    fn run(dir: &Path, options: Options) -> (bool, Vec<Outcome>) {
        let mut outcomes = Vec::new();
        let edited = generate_for_pack(dir, options, |_, o| outcomes.push(o.clone())).unwrap();
        (edited, outcomes)
    }

    #[test]
    fn writes_the_silhouette_and_names_it_in_the_manifest() {
        let dir = tempfile::tempdir().unwrap();
        pack(dir.path(), None);
        let (edited, outcomes) = run(dir.path(), Options::default());
        assert!(edited);
        assert!(matches!(
            &outcomes[..],
            [Outcome::Written {
                width: 4,
                height: 4,
                ..
            }]
        ));
        assert!(dir.path().join("silhouettes/oak.png").is_file());
        let text = std::fs::read_to_string(dir.path().join(PACK_MANIFEST)).unwrap();
        assert!(text.starts_with("# kept\n"), "comments are kept: {text}");
        assert!(
            text.contains("silhouette = \"silhouettes/oak.png\""),
            "{text}"
        );

        // A second run finds it up to date; `force` writes it again without editing the file.
        assert_eq!(
            run(dir.path(), Options::default()),
            (false, vec![Outcome::UpToDate])
        );
        let forced = Options {
            force: true,
            ..Options::default()
        };
        let (edited, outcomes) = run(dir.path(), forced);
        assert!(!edited);
        assert!(matches!(&outcomes[..], [Outcome::Written { .. }]));
    }

    #[test]
    fn leaves_a_hand_authored_silhouette_alone() {
        let dir = tempfile::tempdir().unwrap();
        pack(dir.path(), Some("art/oak.png"));
        assert_eq!(
            run(dir.path(), Options::default()),
            (false, vec![Outcome::HandAuthored])
        );
        assert!(!dir.path().join("silhouettes").exists());
    }

    #[test]
    fn a_missing_manifest_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let err = generate_for_pack(dir.path(), Options::default(), |_, _| {}).unwrap_err();
        assert!(matches!(err, PackSilhouettesError::Io { .. }), "{err}");
    }
}
