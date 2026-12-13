//! Map themes: a named set of the Map's look settings that one Command applies (ADR 0039).
//!
//! A theme holds the same pieces a template sets for a new Map (the background and the look
//! part of [`MapDefaults`]), so it reuses their types. It is saved as a small TOML theme file:
//!
//! ```toml
//! format_version = "1.41"   # the Map file format whose shapes the file follows
//! name = "Night"
//! land_fill = "#303440"
//! lake_fill = "#202848"
//! river_fill = "#222a4a"
//!
//! [background]              # as a Map file's background
//! water = "#101830"
//!
//! [fill_style]              # as the Map's default Fill style; {} is flat
//! [shore]                   # the default Shore style of Landmasses
//! [lake_shore]              # ... and of Lakes and Rivers
//! [path_style]              # the default Path style
//! [[label_styles]]          # the Label styles, matched to the Map's by id, then by name
//! ```
//!
//! Every field but `format_version` and `name` may be left out and takes the value a new,
//! empty Map has.

mod file;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::background::Background;
use crate::color::Color;
use crate::fill::FillStyle;
use crate::label::LabelStyles;
use crate::map::{Map, MapDefaults};
use crate::path::PathStyle;
use crate::shore::ShoreStyle;
use crate::template::MapTemplate;

pub use file::ThemeError;

/// A named set of a Map's look settings (ADR 0039). Applying it sets the background and the
/// Map-wide defaults, and restyles the Objects that follow them.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct MapTheme {
    /// The name the theme is listed under.
    pub name: String,
    /// The background of the Canvas and every Artboard. Its texture seed is not part of the
    /// look: applying keeps each board's own sheet, and a theme made from a Map has seed 0.
    pub background: Background,
    /// The fill color of Landmasses.
    pub land_fill: Color,
    /// The Fill style of Landmasses.
    pub fill_style: FillStyle,
    /// The Shore style of Landmasses.
    pub shore: ShoreStyle,
    /// The fill color of Lakes.
    pub lake_fill: Color,
    /// The Shore style of Lakes, which Rivers use too.
    pub lake_shore: ShoreStyle,
    /// The water color of Rivers.
    pub river_fill: Color,
    /// The Label styles. Applying matches each to the Map's style with its id, else its name,
    /// and adds the rest.
    pub label_styles: LabelStyles,
    /// The Path style of Paths.
    pub path_style: PathStyle,
}

impl Default for MapTheme {
    /// The look of a new, empty Map, named "Untitled".
    fn default() -> Self {
        Self::from_parts("Untitled", &Background::default(), &MapDefaults::default())
    }
}

impl MapTheme {
    /// A theme with `name` from a background and Map-wide defaults, such as a template's.
    pub fn from_parts(name: &str, background: &Background, defaults: &MapDefaults) -> Self {
        let mut background = background.clone();
        background.texture.seed = 0;
        Self {
            name: name.trim().to_owned(),
            background,
            land_fill: defaults.land_fill,
            fill_style: defaults.fill_style.clone(),
            shore: defaults.shore.clone(),
            lake_fill: defaults.lake_fill,
            lake_shore: defaults.lake_shore.clone(),
            river_fill: defaults.river_fill,
            label_styles: defaults.label_styles.clone(),
            path_style: defaults.path_style.clone(),
        }
    }

    /// A theme named after `template` that gives a Map the look new Maps from it get.
    pub fn from_template(template: &MapTemplate) -> Self {
        Self::from_parts(template.name(), template.background(), template.defaults())
    }

    /// A theme with `name` that gives a Map the look of `map`: its Canvas background and the
    /// look part of its Map-wide defaults.
    pub fn from_map(name: &str, map: &Map) -> Self {
        Self::from_parts(name, &map.canvas().background, map.defaults())
    }

    /// Why the theme can't be applied, if it can't: its name is empty, or a setting is out of
    /// range.
    pub fn problem(&self) -> Option<String> {
        if self.name.trim().is_empty() {
            return Some("the name is empty".into());
        }
        let mut names = std::collections::HashSet::new();
        self.background
            .problem()
            .map(|problem| format!("the background is invalid: {problem}"))
            .or_else(|| {
                self.fill_style
                    .problem()
                    .map(|problem| format!("the Fill style is invalid: {problem}"))
            })
            .or_else(|| {
                [("Landmass", &self.shore), ("Lake", &self.lake_shore)]
                    .into_iter()
                    .find_map(|(kind, shore)| {
                        shore
                            .problem()
                            .map(|problem| format!("the {kind} Shore style is invalid: {problem}"))
                    })
            })
            .or_else(|| {
                self.label_styles.iter().find_map(|style| {
                    let name = style.name.trim();
                    if let Some(problem) = style.problem() {
                        Some(format!("the Label style “{name}” is invalid: {problem}"))
                    } else if !names.insert(name.to_owned()) {
                        Some(format!("two Label styles are named “{name}”"))
                    } else {
                        None
                    }
                })
            })
            .or_else(|| {
                self.path_style
                    .problem()
                    .map(|problem| format!("the Path style is invalid: {problem}"))
            })
    }
}
