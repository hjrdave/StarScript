//! Raise and Lower (ADR 0024): soft Land Brush strokes that build land up or wear it down a
//! little with each pass, committed as one Command through the Paint and Erase rules.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use starscript_core::land::{SculptBrush, sculpt_command, signed_area, stroke_region};
use starscript_core::{
    Canvas, Command, DistanceUnit, History, Id, Map, MultiPolygon, Node, Point, Polygon, Roughness,
    RoughnessCache, Scale, Selection,
};

const RADIUS: f64 = 40.0;

fn rect(min: Point, max: Point) -> Polygon {
    Polygon {
        exterior: vec![min, [max[0], min[1]], max, [min[0], max[1]]],
        holes: Vec::new(),
    }
}

/// `rect` with a vertex every `step` along its edges, as a drawn coast has.
fn dense_rect(min: Point, max: Point, step: f64) -> Polygon {
    let corners = rect(min, max).exterior;
    let mut exterior = Vec::new();
    for k in 0..4 {
        let (a, b) = (corners[k], corners[(k + 1) % 4]);
        let pieces = (((b[0] - a[0]).abs() + (b[1] - a[1]).abs()) / step).round() as usize;
        for t in 0..pieces {
            let t = t as f64 / pieces as f64;
            exterior.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    Polygon {
        exterior,
        holes: Vec::new(),
    }
}

fn brush(lower: bool, irregularity: f64) -> SculptBrush {
    SculptBrush {
        radius: RADIUS,
        strength: 0.4,
        irregularity,
        lower,
        seed: 7,
    }
}

/// A Map with a "Land" Group, which strokes work in, holding a Landmass for each outline.
struct World {
    map: Map,
    history: History,
    cache: RoughnessCache,
    group: Id,
    land: Vec<Id>,
}

impl World {
    fn new(outlines: Vec<MultiPolygon>) -> Self {
        let mut map = Map::new(Canvas::new(
            1000,
            1000,
            Scale::new(1.0, DistanceUnit::Miles),
        ));
        let mut history = History::default();
        let group = Id::new();
        let mut step = |map: &mut Map, command: Command| {
            history
                .execute_step(map, &command, Selection::default())
                .unwrap();
        };
        step(
            &mut map,
            Command::CreateEmptyGroup {
                id: group,
                parent: None,
                index: None,
                name: "Land".into(),
            },
        );
        let mut land = Vec::new();
        for geometry in outlines {
            let id = Id::new();
            step(
                &mut map,
                Command::CreateLandmass {
                    id,
                    parent: Some(group),
                    index: None,
                    geometry,
                    fill: None,
                },
            );
            land.push(id);
        }
        Self {
            map,
            history,
            cache: RoughnessCache::new(),
            group,
            land,
        }
    }

    fn plan(&mut self, brush: SculptBrush, points: &[Point]) -> Option<Command> {
        sculpt_command(
            &self.map,
            &mut self.cache,
            &[],
            Some(self.group),
            brush,
            1.0,
            points,
            Id::new(),
        )
    }

    /// Runs the stroke as one Undo step; whether it changed anything.
    fn stroke(&mut self, brush: SculptBrush, points: &[Point]) -> bool {
        let Some(command) = self.plan(brush, points) else {
            return false;
        };
        if let Command::CreateLandmass { id, .. } = command {
            self.land.push(id);
        }
        self.history
            .execute_step(&mut self.map, &command, Selection::default())
            .unwrap();
        true
    }

    fn outline(&self, id: Id) -> MultiPolygon {
        match self.map.node(id) {
            Some(Node::Object(o)) => o.kind.geometry().cloned().unwrap(),
            _ => panic!("no Landmass {id:?}"),
        }
    }
}

/// `passes` passes back and forth between `a` and `b`, as a scrubbing drag.
fn scrub(a: Point, b: Point, passes: usize) -> Vec<Point> {
    (0..=passes)
        .map(|k| if k % 2 == 0 { a } else { b })
        .collect()
}

fn holes(outline: &MultiPolygon) -> usize {
    outline.0.iter().map(|part| part.holes.len()).sum()
}

fn points(outline: &MultiPolygon) -> usize {
    outline
        .0
        .iter()
        .flat_map(Polygon::rings)
        .map(<[Point]>::len)
        .sum()
}

/// The height of Landmass `id` after each of `clicks` Raise clicks at `at`, each its own stroke.
fn click_heights(world: &mut World, brush: SculptBrush, at: Point, clicks: usize) -> Vec<f64> {
    let mut heights = Vec::new();
    for _ in 0..clicks {
        world.stroke(brush, &[at]);
        let id = *world
            .land
            .first()
            .expect("the first click makes a Landmass");
        heights.push(world.outline(id).bounds().unwrap().height());
    }
    heights
}

fn area(outline: &MultiPolygon) -> f64 {
    outline
        .0
        .iter()
        .flat_map(Polygon::rings)
        .map(signed_area)
        .sum::<f64>()
        .abs()
}

/// Which samples, `step` apart over `bounds`, lie on any Landmass: row by row, with the
/// number of samples in a row.
fn land_grid(world: &World, min: Point, max: Point, step: f64) -> (Vec<bool>, usize) {
    let outlines: Vec<MultiPolygon> = world.land.iter().map(|&id| world.outline(id)).collect();
    let columns = ((max[0] - min[0]) / step) as usize + 1;
    let rows = ((max[1] - min[1]) / step) as usize + 1;
    let grid = (0..rows * columns)
        .map(|k| {
            let p = [
                min[0] + (k % columns) as f64 * step,
                min[1] + (k / columns) as f64 * step,
            ];
            outlines.iter().any(|o| o.contains(p))
        })
        .collect();
    (grid, columns)
}

/// The pieces of `true` samples in `grid`, side by side counting as one, of at least `least`
/// samples.
fn pieces(grid: &[bool], columns: usize, least: usize) -> usize {
    let mut seen = vec![false; grid.len()];
    let mut count = 0;
    for begin in 0..grid.len() {
        if !grid[begin] || seen[begin] {
            continue;
        }
        let (mut stack, mut size) = (vec![begin], 0);
        seen[begin] = true;
        while let Some(k) = stack.pop() {
            size += 1;
            let (column, row) = (k % columns, k / columns);
            let mut near = Vec::new();
            if column > 0 {
                near.push(k - 1);
            }
            if column + 1 < columns {
                near.push(k + 1);
            }
            if row > 0 {
                near.push(k - columns);
            }
            if k + columns < grid.len() {
                near.push(k + columns);
            }
            for n in near {
                if grid[n] && !seen[n] {
                    seen[n] = true;
                    stack.push(n);
                }
            }
        }
        if size >= least {
            count += 1;
        }
    }
    count
}

#[test]
fn a_raise_click_on_open_water_makes_a_small_islet_around_it() {
    let mut world = World::new(Vec::new());
    match world.plan(brush(false, 0.0), &[[500.0, 500.0]]) {
        Some(Command::CreateLandmass { geometry, .. }) => {
            assert_eq!(geometry.0.len(), 1);
            assert!(geometry.contains([500.0, 500.0]));
            let bounds = geometry.bounds().unwrap();
            // A speck, far smaller than the brush.
            assert!(bounds.height() < 0.5 * RADIUS, "{bounds:?}");
            assert!(bounds.width() < 0.5 * RADIUS, "{bounds:?}");
        }
        other => panic!("a click makes a Landmass: {other:?}"),
    }
}

#[test]
fn repeated_raise_clicks_grow_quickly_then_stop_inside_the_footprint() {
    let mut world = World::new(Vec::new());
    let heights = click_heights(&mut world, brush(false, 0.0), [500.0, 500.0], 30);
    assert_eq!(world.land.len(), 1, "every click adds to the first islet");
    for k in 1..6 {
        assert!(heights[k] > heights[k - 1], "{heights:?}");
    }
    // Growth slows down...
    assert!(
        heights[5] - heights[4] < heights[1] - heights[0],
        "{heights:?}"
    );
    // ...and stops at about two-thirds of the brush, inside its footprint.
    let last = heights[29];
    assert!((0.9 * RADIUS..1.6 * RADIUS).contains(&last), "{heights:?}");
    assert!(last - heights[24] < 0.05 * RADIUS, "{heights:?}");
}

#[test]
fn a_raise_click_at_a_higher_strength_makes_a_bigger_islet() {
    let first = |strength: f64| {
        let mut world = World::new(Vec::new());
        let brush = SculptBrush {
            strength,
            ..brush(false, 0.0)
        };
        click_heights(&mut world, brush, [500.0, 500.0], 2)[1]
    };
    let (low, default, high) = (first(0.2), first(0.4), first(1.0));
    assert!(low < default && default < high, "{low} {default} {high}");
}

#[test]
fn passes_stop_growing_at_about_the_brush_footprint() {
    let mut world = World::new(Vec::new());
    let (a, b) = ([400.0, 500.0], [600.0, 500.0]);
    let height =
        |world: &mut World, passes| match world.plan(brush(false, 0.0), &scrub(a, b, passes)) {
            Some(Command::CreateLandmass { geometry, .. }) => geometry.bounds().unwrap().height(),
            other => panic!("{other:?}"),
        };
    let (some, many, more) = (
        height(&mut world, 4),
        height(&mut world, 9),
        height(&mut world, 20),
    );
    assert!(some < many && many <= more, "{some} {many} {more}");
    assert!(more < 2.0 * RADIUS, "{more}");
    assert!(more - many < 0.25 * RADIUS, "{many} {more}");
}

#[test]
fn one_raise_pass_over_open_water_scatters_islets() {
    let mut world = World::new(Vec::new());
    let (a, b) = ([400.0, 500.0], [600.0, 500.0]);
    match world.plan(brush(false, 0.0), &[a, b]) {
        Some(Command::CreateLandmass { geometry, .. }) => {
            assert!(geometry.0.len() > 2, "{} islets", geometry.0.len());
            // Far less than the brush covers along the path.
            let footprint = 2.0 * RADIUS * 200.0;
            assert!(area(&geometry) < 0.3 * footprint, "{}", area(&geometry));
        }
        other => panic!("a drag makes a Landmass: {other:?}"),
    }
}

#[test]
fn raise_passes_in_separate_strokes_fill_in_the_scatter() {
    let mut world = World::new(Vec::new());
    let (a, b) = ([400.0, 500.0], [600.0, 500.0]);
    // (land samples, pieces) after each pass.
    let mut after = Vec::new();
    for pass in 0..8 {
        let path = if pass % 2 == 0 { [a, b] } else { [b, a] };
        world.stroke(brush(false, 0.0), &path);
        let (grid, columns) = land_grid(&world, [340.0, 440.0], [660.0, 560.0], 2.0);
        let land = grid.iter().filter(|&&on| on).count();
        after.push((land, pieces(&grid, columns, 3)));
    }
    let (one, four, eight) = (after[0], after[3], after[7]);
    assert!(one.0 < four.0 && four.0 < eight.0, "{after:?}");
    assert!(eight.1 < one.1, "{after:?}");
    // Eight passes make one strip, about half the brush wide on average.
    assert_eq!(eight.1, 1, "{after:?}");
    let width = eight.0 as f64 * 4.0 / 200.0;
    assert!(
        (0.4 * RADIUS * 2.0..0.7 * RADIUS * 2.0).contains(&width),
        "{width}"
    );
}

/// Two passes over the overlap of `[400, 500]`→`[600, 500]` and `[300, 500]`→`[600, 500]`,
/// each alone and one after the other, each starting where the field is flat (open water, or
/// deep land for Lower): the samples in the overlap they change, as (first alone, second
/// alone, both, changed by the second alone but not the first).
fn passes_from_flat_starts(outlines: &[MultiPolygon], lower: bool) -> (usize, usize, usize, usize) {
    let paths = [
        [[400.0, 500.0], [600.0, 500.0]],
        [[300.0, 500.0], [600.0, 500.0]],
    ];
    let changed = |strokes: &[usize]| {
        let mut world = World::new(outlines.to_vec());
        for &k in strokes {
            assert!(world.stroke(brush(lower, 0.0), &paths[k]));
        }
        let (grid, _) = land_grid(&world, [460.0, 440.0], [640.0, 560.0], 2.0);
        grid.into_iter()
            .map(|on| on != lower)
            .collect::<Vec<bool>>()
    };
    let (first, second, both) = (changed(&[0]), changed(&[1]), changed(&[0, 1]));
    let count = |grid: &[bool]| grid.iter().filter(|&&on| on).count();
    let new = first
        .iter()
        .zip(&second)
        .filter(|&(&a, &b)| b && !a)
        .count();
    (count(&first), count(&second), count(&both), new)
}

#[test]
fn raise_passes_starting_in_different_places_on_open_water_scatter_differently() {
    let (first, second, both, new) = passes_from_flat_starts(&[], false);
    assert!(first > 0 && second > 0, "{first} {second}");
    // The second pass lays islets where the first left gaps, not in the same places.
    assert!(new * 4 > second, "{new} of {second}");
    assert!(
        both as f64 > 1.2 * first.max(second) as f64,
        "{first} {second} {both}"
    );
}

#[test]
fn lower_passes_starting_in_different_places_deep_in_land_scatter_differently() {
    let land = [MultiPolygon(vec![rect([100.0, 100.0], [900.0, 900.0])])];
    let (first, second, both, new) = passes_from_flat_starts(&land, true);
    assert!(first > 0 && second > 0, "{first} {second}");
    assert!(new * 4 > second, "{new} of {second}");
    assert!(
        both as f64 > 1.2 * first.max(second) as f64,
        "{first} {second} {both}"
    );
}

#[test]
fn a_raise_click_zoomed_far_out_still_makes_an_islet() {
    let world = World::new(Vec::new());
    let mut cache = RoughnessCache::new();
    let brush = SculptBrush {
        radius: 64.0,
        ..brush(false, 0.0)
    };
    // Eight Canvas units to a pixel: the grid is an eighth of the radius, not a sixteenth.
    match sculpt_command(
        &world.map,
        &mut cache,
        &[],
        Some(world.group),
        brush,
        8.0,
        &[[500.0, 500.0]],
        Id::new(),
    ) {
        Some(Command::CreateLandmass { geometry, .. }) => {
            assert_eq!(geometry.0.len(), 1);
            assert!(geometry.contains([500.0, 500.0]));
            assert!(geometry.bounds().unwrap().width() < 64.0, "{geometry:?}");
        }
        other => panic!("a click makes a Landmass at any zoom: {other:?}"),
    }
}

#[test]
fn one_lower_pass_over_land_leaves_pits_not_an_erased_channel() {
    let mut world = World::new(vec![MultiPolygon(vec![rect(
        [100.0, 100.0],
        [900.0, 900.0],
    )])]);
    let id = world.land[0];
    let before = area(&world.outline(id));
    let path = [[400.0, 500.0], [600.0, 500.0]];
    assert!(world.stroke(brush(true, 0.0), &path));
    let after = world.outline(id);
    let cut = before - area(&after);
    assert!(cut > 0.0);
    let erase = area(&stroke_region(&path, RADIUS));
    assert!(cut < 0.3 * erase, "{cut} {erase}");
    // Land is left between the pits, along the path itself.
    let kept = (0..=100)
        .filter(|&k| after.contains([400.0 + 2.0 * f64::from(k), 500.0]))
        .count();
    assert!(kept > 20, "{kept}");
}

#[test]
fn a_few_passes_across_a_narrow_channel_bridge_it_with_a_neck_narrower_than_the_brush() {
    // One Landmass in two parts, with a channel 20 wide between them.
    let land = MultiPolygon(vec![
        rect([100.0, 100.0], [400.0, 900.0]),
        rect([420.0, 100.0], [900.0, 900.0]),
    ]);
    let mut world = World::new(vec![land]);
    let id = world.land[0];
    // Each pass scatters, so it takes a few to be sure of a bridge.
    let (a, b) = ([330.0, 500.0], [490.0, 500.0]);
    for pass in 0..4 {
        let stroke = if pass % 2 == 0 { [a, b] } else { [b, a] };
        assert!(world.stroke(brush(false, 0.0), &stroke));
    }
    let after = world.outline(id);
    let part_at = |p: Point| {
        after
            .0
            .iter()
            .position(|part| MultiPolygon(vec![part.clone()]).contains(p))
    };
    let west = part_at([200.0, 500.0]);
    assert!(
        west.is_some() && west == part_at([800.0, 500.0]),
        "the parts are joined"
    );
    // The neck, down the middle of the channel.
    let neck = (0..=160)
        .map(|k| [410.0, 420.0 + f64::from(k)])
        .filter(|&p| after.contains(p))
        .count();
    assert!(neck > 0 && f64::from(neck as u32) < 2.0 * RADIUS, "{neck}");
}

#[test]
fn raise_across_a_coast_moves_it_outward_only_inside_the_brush() {
    let coast = dense_rect([100.0, 100.0], [500.0, 900.0], 20.0);
    let old_vertices = coast.exterior.clone();
    let mut world = World::new(vec![MultiPolygon(vec![coast])]);
    let id = world.land[0];
    world
        .history
        .execute_step(
            &mut world.map,
            &Command::SetRoughness {
                ids: vec![id],
                roughness: Some(Roughness::new(6.0, 40.0, 3)),
            },
            Selection::default(),
        )
        .unwrap();
    let rough_before = world.cache.outline(&world.map, id).unwrap();
    // Scrubbed enough that the scatter fills in.
    let stroke = scrub([450.0, 500.0], [560.0, 500.0], 6);
    assert!(world.stroke(brush(false, 0.0), &stroke));
    let after = world.outline(id);
    // The coast itself is pushed out, joined to the old land; a drag may scatter specks
    // beside it too, but only inside the brush (the vertex check below).
    let coast = after
        .0
        .iter()
        .find(|part| MultiPolygon(vec![(*part).clone()]).contains([300.0, 500.0]))
        .cloned()
        .unwrap();
    assert!(
        MultiPolygon(vec![coast]).contains([508.0, 500.0]),
        "pushed out at the stroke"
    );
    assert!(
        !after.contains([502.0, 500.0 + 1.5 * RADIUS]),
        "left alone past the brush"
    );
    // Every vertex away from the brush is an old one.
    let near = |p: Point| (p[1] - 500.0).abs() < RADIUS + 1.0 && p[0] > 400.0;
    for &p in after.0.iter().flat_map(Polygon::rings).flatten() {
        assert!(near(p) || old_vertices.contains(&p), "{p:?}");
    }
    // And the rough coast away from the stroke doesn't re-roll.
    let rough_after = world.cache.outline(&world.map, id).unwrap();
    let kept: Vec<Point> = rough_after
        .0
        .iter()
        .flat_map(Polygon::rings)
        .flatten()
        .copied()
        .collect();
    let far = |p: &Point| (p[1] - 500.0).abs() > 2.0 * RADIUS;
    for p in rough_before
        .0
        .iter()
        .flat_map(Polygon::rings)
        .flatten()
        .filter(|p| far(p))
    {
        assert!(kept.contains(p), "{p:?} re-rolled");
    }
}

#[test]
fn a_few_strokes_of_lower_across_a_landmass_narrower_than_the_brush_split_it_in_two() {
    // A strip 60 tall, under the brush's 80: its middle is 30 from the coast.
    let mut world = World::new(vec![MultiPolygon(vec![rect(
        [100.0, 400.0],
        [900.0, 460.0],
    )])]);
    let id = world.land[0];
    // Each stroke scatters its pits, so it takes a few to be sure of a cut.
    let (a, b) = ([500.0, 330.0], [500.0, 530.0]);
    for stroke in 0..3 {
        let path = if stroke % 2 == 0 {
            scrub(a, b, 4)
        } else {
            scrub(b, a, 4)
        };
        assert!(world.stroke(brush(true, 0.0), &path));
    }
    let after = world.outline(id);
    assert!(!after.contains([500.0, 430.0]));
    // The two ends are separate parts now; specks of land may be left in the cut.
    let part_at = |p: Point| {
        after
            .0
            .iter()
            .position(|part| MultiPolygon(vec![part.clone()]).contains(p))
    };
    let (west, east) = (part_at([200.0, 430.0]), part_at([800.0, 430.0]));
    assert!(
        west.is_some() && east.is_some() && west != east,
        "{after:?}"
    );
}

#[test]
fn a_lower_click_deep_inside_land_cuts_a_small_lake_and_repeats_widen_it() {
    let mut world = World::new(vec![MultiPolygon(vec![rect(
        [100.0, 100.0],
        [900.0, 900.0],
    )])]);
    let id = world.land[0];
    let lake = |world: &World| {
        let outline = world.outline(id);
        assert_eq!(holes(&outline), 1, "{outline:?}");
        assert!(!outline.contains([500.0, 500.0]));
        let hole = Polygon {
            exterior: outline.0[0].holes[0].clone(),
            holes: Vec::new(),
        };
        MultiPolygon(vec![hole]).bounds().unwrap().height()
    };
    assert!(world.stroke(brush(true, 0.0), &[[500.0, 500.0]]));
    let first = lake(&world);
    assert!(first < 0.5 * RADIUS, "{first}");
    assert!(world.stroke(brush(true, 0.0), &[[500.0, 500.0]]));
    assert!(world.stroke(brush(true, 0.0), &[[500.0, 500.0]]));
    let third = lake(&world);
    assert!(third > first && third < 2.0 * RADIUS, "{first} {third}");
}

#[test]
fn a_lower_click_on_a_coast_bites_in_and_repeats_bite_further() {
    let mut world = World::new(vec![MultiPolygon(vec![rect(
        [100.0, 100.0],
        [500.0, 900.0],
    )])]);
    let id = world.land[0];
    // How far in from the old coast the water reaches, along the click's row.
    let bite = |world: &World| {
        let outline = world.outline(id);
        let inland = (0..=160)
            .map(|k| 500.0 - f64::from(k) * 0.5)
            .take_while(|&x| !outline.contains([x, 500.0]))
            .count();
        f64::from(inland as u32) * 0.5
    };
    let mut bites = Vec::new();
    for _ in 0..3 {
        assert!(world.stroke(brush(true, 0.0), &[[500.0, 500.0]]));
        bites.push(bite(&world));
    }
    assert!(bites[0] > 0.0, "{bites:?}");
    assert!(bites[0] < bites[1] && bites[1] < bites[2], "{bites:?}");
    assert!(bites[2] < RADIUS, "{bites:?}");
    // Left alone past the brush.
    assert!(world.outline(id).contains([495.0, 500.0 + 1.5 * RADIUS]));
}

#[test]
fn irregularity_zero_grows_one_round_islet_and_more_a_ragged_one() {
    let at = [500.0, 500.0];
    // How far the islet's coast strays from a circle around the clicks: the farthest point of
    // its outline from them less the nearest.
    let spread = |irregularity: f64| {
        let mut world = World::new(Vec::new());
        click_heights(&mut world, brush(false, irregularity), at, 12);
        let outline = world.outline(world.land[0]);
        assert_eq!(outline.0.len(), 1, "one islet");
        assert_eq!(holes(&outline), 0);
        let distances: Vec<f64> = outline.0[0]
            .exterior
            .iter()
            .map(|p| ((p[0] - at[0]).powi(2) + (p[1] - at[1]).powi(2)).sqrt())
            .collect();
        let (near, far) = distances
            .iter()
            .fold((f64::MAX, 0.0_f64), |(near, far), &d| {
                (near.min(d), far.max(d))
            });
        far - near
    };
    let (smooth, ragged) = (spread(0.0), spread(1.0));
    assert!(smooth < 0.05 * RADIUS, "{smooth}");
    assert!(
        ragged > 0.1 * RADIUS && ragged > 2.0 * smooth,
        "{smooth} {ragged}"
    );
}

#[test]
fn the_same_stroke_settings_and_seed_give_the_same_outline() {
    let run = || {
        let mut world = World::new(vec![MultiPolygon(vec![rect(
            [100.0, 100.0],
            [500.0, 500.0],
        )])]);
        let stroke = scrub([450.0, 300.0], [600.0, 380.0], 3);
        world.stroke(brush(false, 0.5), &stroke);
        world.outline(world.land[0])
    };
    let outline = run();
    assert_eq!(outline, run());
    let rounded: Vec<Vec<[f64; 2]>> = outline
        .0
        .iter()
        .flat_map(Polygon::rings)
        .map(|ring| {
            ring.iter()
                .map(|p| [(p[0] * 10.0).round() / 10.0, (p[1] * 10.0).round() / 10.0])
                .collect()
        })
        .collect();
    insta::assert_json_snapshot!(rounded);
}

#[test]
fn many_passes_keep_the_point_count_bounded() {
    let mut world = World::new(vec![MultiPolygon(vec![rect(
        [100.0, 100.0],
        [500.0, 500.0],
    )])]);
    let id = world.land[0];
    let stroke = scrub([450.0, 200.0], [560.0, 400.0], 3);
    let mut counts = Vec::new();
    for _ in 0..24 {
        world.stroke(brush(false, 0.5), &stroke);
        counts.push(points(&world.outline(id)));
    }
    let (early, late) = (counts[7], counts[23]);
    assert!(late < 400, "{counts:?}");
    assert!(late < early * 2, "{counts:?}");
}

#[test]
fn a_stroke_is_one_undo_step_that_restores_the_old_outline() {
    let mut world = World::new(vec![MultiPolygon(vec![rect(
        [100.0, 100.0],
        [500.0, 500.0],
    )])]);
    let id = world.land[0];
    let before = world.outline(id);
    let steps = world.history.undo_len();
    assert!(world.stroke(brush(false, 0.5), &scrub([450.0, 300.0], [600.0, 300.0], 3)));
    assert_eq!(world.history.undo_len(), steps + 1);
    assert_ne!(world.outline(id), before);
    world.history.undo(&mut world.map).unwrap();
    assert_eq!(world.outline(id), before);
    assert!(world.stroke(brush(true, 0.5), &scrub([300.0, 300.0], [300.0, 600.0], 5)));
    assert_eq!(world.history.undo_len(), steps + 1);
    world.history.undo(&mut world.map).unwrap();
    assert_eq!(world.outline(id), before);
}

#[test]
fn a_locked_landmass_refuses_the_stroke() {
    let mut world = World::new(vec![MultiPolygon(vec![rect(
        [100.0, 100.0],
        [500.0, 500.0],
    )])]);
    let id = world.land[0];
    world
        .history
        .execute_step(
            &mut world.map,
            &Command::SetLocked { id, locked: true },
            Selection::default(),
        )
        .unwrap();
    for lower in [false, true] {
        let command = world
            .plan(brush(lower, 0.0), &scrub([450.0, 300.0], [560.0, 300.0], 3))
            .expect("the stroke plans an edit of the locked Landmass");
        let refused = world
            .history
            .execute_step(&mut world.map, &command, Selection::default());
        assert!(refused.is_err(), "lower = {lower}");
    }
}

/// A Paint stroke that meets a straight coast between two of its vertices keeps the rough
/// coast away from it: the vertices the boolean drops along the straight are put back.
#[test]
fn a_paint_stroke_meeting_a_straight_coast_between_vertices_keeps_the_rest_of_it() {
    use starscript_core::land::{BrushStroke, brush_command, stroke_region};
    let coast = dense_rect([100.0, 100.0], [500.0, 900.0], 20.0);
    let mut world = World::new(vec![MultiPolygon(vec![coast])]);
    let id = world.land[0];
    world
        .history
        .execute_step(
            &mut world.map,
            &Command::SetRoughness {
                ids: vec![id],
                roughness: Some(Roughness::new(6.0, 40.0, 3)),
            },
            Selection::default(),
        )
        .unwrap();
    let before = world.cache.outline(&world.map, id).unwrap();
    let region = stroke_region(&[[450.0, 500.0], [560.0, 500.0]], 17.0);
    let c = brush_command(
        &world.map,
        &mut world.cache,
        &[],
        Some(world.group),
        BrushStroke {
            region,
            start: [450.0, 500.0],
            erase: false,
        },
        Id::new(),
    )
    .unwrap();
    world
        .history
        .execute_step(&mut world.map, &c, Selection::default())
        .unwrap();
    let after = world.cache.outline(&world.map, id).unwrap();
    let kept: Vec<Point> = after
        .0
        .iter()
        .flat_map(Polygon::rings)
        .flatten()
        .copied()
        .collect();
    let lost = before
        .0
        .iter()
        .flat_map(Polygon::rings)
        .flatten()
        .filter(|p| (p[1] - 500.0).abs() > 80.0 && !kept.contains(p))
        .count();
    assert_eq!(lost, 0);
}
