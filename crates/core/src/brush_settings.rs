//! The brush settings a Map remembers: what each mode of the Land Brush, the Lake Brush and the
//! Paint tool was last set to. Like the export settings they are a preference kept with the
//! Map, not Map content, and are written outside Commands (ADR 0020).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::color::Color;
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

/// How much one Raise or Lower pass moves the coast to start with, as a share of the radius.
pub const DEFAULT_SCULPT_STRENGTH: f64 = 0.4;

/// The least Strength: below it a pass would do nothing anyone could see.
pub const MIN_SCULPT_STRENGTH: f64 = 0.05;

/// Raise and Lower's starting Irregularity.
pub const DEFAULT_SCULPT_IRREGULARITY: f64 = 0.5;

/// What one Land Brush sculpt mode (Raise or Lower) keeps.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct SculptBrushSettings {
    /// The brush diameter, in Canvas units.
    pub size: f64,
    /// How much one pass moves the coast, as a share of the brush radius, from
    /// [`MIN_SCULPT_STRENGTH`] to 1.
    pub strength: f64,
    /// How much the noise varies each dab, from 0 (smooth) to 1: the bays and specks it makes.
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

/// What one Paint tool mode (Paint or Erase) keeps: the settings a stroke in that mode takes.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct PaintBrushSettings {
    /// The brush diameter, in Canvas units.
    pub size: f64,
    /// How soft the brush edge is, from 0 (hard) to 1.
    pub softness: f64,
    /// How strong a stroke is, from 0 to 1.
    pub opacity: f64,
}

impl Default for PaintBrushSettings {
    fn default() -> Self {
        Self {
            size: DEFAULT_BRUSH_SIZE,
            softness: 0.3,
            opacity: 1.0,
        }
    }
}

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
    /// The Paint tool's colour. Only its Paint mode uses it.
    pub paint_color: Color,
    /// The Paint tool's Paint mode.
    pub painting: PaintBrushSettings,
    /// The Paint tool's Erase mode.
    pub erasing: PaintBrushSettings,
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
            paint_color: Color::rgb(0xc2, 0x4d, 0x3a),
            painting: PaintBrushSettings::default(),
            erasing: PaintBrushSettings::default(),
            extra: Extra::new(),
        }
    }
}

impl BrushSettings {
    /// These are the settings of a Map whose brushes nobody has changed.
    pub(crate) fn is_default(&self) -> bool {
        *self == Self::default()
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
        assert_eq!(settings.painting, PaintBrushSettings::default());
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
    fn unknown_fields_round_trip() {
        let settings: BrushSettings =
            serde_json::from_str(r#"{"pencil":{"size":3}}"#).expect("parses");
        assert!(!settings.is_default());
        let json = serde_json::to_value(&settings).expect("serialises");
        assert_eq!(json["pencil"]["size"], 3);
    }
}
