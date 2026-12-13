//! Windroses: a compass rose with rhumb lines radiating across the Map (ADR 0035).
//!
//! A Windrose stores only its settings. Its star and its rhumb lines are generated from them,
//! the rhumb lines clipped to whatever area the caller asks for, so render can draw just the
//! visible part and export the whole Map.
//!
//! Angles are degrees clockwise from north, which points up the Map (towards -y).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::asset::AssetRef;
use crate::color::Color;
use crate::extra::Extra;
use crate::geometry::{Point, Rect, clip};
use crate::path::{MAX_PATH_WIDTH, MIN_PATH_WIDTH, PathPattern, PathStyle};

/// The smallest a Windrose can be, in Canvas units from its center to a long point's tip.
pub const MIN_WINDROSE_SIZE: f64 = 1.0;

/// The largest a Windrose can be, in Canvas units from its center to a long point's tip.
pub const MAX_WINDROSE_SIZE: f64 = 100_000.0;

/// The numbers of points a Windrose's star can have.
pub const WINDROSE_POINTS: [u32; 4] = [4, 8, 16, 32];

/// The most rhumb lines a Windrose can have.
pub const MAX_RHUMB_LINES: u32 = 64;

/// The longest a rhumb line can be set, in Canvas units.
pub const MAX_RHUMB_LENGTH: f64 = 1_000_000.0;

/// How far a point's sides reach out, as a fraction of its length.
const WAIST: f64 = 0.25;

/// How long each tier of points is, as a fraction of the size: the four cardinal points, then
/// the four between them, then the eight between those, then the sixteen between those.
const TIER_LENGTHS: [f64; 4] = [1.0, 0.7, 0.5, 0.35];

/// How a Windrose's rose is drawn.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RoseStyle {
    /// The generated star of [`Windrose::star`], each point split into a light and a dark half.
    Star {
        /// The color of each point's light half.
        light: Color,
        /// The color of each point's dark half.
        dark: Color,
    },
    /// An Asset drawn like a Stamp: centered on the Windrose, turned by its rotation and scaled
    /// so its larger side spans twice the size.
    Asset {
        /// The Asset drawn.
        asset: AssetRef,
    },
}

impl Default for RoseStyle {
    /// A star in parchment white and dark ink.
    fn default() -> Self {
        RoseStyle::Star {
            light: Color::rgb(0xf4, 0xec, 0xd8),
            dark: Color::rgb(0x3a, 0x2e, 0x24),
        }
    }
}

/// The lines radiating from a Windrose's center across the Map.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct RhumbLines {
    /// Whether they are drawn.
    pub shown: bool,
    /// How many, evenly spaced from north. `None` draws one per point of the star.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    /// How long, in Canvas units. `None` runs them to the edge of the Canvas.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
    /// Their color.
    pub color: Color,
    /// How thick they are, in Canvas units.
    pub thickness: f64,
    /// From 0 (transparent) to 1 (opaque).
    pub opacity: f32,
    /// Solid or dashed, with dashes as a Path's.
    pub pattern: PathPattern,
    /// Fields from a newer file format that this version keeps without reading.
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for RhumbLines {
    /// Shown, one per point, to the edge of the Canvas, in thin half-opaque solid black.
    fn default() -> Self {
        Self {
            shown: true,
            count: None,
            length: None,
            color: Color::BLACK,
            thickness: 1.0,
            opacity: 0.5,
            pattern: PathPattern::Solid,
            extra: Extra::new(),
        }
    }
}

impl RhumbLines {
    /// What is wrong with the settings, if anything.
    fn problem(&self) -> Option<String> {
        if let Some(count) = self.count
            && !(1..=MAX_RHUMB_LINES).contains(&count)
        {
            return Some(format!(
                "there must be from 1 to {MAX_RHUMB_LINES} rhumb lines, not {count}"
            ));
        }
        if let Some(length) = self.length
            && !(length > 0.0 && length <= MAX_RHUMB_LENGTH)
        {
            return Some(format!(
                "rhumb lines must be longer than 0 and at most {MAX_RHUMB_LENGTH}, not {length}"
            ));
        }
        if !(MIN_PATH_WIDTH..=MAX_PATH_WIDTH).contains(&self.thickness) {
            return Some(format!(
                "rhumb lines must be from {MIN_PATH_WIDTH} to {MAX_PATH_WIDTH} thick, not {}",
                self.thickness
            ));
        }
        if !(0.0..=1.0).contains(&self.opacity) {
            return Some(format!(
                "the Rhumb line opacity must be from 0 to 1, not {}",
                self.opacity
            ));
        }
        if !matches!(self.pattern, PathPattern::Solid | PathPattern::Dashed) {
            return Some("rhumb lines are solid or dashed".into());
        }
        None
    }
}

/// One point of a Windrose's star, as two triangles: `[center, tip, side]` each. The light
/// half is on the point's left, seen from the center, and the dark half on its right.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct StarPoint {
    /// The left half, in Canvas units.
    pub light: [Point; 3],
    /// The right half, in Canvas units.
    pub dark: [Point; 3],
}

/// A Windrose: a star or an Asset, with Rhumb lines radiating from its center.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Windrose {
    /// The center of the rose, in Canvas units.
    pub center: Point,
    /// Degrees clockwise: 0 points north up the Map.
    pub rotation: f64,
    /// From the center to the tip of a long point, in Canvas units.
    pub size: f64,
    /// How many points the star has: one of [`WINDROSE_POINTS`].
    pub points: u32,
    /// How the rose is drawn.
    pub rose: RoseStyle,
    /// The lines radiating from the center.
    pub rhumb_lines: RhumbLines,
    /// Fields from a newer file format that this version keeps without reading.
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for Windrose {
    /// An eight-point star 100 units across at the Canvas origin, pointing north.
    fn default() -> Self {
        Self {
            center: [0.0, 0.0],
            rotation: 0.0,
            size: 100.0,
            points: 8,
            rose: RoseStyle::default(),
            rhumb_lines: RhumbLines::default(),
            extra: Extra::new(),
        }
    }
}

impl Windrose {
    /// A Windrose at `center`, `size` from center to tip, with a star of `points` points and
    /// the other settings at their defaults.
    pub fn new(center: Point, size: f64, points: u32) -> Self {
        Self {
            center,
            size,
            points,
            ..Self::default()
        }
    }

    /// What is wrong with the Windrose's settings, if anything.
    pub fn problem(&self) -> Option<String> {
        let finite = |v: f64| v.is_finite();
        if !self.center.into_iter().all(finite) || !finite(self.rotation) {
            return Some("the center and rotation must be finite".into());
        }
        if !(MIN_WINDROSE_SIZE..=MAX_WINDROSE_SIZE).contains(&self.size) {
            return Some(format!(
                "the size must be from {MIN_WINDROSE_SIZE} to {MAX_WINDROSE_SIZE}, not {}",
                self.size
            ));
        }
        if !WINDROSE_POINTS.contains(&self.points) {
            return Some(format!(
                "a star has 4, 8, 16 or 32 points, not {}",
                self.points
            ));
        }
        self.rhumb_lines.problem()
    }

    /// A copy moved by `offset`.
    pub fn translated(&self, offset: [f64; 2]) -> Windrose {
        Windrose {
            center: [self.center[0] + offset[0], self.center[1] + offset[1]],
            ..self.clone()
        }
    }

    /// The star's points, clockwise from north within each tier, shortest tier first, so
    /// drawing them in order puts the long points on top.
    pub fn star(&self) -> Vec<StarPoint> {
        let count = self.points.max(4);
        let step = 360.0 / f64::from(count);
        let mut tiered: Vec<(usize, StarPoint)> = (0..count)
            .map(|i| {
                let tier = tier(i, count);
                // A point's sides sit halfway to the next point of its tier or longer.
                let half = 180.0 / f64::from(4u32 << tier);
                let angle = self.rotation + step * f64::from(i);
                let length = self.size * TIER_LENGTHS[tier];
                let tip = self.toward(angle, length);
                let side = |turn: f64| self.toward(angle + turn, length * WAIST);
                let point = StarPoint {
                    light: [self.center, tip, side(-half)],
                    dark: [self.center, tip, side(half)],
                };
                (tier, point)
            })
            .collect();
        tiered.sort_by_key(|&(tier, _)| std::cmp::Reverse(tier));
        tiered.into_iter().map(|(_, point)| point).collect()
    }

    /// The drawn stretches of the Rhumb lines on the Canvas, `canvas` in Canvas units, and
    /// inside `view`: the Canvas again for export, or the part on screen. Each runs outwards
    /// from the center, to the edge of the Canvas unless it has a length. A dashed line's
    /// dashes are measured from the center, so they stay put whatever `view` is asked for.
    pub fn rhumb_segments(&self, canvas: Rect, view: Rect) -> Vec<[Point; 2]> {
        let lines = &self.rhumb_lines;
        let area = Rect {
            min: [
                canvas.min[0].max(view.min[0]),
                canvas.min[1].max(view.min[1]),
            ],
            max: [
                canvas.max[0].min(view.max[0]),
                canvas.max[1].min(view.max[1]),
            ],
        };
        if !lines.shown || area.min[0] >= area.max[0] || area.min[1] >= area.max[1] {
            return Vec::new();
        }
        let count = lines.count.unwrap_or(self.points).max(1);
        // Far enough to cross the whole Canvas in any direction.
        let length = lines.length.unwrap_or_else(|| {
            let far = |near: f64, min: f64, max: f64| (near - min).abs().max((near - max).abs());
            far(self.center[0], canvas.min[0], canvas.max[0]).hypot(far(
                self.center[1],
                canvas.min[1],
                canvas.max[1],
            ))
        });
        let style = PathStyle {
            pattern: lines.pattern,
            width: lines.thickness,
            ..PathStyle::default()
        };
        let spans = style.spans(length);
        let step = 360.0 / f64::from(count);
        (0..count)
            .flat_map(|i| {
                let angle = self.rotation + step * f64::from(i);
                let whole = [self.center, self.toward(angle, length)];
                // Skip the dashes of a line that misses the area altogether.
                let hits = clip(whole, &area).is_some();
                spans
                    .iter()
                    .filter(move |_| hits)
                    .filter_map(move |&[from, to]| {
                        clip([self.toward(angle, from), self.toward(angle, to)], &area)
                    })
            })
            .collect()
    }

    /// The point `distance` from the center towards `degrees`.
    fn toward(&self, degrees: f64, distance: f64) -> Point {
        let [x, y] = direction(degrees);
        [self.center[0] + x * distance, self.center[1] + y * distance]
    }
}

/// Which tier point `i` of `count` belongs to: 0 for the cardinal points, 1 for the four
/// between them, and so on.
fn tier(i: u32, count: u32) -> usize {
    let quarter = count / 4;
    let mut tier = 0;
    let mut spacing = quarter;
    while spacing > 0 && !i.is_multiple_of(spacing) {
        spacing /= 2;
        tier += 1;
    }
    tier.min(TIER_LENGTHS.len() - 1)
}

/// The unit vector `degrees` clockwise from north (up the Map), exact for quarter turns.
fn direction(degrees: f64) -> Point {
    let (sin, cos) = match degrees.rem_euclid(360.0) {
        0.0 => (0.0, 1.0),
        90.0 => (1.0, 0.0),
        180.0 => (0.0, -1.0),
        270.0 => (-1.0, 0.0),
        other => other.to_radians().sin_cos(),
    };
    [sin, -cos]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_windrose_without_settings_reads_as_the_default() {
        let windrose: Windrose = serde_json::from_str("{}").unwrap();
        assert_eq!(windrose, Windrose::default());
        assert_eq!(windrose.problem(), None);
    }

    #[test]
    fn rose_styles_are_tagged_by_kind() {
        let json = serde_json::to_value(RoseStyle::default()).unwrap();
        assert_eq!(json["kind"], "star");
    }

    #[test]
    fn tiers_go_cardinal_then_between() {
        let tiers: Vec<usize> = (0..16).map(|i| tier(i, 16)).collect();
        assert_eq!(tiers, [0, 2, 1, 2, 0, 2, 1, 2, 0, 2, 1, 2, 0, 2, 1, 2]);
        assert_eq!(tier(1, 4), 0);
        assert_eq!(tier(1, 32), 3);
    }
}
