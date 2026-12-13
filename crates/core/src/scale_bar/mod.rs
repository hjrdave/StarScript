//! Scale bars: a bar that shows distance in the Map's real-world units (ADR 0036).
//!
//! A Scale bar stores a length in real-world units, not in Canvas units. Its length on the
//! Canvas comes from the Map's scale each time it is drawn, so changing the scale changes the
//! drawn length and the bar always shows true distance.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::color::Color;
use crate::extra::Extra;
use crate::geometry::Point;
use crate::map::{DistanceUnit, Scale};

mod geometry;

pub use geometry::{ScaleBarBlock, ScaleBarGeometry, ScaleBarLabel};

/// The most divisions a Scale bar can have.
pub const MAX_SCALE_BAR_DIVISIONS: u32 = 100;

/// The most parts a Scale bar's first division can be split into.
pub const MAX_SCALE_BAR_SUBDIVISIONS: u32 = 20;

/// The largest a Scale bar's line thickness, height or text size can be, in Canvas units.
pub const MAX_SCALE_BAR_SIZE: f64 = 10_000.0;

/// How a Scale bar is drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ScaleBarStyle {
    /// Blocks that alternate between the color and the fill, outlined in the color.
    #[default]
    Blocks,
    /// One line along the bottom with a tick up from it at each division.
    Ticks,
    /// Two parallel lines joined at each division.
    DoubleLine,
}

/// Which numbers a Scale bar shows above itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ScaleBarLabels {
    /// No numbers.
    None,
    /// `0` and the full length.
    Ends,
    /// A number at each division.
    #[default]
    Divisions,
}

/// A bar that shows a real-world distance on the Map.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct ScaleBar {
    /// Where the bar's `0` end sits: the middle of its left end, in Canvas units.
    pub position: Point,
    /// Degrees clockwise about the position.
    pub rotation: f64,
    /// How long the bar is, in `unit`s.
    pub length: f64,
    /// The unit of `length` and of the labels.
    pub unit: DistanceUnit,
    /// How many equal parts the bar is divided into, from 1 to [`MAX_SCALE_BAR_DIVISIONS`].
    pub divisions: u32,
    /// How many parts the first division is split into, up to [`MAX_SCALE_BAR_SUBDIVISIONS`].
    /// 0 and 1 leave it whole.
    pub subdivisions: u32,
    /// How the bar is drawn.
    pub style: ScaleBarStyle,
    /// The color of the lines and of every other block.
    pub color: Color,
    /// The color of the blocks between the colored ones.
    pub fill: Color,
    /// How thick the lines are, in Canvas units.
    pub thickness: f64,
    /// How tall the bar is, in Canvas units.
    pub height: f64,
    /// Which numbers show above the bar.
    pub labels: ScaleBarLabels,
    /// Whether the last number is followed by the unit, as in `100 mi`.
    pub show_unit: bool,
    /// The height of the numbers' text, in Canvas units.
    pub text_size: f64,
    /// Fields from a newer file format that this version keeps without reading.
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for ScaleBar {
    /// A 100-mile bar at the workspace origin in four black and white blocks, numbered at
    /// each division.
    fn default() -> Self {
        Self {
            position: [0.0, 0.0],
            rotation: 0.0,
            length: 100.0,
            unit: DistanceUnit::Miles,
            divisions: 4,
            subdivisions: 0,
            style: ScaleBarStyle::Blocks,
            color: Color::BLACK,
            fill: Color::WHITE,
            thickness: 2.0,
            height: 12.0,
            labels: ScaleBarLabels::Divisions,
            show_unit: true,
            text_size: 16.0,
            extra: Extra::new(),
        }
    }
}

impl ScaleBar {
    /// A bar `length` `unit`s long with its `0` end at `position`, the other settings at their
    /// defaults.
    pub fn new(position: Point, length: f64, unit: DistanceUnit) -> Self {
        Self {
            position,
            length,
            unit,
            ..Self::default()
        }
    }

    /// How long the bar is on the Canvas at `scale`, in Canvas units. `None` when the scale
    /// is not a positive finite distance.
    pub fn canvas_length(&self, scale: &Scale) -> Option<f64> {
        let per_unit = scale.distance_per_unit;
        if !(per_unit.is_finite() && per_unit > 0.0) {
            return None;
        }
        let length = self.unit.convert(self.length, scale.unit) / per_unit;
        length.is_finite().then_some(length)
    }

    /// What is wrong with the bar's settings, if anything.
    pub fn problem(&self) -> Option<String> {
        if !(self.length.is_finite() && self.length > 0.0) {
            return Some(format!(
                "the length must be above 0 and finite, not {}",
                self.length
            ));
        }
        if !(1..=MAX_SCALE_BAR_DIVISIONS).contains(&self.divisions) {
            return Some(format!(
                "the divisions must be from 1 to {MAX_SCALE_BAR_DIVISIONS}, not {}",
                self.divisions
            ));
        }
        if self.subdivisions > MAX_SCALE_BAR_SUBDIVISIONS {
            return Some(format!(
                "the subdivisions must be at most {MAX_SCALE_BAR_SUBDIVISIONS}, not {}",
                self.subdivisions
            ));
        }
        for (what, size) in [
            ("line thickness", self.thickness),
            ("height", self.height),
            ("text size", self.text_size),
        ] {
            if !(size > 0.0 && size <= MAX_SCALE_BAR_SIZE) {
                return Some(format!(
                    "the {what} must be above 0 and at most {MAX_SCALE_BAR_SIZE}, not {size}"
                ));
            }
        }
        if !self.position.iter().all(|v| v.is_finite()) || !self.rotation.is_finite() {
            return Some("the position and rotation must be finite".into());
        }
        None
    }

    /// The bar moved by `offset` Canvas units, as duplicate and paste move it.
    pub fn translated(&self, offset: Point) -> Self {
        Self {
            position: [self.position[0] + offset[0], self.position[1] + offset[1]],
            ..self.clone()
        }
    }

    /// A bar in `unit` at `position` with the longest [`nice_length`] that fits in `width`
    /// Canvas units at `scale`. `None` when no positive length fits.
    pub fn fitting(scale: &Scale, unit: DistanceUnit, width: f64, position: Point) -> Option<Self> {
        let across = scale.unit.convert(width * scale.distance_per_unit, unit);
        Some(Self::new(position, nice_length(across)?, unit))
    }
}

/// The longest length of 1, 2 or 5 times a power of ten that is at most `max`, for a bar that
/// reads easily. `None` when `max` is not a positive finite number.
pub fn nice_length(max: f64) -> Option<f64> {
    if !(max.is_finite() && max > 0.0) {
        return None;
    }
    // `log10` can land a hair either side of a whole power, so try the powers around it.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "the log of a finite f64 is within ±400"
    )]
    let exponent = max.log10().floor() as i32;
    (exponent - 1..=exponent + 1)
        .rev()
        .flat_map(|power| [5.0, 2.0, 1.0].map(|step| times_power_of_ten(step, power)))
        .find(|&length| length <= max && length > 0.0)
}

/// `step * 10^power`, dividing for negative powers so `2 * 10^-2` is exactly `0.02`.
fn times_power_of_ten(step: f64, power: i32) -> f64 {
    if power < 0 {
        step / 10f64.powi(-power)
    } else {
        step * 10f64.powi(power)
    }
}
