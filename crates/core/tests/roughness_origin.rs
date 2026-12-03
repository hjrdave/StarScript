//! Where Roughness measures a coast from is kept with the outline, so an edit over its first
//! vertex doesn't re-roll the rest of the coast (#736, ADR 0002).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use std::collections::HashSet;

use starscript_core::file::MapFile;
use starscript_core::land::{BrushStroke, brush_command, preview_area, stroke_region};
use starscript_core::{
    Canvas, Command, DistanceUnit, Id, Map, MultiPolygon, Node, ObjectKind, Op, Point, Polygon,
    Property, Roughness, RoughnessCache, Scale,
};

const ROUGH: f64 = 8.0;
const SCALE: f64 = 25.0;

/// The outline of a square `size` across with a vertex every `step`, as a drawn coast has.
fn dense_square(min: [f64; 2], size: f64, step: f64) -> MultiPolygon {
    let [x, y] = min;
    let n = (size / step) as usize;
    let along = |k: usize| k as f64 * step;
    let mut ring = Vec::with_capacity(4 * n);
    ring.extend((0..n).map(|k| [x + along(k), y]));
    ring.extend((0..n).map(|k| [x + size, y + along(k)]));
    ring.extend((0..n).map(|k| [x + size - along(k), y + size]));
    ring.extend((0..n).map(|k| [x, y + size - along(k)]));
    MultiPolygon(vec![Polygon {
        exterior: ring,
        holes: Vec::new(),
    }])
}

/// The distance between a coast's vertices.
const STEP: f64 = 20.0;

/// A rough Landmass, 600 across with a vertex every [`STEP`], alone at the top level.
fn rough_island() -> (Map, Id) {
    let mut map = Map::new(Canvas::new(
        1000,
        1000,
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    let island = Id::new();
    for command in [
        Command::CreateLandmass {
            id: island,
            parent: None,
            index: None,
            geometry: dense_square([100.0, 100.0], 600.0, STEP),
            fill: None,
        },
        Command::SetRoughness {
            ids: vec![island],
            roughness: Some(Roughness::new(ROUGH, SCALE, 7)),
        },
    ] {
        map.execute(&command).unwrap();
    }
    (map, island)
}

fn kind(map: &Map, id: Id) -> &ObjectKind {
    match map.node(id) {
        Some(Node::Object(object)) => &object.kind,
        _ => panic!("an Object"),
    }
}

fn first_vertex(map: &Map, id: Id) -> Point {
    kind(map, id).geometry().unwrap().0[0].exterior[0]
}

fn kept_origin(map: &Map, id: Id) -> Option<Point> {
    match kind(map, id) {
        ObjectKind::Landmass(landmass) => landmass.roughness_origin,
        ObjectKind::Lake(lake) => lake.roughness_origin,
        _ => panic!("a Landmass or Lake"),
    }
}

fn rough(map: &Map, id: Id) -> MultiPolygon {
    (*RoughnessCache::new().outline(map, id).unwrap()).clone()
}

fn bits(p: Point) -> (u64, u64) {
    (p[0].to_bits(), p[1].to_bits())
}

/// Asserts every point of the rough coast `before` further than `reach` from `centre` is still a
/// point of `after`, bit for bit, and that there are many such points.
fn assert_far_coast_kept(before: &MultiPolygon, after: &MultiPolygon, centre: Point, reach: f64) {
    let kept: HashSet<_> = after
        .0
        .iter()
        .flat_map(Polygon::rings)
        .flatten()
        .map(|&p| bits(p))
        .collect();
    let far: Vec<Point> = before
        .0
        .iter()
        .flat_map(Polygon::rings)
        .flatten()
        .copied()
        .filter(|p| (p[0] - centre[0]).hypot(p[1] - centre[1]) > reach)
        .collect();
    assert!(far.len() > 1000, "only {} points far away", far.len());
    let moved = far.iter().filter(|&&p| !kept.contains(&bits(p))).count();
    assert_eq!(moved, 0, "{moved} of {} far points re-rolled", far.len());
}

/// How far an edit at a point can change the rough coast: the stroke, plus the edges it cut
/// into, plus the Roughness either side.
fn reach(radius: f64) -> f64 {
    radius + 2.0 * STEP + 2.0 * ROUGH
}

#[test]
fn an_erase_over_the_first_vertex_leaves_the_far_coast_as_it_was() {
    let (mut map, island) = rough_island();
    let corner = first_vertex(&map, island);
    let before = rough(&map, island);
    map.execute(&Command::SubtractRegion {
        ids: vec![island],
        region: stroke_region(&[corner], 40.0),
    })
    .unwrap();
    assert_ne!(
        first_vertex(&map, island),
        corner,
        "the erase cut the vertex away"
    );
    assert_eq!(kept_origin(&map, island), Some(corner));
    assert_far_coast_kept(&before, &rough(&map, island), corner, reach(40.0));
}

#[test]
fn an_add_over_the_first_vertex_leaves_the_far_coast_as_it_was() {
    let (mut map, island) = rough_island();
    let corner = first_vertex(&map, island);
    let before = rough(&map, island);
    map.execute(&Command::AddRegion {
        id: island,
        region: stroke_region(&[corner], 40.0),
    })
    .unwrap();
    assert_ne!(
        first_vertex(&map, island),
        corner,
        "the add swallowed the vertex"
    );
    assert_eq!(kept_origin(&map, island), Some(corner));
    assert_far_coast_kept(&before, &rough(&map, island), corner, reach(40.0));
}

#[test]
fn moving_the_first_vertex_changes_only_its_own_edges() {
    let (mut map, island) = rough_island();
    let corner = first_vertex(&map, island);
    let before = rough(&map, island);
    map.execute(&Command::MoveNodes {
        id: island,
        nodes: vec![starscript_core::NodeRef {
            part: 0,
            ring: 0,
            index: 0,
        }],
        offset: [-30.0, -20.0],
    })
    .unwrap();
    assert_eq!(kept_origin(&map, island), Some(corner));
    let after = rough(&map, island);
    let kept: HashSet<_> = after
        .0
        .iter()
        .flat_map(Polygon::rings)
        .flatten()
        .map(|&p| bits(p))
        .collect();
    let far_side: Vec<Point> = before.0[0]
        .exterior
        .iter()
        .copied()
        .filter(|p| (p[0] - corner[0]).hypot(p[1] - corner[1]) > reach(40.0))
        .collect();
    assert!(far_side.len() > 100);
    assert!(far_side.iter().all(|&p| kept.contains(&bits(p))));
}

#[test]
fn an_edit_that_keeps_the_first_vertex_keeps_no_origin() {
    let (mut map, island) = rough_island();
    map.execute(&Command::SubtractRegion {
        ids: vec![island],
        region: stroke_region(&[[400.0, 700.0]], 40.0),
    })
    .unwrap();
    assert_eq!(kept_origin(&map, island), None);
}

#[test]
fn undo_forgets_the_origin_the_edit_kept() {
    let (mut map, island) = rough_island();
    let before = map.clone();
    let corner = first_vertex(&map, island);
    let inverses = map
        .execute(&Command::SubtractRegion {
            ids: vec![island],
            region: stroke_region(&[corner], 40.0),
        })
        .unwrap();
    for op in inverses.into_iter().rev() {
        map.apply(op).unwrap();
    }
    assert_eq!(kept_origin(&map, island), None);
    assert_eq!(map.node(island), before.node(island));
}

/// Cuts the island's first vertex away, so it keeps an origin.
fn island_with_origin() -> (Map, Id, Point) {
    let (mut map, island) = rough_island();
    let corner = first_vertex(&map, island);
    map.execute(&Command::SubtractRegion {
        ids: vec![island],
        region: stroke_region(&[corner], 40.0),
    })
    .unwrap();
    (map, island, corner)
}

#[test]
fn a_kept_origin_moves_with_the_outline() {
    let (mut map, island, corner) = island_with_origin();
    let before = rough(&map, island);
    let offset = [37.5, -12.25];
    map.execute(&Command::Translate {
        ids: vec![island],
        offset,
    })
    .unwrap();
    assert_eq!(
        kept_origin(&map, island),
        Some([corner[0] + offset[0], corner[1] + offset[1]])
    );
    // The coast moves as a whole, its detail unchanged (to the rounding Roughness keys on).
    let after = rough(&map, island);
    let (a, b) = (&before.0[0].exterior, &after.0[0].exterior);
    assert_eq!(a.len(), b.len());
    for (p, q) in a.iter().zip(b) {
        assert!((p[0] + offset[0] - q[0]).abs() < 1e-6 && (p[1] + offset[1] - q[1]).abs() < 1e-6);
    }
}

#[test]
fn a_kept_origin_is_transformed_with_the_outline() {
    let (mut map, island, corner) = island_with_origin();
    let transform = starscript_core::Affine([2.0, 0.0, 0.0, 0.5, 10.0, 20.0]);
    map.execute(&Command::Transform {
        ids: vec![island],
        transform,
    })
    .unwrap();
    assert_eq!(kept_origin(&map, island), Some(transform.apply(corner)));
}

#[test]
fn a_pasted_copy_keeps_its_origin_where_its_outline_went() {
    let (mut map, island, corner) = island_with_origin();
    let copy = Id::new();
    let offset = [50.0, 50.0];
    map.execute(&Command::Duplicate {
        ids: vec![island],
        new_ids: vec![copy],
        offset,
    })
    .unwrap();
    assert_eq!(
        kept_origin(&map, copy),
        Some([corner[0] + offset[0], corner[1] + offset[1]])
    );
}

#[test]
fn split_parts_keep_the_coast_they_had() {
    let (mut map, island) = rough_island();
    // Cut the island in two with a channel down the middle.
    map.execute(&Command::SubtractRegion {
        ids: vec![island],
        region: MultiPolygon(vec![Polygon {
            exterior: vec![[380.0, 0.0], [420.0, 0.0], [420.0, 900.0], [380.0, 900.0]],
            holes: Vec::new(),
        }]),
    })
    .unwrap();
    let whole = rough(&map, island);
    assert_eq!(whole.0.len(), 2);
    let other = Id::new();
    map.execute(&Command::SplitApart {
        id: island,
        new_ids: vec![other],
    })
    .unwrap();
    let parts = [rough(&map, island), rough(&map, other)];
    for (part, rough_part) in whole.0.iter().zip(&parts) {
        assert_eq!(&rough_part.0[0], part);
    }
}

#[test]
fn a_kept_origin_is_saved_with_the_map() {
    let (map, island, corner) = island_with_origin();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("world.ssmap");
    MapFile::create(&path, &map, None).unwrap();
    let (file, opened) = MapFile::open(&path).unwrap();
    assert_eq!(file.format_version().to_string(), "1.26");
    assert_eq!(kept_origin(&opened, island), Some(corner));
    assert_eq!(rough(&opened, island), rough(&map, island));
}

#[test]
fn the_origin_property_is_only_for_stored_outlines() {
    let mut map = Map::new(Canvas::new(100, 100, Scale::new(1.0, DistanceUnit::Miles)));
    let group = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id: group,
        parent: None,
        index: None,
        name: "Land".into(),
    })
    .unwrap();
    assert!(
        map.apply(Op::SetProperty {
            id: group,
            property: Property::RoughnessOrigin(Some([0.0, 0.0])),
        })
        .is_err()
    );
}

/// Asserts the preview of `command` covers what committing it changes in the rough coast,
/// sampled on a grid around `centre`.
fn assert_preview_is_the_change(map: &mut Map, island: Id, command: &Command, centre: Point) {
    let mut cache = RoughnessCache::new();
    let before = cache.outline(map, island).unwrap();
    let preview = preview_area(map, &mut cache, command).expect("the stroke changes land");
    map.execute(command).unwrap();
    let after = cache.outline(map, island).unwrap();
    let added = matches!(command, Command::AddRegion { .. });
    let (mut wrong, mut changed) = (0, 0);
    let steps = 120;
    for i in 0..steps {
        for j in 0..steps {
            let off = std::f64::consts::FRAC_1_SQRT_2;
            let p = [
                centre[0] - 80.0 + 160.0 * (f64::from(i) + off) / f64::from(steps),
                centre[1] - 80.0 + 160.0 * (f64::from(j) + off) / f64::from(steps),
            ];
            let expected = if added {
                after.contains(p) && !before.contains(p)
            } else {
                before.contains(p) && !after.contains(p)
            };
            changed += usize::from(expected);
            wrong += usize::from(preview.contains(p) != expected);
        }
    }
    assert!(changed > 0);
    assert!(wrong <= 2, "{wrong} points differ ({changed} changed)");
}

#[test]
fn strokes_over_the_first_vertex_preview_what_they_commit() {
    let (mut map, island) = rough_island();
    let corner = first_vertex(&map, island);
    let region = stroke_region(&[corner], 40.0);
    let erase = brush_command(
        &map,
        &mut RoughnessCache::new(),
        &[island],
        None,
        BrushStroke {
            start: corner,
            region: region.clone(),
            erase: true,
        },
        Id::new(),
    )
    .unwrap();
    assert_preview_is_the_change(&mut map, island, &erase, corner);
    // Now with the origin kept, over the new first vertex.
    let next = first_vertex(&map, island);
    let add = Command::AddRegion {
        id: island,
        region: stroke_region(&[next], 30.0),
    };
    assert_preview_is_the_change(&mut map, island, &add, next);
}
