//! The Landmass Wizard: random Landmasses from a land fraction, a feature scale and a seed. It
//! samples fractal noise over an area, shapes it near the area's edges to the [`LandForm`], picks
//! the sea level that leaves the asked-for share of samples above water, and traces that contour
//! to Landmass outlines (ADR 0002: nothing raster is stored).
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

/// An Island's noise sinks away from the middle, by this much halfway along a side and four
/// times it in a corner, so coasts come out round rather than along the area's edges.
const ISLAND_SINK: f64 = 1.1;

/// It sinks again close to the edges: from how far in, as a share of the shorter side, and by
/// how much at the edge itself.
const ISLAND_MARGIN: f64 = 0.1;
const ISLAND_DROP: f64 = 1.5;

/// The strip along the area's edges that is always water for an Island, as a share of the
/// shorter side, and its height: below any the noise has.
const ISLAND_WATER: f64 = 0.02;
const DEEP: f64 = -10.0;

/// How much a Continent's noise rises towards the side or corner its land comes in from.
const CONTINENT_RISE: f64 = 0.9;

/// How far past the area's edges a Continent's land goes on, as a share of the shorter side, so
/// that the coast where it is cut off, and the shore drawn along it, are out of sight.
const CONTINENT_BLEED: f64 = 0.04;

/// Landmasses smaller than this many noise samples are dropped as specks.
const MIN_LANDMASS_SAMPLES: f64 = 6.0;

/// How far simplifying may move a coast, in noise samples.
const SIMPLIFY_SAMPLES: f64 = 0.35;

/// How the Landmass Wizard's land meets the edges of its area.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LandForm {
    /// Land runs off the edges, as part of a continent that goes on outside the area.
    #[default]
    Continent,
    /// Water all around: no land reaches an edge.
    Island,
}

/// The Landmass Wizard's settings.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LandmassWizard {
    /// Whether the land runs off the area's edges or has water all around.
    pub form: LandForm,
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
    /// The outlines of the generated Landmasses, one solid part each. An Island's are inside
    /// `area`; a Continent's go a little past the edges they run off. Empty for no land or an
    /// empty area. It does not touch the Map, so a preview can call it as often as the settings
    /// change.
    pub fn generate(&self) -> Vec<MultiPolygon> {
        let Some(inner) = Grid::new(self.area, samples(self.area)) else {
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
        let short = inner.size[0].min(inner.size[1]);
        // How many samples the grid has past each edge of the area.
        let bleed = match self.form {
            LandForm::Island => [0, 0],
            LandForm::Continent => inner
                .cell
                .map(|cell| (CONTINENT_BLEED * short / cell).ceil() as usize),
        };
        let Some(grid) = widened(&inner, bleed) else {
            return Vec::new();
        };
        let heights = self.heights(&inner, bleed);
        // The share of land is of the area alone, whatever lies past its edges.
        let seen: Vec<f64> = heights
            .chunks(grid.nx)
            .skip(bleed[1])
            .take(inner.ny)
            .flat_map(|row| &row[bleed[0]..bleed[0] + inner.nx])
            .copied()
            .collect();
        // Never as low as an Island's strip of water, so all land still leaves that.
        let sea = sea_level(&seen, land).max(DEEP);
        let min_area = MIN_LANDMASS_SAMPLES * grid.cell[0] * grid.cell[1];
        let tolerance = SIMPLIFY_SAMPLES * grid.cell[0].min(grid.cell[1]);
        let mut outlines = grid.outlines(&heights, sea, min_area, tolerance);
        if self.form == LandForm::Continent {
            // An Object belongs to the board its middle is on (`Map::membership_at`), which
            // clips it: one centered past the edge would draw outside the area, so it goes.
            outlines.retain(|outline| {
                Rect::around(
                    outline
                        .0
                        .iter()
                        .flat_map(|part| part.exterior.iter().copied()),
                )
                .is_some_and(|bounds| holds_middle(self.area, bounds))
            });
        }
        outlines
    }

    /// Noise heights at each sample of `inner`, with `bleed` more past each edge, row by row,
    /// shaped to the form.
    fn heights(&self, inner: &Grid, bleed: [usize; 2]) -> Vec<f64> {
        let scale = if self.scale.is_nan() {
            0.5
        } else {
            self.scale.clamp(0.0, 1.0)
        };
        let short = inner.size[0].min(inner.size[1]);
        let wavelength = short * (FEATURE_RANGE.0 + (FEATURE_RANGE.1 - FEATURE_RANGE.0) * scale);
        let from = side(self.seed);
        let (nx, ny) = (inner.nx + 2 * bleed[0], inner.ny + 2 * bleed[1]);
        let mut heights = Vec::with_capacity(nx * ny);
        for j in 0..ny {
            for i in 0..nx {
                let x = (i as f64 - bleed[0] as f64 + 0.5) * inner.cell[0];
                let y = (j as f64 - bleed[1] as f64 + 0.5) * inner.cell[1];
                // -1 to 1 across the area.
                let [u, v] = [x / inner.size[0], y / inner.size[1]].map(|s| 2.0 * s - 1.0);
                let h = fbm(x / wavelength, y / wavelength, self.seed, OCTAVES);
                heights.push(match self.form {
                    LandForm::Island => {
                        let edge = x.min(y).min(inner.size[0] - x).min(inner.size[1] - y);
                        if edge < ISLAND_WATER * short {
                            DEEP
                        } else {
                            let t = (1.0 - edge / (ISLAND_MARGIN * short)).max(0.0);
                            let out = u * u + v * v;
                            h - ISLAND_SINK * out * out - ISLAND_DROP * t * t
                        }
                    }
                    LandForm::Continent => {
                        // How far along the way to the side the land is on.
                        let t = (u * from[0] + v * from[1]).max(0.0);
                        h + CONTINENT_RISE * t * t
                    }
                });
            }
        }
        heights
    }
}

/// The side or corner of the area a Continent's land comes in from, picked by `seed`: the way
/// there from the middle.
fn side(seed: u32) -> [f64; 2] {
    /// A corner is as far as a side, with each axis half the way.
    const C: f64 = 0.5;
    const SIDES: [[f64; 2]; 8] = [
        [1.0, 0.0],
        [C, C],
        [0.0, 1.0],
        [-C, C],
        [-1.0, 0.0],
        [-C, -C],
        [0.0, -1.0],
        [C, -C],
    ];
    // Multiplying spreads neighboring seeds over the top three bits.
    SIDES[(seed.wrapping_mul(0x9E37_79B1) >> 29) as usize]
}

/// `grid` with `more` samples past each of its edges, in the same places.
fn widened(grid: &Grid, more: [usize; 2]) -> Option<Grid> {
    let by = [more[0] as f64 * grid.cell[0], more[1] as f64 * grid.cell[1]];
    let area = Rect {
        min: [grid.area.min[0] - by[0], grid.area.min[1] - by[1]],
        max: [grid.area.max[0] + by[0], grid.area.max[1] + by[1]],
    };
    Grid::new(area, [grid.nx + 2 * more[0], grid.ny + 2 * more[1]])
}

/// Whether the middle of `bounds` is in `area`.
fn holds_middle(area: Rect, bounds: Rect) -> bool {
    [0, 1].into_iter().all(|axis| {
        let middle = (bounds.min[axis] + bounds.max[axis]) / 2.0;
        (area.min[axis]..=area.max[axis]).contains(&middle)
    })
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
