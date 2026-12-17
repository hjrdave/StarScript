//! The Landmass Wizard: random Landmasses from a land fraction, a feature scale and a seed,
//! added to the Map as one Command.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use starscript_core::land::{LandForm, LandmassWizard, signed_area, wizard_command};
use starscript_core::{
    Canvas, Command, DistanceUnit, History, Id, Map, Membership, MultiPolygon, Node, ObjectKind,
    Point, Rect, Scale,
};

const WIDTH: f64 = 1920.0;
const HEIGHT: f64 = 1080.0;

/// An Island wizard, whose land is all inside the area.
fn wizard(land: f64, scale: f64, seed: u32) -> LandmassWizard {
    LandmassWizard {
        form: LandForm::Island,
        land,
        scale,
        seed,
        area: Rect {
            min: [0.0, 0.0],
            max: [WIDTH, HEIGHT],
        },
    }
}

fn continent(land: f64, scale: f64, seed: u32) -> LandmassWizard {
    LandmassWizard {
        form: LandForm::Continent,
        ..wizard(land, scale, seed)
    }
}

fn area(outlines: &[MultiPolygon]) -> f64 {
    outlines
        .iter()
        .flat_map(|outline| &outline.0)
        .map(|polygon| {
            signed_area(&polygon.exterior)
                + polygon
                    .holes
                    .iter()
                    .map(|hole| signed_area(hole))
                    .sum::<f64>()
        })
        .sum()
}

fn rings(outlines: &[MultiPolygon]) -> Vec<&[Point]> {
    outlines
        .iter()
        .flat_map(|outline| &outline.0)
        .flat_map(|polygon| polygon.rings())
        .collect()
}

fn edges(ring: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(&a, &b)| (a, b))
}

fn cross(o: Point, a: Point, b: Point) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

/// Whether segments `ab` and `cd` cross at a point inside both.
fn crosses((a, b): (Point, Point), (c, d): (Point, Point)) -> bool {
    let (d1, d2) = (cross(a, b, c), cross(a, b, d));
    let (d3, d4) = (cross(c, d, a), cross(c, d, b));
    d1 * d2 < 0.0 && d3 * d4 < 0.0
}

/// Whether `p` lies inside `ring` (even-odd).
fn inside([x, y]: Point, ring: &[Point]) -> bool {
    let mut result = false;
    for (a, b) in edges(ring) {
        if (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            result = !result;
        }
    }
    result
}

/// FNV-1a over every coordinate's bits, in order.
fn fingerprint(outlines: &[MultiPolygon]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for &[x, y] in rings(outlines).into_iter().flatten() {
        for byte in x
            .to_bits()
            .to_le_bytes()
            .into_iter()
            .chain(y.to_bits().to_le_bytes())
        {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    hash
}

#[test]
fn a_fixed_seed_gives_the_same_outlines_on_every_platform() {
    // Pinned: a change here means the noise, the simplification or geo's union moved. If it
    // was meant, update the numbers; if not, the Landmass Wizard lost its determinism.
    let pin = |wizard: LandmassWizard| {
        let outlines = wizard.generate();
        let vertices: usize = rings(&outlines).iter().map(|ring| ring.len()).sum();
        (outlines.len(), vertices, fingerprint(&outlines))
    };
    assert_eq!(
        [pin(wizard(0.4, 0.5, 42)), pin(continent(0.4, 0.5, 42))],
        [
            (3, 170, 17_328_868_882_494_973_393),
            (2, 329, 14_916_453_217_726_945_354)
        ]
    );
}

#[test]
fn the_same_settings_and_seed_give_the_same_landmasses_and_another_seed_others() {
    let first = wizard(0.4, 0.5, 7).generate();
    assert!(!first.is_empty());
    assert_eq!(first, wizard(0.4, 0.5, 7).generate());
    assert_ne!(first, wizard(0.4, 0.5, 8).generate());
}

#[test]
fn the_land_covers_about_the_fraction_asked_for() {
    for (land, scale, seed, tolerance) in [
        (0.05, 0.5, 5, 0.02),
        (0.2, 0.2, 1, 0.04),
        (0.4, 0.5, 2, 0.04),
        (0.6, 0.9, 3, 0.04),
        // Small features enclose more water, which is filled in.
        (0.3, 0.0, 4, 0.06),
        (0.9, 0.5, 6, 0.05),
    ] {
        let share = area(&wizard(land, scale, seed).generate()) / (WIDTH * HEIGHT);
        assert!(
            (share - land).abs() < tolerance,
            "asked for {land} at scale {scale}, got {share}"
        );
    }
}

#[test]
fn a_continent_runs_past_the_edges_of_the_area_so_no_coast_shows_along_them() {
    for seed in 0..20 {
        for (land, scale) in [(0.05, 0.5), (0.3, 0.0), (0.3, 0.5), (0.5, 1.0)] {
            let outlines = continent(land, scale, seed).generate();
            let mut crossing = 0;
            for (a, b) in rings(&outlines).into_iter().flat_map(edges) {
                let within = |[x, y]: Point| x > 0.0 && x < WIDTH && y > 0.0 && y < HEIGHT;
                crossing += usize::from(within(a) != within(b));
                // Where the land is cut off, the cut is well outside, with its shore.
                let on_edge =
                    |k: usize, at: f64| (a[k] - at).abs() < 1.0 && (b[k] - at).abs() < 1.0;
                assert!(
                    !(on_edge(0, 0.0)
                        || on_edge(0, WIDTH)
                        || on_edge(1, 0.0)
                        || on_edge(1, HEIGHT))
                        || (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 100.0,
                    "seed {seed}: a coast from {a:?} to {b:?} runs along the edge"
                );
            }
            assert!(
                crossing >= 2,
                "seed {seed}, land {land}, scale {scale}: no land leaves the area"
            );
        }
    }
}

#[test]
fn a_continents_landmasses_all_belong_to_the_canvas_which_clips_them() {
    for seed in 0..20 {
        let mut map = empty_map();
        let outlines = continent(0.3, 0.0, seed).generate();
        let command = wizard_command(&outlines, None, Id::new).unwrap();
        History::default()
            .execute_step(&mut map, &command, vec![])
            .unwrap();
        for &id in map.children(None) {
            let Some(Node::Object(object)) = map.node(id) else {
                panic!("no Landmass {id:?}");
            };
            assert_eq!(object.membership, Membership::Canvas, "seed {seed}");
        }
    }
}

#[test]
fn an_island_has_water_all_around_it_however_much_land_there_is() {
    for seed in 0..20 {
        for (land, scale) in [(0.05, 0.5), (0.3, 0.0), (0.5, 1.0), (0.7, 0.5), (1.0, 0.5)] {
            for &[x, y] in rings(&wizard(land, scale, seed).generate())
                .into_iter()
                .flatten()
            {
                let gap = x.min(y).min(WIDTH - x).min(HEIGHT - y);
                assert!(gap > 10.0, "seed {seed}, land {land}: {gap} from the edge");
            }
        }
    }
}

#[test]
fn a_continent_covers_about_the_fraction_asked_for_inside_the_area() {
    for (land, scale, seed) in [(0.05, 0.5, 5), (0.3, 0.2, 1), (0.4, 0.5, 2), (0.6, 0.9, 3)] {
        let outlines = continent(land, scale, seed).generate();
        let (mut inside_count, mut all) = (0, 0);
        for i in 0..96 {
            for j in 0..54 {
                let p = [f64::from(i) * 20.0 + 10.0, f64::from(j) * 20.0 + 10.0];
                all += 1;
                inside_count +=
                    usize::from(rings(&outlines).into_iter().any(|ring| inside(p, ring)));
            }
        }
        let share = inside_count as f64 / f64::from(all);
        assert!(
            (share - land).abs() < 0.06,
            "asked for {land} at scale {scale}, got {share}"
        );
    }
}

#[test]
fn no_land_gives_no_landmasses() {
    assert!(wizard(0.0, 0.5, 1).generate().is_empty());
}

#[test]
fn a_smaller_feature_scale_makes_more_landmasses() {
    let small = wizard(0.35, 0.0, 5).generate().len();
    let large = wizard(0.35, 1.0, 5).generate().len();
    assert!(small > large, "{small} small against {large} large");
}

#[test]
fn outlines_are_closed_counter_clockwise_and_never_cross_themselves_or_each_other() {
    for (land, scale, seed) in [(0.4, 0.5, 11), (0.5, 0.0, 12), (0.7, 1.0, 13)] {
        let outlines = wizard(land, scale, seed).generate();
        for outline in &outlines {
            assert_eq!(outline.problem(), None);
            for polygon in &outline.0 {
                // Holes in the land are filled in, so every part is one ring.
                assert!(polygon.holes.is_empty());
                assert!(signed_area(&polygon.exterior) > 0.0);
                // Stored rings are implicitly closed: the first point is not repeated.
                assert_ne!(polygon.exterior.first(), polygon.exterior.last());
            }
        }
        // Filling holes never leaves one Landmass inside another.
        for (k, outline) in outlines.iter().enumerate() {
            for (m, other) in outlines.iter().enumerate() {
                assert!(
                    m == k || !inside(other.0[0].exterior[0], &outline.0[0].exterior),
                    "Landmass {m} lies inside Landmass {k}"
                );
            }
        }
        let all: Vec<(Point, Point)> = rings(&outlines).into_iter().flat_map(edges).collect();
        for (i, &e) in all.iter().enumerate() {
            for &f in &all[i + 1..] {
                assert!(!crosses(e, f), "{e:?} crosses {f:?}");
            }
        }
    }
}

#[test]
fn outlines_stay_inside_the_area_and_are_simplified() {
    let outlines = wizard(0.5, 0.5, 21).generate();
    let points: usize = rings(&outlines).iter().map(|ring| ring.len()).sum();
    assert!(points < 20_000, "{points} points");
    for ring in rings(&outlines) {
        for &[x, y] in ring {
            assert!((0.0..=WIDTH).contains(&x) && (0.0..=HEIGHT).contains(&y));
        }
    }
}

fn empty_map() -> Map {
    Map::new(Canvas::new(
        WIDTH as u32,
        HEIGHT as u32,
        Scale::new(1.0, DistanceUnit::Miles),
    ))
}

#[test]
fn the_command_adds_every_landmass_in_one_step_and_undo_removes_them() {
    let mut map = empty_map();
    let outlines = wizard(0.4, 0.3, 9).generate();
    let command = wizard_command(&outlines, None, Id::new).unwrap();
    let Command::CreateLandmasses { landmasses, .. } = &command else {
        panic!("not CreateLandmasses: {command:?}");
    };
    let ids: Vec<Id> = landmasses.iter().map(|landmass| landmass.id).collect();
    assert_eq!(ids.len(), outlines.len());

    let mut history = History::default();
    history.execute_step(&mut map, &command, vec![]).unwrap();
    assert_eq!(history.undo_len(), 1);
    assert_eq!(history.undo_label(), Some("Create Landmasses"));
    assert_eq!(map.children(None), ids.as_slice());
    for (k, (&id, outline)) in ids.iter().zip(&outlines).enumerate() {
        let Some(Node::Object(object)) = map.node(id) else {
            panic!("no Landmass {id:?}");
        };
        let ObjectKind::Landmass(landmass) = &object.kind else {
            panic!("not a Landmass");
        };
        assert_eq!(&landmass.geometry, outline);
        assert_eq!(landmass.fill, map.defaults().land_fill);
        assert_eq!(
            object.name.as_deref(),
            Some(format!("Landmass {:03}", k + 1).as_str())
        );
    }

    history.undo(&mut map).unwrap();
    assert!(map.children(None).is_empty());
    history.redo(&mut map).unwrap();
    assert_eq!(map.children(None), ids.as_slice());
}

#[test]
fn generated_names_never_repeat_one_in_the_map_when_numbering_has_gaps() {
    let mut map = empty_map();
    let mut history = History::default();
    let square = |x: f64| {
        MultiPolygon(vec![starscript_core::Polygon {
            exterior: vec![[x, 0.0], [x + 10.0, 0.0], [x + 10.0, 10.0], [x, 10.0]],
            holes: Vec::new(),
        }])
    };
    let ids: Vec<Id> = (0..3).map(|_| Id::new()).collect();
    for (k, &id) in ids.iter().enumerate() {
        let command = Command::CreateLandmass {
            id,
            parent: None,
            index: None,
            geometry: square(20.0 * k as f64),
            fill: None,
        };
        history.execute_step(&mut map, &command, vec![]).unwrap();
    }
    // Landmass 001 and 007 left, with gaps below and between.
    for command in [
        Command::Delete { ids: vec![ids[1]] },
        Command::RenameObject {
            id: ids[2],
            name: "Landmass 007".into(),
        },
    ] {
        history.execute_step(&mut map, &command, vec![]).unwrap();
    }

    let outlines = wizard(0.3, 0.2, 2).generate();
    let command = wizard_command(&outlines, None, Id::new).unwrap();
    history.execute_step(&mut map, &command, vec![]).unwrap();
    let names: Vec<String> = map
        .children(None)
        .iter()
        .map(|&id| match map.node(id) {
            Some(Node::Object(object)) => object.name.clone().unwrap(),
            other => panic!("not an Object: {other:?}"),
        })
        .collect();
    assert_eq!(names[..3], ["Landmass 001", "Landmass 007", "Landmass 008"]);
    let mut unique = names.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), names.len(), "{names:?}");
}

#[test]
fn nothing_generated_gives_no_command() {
    assert_eq!(wizard_command(&[], None, Id::new), None);
}

#[test]
fn the_command_refuses_an_id_in_use_or_invalid_geometry_and_changes_nothing() {
    let mut map = empty_map();
    let outlines = wizard(0.4, 0.5, 3).generate();
    let mut command = wizard_command(&outlines, None, Id::new).unwrap();
    let Command::CreateLandmasses { landmasses, .. } = &mut command else {
        unreachable!()
    };
    let repeated = landmasses[0].id;
    landmasses.last_mut().unwrap().id = repeated;
    let mut history = History::default();
    assert!(history.execute_step(&mut map, &command, vec![]).is_err());
    assert!(map.children(None).is_empty());

    let broken = Command::CreateLandmasses {
        parent: None,
        landmasses: vec![starscript_core::NewLandmass {
            id: Id::new(),
            geometry: MultiPolygon(Vec::new()),
        }],
    };
    assert!(history.execute_step(&mut map, &broken, vec![]).is_err());
    assert!(map.children(None).is_empty());
}
