//! Theme files: reading and writing a [`MapTheme`] as TOML, and finding the built-in ones.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::MapTheme;
use crate::asset::assets_dir;
use crate::background::Background;
use crate::color::Color;
use crate::file::{FORMAT_VERSION, FormatVersion};
use crate::fill::FillStyle;
use crate::label::LabelStyles;
use crate::path::PathStyle;
use crate::shore::ShoreStyle;

/// The folder of built-in themes, inside the assets folder.
const THEMES_DIR: &str = "themes";

/// The extension of a theme file.
const THEME_EXTENSION: &str = "toml";

/// Why a theme file could not be loaded.
#[derive(Debug, Error)]
pub enum ThemeError {
    /// The theme file could not be read.
    #[error("couldn't read {path}: {source}")]
    Read {
        /// The file that could not be read.
        path: PathBuf,
        /// Why it failed.
        source: std::io::Error,
    },
    /// The file is not valid TOML for a theme, such as a missing name or a misspelt field.
    #[error("the theme is not valid: {}", .0.to_string().trim_end())]
    Parse(#[from] toml::de::Error),
    /// The `format_version` is not `major.minor`.
    #[error("the theme's format_version “{0}” is not `major.minor`")]
    BadVersion(String),
    /// The theme follows a Map format this version can't read.
    #[error(
        "the theme uses Map format {found}, but this version reads {}.x",
        FORMAT_VERSION.major
    )]
    UnsupportedVersion {
        /// The theme's format version.
        found: FormatVersion,
    },
    /// The file has a field this version doesn't know, though its format is not newer.
    #[error("the theme has an unknown field `{0}`")]
    UnknownField(String),
    /// The theme could not be written as TOML.
    #[error("couldn't write the theme as TOML: {0}")]
    Serialize(#[from] toml::ser::Error),
    /// A setting is out of range; see [`MapTheme::problem`].
    #[error("the theme is not valid: {0}")]
    Invalid(String),
    /// The theme file at `path` is not a valid theme.
    #[error("{}: {source}", path.display())]
    InFile {
        /// The theme file.
        path: PathBuf,
        /// What is wrong with it.
        source: Box<ThemeError>,
    },
    /// The theme could not be written.
    #[error("couldn't save the theme to {path}: {source}")]
    Write {
        /// The file that could not be written.
        path: PathBuf,
        /// Why it failed.
        source: std::io::Error,
    },
}

impl ThemeError {
    /// This error, naming the file it came from when it doesn't already.
    fn in_file(self, path: &Path) -> Self {
        match self {
            ThemeError::Read { .. }
            | ThemeError::InFile { .. }
            | ThemeError::Write { .. }
            | ThemeError::Serialize(_) => self,
            other => ThemeError::InFile {
                path: path.to_path_buf(),
                source: Box::new(other),
            },
        }
    }
}

/// A theme file: the format version, then the theme's fields. A field left out takes the
/// value a new, empty Map has.
#[derive(Deserialize)]
struct ThemeIn {
    format_version: String,
    name: String,
    #[serde(default)]
    background: Option<Background>,
    #[serde(default)]
    land_fill: Option<Color>,
    #[serde(default)]
    fill_style: Option<FillStyle>,
    #[serde(default)]
    shore: Option<ShoreStyle>,
    #[serde(default)]
    lake_fill: Option<Color>,
    #[serde(default)]
    lake_shore: Option<ShoreStyle>,
    #[serde(default)]
    river_fill: Option<Color>,
    #[serde(default)]
    label_styles: Option<LabelStyles>,
    #[serde(default)]
    path_style: Option<PathStyle>,
    /// Fields this version doesn't know: a misspelling in a file of our format or older, or
    /// a field a newer minor format added.
    #[serde(flatten)]
    unknown: toml::Table,
}

/// What [`MapTheme::to_toml`] writes.
#[derive(Serialize)]
struct ThemeOut<'a> {
    format_version: String,
    #[serde(flatten)]
    theme: &'a MapTheme,
}

impl MapTheme {
    /// Reads a theme from theme file text. A minor format version newer than ours is read,
    /// since minor bumps only add optional fields, and fields it adds are ignored; in a file of
    /// our format or older an unknown field is refused, and so are a different major and a
    /// setting out of range.
    pub fn parse(text: &str) -> Result<Self, ThemeError> {
        let file: ThemeIn = toml::from_str(text)?;
        let found: FormatVersion = file
            .format_version
            .parse()
            .map_err(|()| ThemeError::BadVersion(file.format_version.clone()))?;
        if found.major != FORMAT_VERSION.major {
            return Err(ThemeError::UnsupportedVersion { found });
        }
        if found.minor <= FORMAT_VERSION.minor
            && let Some(field) = file.unknown.keys().next()
        {
            return Err(ThemeError::UnknownField(field.clone()));
        }
        let base = MapTheme::default();
        let theme = MapTheme {
            name: file.name.trim().to_owned(),
            background: file.background.unwrap_or(base.background),
            land_fill: file.land_fill.unwrap_or(base.land_fill),
            fill_style: file.fill_style.unwrap_or(base.fill_style),
            shore: file.shore.unwrap_or(base.shore),
            lake_fill: file.lake_fill.unwrap_or(base.lake_fill),
            lake_shore: file.lake_shore.unwrap_or(base.lake_shore),
            river_fill: file.river_fill.unwrap_or(base.river_fill),
            label_styles: file.label_styles.unwrap_or(base.label_styles),
            path_style: file.path_style.unwrap_or(base.path_style),
        };
        match theme.problem() {
            Some(problem) => Err(ThemeError::Invalid(problem)),
            None => Ok(theme),
        }
    }

    /// The theme as theme file text, in the shape [`parse`](Self::parse) reads.
    pub fn to_toml(&self) -> Result<String, ThemeError> {
        let out = ThemeOut {
            format_version: FORMAT_VERSION.to_string(),
            theme: self,
        };
        Ok(toml::to_string_pretty(&out)?)
    }

    /// Reads the theme file at `path`. Errors name the file.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, ThemeError> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path).map_err(|source| ThemeError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        Self::parse(&text).map_err(|err| err.in_file(path))
    }

    /// Writes the theme file to `path`, replacing any file there.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), ThemeError> {
        let path = path.as_ref();
        std::fs::write(path, self.to_toml()?).map_err(|source| ThemeError::Write {
            path: path.to_path_buf(),
            source,
        })
    }

    /// The themes that ship with the app, by file name. A theme that can't be loaded is
    /// returned among the problems and left out of the list.
    pub fn built_in() -> (Vec<Self>, Vec<ThemeError>) {
        Self::load_dir(&assets_dir().join(THEMES_DIR))
    }

    /// Every theme file (`*.toml`) in `dir`, by file name, and the problems of those that
    /// can't be loaded.
    fn load_dir(dir: &Path) -> (Vec<Self>, Vec<ThemeError>) {
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(source) => {
                let path = dir.to_path_buf();
                return (Vec::new(), vec![ThemeError::Read { path, source }]);
            }
        };
        let mut paths: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == THEME_EXTENSION))
            .collect();
        paths.sort();
        let mut themes = Vec::new();
        let mut problems = Vec::new();
        for path in paths {
            match Self::load(&path) {
                Ok(theme) => themes.push(theme),
                Err(err) => problems.push(err),
            }
        }
        (themes, problems)
    }
}
