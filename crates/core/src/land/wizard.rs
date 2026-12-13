//! The Landmass Wizard: random Landmasses from a land fraction, a feature scale and a seed. It
//! samples fractal noise over an area, sinks it near the area's edges, picks the sea level that
//! leaves the asked-for share of samples above water, and traces that contour to Landmass
//! outlines (ADR 0002: nothing raster is stored).
//!
//! Holes in the land (inland water) are filled in, and any land inside one is dropped with it,
//! so every outline is one solid part: Lakes are for the user to add (`contour.rs`).
//!
//! The same settings give the same outlines on every platform. The noise and the sea level use
//! only `+ - * /`, `sqrt`, `floor` and comparisons, which IEEE 754 rounds the same everywhere,
//! and so does the tracing. A test pins the output for a fixed seed, so drift from a platform
//! or a geo upgrade is caught.
use crate::command::{Command, NewLandmass};
use crate::geometry::{MultiPolygon, Rect};
use crate::id::Id;

use super::contour::Grid;
use super::lake::fbm;

/// Noise samples along the longer side of the area. Sets the finest detail an outline has;
/// Roughness adds the rest when it is drawn.
const RESOLUTION: f64 = 320.0;

/// Octaves of noise: each adds bays and headlands half the size of the last.
const OCTAVES: u32 = 5;

/// The noise's largest wavelength at the smallest and largest feature scale, as a share of the
/// area's shorter side: from many small Landmasses to one or two large ones.
const FEATURE_RANGE: (f64, f64) = (0.06, 0.75);

/// How far in from the area's edges the noise is sunk, as a share of the shorter side, and by
/// how much at the edge itself, so coasts seldom run along the edge.
const EDGE_MARGIN: f64 = 0.08;
const EDGE_DROP: f64 = 1.5;

/// Landmasses smaller than this many noise samples are dropped as specks.
const MIN_LANDMASS_SAMPLES: f64 = 6.0;

/// How far simplifying may move a coast, in noise samples.
const SIMPLIFY_SAMPLES: f64 = 0.35;

/// The Landmass Wizard's settings.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LandmassWizard {
    /// The share of `area` that is land, from 0 to 1.
    pub land: f64,
    /// The size of the land's features, from 0 (many small Landmasses) to 1 (a few large
    /// ones).
    pub scale: f64,
    /// Picks the arrangement of land; each seed gives a different one.
    pub seed: u32,
    /// The area to fill, usually the Canvas.
    pub area: Rect,
}

impl LandmassWizard {
    /// The outlines of the generated Landmasses, one solid part each, inside `area`. Empty for
    /// no land or an empty area. It does not touch the Map, so a preview can call it as often
    /// as the settings change.
    pub fn generate(&self) -> Vec<MultiPolygon> {
        let Some(grid) = Grid::new(self.area, samples(self.area)) else {
            return Vec::new();
        };
        let land = if self.land.is_nan() {
            0.0
        } else {
            self.land.clamp(0.0, 1.0)
        };
        if land <= 0.0 {
            return Vec::new();
        }
        let heights = self.heights(&grid);
        let sea = sea_level(&heights, land);
        let min_area = MIN_LANDMASS_SAMPLES * grid.cell[0] * grid.cell[1];
        let tolerance = SIMPLIFY_SAMPLES * grid.cell[0].min(grid.cell[1]);
        grid.outlines(&heights, sea, min_area, tolerance)
    }

    /// Noise heights at each sample, row by row, sunk near the edges.
    fn heights(&self, grid: &Grid) -> Vec<f64> {
        let scale = if self.scale.is_nan() {
            0.5
        } else {
            self.scale.clamp(0.0, 1.0)
        };
        let short = grid.size[0].min(grid.size[1]);
        let wavelength = short * (FEATURE_RANGE.0 + (FEATURE_RANGE.1 - FEATURE_RANGE.0) * scale);
        let margin = EDGE_MARGIN * short;
        let mut heights = Vec::with_capacity(grid.nx * grid.ny);
        for j in 0..grid.ny {
            for i in 0..grid.nx {
                let x = (i as f64 + 0.5) * grid.cell[0];
                let y = (j as f64 + 0.5) * grid.cell[1];
                let mut h = fbm(x / wavelength, y / wavelength, self.seed, OCTAVES);
                let edge = x.min(y).min(grid.size[0] - x).min(grid.size[1] - y);
                if edge < margin {
                    let t = 1.0 - edge / margin;
                    h -= EDGE_DROP * t * t;
                }
                heights.push(h);
            }
        }
        heights
    }
}

/// The Command that adds `outlines` to the Map as Landmasses on top of `parent` (the top level
/// when `None`), as one Undo step. `None` when there is nothing to add.
pub fn wizard_command(
    outlines: &[MultiPolygon],
    parent: Option<Id>,
    mut new_id: impl FnMut() -> Id,
) -> Option<Command> {
    if outlines.is_empty() {
        return None;
    }
    Some(Command::CreateLandmasses {
        parent,
        landmasses: outlines
            .iter()
            .map(|geometry| NewLandmass {
                id: new_id(),
                geometry: geometry.clone(),
            })
            .collect(),
    })
}

/// How many noise samples cover `area` across and down: [`RESOLUTION`] along the longer side.
fn samples(area: Rect) -> [usize; 2] {
    let size = [area.max[0] - area.min[0], area.max[1] - area.min[1]];
    let long = size[0].max(size[1]);
    let count = |side: f64| ((RESOLUTION * side / long).round() as usize).max(2);
    [count(size[0]), count(size[1])]
}

/// The height that leaves a share `land` of `heights` above it.
fn sea_level(heights: &[f64], land: f64) -> f64 {
    let mut sorted = heights.to_vec();
    sorted.sort_by(f64::total_cmp);
    let lowest = sorted.first().copied().unwrap_or(0.0);
    if land >= 1.0 {
        return lowest - 1.0;
    }
    let below = ((1.0 - land) * sorted.len() as f64).floor() as usize;
    // Samples at the sea level are water, so the one just under the share is the level.
    sorted
        .get(below.saturating_sub(1))
        .copied()
        .unwrap_or(lowest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sea_level_leaves_the_share_of_samples_above_it() {
        let heights: Vec<f64> = (0..100).map(f64::from).collect();
        let sea = sea_level(&heights, 0.3);
        assert_eq!(heights.iter().filter(|&&h| h > sea).count(), 30);
        assert!(heights.iter().all(|&h| h > sea_level(&heights, 1.0)));
    }
}
