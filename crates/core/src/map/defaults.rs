//! Map-wide defaults, and the Map's queries that resolve an Object's style against them.

use std::sync::LazyLock;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::Map;
use crate::color::Color;
use crate::extra::Extra;
use crate::fill::FillStyle;
use crate::id::Id;
use crate::label::{LabelStyles, ResolvedLabel};
use crate::node::{Lake, Landmass, Node, Object, ObjectKind};
use crate::path::PathStyle;
use crate::roughness::Roughness;
use crate::shore::{ShoreKind, ShoreStyle};

/// Map-wide defaults for Objects that don't override them.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct MapDefaults {
    /// The fill of a Landmass created without one of its own.
    #[serde(
        default = "default_land_fill",
        skip_serializing_if = "is_default_land_fill"
    )]
    pub land_fill: Color,
    /// The fill of a Lake created without one of its own. New Maps start with
    /// [`Lake::DEFAULT_FILL`]; a file saved without one reads with [`Lake::DEEP_FILL`], the
    /// color its Lakes were made with, so a Lake painted in it matches them.
    #[serde(
        default = "default_old_lake_fill",
        skip_serializing_if = "is_old_lake_fill"
    )]
    pub lake_fill: Color,
    /// The water color of a River drawn without one of its own: [`Lake::DEEP_FILL`] in new
    /// Maps and in files saved without one (format 1.40).
    #[serde(
        default = "default_old_lake_fill",
        skip_serializing_if = "is_old_lake_fill"
    )]
    pub river_fill: Color,
    /// The Roughness of every Landmass and Lake without its own.
    #[serde(default)]
    pub roughness: Roughness,
    /// The Fill style of every Landmass without its own. New Maps start with
    /// [`FillStyle::LANDMASS_DEFAULT`]; a file saved without one, from before it existed or
    /// with the Fill style flat, reads as flat.
    #[serde(default, skip_serializing_if = "FillStyle::is_flat")]
    pub fill_style: FillStyle,
    /// The Shore style of every Landmass without its own. New Maps start with
    /// [`ShoreStyle::landmass_default`]; a file saved without one reads with
    /// [`ShoreStyle::landmass_gradient`], the default it was drawn with.
    #[serde(default = "ShoreStyle::landmass_gradient")]
    pub shore: ShoreStyle,
    /// The Shore style of every Lake without its own: [`ShoreStyle::lake_default`] in new Maps
    /// and in files saved without one.
    #[serde(default = "ShoreStyle::lake_default")]
    pub lake_shore: ShoreStyle,
    /// The Label styles Labels refer to. Files saved before they existed get the default one.
    #[serde(default)]
    pub label_styles: LabelStyles,
    /// The Path style of a Path drawn without one picked: [`PathStyle::default`] in new Maps
    /// and in files saved without one (format 1.40).
    #[serde(default, skip_serializing_if = "is_default_path_style")]
    pub path_style: PathStyle,
    /// Fields from a newer file format that this version keeps without reading.
    #[serde(flatten)]
    pub extra: Extra,
}

fn default_land_fill() -> Color {
    Landmass::DEFAULT_FILL
}

fn is_default_land_fill(fill: &Color) -> bool {
    *fill == Landmass::DEFAULT_FILL
}

fn default_old_lake_fill() -> Color {
    Lake::DEEP_FILL
}

fn is_old_lake_fill(fill: &Color) -> bool {
    *fill == Lake::DEEP_FILL
}

fn is_default_path_style(style: &PathStyle) -> bool {
    *style == PathStyle::default()
}

impl Default for MapDefaults {
    fn default() -> Self {
        Self {
            land_fill: default_land_fill(),
            lake_fill: Lake::DEFAULT_FILL,
            river_fill: Lake::DEEP_FILL,
            roughness: Roughness::default(),
            fill_style: FillStyle::LANDMASS_DEFAULT,
            shore: ShoreStyle::landmass_default(),
            lake_shore: ShoreStyle::lake_default(),
            label_styles: LabelStyles::default(),
            path_style: PathStyle::default(),
            extra: Extra::new(),
        }
    }
}

impl MapDefaults {
    /// The Shore style default for a kind of Object.
    pub fn shore_for(&self, kind: ShoreKind) -> &ShoreStyle {
        match kind {
            ShoreKind::Landmass => &self.shore,
            ShoreKind::Lake => &self.lake_shore,
        }
    }
}

impl Map {
    /// The Map-wide defaults.
    pub fn defaults(&self) -> &MapDefaults {
        &self.defaults
    }

    /// The Roughness a Landmass or Lake is drawn with: its own, or the Map-wide default. A
    /// River is always smooth: its bends and banks are its detail. `None` for anything without
    /// an outline.
    pub fn roughness(&self, id: Id) -> Option<&Roughness> {
        let Node::Object(Object { kind, .. }) = self.node(id)? else {
            return None;
        };
        self.roughness_of(kind)
    }

    /// [`Map::roughness`] for an Object of this `kind`, for a caller that already has it.
    pub(crate) fn roughness_of<'a>(&'a self, kind: &'a ObjectKind) -> Option<&'a Roughness> {
        static SMOOTH: LazyLock<Roughness> = LazyLock::new(|| Roughness::new(0.0, 32.0, 0));
        kind.geometry()?;
        if matches!(kind, ObjectKind::River(_)) {
            return Some(&SMOOTH);
        }
        Some(kind.roughness().unwrap_or(&self.defaults.roughness))
    }

    /// The Fill style an Object is drawn with: a Landmass's own, or the Map-wide default.
    /// Flat for anything that is not a Landmass.
    pub fn fill_style(&self, id: Id) -> FillStyle {
        match self.node(id) {
            Some(Node::Object(Object {
                kind: ObjectKind::Landmass(landmass),
                ..
            })) => landmass
                .fill_style
                .clone()
                .unwrap_or_else(|| self.defaults.fill_style.clone()),
            _ => FillStyle::FLAT,
        }
    }

    /// The Shore style a Landmass or Lake is drawn with: its own, or the Map-wide default for
    /// its kind. `None` for anything without an outline.
    pub fn shore(&self, id: Id) -> Option<&ShoreStyle> {
        let Node::Object(Object { kind, .. }) = self.node(id)? else {
            return None;
        };
        let default = self.defaults.shore_for(kind.shore_kind()?);
        Some(kind.shore().unwrap_or(default))
    }

    /// The Label styles of the Map.
    pub fn label_styles(&self) -> &LabelStyles {
        &self.defaults.label_styles
    }

    /// A Label with its style applied. `None` for anything that is not a Label.
    pub fn resolved_label(&self, id: Id) -> Option<ResolvedLabel> {
        match self.node(id)? {
            Node::Object(Object {
                kind: ObjectKind::Label(label),
                ..
            }) => Some(label.resolve(&self.defaults.label_styles)),
            _ => None,
        }
    }

    /// The Labels that follow the style `style`, in no particular order.
    pub fn labels_using(&self, style: Id) -> Vec<Id> {
        self.entries
            .iter()
            .filter(|(_, entry)| {
                matches!(
                    &entry.node,
                    Node::Object(Object { kind: ObjectKind::Label(label), .. }) if label.style == style
                )
            })
            .map(|(&id, _)| id)
            .collect()
    }
}
