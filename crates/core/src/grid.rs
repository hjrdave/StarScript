//! Grids: square or hex cells laid over the Map, for battle maps and hex crawls (ADR 0032).
//!
//! A Grid stores only its settings. Its lines are generated for whatever area the caller
//! asks for, clipped to that area and to the Grid's own area when it has one, so render can
//! draw just the visible part and export the whole Map.
//!
//! The geometry works in the Grid's lattice space: Map points are moved by `-origin`, turned
//! by `-rotation`, and for a flat-top hex Grid mirrored across the diagonal, which turns a
//! flat-top hex lattice into a pointy-top one. Hex cells use axial coordinates.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::color::Color;
use crate::extra::Extra;
use crate::geometry::{Point, Rect};

/// The smallest cell a Grid can have, in Canvas units.
pub const MIN_GRID_CELL_SIZE: f64 = 1.0;

/// The largest cell a Grid can have, in Canvas units.
pub const MAX_GRID_CELL_SIZE: f64 = 100_000.0;

/// The thickest a Grid's lines can be, in Canvas units.
pub const MAX_GRID_THICKNESS: f64 = 1000.0;

/// [`Grid::lines`] refuses an area holding more cells than this: the caller should ask for a
/// smaller area, such as the part on screen, or draw the area in tiles.
pub const MAX_GRID_CELLS: u32 = 1_000_000;

/// The shape of a Grid's cells.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GridShape {
    /// Squares.
    #[default]
    Square,
    /// Hexagons with a corner at the top, in rows offset by half a cell.
    PointyHex,
    /// Hexagons with a flat edge at the top, in columns offset by half a cell.
    FlatHex,
}

/// One cell of a Grid: its column and row for a square Grid, or its axial coordinates `q`
/// (`col`) and `r` (`row`) for a hex Grid. Cell (0, 0) is centered on the Grid's origin.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Cell {
    /// The column, or the axial `q` of a hex cell.
    pub col: i64,
    /// The row, or the axial `r` of a hex cell.
    pub row: i64,
}

/// Square or hex cells over the Map, drawn as lines.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Grid {
    /// The shape of the cells.
    pub shape: GridShape,
    /// The center of cell (0, 0), in Canvas units.
    pub origin: Point,
    /// Degrees clockwise about the origin.
    pub rotation: f64,
    /// The distance between the centers of neighbouring cells, in Canvas units: a square's
    /// side, or a hexagon's width across its flat edges.
    pub cell_size: f64,
    /// The color of the lines.
    pub color: Color,
    /// How thick the lines are, in Canvas units.
    pub thickness: f64,
    /// From 0 (transparent) to 1 (opaque).
    pub opacity: f32,
    /// The area the Grid covers. `None` covers the whole Map.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub area: Option<Rect>,
    /// Fields from a newer file format that this version keeps without reading.
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for Grid {
    /// A square Grid of 64-unit cells over the whole Map, in thin half-opaque black lines.
    fn default() -> Self {
        Self {
            shape: GridShape::Square,
            origin: [0.0, 0.0],
            rotation: 0.0,
            cell_size: 64.0,
            color: Color::BLACK,
            thickness: 2.0,
            opacity: 0.5,
            area: None,
            extra: Extra::new(),
        }
    }
}

/// `sqrt(3)`, which hex geometry is full of.
const SQRT_3: f64 = 1.732_050_807_568_877_2;

impl Grid {
    /// A Grid of `shape` cells `cell_size` apart, with the other settings at their defaults.
    pub fn new(shape: GridShape, cell_size: f64) -> Self {
        Self {
            shape,
            cell_size,
            ..Self::default()
        }
    }

    /// What is wrong with the Grid's settings, if anything.
    pub fn problem(&self) -> Option<String> {
        let finite = |v: f64| v.is_finite();
        if !(MIN_GRID_CELL_SIZE..=MAX_GRID_CELL_SIZE).contains(&self.cell_size) {
            return Some(format!(
                "the cell size must be from {MIN_GRID_CELL_SIZE} to {MAX_GRID_CELL_SIZE}, not {}",
                self.cell_size
            ));
        }
        if !(self.thickness > 0.0 && self.thickness <= MAX_GRID_THICKNESS) {
            return Some(format!(
                "the line thickness must be above 0 and at most {MAX_GRID_THICKNESS}, not {}",
                self.thickness
            ));
        }
        if !(0.0..=1.0).contains(&self.opacity) {
            return Some(format!(
                "the opacity must be from 0 to 1, not {}",
                self.opacity
            ));
        }
        if !self.origin.into_iter().all(finite) || !finite(self.rotation) {
            return Some("the origin and rotation must be finite".into());
        }
        if let Some(area) = self.area {
            let corners = [area.min[0], area.min[1], area.max[0], area.max[1]];
            if !corners.into_iter().all(finite)
                || area.min[0] >= area.max[0]
                || area.min[1] >= area.max[1]
            {
                return Some("the area must be finite and have a width and a height".into());
            }
        }
        None
    }

    /// A copy moved by `offset`, its area included.
    pub fn translated(&self, offset: [f64; 2]) -> Grid {
        let moved = |p: Point| [p[0] + offset[0], p[1] + offset[1]];
        Grid {
            origin: moved(self.origin),
            area: self.area.map(|area| Rect {
                min: moved(area.min),
                max: moved(area.max),
            }),
            ..self.clone()
        }
    }

    /// The Grid's line segments inside `view` (and inside its own area, when it has one),
    /// in Canvas units. Where hex cells share an edge, it is drawn once. Returns `None` when
    /// the area would hold more than [`MAX_GRID_CELLS`] cells, so a caller can tell that from
    /// an area with nothing in it.
    pub fn lines(&self, view: Rect) -> Option<Vec<[Point; 2]>> {
        let Some(area) = self.covered(view) else {
            return Some(Vec::new());
        };
        let corners = [
            area.min,
            [area.max[0], area.min[1]],
            area.max,
            [area.min[0], area.max[1]],
        ]
        .map(|p| self.map_to_lattice(p));
        let bounds = Rect::around(corners)?;
        let size = self.cell_size;
        let cells = (bounds.width() / size + 2.0) * (bounds.height() / size + 2.0);
        if !cells.is_finite() || cells > f64::from(MAX_GRID_CELLS) {
            return None;
        }
        let local = match self.shape {
            GridShape::Square => square_lines(bounds, size),
            GridShape::PointyHex | GridShape::FlatHex => hex_lines(bounds, size),
        };
        Some(
            local
                .into_iter()
                .filter_map(|[a, b]| clip([self.lattice_to_map(a), self.lattice_to_map(b)], &area))
                .collect(),
        )
    }

    /// The cell that holds `point`. A point on an edge goes to either cell.
    pub fn cell_at(&self, point: Point) -> Cell {
        let [x, y] = self.map_to_lattice(point);
        let size = self.cell_size;
        match self.shape {
            GridShape::Square => Cell {
                col: (x / size).round() as i64,
                row: (y / size).round() as i64,
            },
            GridShape::PointyHex | GridShape::FlatHex => {
                let r = y / (size * SQRT_3 / 2.0);
                let q = x / size - r / 2.0;
                hex_round(q, r)
            }
        }
    }

    /// The center of `cell`, in Canvas units.
    pub fn cell_center(&self, cell: Cell) -> Point {
        self.lattice_to_map(self.lattice_center(cell))
    }

    /// The corners of `cell` in order around it, in Canvas units: four for a square, six for
    /// a hexagon. Flat-top hexagons list theirs the other way round, as they are mirrored.
    pub fn cell_vertices(&self, cell: Cell) -> Vec<Point> {
        self.lattice_vertices(cell)
            .into_iter()
            .map(|p| self.lattice_to_map(p))
            .collect()
    }

    /// The center of the cell nearest `point`, which is the cell that holds it.
    pub fn nearest_center(&self, point: Point) -> Point {
        self.cell_center(self.cell_at(point))
    }

    /// The cell corner nearest `point`. It is always a corner of the cell that holds it.
    pub fn nearest_vertex(&self, point: Point) -> Point {
        let p = self.map_to_lattice(point);
        let distance = |v: &Point| (v[0] - p[0]).powi(2) + (v[1] - p[1]).powi(2);
        self.lattice_vertices(self.cell_at(point))
            .into_iter()
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .map_or(point, |v| self.lattice_to_map(v))
    }

    /// The part of `view` the Grid covers, if any.
    fn covered(&self, view: Rect) -> Option<Rect> {
        let area = match self.area {
            Some(own) => Rect {
                min: [own.min[0].max(view.min[0]), own.min[1].max(view.min[1])],
                max: [own.max[0].min(view.max[0]), own.max[1].min(view.max[1])],
            },
            None => view,
        };
        (area.min[0] < area.max[0] && area.min[1] < area.max[1]).then_some(area)
    }

    fn lattice_center(&self, cell: Cell) -> Point {
        let (col, row) = (cell.col as f64, cell.row as f64);
        let size = self.cell_size;
        match self.shape {
            GridShape::Square => [col * size, row * size],
            GridShape::PointyHex | GridShape::FlatHex => {
                [size * (col + row / 2.0), size * SQRT_3 / 2.0 * row]
            }
        }
    }

    fn lattice_vertices(&self, cell: Cell) -> Vec<Point> {
        let [x, y] = self.lattice_center(cell);
        let offsets: &[Point] = match self.shape {
            GridShape::Square => &[[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]],
            GridShape::PointyHex | GridShape::FlatHex => &HEX_CORNERS,
        };
        offsets
            .iter()
            .map(|&o| scaled_offset([x, y], o, self.cell_size))
            .collect()
    }

    /// The sine and cosine of the rotation, exact for quarter turns.
    fn turn(&self) -> (f64, f64) {
        let degrees = self.rotation.rem_euclid(360.0);
        match degrees {
            0.0 => (0.0, 1.0),
            90.0 => (1.0, 0.0),
            180.0 => (0.0, -1.0),
            270.0 => (-1.0, 0.0),
            _ => degrees.to_radians().sin_cos(),
        }
    }

    fn map_to_lattice(&self, p: Point) -> Point {
        let (sin, cos) = self.turn();
        let (dx, dy) = (p[0] - self.origin[0], p[1] - self.origin[1]);
        let local = [dx * cos + dy * sin, -dx * sin + dy * cos];
        self.mirror(local)
    }

    fn lattice_to_map(&self, p: Point) -> Point {
        let (sin, cos) = self.turn();
        let [x, y] = self.mirror(p);
        [
            self.origin[0] + x * cos - y * sin,
            self.origin[1] + x * sin + y * cos,
        ]
    }

    /// Flat-top hexes are pointy-top hexes mirrored across the diagonal.
    fn mirror(&self, [x, y]: Point) -> Point {
        match self.shape {
            GridShape::FlatHex => [y, x],
            GridShape::Square | GridShape::PointyHex => [x, y],
        }
    }
}

/// The corners of a pointy-top hexagon of width 1 across its flats, clockwise from the top
/// (y points down).
const HEX_CORNERS: [Point; 6] = [
    [0.0, -1.0 / SQRT_3],
    [0.5, -0.5 / SQRT_3],
    [0.5, 0.5 / SQRT_3],
    [0.0, 1.0 / SQRT_3],
    [-0.5, 0.5 / SQRT_3],
    [-0.5, -0.5 / SQRT_3],
];

/// `center` moved by `offset` times `size`.
fn scaled_offset(center: Point, offset: Point, size: f64) -> Point {
    [center[0] + offset[0] * size, center[1] + offset[1] * size]
}

/// Lines halfway between square cell centers, across `bounds`.
fn square_lines(bounds: Rect, size: f64) -> Vec<[Point; 2]> {
    let between = |min: f64, max: f64| {
        let first = (min / size - 0.5).ceil() as i64;
        let last = (max / size - 0.5).floor() as i64;
        (first..=last).map(move |k| (k as f64 + 0.5) * size)
    };
    let vertical =
        between(bounds.min[0], bounds.max[0]).map(|x| [[x, bounds.min[1]], [x, bounds.max[1]]]);
    let horizontal =
        between(bounds.min[1], bounds.max[1]).map(|y| [[bounds.min[0], y], [bounds.max[0], y]]);
    vertical.chain(horizontal).collect()
}

/// Edges of pointy-top hex cells over `bounds`. Each cell draws its top-left, top-right and
/// right edges; the other three belong to its neighbours below and to the left. The cells
/// reach one past `bounds` on every side, so edges owned by cells just outside are drawn too.
fn hex_lines(bounds: Rect, size: f64) -> Vec<[Point; 2]> {
    let row_height = size * SQRT_3 / 2.0;
    let first_row = (bounds.min[1] / row_height).floor() as i64 - 1;
    let last_row = (bounds.max[1] / row_height).ceil() as i64 + 1;
    let mut lines = Vec::new();
    for r in first_row..=last_row {
        let shift = r as f64 / 2.0;
        let first = (bounds.min[0] / size - shift).floor() as i64 - 1;
        let last = (bounds.max[0] / size - shift).ceil() as i64 + 1;
        for q in first..=last {
            let center = [size * (q as f64 + shift), row_height * r as f64];
            let corner = |i: usize| scaled_offset(center, HEX_CORNERS[i], size);
            lines.push([corner(5), corner(0)]);
            lines.push([corner(0), corner(1)]);
            lines.push([corner(1), corner(2)]);
        }
    }
    lines
}

/// The hex cell holding fractional axial coordinates `(q, r)`, by cube rounding.
fn hex_round(q: f64, r: f64) -> Cell {
    let s = -q - r;
    let (mut rq, mut rr, rs) = (q.round(), r.round(), s.round());
    let (dq, dr, ds) = ((rq - q).abs(), (rr - r).abs(), (rs - s).abs());
    if dq > dr && dq > ds {
        rq = -rr - rs;
    } else if dr > ds {
        rr = -rq - rs;
    }
    Cell {
        col: rq as i64,
        row: rr as i64,
    }
}

/// The part of `segment` inside `area` (Liang-Barsky), or `None` when no length of it is.
fn clip([a, b]: [Point; 2], area: &Rect) -> Option<[Point; 2]> {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for (p, q) in [
        (-dx, a[0] - area.min[0]),
        (dx, area.max[0] - a[0]),
        (-dy, a[1] - area.min[1]),
        (dy, area.max[1] - a[1]),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    (t0 < t1).then(|| {
        [
            [a[0] + t0 * dx, a[1] + t0 * dy],
            [a[0] + t1 * dx, a[1] + t1 * dy],
        ]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grid_without_settings_reads_as_the_default() {
        let grid: Grid = serde_json::from_str("{}").unwrap();
        assert_eq!(grid, Grid::default());
    }

    #[test]
    fn shapes_are_stored_by_name() {
        let json = serde_json::to_string(&GridShape::FlatHex).unwrap();
        assert_eq!(json, "\"flat_hex\"");
    }

    #[test]
    fn clip_keeps_the_part_inside() {
        let area = Rect {
            min: [0.0, 0.0],
            max: [10.0, 10.0],
        };
        assert_eq!(
            clip([[-5.0, 5.0], [15.0, 5.0]], &area),
            Some([[0.0, 5.0], [10.0, 5.0]])
        );
        assert_eq!(clip([[-5.0, -5.0], [-1.0, 20.0]], &area), None);
    }

    #[test]
    fn out_of_range_settings_are_problems() {
        assert!(Grid::default().problem().is_none());
        let grid = Grid {
            thickness: 0.0,
            ..Grid::default()
        };
        assert!(grid.problem().is_some());
        let grid = Grid {
            opacity: 1.5,
            ..Grid::default()
        };
        assert!(grid.problem().is_some());
        let grid = Grid {
            rotation: f64::NAN,
            ..Grid::default()
        };
        assert!(grid.problem().is_some());
    }
}
