//! The Map's Grid (ADR 0042): its lines, built for the part of the Canvas in view, drawn as one
//! group at its Draws place in the Stacking order.
//!
//! While the Map is shown in the editor, only the lines inside a window a little larger than the
//! view are built, so a small cell size on a big Map stays fast; panning within the window draws
//! the same group, and leaving it builds the group again. Export asks for the whole Canvas, in
//! quarters where core says one area would hold too many cells.

use std::sync::Arc;

use lyon::math::point;
use lyon::path::Path;
use starscript_core::{FillStyle, Grid, GridDraws, GridShape, Id, Map, ObjectKind, Point, Rect};

use crate::canvas::Content;
use crate::color::ColorExt;
use crate::vector::{ObjectRef, Paint, VectorGroup, VectorShape};

/// How much bigger than the view, on each side and as a share of its size, the window the
/// lines are built for is.
const PAD: f64 = 0.5;

/// The window is built again once it is this many times the area of the padded view, as after
/// zooming in a long way, so it never holds far more lines than are seen.
const SHRINK_AT: f64 = 16.0;

/// The most cells the editor builds lines for at once. More means cells only a few pixels
/// across, which draw nothing rather than stall a frame.
const MAX_DRAWN_CELLS: f64 = 250_000.0;

/// Times an export area is split into quarters before giving up, in case core keeps refusing:
/// at most 4,096 parts of up to `MAX_GRID_CELLS` cells each.
const MAX_SPLITS: u32 = 6;

/// The Grid's group, kept while the Grid, the Canvas and the window stay the same, so its mesh
/// stays cached.
pub(super) struct GridCache {
    /// The id the Grid's group is cached under.
    id: Id,
    version: u64,
    built: Option<Built>,
}

struct Built {
    key: GridKey,
    /// The area the lines were built for, inside the Canvas.
    window: Rect,
    /// Whether they were built for the editor, which draws none past [`MAX_DRAWN_CELLS`],
    /// rather than for export.
    editor: bool,
    group: VectorGroup,
}

/// What the Grid's lines are built from, apart from the window.
#[derive(PartialEq)]
struct GridKey {
    grid: Grid,
    canvas: Rect,
}

impl Default for GridCache {
    fn default() -> Self {
        Self {
            id: Id::new(),
            version: 0,
            built: None,
        }
    }
}

impl GridCache {
    /// The group that draws `map`'s Grid for `view`, the Canvas area on screen, or for the whole
    /// Canvas when `None`. None when the Map has no Grid or it is hidden. A shown Grid always has
    /// one group, empty where it has no lines, so the view never changes how many groups the
    /// content has.
    pub(super) fn group(&mut self, map: &Map, view: Option<Rect>) -> Option<VectorGroup> {
        let Some(grid) = map.grid().filter(|grid| grid.shown) else {
            self.built = None;
            return None;
        };
        let canvas = map.canvas().rect();
        let key = GridKey {
            grid: grid.clone(),
            canvas,
        };
        let needed = needed(canvas, view);
        if let Some(built) = &self.built
            && built.serves(&key, needed, view.is_some())
        {
            return Some(built.group.clone());
        }
        let window = match view {
            Some(_) => window_for(needed, canvas),
            None => canvas,
        };
        self.version += 1;
        let object = ObjectRef {
            id: self.id,
            version: self.version,
        };
        let segments = match view {
            Some(_) => editor_lines(grid, window),
            None => export_lines(grid, window),
        };
        let group = stroke(grid, &segments).of_object(object);
        self.built = Some(Built {
            key,
            window,
            editor: view.is_some(),
            group: group.clone(),
        });
        Some(group)
    }

    /// Whether the group last built is the one `map`'s Grid draws for `view`: the next
    /// [`GridCache::group`] would give it again.
    pub(super) fn current(&self, map: &Map, view: Option<Rect>) -> bool {
        let shown = map.grid().filter(|grid| grid.shown);
        match (&self.built, shown) {
            (None, None) => true,
            (Some(built), Some(grid)) => {
                let canvas = map.canvas().rect();
                let key = GridKey {
                    grid: grid.clone(),
                    canvas,
                };
                built.serves(&key, needed(canvas, view), view.is_some())
            }
            _ => false,
        }
    }

    /// Whether `group` is the Grid's.
    pub(super) fn is_grid(&self, group: &VectorGroup) -> bool {
        group.object.is_some_and(|object| object.id == self.id)
    }

    /// Where the Grid's group is among `content`'s, if it has one.
    pub(super) fn position_in(&self, content: &Content) -> Option<usize> {
        content
            .groups()
            .iter()
            .position(|group| self.is_grid(group))
    }
}

impl Built {
    /// Whether these lines are the ones a Grid built from `key` draws where `needed`, for the
    /// editor or for export.
    fn serves(&self, key: &GridKey, needed: Rect, editor: bool) -> bool {
        self.key == *key && self.editor == editor && fits(self.window, needed, editor)
    }
}

/// Whether `map`'s Grid draws under every Stamp, so a Stamp added under it means drawing the
/// content again.
pub(super) fn under_stamps(map: &Map) -> bool {
    map.grid()
        .is_some_and(|grid| grid.shown && grid.draws == GridDraws::UnderStamps)
}

/// Whether the Grid draws just before an Object of `kind`, given where it draws: under the first
/// Label, or under the first Stamp or Label, whichever comes first. Over everything it draws
/// after every Object.
pub(super) fn draws_before(map: &Map, kind: &ObjectKind) -> bool {
    match map.grid().filter(|grid| grid.shown).map(|grid| grid.draws) {
        Some(GridDraws::UnderLabels) => matches!(kind, ObjectKind::Label(_)),
        Some(GridDraws::UnderStamps) => {
            matches!(kind, ObjectKind::Label(_) | ObjectKind::Stamp(_))
        }
        Some(GridDraws::OverEverything) | None => false,
    }
}

/// The part of the Canvas the lines must reach: the view inside the Canvas, or all of it.
/// Empty, with its corners crossed, when the view is off the Canvas.
pub(super) fn needed(canvas: Rect, view: Option<Rect>) -> Rect {
    match view {
        Some(view) => Rect {
            min: [
                view.min[0].max(canvas.min[0]),
                view.min[1].max(canvas.min[1]),
            ],
            max: [
                view.max[0].min(canvas.max[0]),
                view.max[1].min(canvas.max[1]),
            ],
        },
        None => canvas,
    }
}

/// Whether lines built for `window` serve `needed`: it holds it, and for the editor isn't far
/// bigger than it needs to be.
pub(super) fn fits(window: Rect, needed: Rect, editor: bool) -> bool {
    if needed.min[0] >= needed.max[0] || needed.min[1] >= needed.max[1] {
        return true;
    }
    let holds = window.min[0] <= needed.min[0]
        && window.min[1] <= needed.min[1]
        && window.max[0] >= needed.max[0]
        && window.max[1] >= needed.max[1];
    if !editor {
        return holds && window == needed;
    }
    let padded = (1.0 + 2.0 * PAD).powi(2) * needed.width() * needed.height();
    holds && window.width() * window.height() <= SHRINK_AT * padded
}

/// `needed` grown by [`PAD`] on each side, kept inside the Canvas.
pub(super) fn window_for(needed: Rect, canvas: Rect) -> Rect {
    let [dx, dy] = [needed.width() * PAD, needed.height() * PAD].map(|d| d.max(0.0));
    Rect {
        min: [
            (needed.min[0] - dx).max(canvas.min[0]),
            (needed.min[1] - dy).max(canvas.min[1]),
        ],
        max: [
            (needed.max[0] + dx).min(canvas.max[0]),
            (needed.max[1] + dy).min(canvas.max[1]),
        ],
    }
}

/// How many cells `area` holds, roughly.
fn cells_in(grid: &Grid, area: Rect) -> f64 {
    let cell = match grid.shape {
        GridShape::Square => grid.cell_size * grid.cell_size,
        GridShape::PointyHex | GridShape::FlatHex => {
            grid.cell_size * grid.cell_size * 3f64.sqrt() / 2.0
        }
    };
    area.width() * area.height() / cell
}

/// The lines in `window`, or none past [`MAX_DRAWN_CELLS`].
fn editor_lines(grid: &Grid, window: Rect) -> Vec<[Point; 2]> {
    if cells_in(grid, window) > MAX_DRAWN_CELLS {
        return Vec::new();
    }
    grid.lines(window).unwrap_or_default()
}

/// Every line in `area`, asked for in quarters wherever core says a part holds too many cells.
/// Lines crossing from one part to the next come in pieces.
fn export_lines(grid: &Grid, area: Rect) -> Vec<[Point; 2]> {
    let mut lines = Vec::new();
    let mut todo = vec![(area, 0)];
    while let Some((part, depth)) = todo.pop() {
        match grid.lines(part) {
            Some(found) => lines.extend(found),
            None if depth < MAX_SPLITS => {
                let mid = [
                    (part.min[0] + part.max[0]) / 2.0,
                    (part.min[1] + part.max[1]) / 2.0,
                ];
                for (min, max) in [
                    (part.min, mid),
                    ([mid[0], part.min[1]], [part.max[0], mid[1]]),
                    ([part.min[0], mid[1]], [mid[0], part.max[1]]),
                    (mid, part.max),
                ] {
                    todo.push((Rect { min, max }, depth + 1));
                }
            }
            None => {}
        }
    }
    lines
}

/// The segments as one stroke in the Grid's color, faded by its opacity, `thickness` Canvas
/// units wide. One group, so lines that cross never darken where they meet.
fn stroke(grid: &Grid, segments: &[[Point; 2]]) -> VectorGroup {
    let mut builder = Path::builder();
    for [a, b] in segments {
        builder.begin(point(a[0] as f32, a[1] as f32));
        builder.line_to(point(b[0] as f32, b[1] as f32));
        builder.end(false);
    }
    VectorGroup {
        shapes: vec![VectorShape {
            path: Arc::new(builder.build()),
            color: grid.color.faded(grid.opacity),
            paint: Paint::Stroke {
                width: grid.thickness as f32,
            },
            style: FillStyle::FLAT,
        }],
        ..VectorGroup::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use starscript_core::{Canvas, Command, DistanceUnit, Scale};

    fn map_with(grid: Grid) -> Map {
        let mut map = Map::new(Canvas::new(1000, 800, Scale::new(1.0, DistanceUnit::Miles)));
        map.execute(&Command::SetGrid {
            grid: Some(Box::new(grid)),
        })
        .unwrap();
        map
    }

    fn rect(min: Point, max: Point) -> Rect {
        Rect { min, max }
    }

    fn segments(group: &VectorGroup) -> usize {
        group.shapes[0]
            .path
            .iter()
            .filter(|event| matches!(event, lyon::path::Event::Line { .. }))
            .count()
    }

    #[test]
    fn no_grid_or_a_hidden_one_draws_nothing() {
        let mut cache = GridCache::default();
        let map = Map::new(Canvas::new(10, 10, Scale::new(1.0, DistanceUnit::Miles)));
        assert!(cache.group(&map, None).is_none());
        let map = map_with(Grid {
            shown: false,
            ..Grid::default()
        });
        assert!(cache.group(&map, None).is_none());
        assert!(cache.current(&map, None));
    }

    #[test]
    fn panning_inside_the_window_keeps_the_group_and_leaving_it_builds_another() {
        let mut cache = GridCache::default();
        let map = map_with(Grid::new(GridShape::Square, 10.0));
        let view = rect([100.0, 100.0], [300.0, 300.0]);
        let first = cache.group(&map, Some(view)).unwrap();
        let nudged = rect([120.0, 110.0], [320.0, 310.0]);
        assert!(cache.current(&map, Some(nudged)));
        assert_eq!(
            cache.group(&map, Some(nudged)).unwrap().object,
            first.object
        );
        let far = rect([700.0, 500.0], [900.0, 700.0]);
        assert!(!cache.current(&map, Some(far)));
        assert_ne!(cache.group(&map, Some(far)).unwrap().object, first.object);
    }

    #[test]
    fn the_editor_builds_lines_near_the_view_only() {
        let mut cache = GridCache::default();
        let map = map_with(Grid::new(GridShape::Square, 10.0));
        let near = segments(
            &cache
                .group(&map, Some(rect([0.0, 0.0], [100.0, 100.0])))
                .unwrap(),
        );
        let whole = segments(&GridCache::default().group(&map, None).unwrap());
        assert!(near > 0 && near < whole, "{near} of {whole}");
    }

    #[test]
    fn too_many_cells_in_view_draw_an_empty_group() {
        let mut cache = GridCache::default();
        let map = map_with(Grid::new(GridShape::PointyHex, 1.0));
        let group = cache
            .group(&map, Some(rect([0.0, 0.0], [1000.0, 800.0])))
            .unwrap();
        assert_eq!(segments(&group), 0);
    }

    #[test]
    fn export_splits_an_area_core_refuses_into_quarters() {
        let grid = Grid::new(GridShape::Square, 1.0);
        let area = rect([0.0, 0.0], [1500.0, 1000.0]);
        assert!(grid.lines(area).is_none());
        let lines = export_lines(&grid, area);
        // Every vertical line across the area is drawn, if in pieces.
        let mut xs: Vec<i64> = lines
            .iter()
            .filter(|[a, b]| a[0] == b[0])
            .map(|[a, _]| (a[0] * 2.0).round() as i64)
            .collect();
        xs.sort_unstable();
        xs.dedup();
        assert_eq!(xs.len(), 1500);
    }

    #[test]
    fn the_grid_draws_under_the_kinds_its_draws_place_names() {
        let label = ObjectKind::Label(Box::default());
        let under_labels = map_with(Grid::default());
        assert!(draws_before(&under_labels, &label));
        let over = map_with(Grid {
            draws: GridDraws::OverEverything,
            ..Grid::default()
        });
        assert!(!draws_before(&over, &label));
    }
}
