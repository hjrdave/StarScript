//! A Scale bar's generated geometry: its blocks, lines and number labels, for render to draw.
//!
//! The bar is laid out in its own frame, then moved to the Map: `x` runs along the bar from
//! its `0` end to its full length, `y` runs down across it with the bar centered on `y = 0`.

use serde::Serialize;

use super::{ScaleBar, ScaleBarLabels, ScaleBarStyle};
use crate::geometry::Point;
use crate::map::Scale;

/// How far the labels' baseline sits above the bar, as a multiple of the text size.
const LABEL_GAP: f64 = 0.25;

/// Everything a Scale bar draws, in Canvas units.
#[derive(Clone, PartialEq, Debug, Default, Serialize)]
pub struct ScaleBarGeometry {
    /// The blocks, from the `0` end on.
    pub blocks: Vec<ScaleBarBlock>,
    /// Line segments drawn in the bar's color at its thickness.
    pub lines: Vec<[Point; 2]>,
    /// The numbers, from the `0` end on.
    pub labels: Vec<ScaleBarLabel>,
}

/// One block of a Scale bar.
#[derive(Clone, Copy, PartialEq, Debug, Serialize)]
pub struct ScaleBarBlock {
    /// Its corners in order: start top, end top, end bottom, start bottom.
    pub corners: [Point; 4],
    /// Filled with the bar's color when `true`, with its fill color when `false`.
    pub filled: bool,
}

/// One number of a Scale bar.
#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct ScaleBarLabel {
    /// The middle of the text's baseline. The text turns with the bar.
    pub position: Point,
    /// What it reads, such as `50` or `100 mi`.
    pub text: String,
}

impl ScaleBar {
    /// The bar's blocks, lines and labels at `scale`. `None` when the bar has no length on the
    /// Canvas at that scale (see [`ScaleBar::canvas_length`]).
    pub fn geometry(&self, scale: &Scale) -> Option<ScaleBarGeometry> {
        let length = self.canvas_length(scale)?;
        let frame = Frame::new(self);
        let divisions = self.divisions.max(1);
        let division = length / f64::from(divisions);
        let parts = self.subdivisions.max(1);
        let half = self.height / 2.0;
        let ticks: Vec<f64> = (0..=divisions).map(|i| f64::from(i) * division).collect();
        let sub_ticks: Vec<f64> = (1..parts)
            .map(|i| f64::from(i) * division / f64::from(parts))
            .collect();

        let mut geometry = ScaleBarGeometry::default();
        let mut line = |a: Point, b: Point| geometry.lines.push([frame.place(a), frame.place(b)]);
        if self.style == ScaleBarStyle::Ticks {
            line([0.0, half], [length, half]);
        } else {
            line([0.0, -half], [length, -half]);
            line([0.0, half], [length, half]);
        }
        for &x in &ticks {
            line([x, -half], [x, half]);
        }
        for &x in &sub_ticks {
            match self.style {
                ScaleBarStyle::Blocks => line([x, -half], [x, half]),
                ScaleBarStyle::Ticks => line([x, 0.0], [x, half]),
                ScaleBarStyle::DoubleLine => line([x, -half], [x, 0.0]),
            }
        }
        if self.style == ScaleBarStyle::Blocks {
            let edges: Vec<f64> = [0.0]
                .iter()
                .chain(&sub_ticks)
                .chain(&ticks[1..])
                .copied()
                .collect();
            geometry.blocks = edges
                .windows(2)
                .enumerate()
                .map(|(i, pair)| ScaleBarBlock {
                    corners: [
                        frame.place([pair[0], -half]),
                        frame.place([pair[1], -half]),
                        frame.place([pair[1], half]),
                        frame.place([pair[0], half]),
                    ],
                    filled: i % 2 == 0,
                })
                .collect();
        }
        let numbered = self.numbered_divisions(divisions);
        let baseline = -half - self.text_size * LABEL_GAP;
        let last = numbered.len().saturating_sub(1);
        geometry.labels = numbered
            .into_iter()
            .enumerate()
            .map(|(n, i)| {
                let distance = self.length * f64::from(i) / f64::from(divisions);
                let mut text = format_distance(distance);
                if n == last && self.show_unit {
                    text = format!("{text} {}", self.unit.abbreviation());
                }
                ScaleBarLabel {
                    position: frame.place([f64::from(i) * division, baseline]),
                    text,
                }
            })
            .collect();
        Some(geometry)
    }

    /// The divisions that get a number, counted from the `0` end.
    fn numbered_divisions(&self, divisions: u32) -> Vec<u32> {
        match self.labels {
            ScaleBarLabels::None => Vec::new(),
            ScaleBarLabels::Ends => vec![0, divisions],
            ScaleBarLabels::Divisions => (0..=divisions).collect(),
        }
    }
}

/// Moves points from the bar's own frame to the Map.
struct Frame {
    origin: Point,
    sin: f64,
    cos: f64,
}

impl Frame {
    fn new(bar: &ScaleBar) -> Self {
        let degrees = bar.rotation.rem_euclid(360.0);
        // Exact for quarter turns, so an upright bar has whole-number corners.
        let (sin, cos) = match degrees {
            0.0 => (0.0, 1.0),
            90.0 => (1.0, 0.0),
            180.0 => (0.0, -1.0),
            270.0 => (-1.0, 0.0),
            _ => degrees.to_radians().sin_cos(),
        };
        Self {
            origin: bar.position,
            sin,
            cos,
        }
    }

    /// `[x, y]` in the bar's frame, turned clockwise by the rotation and moved to the position.
    fn place(&self, [x, y]: Point) -> Point {
        [
            self.origin[0] + x * self.cos - y * self.sin,
            self.origin[1] + x * self.sin + y * self.cos,
        ]
    }
}

/// `distance` with at most two decimals and no trailing zeros: `50`, `33.33`, `2.5`.
fn format_distance(distance: f64) -> String {
    let text = format!("{distance:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}
