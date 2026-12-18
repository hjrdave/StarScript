//! The Grid through the public API: line geometry, cell lookups, the one Command that sets it
//! with undo and redo, and the Map file (ADR 0042).

use starscript_core::file::MapFile;
use starscript_core::{
    Canvas, Cell, Color, Command, CommandError, DistanceUnit, Grid, GridDraws, GridShape, History,
    Map, Point, Rect, Scale,
};

fn map() -> Map {
    Map::new(Canvas::new(400, 300, Scale::new(1.0, DistanceUnit::Miles)))
}

fn rect(min: Point, max: Point) -> Rect {
    Rect { min, max }
}

/// Segments rounded to 3 decimals, so snapshots don't depend on the last bits.
fn rounded(lines: &[[Point; 2]]) -> Vec<[[f64; 2]; 2]> {
    let r = |v: f64| {
        let v = (v * 1000.0).round() / 1000.0;
        if v == 0.0 { 0.0 } else { v }
    };
    lines
        .iter()
        .map(|[a, b]| [[r(a[0]), r(a[1])], [r(b[0]), r(b[1])]])
        .collect()
}

fn close(a: Point, b: Point) -> bool {
    (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
}

/// Each segment's ends in a canonical order, so a segment and its reverse compare equal.
fn key([a, b]: [[f64; 2]; 2]) -> [[i64; 2]; 2] {
    let k = |p: [f64; 2]| {
        [
            (p[0] * 1000.0).round() as i64,
            (p[1] * 1000.0).round() as i64,
        ]
    };
    let (a, b) = (k(a), k(b));
    if a <= b { [a, b] } else { [b, a] }
}

#[test]
fn square_lines_match_their_snapshot() {
    let mut grid = Grid::new(GridShape::Square, 10.0);
    grid.origin = [5.0, 5.0];
    insta::assert_json_snapshot!(rounded(
        &grid.lines(rect([0.0, 0.0], [30.0, 20.0])).unwrap()
    ));
}

#[test]
fn rotated_square_lines_with_an_offset_origin_match_their_snapshot() {
    let mut grid = Grid::new(GridShape::Square, 10.0);
    grid.origin = [3.0, 4.0];
    grid.rotation = 30.0;
    insta::assert_json_snapshot!(rounded(
        &grid.lines(rect([0.0, 0.0], [20.0, 20.0])).unwrap()
    ));
}

#[test]
fn pointy_hex_lines_match_their_snapshot() {
    let grid = Grid::new(GridShape::PointyHex, 10.0);
    insta::assert_json_snapshot!(rounded(
        &grid.lines(rect([-5.0, -5.0], [15.0, 12.0])).unwrap()
    ));
}

#[test]
fn flat_hex_lines_match_their_snapshot() {
    let grid = Grid::new(GridShape::FlatHex, 10.0);
    insta::assert_json_snapshot!(rounded(
        &grid.lines(rect([-5.0, -5.0], [12.0, 15.0])).unwrap()
    ));
}

#[test]
fn rotated_hex_lines_with_an_offset_origin_match_their_snapshot() {
    let mut grid = Grid::new(GridShape::PointyHex, 10.0);
    grid.origin = [2.0, -3.0];
    grid.rotation = 15.0;
    insta::assert_json_snapshot!(rounded(
        &grid.lines(rect([0.0, 0.0], [16.0, 16.0])).unwrap()
    ));
}

#[test]
fn every_line_stays_inside_the_area() {
    for shape in [GridShape::Square, GridShape::PointyHex, GridShape::FlatHex] {
        let mut grid = Grid::new(shape, 7.0);
        grid.rotation = 22.0;
        grid.origin = [1.5, 2.5];
        let area = rect([10.0, 20.0], [60.0, 50.0]);
        let lines = grid.lines(area).unwrap();
        assert!(!lines.is_empty(), "{shape:?}");
        for [a, b] in lines {
            for p in [a, b] {
                assert!(
                    p[0] >= area.min[0] - 1e-9
                        && p[0] <= area.max[0] + 1e-9
                        && p[1] >= area.min[1] - 1e-9
                        && p[1] <= area.max[1] + 1e-9,
                    "{shape:?}: {p:?} is outside the area"
                );
            }
        }
    }
}

#[test]
fn shared_hex_edges_are_drawn_once() {
    for shape in [GridShape::PointyHex, GridShape::FlatHex] {
        let mut grid = Grid::new(shape, 10.0);
        grid.rotation = 10.0;
        let lines = rounded(&grid.lines(rect([-40.0, -40.0], [40.0, 40.0])).unwrap());
        let mut keys: Vec<_> = lines.into_iter().map(key).collect();
        let count = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), count, "{shape:?} draws an edge twice");
    }
}

#[test]
fn too_many_cells_draws_no_lines() {
    let grid = Grid::new(GridShape::PointyHex, 1.0);
    assert_eq!(grid.lines(rect([0.0, 0.0], [1e6, 1e6])), None);
}

#[test]
fn square_point_to_cell_and_nearest_center_and_vertex() {
    let mut grid = Grid::new(GridShape::Square, 10.0);
    grid.origin = [5.0, 5.0];
    assert_eq!(grid.cell_at([5.0, 5.0]), Cell { col: 0, row: 0 });
    assert_eq!(grid.cell_at([12.0, 26.0]), Cell { col: 1, row: 2 });
    assert_eq!(grid.cell_at([-0.5, 3.0]), Cell { col: -1, row: 0 });
    assert!(close(grid.nearest_center([12.0, 26.0]), [15.0, 25.0]));
    assert!(close(grid.nearest_vertex([12.0, 26.0]), [10.0, 30.0]));
    assert!(close(
        grid.cell_center(Cell { col: 2, row: -1 }),
        [25.0, -5.0]
    ));
}

#[test]
fn rotated_square_lookups_follow_the_rotation() {
    let mut grid = Grid::new(GridShape::Square, 10.0);
    grid.rotation = 90.0;
    // Rotated a quarter turn clockwise, the grid's x axis points down the Map.
    let center = grid.cell_center(Cell { col: 1, row: 0 });
    assert!(close(center, [0.0, 10.0]), "{center:?}");
    assert_eq!(grid.cell_at([1.0, 11.0]), Cell { col: 1, row: 0 });
}

#[test]
fn hex_point_to_cell_and_nearest_center() {
    for shape in [GridShape::PointyHex, GridShape::FlatHex] {
        let mut grid = Grid::new(shape, 10.0);
        grid.origin = [100.0, 50.0];
        grid.rotation = 40.0;
        for col in -3..=3 {
            for row in -3..=3 {
                let cell = Cell { col, row };
                let center = grid.cell_center(cell);
                // Any point well inside the cell finds it.
                for offset in [[0.0, 0.0], [3.0, 1.0], [-2.0, 3.5], [1.0, -4.0]] {
                    let p = [center[0] + offset[0], center[1] + offset[1]];
                    assert_eq!(grid.cell_at(p), cell, "{shape:?} {p:?}");
                    assert!(close(grid.nearest_center(p), center));
                }
                // Neighbouring centers are one cell size apart.
                let next = grid.cell_center(Cell { col: col + 1, row });
                let d = ((next[0] - center[0]).powi(2) + (next[1] - center[1]).powi(2)).sqrt();
                assert!((d - 10.0).abs() < 1e-9, "{d}");
            }
        }
    }
}

#[test]
fn the_nearest_hex_vertex_is_a_corner_of_the_cell() {
    let grid = Grid::new(GridShape::PointyHex, 10.0);
    let radius = 10.0 / 3f64.sqrt();
    // The top corner of the cell at the origin, from a point just below it.
    let vertex = grid.nearest_vertex([0.5, -radius + 1.0]);
    assert!(close(vertex, [0.0, -radius]), "{vertex:?}");
    let flat = Grid::new(GridShape::FlatHex, 10.0);
    let vertex = flat.nearest_vertex([-radius + 1.0, 0.5]);
    assert!(close(vertex, [-radius, 0.0]), "{vertex:?}");
}

fn set(grid: Option<Grid>) -> Command {
    Command::SetGrid {
        grid: grid.map(Box::new),
    }
}

#[test]
fn a_new_grid_is_centered_on_the_canvas() {
    let mut canvas = Canvas::new(400, 300, Scale::new(1.0, DistanceUnit::Miles));
    canvas.origin = [-100.0, 50.0];
    let grid = Grid::centered_on(&canvas);
    assert_eq!(grid.origin, [100.0, 200.0]);
    assert!(grid.shown);
    assert_eq!(grid.draws, GridDraws::UnderLabels);
    assert_eq!(
        Grid {
            origin: [0.0, 0.0],
            ..grid
        },
        Grid::default()
    );
}

#[test]
fn a_map_starts_without_a_grid() {
    assert_eq!(map().grid(), None);
}

#[test]
fn setting_changing_and_removing_the_grid_undo_and_redo() {
    let mut map = map();
    let mut history = History::new(usize::MAX);
    let first = Grid::centered_on(map.canvas());
    history
        .execute_step(&mut map, &set(Some(first.clone())), Vec::new())
        .unwrap();
    assert_eq!(map.grid(), Some(&first));
    assert_eq!(history.undo_label(), Some("Change Grid"));

    let mut second = first.clone();
    second.shape = GridShape::FlatHex;
    second.origin = [12.0, -4.0];
    second.rotation = 45.0;
    second.cell_size = 48.0;
    second.color = Color::rgb(0x20, 0x30, 0x40);
    second.thickness = 3.0;
    second.opacity = 0.25;
    second.draws = GridDraws::UnderStamps;
    history
        .execute_step(&mut map, &set(Some(second.clone())), Vec::new())
        .unwrap();
    assert_eq!(map.grid(), Some(&second));

    history
        .execute_step(&mut map, &set(None), Vec::new())
        .unwrap();
    assert_eq!(map.grid(), None);
    assert_eq!(history.undo_label(), Some("Remove Grid"));

    history.undo(&mut map).unwrap();
    assert_eq!(map.grid(), Some(&second));
    history.undo(&mut map).unwrap();
    assert_eq!(map.grid(), Some(&first));
    history.undo(&mut map).unwrap();
    assert_eq!(map.grid(), None);
    history.redo(&mut map).unwrap();
    assert_eq!(map.grid(), Some(&first));
    history.redo(&mut map).unwrap();
    assert_eq!(map.grid(), Some(&second));
    history.redo(&mut map).unwrap();
    assert_eq!(map.grid(), None);
}

#[test]
fn hiding_the_grid_keeps_its_settings() {
    let mut map = map();
    let mut shown = Grid::new(GridShape::PointyHex, 40.0);
    shown.rotation = 30.0;
    shown.draws = GridDraws::OverEverything;
    let mut history = History::new(usize::MAX);
    let mut step = |map: &mut Map, grid: Grid| {
        history
            .execute_step(map, &set(Some(grid)), Vec::new())
            .unwrap();
    };
    step(&mut map, shown.clone());

    let hidden = Grid {
        shown: false,
        ..shown.clone()
    };
    step(&mut map, hidden.clone());
    assert_eq!(map.grid(), Some(&hidden));

    let again = Grid {
        shown: true,
        ..map.grid().unwrap().clone()
    };
    step(&mut map, again);
    assert_eq!(map.grid(), Some(&shown));

    history.undo(&mut map).unwrap();
    assert_eq!(map.grid(), Some(&hidden));
    history.undo(&mut map).unwrap();
    assert_eq!(map.grid(), Some(&shown));
}

#[test]
fn an_invalid_grid_is_refused_and_changes_nothing() {
    let mut map = map();
    map.execute(&set(Some(Grid::default()))).unwrap();
    for bad in [
        Grid::new(GridShape::Square, 0.0),
        Grid {
            thickness: 0.0,
            ..Grid::default()
        },
        Grid {
            opacity: 1.5,
            ..Grid::default()
        },
        Grid {
            origin: [f64::NAN, 0.0],
            ..Grid::default()
        },
    ] {
        let err = map.execute(&set(Some(bad))).unwrap_err();
        assert!(matches!(err, CommandError::InvalidGrid(_)), "{err}");
        assert_eq!(map.grid(), Some(&Grid::default()));
    }
}

#[test]
fn the_grid_survives_saving_and_opening_for_every_shape_and_draws() {
    let dir = tempfile::tempdir().unwrap();
    for (i, shape) in [GridShape::Square, GridShape::PointyHex, GridShape::FlatHex]
        .into_iter()
        .enumerate()
    {
        for (j, draws) in [
            GridDraws::OverEverything,
            GridDraws::UnderLabels,
            GridDraws::UnderStamps,
        ]
        .into_iter()
        .enumerate()
        {
            let mut map = map();
            let mut saved = Grid::new(shape, 24.5);
            saved.origin = [7.25, -3.5];
            saved.rotation = 12.5;
            saved.color = Color::rgba(0x10, 0x20, 0x30, 0x80);
            saved.thickness = 1.5;
            saved.opacity = 0.6;
            saved.shown = j != 1;
            saved.draws = draws;
            map.execute(&set(Some(saved.clone()))).unwrap();
            let file = dir.path().join(format!("grid-{i}-{j}.ssmap"));
            MapFile::create(&file, &map, None).unwrap();
            let (_, opened) = MapFile::open(&file).unwrap();
            assert_eq!(opened.grid(), Some(&saved), "{shape:?} {draws:?}");
        }
    }
}

#[test]
fn removing_the_grid_and_saving_again_leaves_none_in_the_file() {
    let mut map = map();
    map.execute(&set(Some(Grid::default()))).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("grid.ssmap");
    let (mut file, _) = MapFile::create(&path, &map, None).unwrap();
    map.execute(&set(None)).unwrap();
    file.save(&map, None).unwrap();
    let (_, opened) = MapFile::open(&path).unwrap();
    assert_eq!(opened.grid(), None);
}

#[test]
fn a_grid_out_of_range_in_the_file_is_damage() {
    let mut map = map();
    map.execute(&set(Some(Grid::default()))).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("grid.ssmap");
    let (file, _) = MapFile::create(&path, &map, None).unwrap();
    drop(file);
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute(
        "UPDATE meta SET value = ?1 WHERE key = 'grid'",
        [r#"{"cell_size": 0}"#],
    )
    .unwrap();
    drop(conn);
    let err = MapFile::open(&path).unwrap_err();
    assert!(err.to_string().contains("the Grid"), "{err}");
}
