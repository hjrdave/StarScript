use geo::Validation;

use super::*;
use crate::geometry::NodeRef;

fn square(min: f64, max: f64) -> MultiPolygon {
    MultiPolygon(vec![Polygon {
        exterior: vec![[min, min], [max, min], [max, max], [min, max]],
        holes: Vec::new(),
    }])
}

fn area(region: &MultiPolygon) -> f64 {
    region
        .0
        .iter()
        .flat_map(Polygon::rings)
        .map(signed_area)
        .sum()
}

fn assert_oriented(region: &MultiPolygon) {
    for polygon in &region.0 {
        assert!(
            signed_area(&polygon.exterior) > 0.0,
            "exterior is counter-clockwise"
        );
        for hole in &polygon.holes {
            assert!(signed_area(hole) < 0.0, "hole is clockwise");
        }
    }
}

#[test]
fn a_click_is_a_disc_and_a_drag_a_capsule() {
    let disc = stroke_region(&[[50.0, 50.0]], 10.0);
    assert_eq!(disc.0.len(), 1);
    let expected = std::f64::consts::PI * 100.0;
    assert!((area(&disc) - expected).abs() < expected * 0.02);

    let capsule = stroke_region(&[[0.0, 0.0], [100.0, 0.0]], 10.0);
    let expected = 100.0 * 20.0 + std::f64::consts::PI * 100.0;
    assert!((area(&capsule) - expected).abs() < expected * 0.02);
    assert!(capsule.contains([-9.0, 0.0]) && capsule.contains([109.0, 0.0]));
    assert!(!capsule.contains([50.0, 11.0]));
}

#[test]
fn a_committed_click_is_a_disc() {
    let disc = brush_region(&[[50.0, 50.0]], 10.0, simplify_tolerance(10.0, 1.0));
    assert_eq!(disc.0.len(), 1);
    let expected = std::f64::consts::PI * 100.0;
    assert!((area(&disc) - expected).abs() < expected * 0.05);
    assert_oriented(&disc);
}

#[test]
fn a_committed_stroke_is_lighter_than_its_preview() {
    let points: Vec<Point> = (0..200)
        .map(|i| {
            let t = f64::from(i) / 10.0;
            [t * 20.0, t.sin() * 40.0]
        })
        .collect();
    let preview = stroke_region(&points, 15.0);
    let committed = brush_region(&points, 15.0, simplify_tolerance(15.0, 1.0));
    let count = |r: &MultiPolygon| r.0.iter().map(|p| p.exterior.len()).sum::<usize>();
    assert!(count(&committed) < count(&preview));
    assert!(committed.problem().is_none());
    assert_oriented(&committed);
    assert!((area(&committed) - area(&preview)).abs() < area(&preview) * 0.05);
}

#[test]
fn union_and_difference_keep_outlines_valid() {
    let joined = union(&square(0.0, 10.0), &square(5.0, 15.0));
    assert_eq!(joined.0.len(), 1);
    assert!((area(&joined) - 175.0).abs() < 1e-9);
    assert_oriented(&joined);

    let holed = difference(&square(0.0, 10.0), &square(4.0, 6.0));
    assert_eq!(holed.0[0].holes.len(), 1);
    assert_oriented(&holed);

    // A cut across the middle leaves two parts of one outline.
    let band = MultiPolygon(vec![Polygon {
        exterior: vec![[4.0, -1.0], [6.0, -1.0], [6.0, 11.0], [4.0, 11.0]],
        holes: Vec::new(),
    }]);
    let split = difference(&square(0.0, 10.0), &band);
    assert_eq!(split.0.len(), 2);
    assert_oriented(&split);

    assert!(difference(&square(0.0, 10.0), &square(-1.0, 11.0)).is_empty());
}

#[test]
fn clockwise_input_comes_out_counter_clockwise() {
    let mut clockwise = square(0.0, 10.0);
    clockwise.0[0].exterior.reverse();
    assert!(signed_area(&clockwise.0[0].exterior) < 0.0);
    assert_oriented(&union(&clockwise, &square(20.0, 30.0)));
}

#[test]
fn intersects_needs_shared_area_not_just_shared_bounds() {
    let l_shape = MultiPolygon(vec![Polygon {
        exterior: vec![
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, 2.0],
            [2.0, 2.0],
            [2.0, 10.0],
            [0.0, 10.0],
        ],
        holes: Vec::new(),
    }]);
    assert!(intersects(&l_shape, &square(1.0, 3.0)));
    assert!(!intersects(&l_shape, &square(5.0, 9.0)));
    assert!(!intersects(&l_shape, &square(20.0, 30.0)));
}

fn node(part: usize, ring: usize, index: usize) -> NodeRef {
    NodeRef { part, ring, index }
}

#[test]
fn moving_nodes_keeps_indices_when_the_outline_stays_valid() {
    let moved = move_nodes(&square(0.0, 10.0), &[node(0, 0, 2)], [5.0, 5.0]).unwrap();
    assert_eq!(moved.0[0].exterior[2], [15.0, 15.0]);
    assert_eq!(moved.0[0].exterior.len(), 4);
    // Naming a node twice moves it once.
    let moved = move_nodes(&square(0.0, 10.0), &[node(0, 0, 2); 2], [5.0, 0.0]).unwrap();
    assert_eq!(moved.0[0].exterior[2], [15.0, 10.0]);
    assert_eq!(
        move_nodes(&square(0.0, 10.0), &[node(0, 0, 9)], [1.0, 1.0]),
        Err(NodeEditError::NoSuchNode(node(0, 0, 9)))
    );
}

#[test]
fn dragging_a_node_across_the_outline_is_repaired() {
    // Dragging a corner past the opposite one ties the square into a bow-tie.
    let bowtie = move_nodes(&square(0.0, 10.0), &[node(0, 0, 2)], [-20.0, 0.0]).unwrap();
    assert!(to_geo(&bowtie).is_valid());
    assert_oriented(&bowtie);
}

#[test]
fn insert_adds_a_node_after_the_edge_start_and_the_last_edge_wraps() {
    let inserted = insert_node(&square(0.0, 10.0), node(0, 0, 0), [5.0, -3.0]).unwrap();
    assert_eq!(inserted.0[0].exterior[1], [5.0, -3.0]);
    assert_eq!(inserted.0[0].exterior.len(), 5);
    let closing = insert_node(&square(0.0, 10.0), node(0, 0, 3), [-2.0, 5.0]).unwrap();
    assert_eq!(closing.0[0].exterior[4], [-2.0, 5.0]);
    assert_oriented(&closing);
}

#[test]
fn delete_refuses_to_leave_a_ring_with_fewer_than_three_points() {
    let pentagon = MultiPolygon(vec![Polygon {
        exterior: vec![
            [0.0, 0.0],
            [10.0, 0.0],
            [12.0, 6.0],
            [5.0, 10.0],
            [-2.0, 6.0],
        ],
        holes: Vec::new(),
    }]);
    let fewer = delete_nodes(&pentagon, &[node(0, 0, 1), node(0, 0, 3), node(0, 0, 3)]).unwrap();
    assert_eq!(fewer.0[0].exterior.len(), 3);
    assert_eq!(
        delete_nodes(&pentagon, &[node(0, 0, 0), node(0, 0, 1), node(0, 0, 2)]),
        Err(NodeEditError::TooFewPoints)
    );
    assert_eq!(
        delete_nodes(&square(0.0, 10.0), &[node(0, 0, 0), node(0, 0, 2)]),
        Err(NodeEditError::TooFewPoints)
    );
}

#[test]
fn a_big_coastline_stays_quick_to_edit() {
    let n = 50_000;
    let ring: Vec<Point> = (0..n)
        .map(|i| {
            let t = f64::from(i) / f64::from(n) * std::f64::consts::TAU;
            let r = 10_000.0 + 400.0 * (t * 37.0).sin();
            [r * t.cos(), r * t.sin()]
        })
        .collect();
    let coast = MultiPolygon(vec![Polygon {
        exterior: ring,
        holes: Vec::new(),
    }]);
    let started = std::time::Instant::now();
    let edited = move_nodes(&coast, &[node(0, 0, 25_000)], [30.0, 0.0]).unwrap();
    assert_eq!(edited.0[0].exterior.len(), 50_000);
    let elapsed = started.elapsed();
    // Generous for debug builds; a drag runs this every frame.
    assert!(elapsed.as_millis() < 1500, "took {elapsed:?}");
}

#[test]
fn offset_grows_and_shrinks_outlines() {
    let grown = offset(&square(0.0, 10.0), 2.0);
    assert!(grown.contains([-1.0, 5.0]) && !grown.contains([-3.0, 5.0]));
    let shrunk = offset(&square(0.0, 10.0), -2.0);
    assert!(shrunk.contains([5.0, 5.0]) && !shrunk.contains([1.0, 5.0]));
    assert!(offset(&square(0.0, 10.0), -6.0).is_empty());
    // A hole grows when the land around it shrinks.
    let ring = difference(&square(0.0, 30.0), &square(10.0, 20.0));
    let inset = offset(&ring, -2.0);
    assert!(!inset.contains([8.5, 15.0]) && inset.contains([7.0, 15.0]));
}

#[test]
fn a_lasso_loop_becomes_a_valid_region_even_when_it_crosses_itself() {
    let square = lasso_region(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]], 0.0);
    assert_eq!(square.0.len(), 1);
    assert_oriented(&square);
    assert!((area(&square) - 100.0).abs() < 1e-9);
    // A bow-tie is two triangles.
    let bowtie = lasso_region(&[[0.0, 0.0], [10.0, 10.0], [10.0, 0.0], [0.0, 10.0]], 0.0);
    assert_eq!(bowtie.0.len(), 2);
    assert_oriented(&bowtie);
    assert!(lasso_region(&[[0.0, 0.0], [5.0, 5.0]], 0.0).is_empty());
    assert!(lasso_region(&[[0.0, 0.0], [5.0, 5.0], [10.0, 10.0]], 0.0).is_empty());
}

/// How far a region's outline strays from a circle about `centre`: the spread between its
/// nearest and farthest points, as a share of the farthest.
fn out_of_round(region: &MultiPolygon, centre: Point) -> f64 {
    let distances: Vec<f64> = region
        .0
        .iter()
        .flat_map(|polygon| polygon.exterior.iter())
        .map(|p| (p[0] - centre[0]).hypot(p[1] - centre[1]))
        .collect();
    let far = distances.iter().copied().fold(0.0, f64::max);
    let near = distances.iter().copied().fold(f64::INFINITY, f64::min);
    (far - near) / far
}

fn stored_points(region: &MultiPolygon) -> usize {
    region
        .0
        .iter()
        .flat_map(Polygon::rings)
        .map(<[Point]>::len)
        .sum()
}

#[test]
fn irregularity_zero_is_the_round_stroke() {
    let points = [[0.0, 0.0], [80.0, 30.0], [160.0, 0.0]];
    let tolerance = simplify_tolerance(30.0, 1.0);
    let round = brush_region(&points, 30.0, tolerance);
    for irregularity in [0.0, -0.2, f64::NAN] {
        assert_eq!(
            irregular_region(&points, 30.0, tolerance, irregularity, 7),
            round
        );
    }
}

#[test]
fn an_irregular_click_is_a_lumpy_blob() {
    let tolerance = simplify_tolerance(60.0, 1.0);
    let dab = [[100.0, 100.0]];
    let round = irregular_region(&dab, 60.0, tolerance, 0.0, 3);
    let blob = irregular_region(&dab, 60.0, tolerance, 0.2, 3);
    assert!(!round.is_empty() && !blob.is_empty());
    assert!(out_of_round(&round, [100.0, 100.0]) < 0.05);
    assert!(out_of_round(&blob, [100.0, 100.0]) > 0.2);
    assert!(blob.problem().is_none());
    assert_oriented(&blob);
}

#[test]
fn the_seed_picks_the_shape() {
    let points = [[0.0, 0.0], [120.0, 40.0]];
    let tolerance = simplify_tolerance(40.0, 1.0);
    let shape = |seed| irregular_region(&points, 40.0, tolerance, 0.25, seed);
    assert_eq!(shape(11), shape(11));
    assert_ne!(shape(11), shape(12));
}

#[test]
fn an_irregular_stroke_stays_light_and_valid() {
    let points: Vec<Point> = (0..200)
        .map(|i| {
            let t = f64::from(i) / 10.0;
            [t * 20.0, t.sin() * 40.0]
        })
        .collect();
    let tolerance = simplify_tolerance(15.0, 1.0);
    let round = brush_region(&points, 15.0, tolerance);
    for seed in 0..8 {
        let region = irregular_region(&points, 15.0, tolerance, MAX_IRREGULARITY, seed);
        assert!(region.problem().is_none());
        assert_oriented(&region);
        assert!(stored_points(&region) < stored_points(&round) * 4);
        // Pushed out and in about evenly, it covers about as much as the round stroke.
        assert!((area(&region) - area(&round)).abs() < area(&round) * 0.25);
    }
}

#[test]
fn an_irregular_erase_cuts_an_uneven_bite() {
    let points = [[50.0, 120.0], [150.0, 120.0]];
    let tolerance = simplify_tolerance(30.0, 1.0);
    let round = difference(&square(0.0, 200.0), &brush_region(&points, 30.0, tolerance));
    let ragged = difference(
        &square(0.0, 200.0),
        &irregular_region(&points, 30.0, tolerance, 0.3, 5),
    );
    assert!(ragged.problem().is_none());
    assert_oriented(&ragged);
    assert_eq!(ragged.0.len(), 1);
    assert!(stored_points(&ragged) > stored_points(&round));
}

/// What the cut was before #696: one boolean on the whole outline.
fn full_difference(outline: &MultiPolygon, region: &MultiPolygon) -> MultiPolygon {
    normalised(to_geo(outline).difference(&to_geo(region)))
}

/// Asserts `cut` is valid, stored-oriented land covering what `expected` covers.
fn assert_same_land(cut: &MultiPolygon, expected: &MultiPolygon) {
    use geo::Area;
    assert!(cut.problem().is_none(), "{:?}", cut.problem());
    assert_oriented(cut);
    let apart = to_geo(cut).xor(&to_geo(expected)).unsigned_area();
    assert!(
        apart < 1e-6 * area(expected).max(1.0),
        "the cuts differ by {apart}"
    );
}

/// A rough coast of `n` vertices around the origin, radius about 1,000.
fn rough_coast(n: u32) -> MultiPolygon {
    let ring = (0..n)
        .map(|i| {
            let t = f64::from(i) / f64::from(n) * std::f64::consts::TAU;
            let r = 1_000.0 + 40.0 * (t * 37.0).sin();
            [r * t.cos(), r * t.sin()]
        })
        .collect();
    MultiPolygon(vec![Polygon {
        exterior: ring,
        holes: Vec::new(),
    }])
}

fn ring(region: MultiPolygon) -> Vec<Point> {
    region.0.into_iter().next().unwrap().exterior
}

#[test]
fn an_eraser_stroke_inside_land_leaves_the_coast_as_it_was() {
    let coast = rough_coast(5_000);
    let tolerance = simplify_tolerance(120.0, 1.0);
    let at = |t: f64| {
        let angle = t * std::f64::consts::PI;
        [600.0 * angle.cos(), 600.0 * angle.sin()]
    };
    let mut cut = coast.clone();
    for frame in 0..30 {
        let t = f64::from(frame) / 30.0;
        let region = brush_region(&[at(t), at(t + 1.0 / 30.0)], 120.0, tolerance);
        let expected = full_difference(&cut, &region);
        cut = difference(&cut, &region);
        assert_same_land(&cut, &expected);
        assert_eq!(cut.0.len(), 1);
        assert_eq!(
            cut.0[0].exterior, coast.0[0].exterior,
            "the coast is untouched"
        );
        assert_eq!(cut.0[0].holes.len(), 1, "one channel, growing");
    }
}

#[test]
fn an_eraser_stroke_across_the_coast_still_bites_it() {
    let coast = rough_coast(2_000);
    let region = stroke_region(&[[900.0, 0.0], [1_100.0, 0.0]], 50.0);
    let cut = difference(&coast, &region);
    assert_same_land(&cut, &full_difference(&coast, &region));
    assert!(cut.0[0].holes.is_empty(), "a bite, not a hole");
    assert!(area(&cut) < area(&coast));
}

#[test]
fn an_eraser_stroke_in_a_lake_changes_nothing() {
    let holed = difference(&square(0.0, 1_000.0), &square(300.0, 700.0));
    let region = stroke_region(&[[450.0, 500.0], [550.0, 500.0]], 20.0);
    let cut = difference(&holed, &region);
    assert_eq!(cut, holed);
}

#[test]
fn a_stroke_joining_two_lakes_makes_one() {
    let lakes = difference(
        &difference(&square(0.0, 1_000.0), &square(200.0, 400.0)),
        &square(600.0, 800.0),
    );
    assert_eq!(lakes.0[0].holes.len(), 2);
    let region = stroke_region(&[[300.0, 300.0], [700.0, 700.0]], 30.0);
    let cut = difference(&lakes, &region);
    assert_same_land(&cut, &full_difference(&lakes, &region));
    assert_eq!(cut.0[0].holes.len(), 1);
}

#[test]
fn a_ring_cut_inside_land_leaves_an_island_with_its_lake() {
    // A lake far from the ring's edges, then a square ring cut around it.
    let land = difference(&square(0.0, 1_000.0), &square(480.0, 520.0));
    let mut moat = ring(square(300.0, 700.0));
    let mut inner = ring(square(350.0, 650.0));
    inner.reverse();
    let region = MultiPolygon(vec![Polygon {
        exterior: std::mem::take(&mut moat),
        holes: vec![inner],
    }]);
    let cut = difference(&land, &region);
    assert_same_land(&cut, &full_difference(&land, &region));
    assert_eq!(cut.0.len(), 2, "the coast and the island");
    assert_eq!(cut.0[0].holes.len(), 1, "the moat");
    assert_eq!(cut.0[1].holes.len(), 1, "the lake stays in the island");
}

#[test]
fn a_cut_in_one_part_leaves_the_others_as_they_were() {
    let mut parts = square(2_000.0, 2_100.0);
    parts.0.extend(rough_coast(500).0);
    assert!(parts.problem().is_none());
    let region = stroke_region(&[[2_040.0, 2_050.0], [2_060.0, 2_050.0]], 5.0);
    let cut = difference(&parts, &region);
    assert_same_land(&cut, &full_difference(&parts, &region));
    assert_eq!(cut.0.len(), 2, "the parts keep their order");
    assert_eq!(cut.0[0].exterior, parts.0[0].exterior);
    assert_eq!(cut.0[0].holes.len(), 1);
    assert_eq!(cut.0[1], parts.0[1]);
}

#[test]
fn a_clockwise_outline_is_cut_whole_and_comes_out_oriented() {
    let mut clockwise = square(0.0, 1_000.0);
    clockwise.0[0].exterior.reverse();
    let region = stroke_region(&[[400.0, 500.0], [600.0, 500.0]], 20.0);
    let cut = difference(&clockwise, &region);
    assert_same_land(&cut, &full_difference(&clockwise, &region));
    assert_eq!(cut.0[0].holes.len(), 1);
}

#[test]
fn random_eraser_strokes_cut_as_the_whole_outline_boolean_does() {
    let mut seed = 0x2545_f491_u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % 10_000) as f64 / 10_000.0
    };
    let mut land = rough_coast(3_000);
    for _ in 0..150 {
        let from = [next() * 2_000.0 - 1_000.0, next() * 2_000.0 - 1_000.0];
        let to = [
            from[0] + next() * 300.0 - 150.0,
            from[1] + next() * 300.0 - 150.0,
        ];
        let region = stroke_region(&[from, to], 10.0 + next() * 60.0);
        let expected = full_difference(&land, &region);
        land = difference(&land, &region);
        assert_same_land(&land, &expected);
    }
    assert!(land.0.iter().map(|p| p.holes.len()).sum::<usize>() > 5);
}

#[test]
fn a_curved_stroke_whose_box_reaches_the_coast_still_leaves_the_coast_alone() {
    let coast = rough_coast(5_000);
    let arc: Vec<Point> = (0..=45)
        .map(|k| {
            let angle = f64::from(k) / 45.0 * std::f64::consts::PI;
            [600.0 * angle.cos(), 600.0 * angle.sin()]
        })
        .collect();
    let region = brush_region(&arc, 120.0, simplify_tolerance(120.0, 1.0));
    // The arc's bounds reach past the coast at their corners, but the arc itself stays inside.
    let bounds = region.bounds().unwrap();
    assert!(!coast.contains(bounds.max) && !coast.contains([bounds.min[0], bounds.max[1]]));
    let cut = difference(&coast, &region);
    assert_same_land(&cut, &full_difference(&coast, &region));
    assert_eq!(
        cut.0[0].exterior, coast.0[0].exterior,
        "the coast is untouched"
    );
    assert_eq!(cut.0[0].holes.len(), 1);
}

/// What `union` gave before #729: one boolean, every vertex as i_overlay returns it.
fn full_union(outline: &MultiPolygon, region: &MultiPolygon) -> MultiPolygon {
    normalised(to_geo(outline).union(&to_geo(region)))
}

/// A hand-drawn-scale island: 400 vertices on uneven coordinates, edges about 16 units.
fn drawn_island() -> (MultiPolygon, Point) {
    let centre = [503.17, 498.71];
    let ring = (0..400)
        .map(|i| {
            let t = f64::from(i) / 400.0 * std::f64::consts::TAU;
            let r = 1_000.0 + 37.3 * (t * 7.0).sin();
            [centre[0] + r * t.cos(), centre[1] + r * t.sin()]
        })
        .collect();
    let island = MultiPolygon(vec![Polygon {
        exterior: ring,
        holes: Vec::new(),
    }]);
    (island, centre)
}

/// The roughened points of `outline` on the far (left) side of the island.
fn far_side(outline: &MultiPolygon, centre: Point) -> Vec<Point> {
    let rough = crate::Roughness::new(8.0, 25.0, 7);
    crate::roughen(outline, &rough)
        .0
        .iter()
        .flat_map(Polygon::rings)
        .flatten()
        .copied()
        .filter(|p| p[0] < centre[0] - 900.0)
        .collect()
}

#[test]
fn adding_on_the_coast_leaves_the_far_coast_and_its_rough_detail_as_they_were() {
    let (island, centre) = drawn_island();
    // At the top of the island: away from its first vertex, which roughening measures from.
    let region = stroke_region(
        &[
            [centre[0], centre[1] + 1_000.0],
            [centre[0], centre[1] + 1_100.0],
        ],
        30.0,
    );
    let joined = union(&island, &region);
    assert_same_land(&joined, &full_union(&island, &region));
    assert_eq!(
        joined.0[0].exterior[0], island.0[0].exterior[0],
        "it starts where it did"
    );
    for p in island.0[0].exterior.iter().filter(|p| p[0] < centre[0]) {
        assert!(joined.0[0].exterior.contains(p), "{p:?} is kept exactly");
    }
    assert_eq!(far_side(&joined, centre), far_side(&island, centre));
}

#[test]
fn a_bite_across_the_coast_leaves_the_far_rough_detail_as_it_was() {
    let (island, centre) = drawn_island();
    let region = stroke_region(
        &[
            [centre[0], centre[1] + 950.0],
            [centre[0], centre[1] + 1_100.0],
        ],
        40.0,
    );
    let cut = difference(&island, &region);
    assert_same_land(&cut, &full_difference(&island, &region));
    assert!(area(&cut) < area(&island));
    assert_eq!(far_side(&cut, centre), far_side(&island, centre));
}

#[test]
fn points_the_boolean_drops_on_a_straight_coast_come_back() {
    // A square whose bottom edge has extra points on the line.
    let mut land = square(0.0, 100.0);
    land.0[0].exterior = vec![
        [0.0, 0.0],
        [25.0, 0.0],
        [50.0, 0.0],
        [75.0, 0.0],
        [100.0, 0.0],
        [100.0, 100.0],
        [0.0, 100.0],
    ];
    let joined = union(&land, &square(90.0, 120.0));
    assert_same_land(&joined, &full_union(&land, &square(90.0, 120.0)));
    for p in [[25.0, 0.0], [50.0, 0.0], [75.0, 0.0]] {
        assert!(joined.0[0].exterior.contains(&p), "{p:?} is back");
    }
}

#[test]
fn random_strokes_on_the_coast_cut_and_join_as_the_plain_boolean_does() {
    let (mut land, centre) = drawn_island();
    let mut seed = 0x9e37_79b9_u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % 10_000) as f64 / 10_000.0
    };
    for k in 0..60 {
        let angle = next() * std::f64::consts::TAU;
        let r = 900.0 + next() * 250.0;
        let from = [centre[0] + r * angle.cos(), centre[1] + r * angle.sin()];
        let to = [
            from[0] + next() * 200.0 - 100.0,
            from[1] + next() * 200.0 - 100.0,
        ];
        let region = stroke_region(&[from, to], 10.0 + next() * 50.0);
        let (expected, edited) = if k % 2 == 0 {
            (full_union(&land, &region), union(&land, &region))
        } else {
            (full_difference(&land, &region), difference(&land, &region))
        };
        assert_same_land(&edited, &expected);
        land = edited;
    }
}

/// A many-sided island, as a user draws one: 200 vertices on a circle of radius 100.
fn round_island() -> MultiPolygon {
    let exterior = (0..200)
        .map(|i| {
            let a = f64::from(i) * std::f64::consts::TAU / 200.0;
            [100.0 * a.cos() + 0.1234567, 100.0 * a.sin() + 0.7654321]
        })
        .collect();
    MultiPolygon(vec![Polygon {
        exterior,
        holes: Vec::new(),
    }])
}

#[test]
fn an_edit_on_one_coast_leaves_the_far_coast_roughening_alone() {
    use crate::roughness::{Roughness, roughen};

    let island = round_island();
    let roughness = Roughness::new(8.0, 25.0, 3);
    let before = roughen(&island, &roughness);

    let bump = square(95.0, 120.0);
    let added = union(&island, &bump);
    let cut = difference(&island, &square(98.0, 110.0));
    for edited in [added, cut] {
        // The first vertex survives, so it is still where positions are measured from.
        assert_eq!(edited.0[0].exterior[0], island.0[0].exterior[0]);
        let after = roughen(&edited, &roughness);
        let far_before: Vec<_> = before.0[0].exterior.iter().filter(|p| p[0] < 0.0).collect();
        let far_after: Vec<_> = after.0[0].exterior.iter().filter(|p| p[0] < 0.0).collect();
        assert!(!far_before.is_empty());
        assert_eq!(far_before, far_after);
    }
}
