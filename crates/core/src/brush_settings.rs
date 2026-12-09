//! The brush settings a Map remembers: what each mode of the Land Brush and the Lake Brush was
//! last set to. Like the export settings they are a preference kept with the
//! Map, not Map content, and are written outside Commands (ADR 0020).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::extra::Extra;
use crate::land::{LakeShape, MAX_LAKE_DETAIL, MAX_LAKE_IRREGULARITY, MIN_LAKE_DETAIL};

/// The brush diameter every brush mode starts with, in Canvas units.
pub const DEFAULT_BRUSH_SIZE: f64 = 48.0;

/// The Land Brush's starting Irregularity: enough that strokes look natural, not round.
pub const DEFAULT_BRUSH_IRREGULARITY: f64 = 0.15;

/// The Lake Brush's starting Irregularity: full noise, so a click makes a natural Lake.
pub const DEFAULT_LAKE_IRREGULARITY: f64 = 1.0;

/// The Lake Brush's starting Detail.
pub const DEFAULT_LAKE_DETAIL: u32 = 2;

/// The seed a new Map's first Lake Brush stroke uses. Fixed, so a new Map always starts the same.
pub const DEFAULT_LAKE_SEED: u32 = 0x5EED_1A4E;

/// What one Land Brush mode (Paint or Erase) keeps.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct LandBrushSettings {
    /// The brush diameter, in Canvas units.
    pub size: f64,
    /// How far the brush pushes a stroke's outline out and in, as a share of its radius.
    pub irregularity: f64,
}

impl Default for LandBrushSettings {
    fn default() -> Self {
        Self {
            size: DEFAULT_BRUSH_SIZE,
            irregularity: DEFAULT_BRUSH_IRREGULARITY,
        }
    }
}

/// The brush diameter Raise and Lower start with, in Canvas units: a broad brush, as building
/// land up is broad work.
pub const DEFAULT_SCULPT_SIZE: f64 = 128.0;

/// How much one Raise or Lower click or dab moves the coast to start with: enough that a few
/// clicks grow a clear Landmass, which stops at about 0.6 of the brush's diameter.
pub const DEFAULT_SCULPT_STRENGTH: f64 = 0.4;

/// The least Strength: a click still makes land, but repeated clicks grow it very slowly.
pub const MIN_SCULPT_STRENGTH: f64 = 0.05;

/// Raise and Lower's starting Irregularity: a ragged coast, not a round one.
pub const DEFAULT_SCULPT_IRREGULARITY: f64 = 0.5;

/// What one Land Brush sculpt mode (Raise or Lower) keeps.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct SculptBrushSettings {
    /// The brush diameter, in Canvas units.
    pub size: f64,
    /// How much one click or dab moves the coast, from [`MIN_SCULPT_STRENGTH`] to 1: each click
    /// moves it less than the last, so land built by clicking grows and then stops.
    pub strength: f64,
    /// How ragged the coast each dab leaves is, from 0 (smooth) to 1. It shapes the outline
    /// only: a drag scatters islets (or pits) at every Irregularity.
    pub irregularity: f64,
}

impl Default for SculptBrushSettings {
    fn default() -> Self {
        Self {
            size: DEFAULT_SCULPT_SIZE,
            strength: DEFAULT_SCULPT_STRENGTH,
            irregularity: DEFAULT_SCULPT_IRREGULARITY,
        }
    }
}

/// The fields the removed Paint tool kept in the brush settings (format 1.21 to 1.32). A file
/// may still have them; they are dropped when it is read (ADR 0026).
const PAINT_TOOL_FIELDS: [&str; 3] = ["paint_color", "painting", "erasing"];

/// The settings of every brush mode, saved with the Map. Files saved before they existed get
/// the defaults, and so does any field a file leaves out.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct BrushSettings {
    /// The Land Brush's Paint mode.
    pub land_paint: LandBrushSettings,
    /// The Land Brush's Erase mode.
    pub land_erase: LandBrushSettings,
    /// The Land Brush's Raise mode.
    pub land_raise: SculptBrushSettings,
    /// The Land Brush's Lower mode.
    pub land_lower: SculptBrushSettings,
    /// The Lake Brush's Paint mode diameter, in Canvas units.
    pub water_paint_size: f64,
    /// The Lake Brush's Erase mode diameter, in Canvas units.
    pub water_erase_size: f64,
    /// How much noise shapes a Lake Brush stroke's shore, from 0 (round) to 1.
    pub water_irregularity: f64,
    /// How fine the Lake Brush's noise goes, from [`MIN_LAKE_DETAIL`] to [`MAX_LAKE_DETAIL`].
    pub water_detail: u32,
    /// The seed the next Lake Brush stroke uses; rolled after each committed stroke.
    pub water_seed: u32,
    /// Fields from a newer file format that this version keeps without reading.
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for BrushSettings {
    fn default() -> Self {
        Self {
            land_paint: LandBrushSettings::default(),
            land_erase: LandBrushSettings::default(),
            land_raise: SculptBrushSettings::default(),
            land_lower: SculptBrushSettings::default(),
            water_paint_size: DEFAULT_BRUSH_SIZE,
            water_erase_size: DEFAULT_BRUSH_SIZE,
            water_irregularity: DEFAULT_LAKE_IRREGULARITY,
            water_detail: DEFAULT_LAKE_DETAIL,
            water_seed: DEFAULT_LAKE_SEED,
            extra: Extra::new(),
        }
    }
}

impl BrushSettings {
    /// These are the settings of a Map whose brushes nobody has changed.
    pub(crate) fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// These settings without the removed Paint tool's fields, which [`Extra`] would otherwise
    /// keep and write back.
    pub(crate) fn without_paint_tool(mut self) -> Self {
        for field in PAINT_TOOL_FIELDS {
            self.extra.remove(field);
        }
        self
    }

    /// The shape the next Lake Brush stroke takes, with Irregularity and Detail kept in range.
    pub fn lake_shape(&self) -> LakeShape {
        LakeShape {
            irregularity: self.water_irregularity.clamp(0.0, MAX_LAKE_IRREGULARITY),
            detail: self.water_detail.clamp(MIN_LAKE_DETAIL, MAX_LAKE_DETAIL),
            seed: self.water_seed,
        }
    }

    /// Moves the Lake Brush on to a new seed, so the next stroke makes a different Lake, and
    /// returns it. The next seed depends only on the last, so it is the same on every machine.
    pub fn roll_lake_seed(&mut self) -> u32 {
        let next = mix(self.water_seed.wrapping_add(0x9E37_79B9));
        self.water_seed = if next == self.water_seed {
            next.wrapping_add(1)
        } else {
            next
        };
        self.water_seed
    }
}

/// Scrambles a `u32` (the "lowbias32" integer hash).
fn mix(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^ (x >> 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_partial_object_fills_the_rest_with_defaults() {
        let settings: BrushSettings =
            serde_json::from_str(r#"{"land_erase":{"size":120.0}}"#).expect("parses");
        assert_eq!(settings.land_erase.size, 120.0);
        assert_eq!(settings.land_erase.irregularity, DEFAULT_BRUSH_IRREGULARITY);
        assert_eq!(settings.land_paint, LandBrushSettings::default());
        assert_eq!(settings.land_raise, SculptBrushSettings::default());
    }

    #[test]
    fn raise_and_lower_settings_round_trip() {
        let settings: BrushSettings =
            serde_json::from_str(r#"{"land_lower":{"strength":0.75}}"#).expect("parses");
        assert_eq!(settings.land_lower.strength, 0.75);
        assert_eq!(settings.land_lower.size, DEFAULT_SCULPT_SIZE);
        assert_eq!(settings.land_raise, SculptBrushSettings::default());
        let json = serde_json::to_string(&settings).expect("serialises");
        let back: BrushSettings = serde_json::from_str(&json).expect("parses");
        assert_eq!(back, settings);
    }

    #[test]
    fn lake_brush_settings_default_when_left_out() {
        let settings: BrushSettings =
            serde_json::from_str(r#"{"water_detail":3}"#).expect("parses");
        assert_eq!(settings.water_detail, 3);
        assert_eq!(settings.water_irregularity, DEFAULT_LAKE_IRREGULARITY);
        assert_eq!(settings.water_seed, DEFAULT_LAKE_SEED);
    }

    #[test]
    fn a_file_from_before_the_lake_settings_reads() {
        let settings: BrushSettings =
            serde_json::from_str(r#"{"water_paint_size":64.0,"water_erase_size":32.0}"#)
                .expect("parses");
        assert_eq!(settings.water_paint_size, 64.0);
        assert_eq!(settings.water_irregularity, DEFAULT_LAKE_IRREGULARITY);
        assert_eq!(settings.water_detail, DEFAULT_LAKE_DETAIL);
        assert_eq!(settings.water_seed, DEFAULT_LAKE_SEED);
    }

    #[test]
    fn lake_brush_settings_round_trip() {
        let mut settings = BrushSettings {
            water_irregularity: 0.4,
            water_detail: 1,
            ..BrushSettings::default()
        };
        settings.roll_lake_seed();
        let json = serde_json::to_string(&settings).expect("serialises");
        let back: BrushSettings = serde_json::from_str(&json).expect("parses");
        assert_eq!(back, settings);
    }

    #[test]
    fn rolling_the_lake_seed_is_deterministic_and_changes_it() {
        let mut a = BrushSettings::default();
        let mut b = BrushSettings::default();
        let first = a.roll_lake_seed();
        assert_ne!(first, DEFAULT_LAKE_SEED);
        assert_eq!(a.water_seed, first);
        assert_eq!(b.roll_lake_seed(), first);
        let second = a.roll_lake_seed();
        assert_ne!(second, first);
        assert_eq!(b.roll_lake_seed(), second);
    }

    #[test]
    fn rolling_the_lake_seed_leaves_the_defaults() {
        let mut settings = BrushSettings::default();
        settings.roll_lake_seed();
        assert!(!settings.is_default());
    }

    #[test]
    fn the_lake_shape_follows_the_settings_and_stays_in_range() {
        let settings = BrushSettings::default();
        assert_eq!(
            settings.lake_shape(),
            LakeShape {
                irregularity: DEFAULT_LAKE_IRREGULARITY,
                detail: DEFAULT_LAKE_DETAIL,
                seed: DEFAULT_LAKE_SEED,
            }
        );
        let wild = BrushSettings {
            water_irregularity: 5.0,
            water_detail: 9,
            ..BrushSettings::default()
        };
        assert_eq!(wild.lake_shape().irregularity, MAX_LAKE_IRREGULARITY);
        assert_eq!(wild.lake_shape().detail, MAX_LAKE_DETAIL);
        let flat = BrushSettings {
            water_irregularity: -1.0,
            water_detail: 0,
            ..BrushSettings::default()
        };
        assert_eq!(flat.lake_shape().irregularity, 0.0);
        assert_eq!(flat.lake_shape().detail, MIN_LAKE_DETAIL);
    }

    #[test]
    fn the_paint_tool_fields_are_dropped() {
        let settings: BrushSettings = serde_json::from_str(
            r#"{"paint_color":[1,2,3,255],"painting":{"size":9.0},"erasing":{},"pencil":1}"#,
        )
        .expect("parses");
        let settings = settings.without_paint_tool();
        assert_eq!(settings.extra.len(), 1);
        assert_eq!(settings.extra["pencil"], 1);
        let empty: BrushSettings =
            serde_json::from_str(r#"{"painting":{"size":9.0}}"#).expect("parses");
        assert!(empty.without_paint_tool().is_default());
    }

    #[test]
    fn unknown_fields_round_trip() {
        let settings: BrushSettings =
            serde_json::from_str(r#"{"pencil":{"size":3}}"#).expect("parses");
        assert!(!settings.is_default());
        let json = serde_json::to_value(&settings).expect("serialises");
        assert_eq!(json["pencil"]["size"], 3);
    }
}
