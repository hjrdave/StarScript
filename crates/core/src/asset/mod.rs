//! Asset packs: the `pack.toml` format, its validation, and finding packs on disk (ADR 0003).
//!
//! Nothing here touches pixels. Rasterising art, Silhouettes and atlases live in `render`.
//!
//! An Asset pack is a folder holding a hand-editable `pack.toml` and image files:
//!
//! ```toml
//! [pack]
//! id = "kenney-cartography"          # lowercase letters, digits, `-` and `_`
//! name = "Kenney Cartography"
//! license = "CC0-1.0"                # the default for every Asset
//! license_url = "https://creativecommons.org/publicdomain/zero/1.0/"  # optional
//! credits = "Art by Kenney (kenney.nl)."
//! attribution_required = false       # optional; true means exports must credit it
//! default = false                    # optional; true makes the Asset browser select this pack
//! author = "Kenney"                  # optional default for every Asset
//! source_url = "https://kenney.nl/"  # optional default for every Asset
//! modified = "2024-05-01"            # optional default for every Asset
//!
//! [[asset]]
//! id = "mountain-1"
//! name = "Mountain"
//! category = "mountains"
//! tags = ["peak", "rocky"]           # optional
//! file = "art/mountain-1.svg"        # SVG or PNG, relative to the pack folder
//! anchor = [0.5, 0.92]               # the ground point, as fractions of the art's width and height
//! width = 64.0                       # default width in Canvas units; height follows the art
//! silhouette = "silhouettes/mountain-1.png"  # optional
//! variant_group = "mountains"        # optional
//! tint_from_fill = false             # optional; true multiplies the art by the Stamp's fill
//! author = "Kenney"                  # these four fall back to the [pack] values
//! source_url = "https://kenney.nl/assets/cartography-pack"
//! license = "CC0-1.0"
//! modified = "2024-05-01"
//! ```
//!
//! A pack can also hold **textures**: seamless tiling PNG images that a Landmass's Fill style
//! blends over its color (ADR 0015). Each is a `[[texture]]` table:
//!
//! ```toml
//! [[texture]]
//! id = "parchment"
//! name = "Parchment"
//! file = "textures/parchment.png"    # a PNG that tiles seamlessly
//! tags = ["paper"]                   # optional
//! author = "Kenney"                  # these four fall back to the [pack] values
//! source_url = "https://kenney.nl/"
//! license = "CC0-1.0"
//! modified = "2024-05-01"
//! ```
//!
//! A pack can also hold **Map themes** (ADR 0037): theme files, each a `[[theme]]` table.
//! Reading the pack checks that each file is a valid theme:
//!
//! ```toml
//! [[theme]]
//! id = "dusk"
//! name = "Dusk"                      # the name the theme is listed under
//! file = "themes/dusk.toml"          # a theme file, relative to the pack folder
//! ```
//!
//! Assets and textures are referenced as `pack-id/asset-id` ([`AssetRef`]); their ids are
//! separate, so a texture and an Asset in one pack may share an id.

mod add;
mod credits;
mod install;
mod library;
mod manage;
mod manifest;
mod unzip;
mod wonderdraft;

use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub use add::{
    AddPackError, AddStep, AddedPack, ImportError, MakeSilhouettes, StagingDir, TrashPack,
};
pub use credits::{AttributedAsset, PackCredit, credit_lines};
pub(crate) use install::user_data_dir;
pub use install::{PACK_MANIFEST, assets_dir};
pub use library::{LoadProblem, PackLibrary, PackRoots};
pub use manage::{
    DeleteError, EditError, InstallError, InstallProgress, MAX_PACK_BYTES, MAX_PACK_FILES,
    PackDetails, TrashError,
};
pub use manifest::{ManifestError, ManifestErrors, parse_manifest, read_pack};
pub use unzip::{UnzipError, is_zip, unzip_pack};
pub use wonderdraft::{
    TODO_LICENSE, WonderdraftError, WonderdraftImport, pack_id as wonderdraft_pack_id, plan_import,
};

/// One Asset pack, as read from its manifest.
#[derive(Clone, PartialEq, Debug)]
pub struct Pack {
    /// The pack's id, which Asset references start with.
    pub id: String,
    /// The pack's display name.
    pub name: String,
    /// The folder holding `pack.toml`. Asset files are relative to it.
    pub dir: PathBuf,
    /// The pack's license.
    pub license: String,
    /// Where the license text can be read.
    pub license_url: Option<String>,
    /// Free-form credits text shown wherever the pack is credited.
    pub credits: String,
    /// The author `[pack]` gives, which every Asset without its own takes.
    pub author: Option<String>,
    /// Whether a Map using this pack's Assets must credit it on export.
    pub attribution_required: bool,
    /// Whether the Asset browser selects this pack. At most one pack should be flagged.
    pub default: bool,
    /// Where the pack was found.
    pub source: PackSource,
    /// In manifest order.
    pub assets: Vec<Asset>,
    /// The pack's textures, in manifest order.
    pub textures: Vec<Texture>,
    /// The pack's Map themes, in manifest order.
    pub themes: Vec<PackTheme>,
}

impl Pack {
    /// The Asset with id `id`, if the pack has it.
    pub fn asset(&self, id: &str) -> Option<&Asset> {
        self.assets.iter().find(|asset| asset.id == id)
    }

    /// The texture with id `id`, if the pack has it.
    pub fn texture(&self, id: &str) -> Option<&Texture> {
        self.textures.iter().find(|texture| texture.id == id)
    }

    /// The Map theme with id `id`, if the pack has it.
    pub fn theme(&self, id: &str) -> Option<&PackTheme> {
        self.themes.iter().find(|theme| theme.id == id)
    }

    /// Reads the Map theme `theme` of this pack from its theme file.
    pub fn load_theme(
        &self,
        theme: &PackTheme,
    ) -> Result<crate::theme::MapTheme, crate::theme::ThemeError> {
        crate::theme::MapTheme::load(self.path(&theme.file))
    }

    /// The Assets in `group`, in manifest order.
    pub fn variant_group<'a>(&'a self, group: &'a str) -> impl Iterator<Item = &'a Asset> + 'a {
        self.assets
            .iter()
            .filter(move |asset| asset.variant_group.as_deref() == Some(group))
    }

    /// The absolute path of a file named in the manifest.
    pub fn path(&self, file: &std::path::Path) -> PathBuf {
        self.dir.join(file)
    }
}

/// Where a pack was found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PackSource {
    /// Installed with the app (the repo's `assets/packs` in development).
    BuiltIn,
    /// The per-user packs folder. Unsupported in v1, but loaded.
    User,
}

/// One piece of map art.
#[derive(Clone, PartialEq, Debug)]
pub struct Asset {
    /// The Asset's id within its pack.
    pub id: String,
    /// The Asset's display name.
    pub name: String,
    /// The category it is listed under.
    pub category: String,
    /// Search tags.
    pub tags: Vec<String>,
    /// Relative to the pack folder.
    pub file: PathBuf,
    /// The format of the art file.
    pub format: ArtFormat,
    /// The ground point, as fractions of the art's width and height from its top-left.
    pub anchor: [f64; 2],
    /// Default width in Canvas units. The height follows the art's aspect ratio.
    pub width: f64,
    /// Relative to the pack folder.
    pub silhouette: Option<PathBuf>,
    /// The Variant group the Asset belongs to, if any.
    pub variant_group: Option<String>,
    /// Multiplies the art by the Stamp's fill color, so white art takes the land color and
    /// black lines stay black, as Wonderdraft's `sample_color` symbols draw.
    pub tint_from_fill: bool,
    /// Who made the Asset.
    pub author: String,
    /// Where the Asset came from, if it says.
    pub source_url: Option<String>,
    /// The Asset's license.
    pub license: String,
    /// `YYYY-MM-DD`.
    pub modified: String,
}

/// One seamless tiling image, for a Fill style's texture.
#[derive(Clone, PartialEq, Debug)]
pub struct Texture {
    /// The texture's id within its pack.
    pub id: String,
    /// The texture's display name.
    pub name: String,
    /// Search tags.
    pub tags: Vec<String>,
    /// A PNG, relative to the pack folder.
    pub file: PathBuf,
    /// Who made the texture.
    pub author: String,
    /// Where the texture came from, if it says.
    pub source_url: Option<String>,
    /// The texture's license.
    pub license: String,
    /// `YYYY-MM-DD`.
    pub modified: String,
}

/// A Map theme in a pack: a theme file listed in the manifest.
#[derive(Clone, PartialEq, Debug)]
pub struct PackTheme {
    /// The theme's id within its pack.
    pub id: String,
    /// The name the theme is listed under.
    pub name: String,
    /// The theme file, relative to the pack folder.
    pub file: PathBuf,
}

/// How an Asset's art is stored, from its file extension.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ArtFormat {
    /// Rasterised at whatever scale is needed.
    Svg,
    /// Used at its native resolution.
    Png,
}

impl ArtFormat {
    /// The format a file's extension names, or `None` if it is not Asset art.
    pub fn from_path(path: &std::path::Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        match extension.as_str() {
            "svg" => Some(ArtFormat::Svg),
            "png" => Some(ArtFormat::Png),
            _ => None,
        }
    }
}

/// A reference to one Asset, written `pack-id/asset-id`.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct AssetRef {
    /// The id of the pack.
    pub pack: String,
    /// The id of the Asset within the pack.
    pub asset: String,
}

impl AssetRef {
    /// Fails unless both ids are valid ([`is_valid_id`]).
    pub fn new(pack: impl Into<String>, asset: impl Into<String>) -> Result<Self, AssetRefError> {
        let (pack, asset) = (pack.into(), asset.into());
        if !is_valid_id(&pack) || !is_valid_id(&asset) {
            return Err(AssetRefError(format!("{pack}/{asset}")));
        }
        Ok(Self { pack, asset })
    }
}

impl fmt::Display for AssetRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.pack, self.asset)
    }
}

/// A string that is not a valid `pack-id/asset-id`.
#[derive(Clone, PartialEq, Eq, Debug, thiserror::Error)]
#[error("`{0}` is not a valid Asset reference; expected `pack-id/asset-id`")]
pub struct AssetRefError(String);

impl FromStr for AssetRef {
    type Err = AssetRefError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (pack, asset) = s.split_once('/').ok_or_else(|| AssetRefError(s.into()))?;
        AssetRef::new(pack, asset).map_err(|_| AssetRefError(s.into()))
    }
}

impl Serialize for AssetRef {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for AssetRef {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

impl schemars::JsonSchema for AssetRef {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "AssetRef".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "pattern": "^[a-z0-9][a-z0-9_-]*/[a-z0-9][a-z0-9_-]*$",
        })
    }
}

/// Pack and Asset ids: a lowercase letter or digit, then lowercase letters, digits, `-` and `_`.
pub(crate) fn is_valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_refs_round_trip_through_text() {
        let reference: AssetRef = "kenney/mountain-1".parse().unwrap();
        assert_eq!(reference, AssetRef::new("kenney", "mountain-1").unwrap());
        assert_eq!(reference.to_string(), "kenney/mountain-1");
        let json = serde_json::to_string(&reference).unwrap();
        assert_eq!(json, "\"kenney/mountain-1\"");
        assert_eq!(serde_json::from_str::<AssetRef>(&json).unwrap(), reference);
    }

    #[test]
    fn malformed_asset_refs_are_rejected() {
        for bad in [
            "",
            "kenney",
            "kenney/",
            "/mountain",
            "a/b/c",
            "Kenney/m",
            "k/m 1",
        ] {
            assert!(bad.parse::<AssetRef>().is_err(), "{bad:?} parsed");
        }
    }
}
