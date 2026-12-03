//! The live preview of a land brush stroke: the rough shore shown while painting is the one the
//! stroke commits.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use starscript_core::land::{BrushStroke, brush_command, preview_area};
use starscript_core::{
    Canvas, Command, DistanceUnit, Id, Map, MultiPolygon, Polygon, Roughness, RoughnessCache, Scale,
};

fn square(min: [f64; 2], size: f64) -> MultiPolygon {
    let [x, y] = min;
    MultiPolygon(vec![Polygon {
        exterior: vec![[x, y], [x + size, y], [x + size, y + size], [x, y + size]],
        holes: Vec::new(),
    }])
}

/// Asserts `preview` is the land the commit added (`added`) or took away, from `before` to
/// `after` (both roughened), point by point over `around`: inside one coast and not the other.
/// Points, not a boolean, since a boolean on two coasts that share long stretches exactly
/// splits the change between added and lost land wrongly by up to a percent (#729).
fn assert_matches_commit(
    preview: &MultiPolygon,
    before: &MultiPolygon,
    after: &MultiPolygon,
    added: bool,
    around: MultiPolygon,
) {
    let bounds = around.bounds().unwrap();
    let (min, max) = (
        [bounds.min[0] - 20.0, bounds.min[1] - 20.0],
        [bounds.max[0] + 20.0, bounds.max[1] + 20.0],
    );
    let steps = 150;
    // An irrational share of a step, so no point lands on the round coordinates the test
    // shapes' edges sit on, where it could fall either way.
    const OFF_GRID: f64 = std::f64::consts::FRAC_1_SQRT_2;
    let mut wrong = 0;
    let mut changed = 0;
    for i in 0..steps {
        for j in 0..steps {
            let p = [
                min[0] + (max[0] - min[0]) * (f64::from(i) + OFF_GRID) / f64::from(steps),
                min[1] + (max[1] - min[1]) * (f64::from(j) + OFF_GRID) / f64::from(steps),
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
    assert!(changed > 0, "the commit changes land here");
    // A point a hair from both coasts may fall either way.
    assert!(
        wrong <= 2,
        "{wrong} of {} points differ ({changed} changed)",
        steps * steps
    );
}

/// A rough island with a fixed seed, alone in its Group.
fn rough_island() -> (Map, Id, Id) {
    let mut map = Map::new(Canvas::new(
        1000,
        1000,
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    let (land, island) = (Id::new(), Id::new());
    for command in [
        Command::CreateEmptyGroup {
            id: land,
            parent: None,
            index: None,
            name: "Land".into(),
        },
        Command::CreateLandmass {
            id: island,
            parent: Some(land),
            index: None,
            geometry: square([100.0, 100.0], 200.0),
            fill: None,
        },
        Command::SetRoughness {
            ids: vec![island],
            roughness: Some(Roughness::new(8.0, 25.0, 7)),
        },
    ] {
        map.execute(&command).unwrap();
    }
    (map, land, island)
}

/// A stroke across the island's right-hand coast.
fn stroke(erase: bool) -> BrushStroke {
    BrushStroke {
        region: square([260.0, 150.0], 80.0),
        start: [270.0, 160.0],
        erase,
    }
}

#[test]
fn the_live_preview_is_the_committed_shore() {
    for erase in [false, true] {
        let (mut map, land, island) = rough_island();
        let mut cache = RoughnessCache::new();
        let before = cache.outline(&map, island).unwrap();
        let command = brush_command(
            &map,
            &mut cache,
            &[island],
            Some(land),
            stroke(erase),
            Id::new(),
        )
        .unwrap();
        let preview = preview_area(&map, &mut cache, &command).expect("the stroke changes land");
        map.execute(&command).unwrap();
        let after = cache.outline(&map, island).unwrap();
        // What the committed stroke added to the rough shore, or cut from it.
        assert_matches_commit(&preview, &before, &after, !erase, stroke(erase).region);
    }
}

/// A big rough island, 600 across, with a lake, alone in its Group.
fn big_island_with_lake() -> (Map, Id, Id) {
    let (mut map, land, island) = rough_island();
    for command in [
        Command::AddRegion {
            id: island,
            region: square([100.0, 100.0], 600.0),
        },
        Command::SubtractRegion {
            ids: vec![island],
            region: square([560.0, 560.0], 60.0),
        },
    ] {
        map.execute(&command).unwrap();
    }
    (map, land, island)
}

/// Asserts the erase preview of `region` is what committing it cuts from the rough shore, then
/// commits it.
fn assert_preview_is_the_cut(map: &mut Map, land: Id, island: Id, region: MultiPolygon) {
    let mut cache = RoughnessCache::new();
    let before = cache.outline(map, island).unwrap();
    let region_for_check = region.clone();
    let stroke = BrushStroke {
        start: region.0[0].exterior[0],
        region,
        erase: true,
    };
    let command = brush_command(map, &mut cache, &[], Some(land), stroke, Id::new()).unwrap();
    let preview = preview_area(map, &mut cache, &command).expect("the stroke cuts land");
    map.execute(&command).unwrap();
    let after = cache.outline(map, island).unwrap();
    assert_matches_commit(&preview, &before, &after, false, region_for_check);
}

fn disc(centre: [f64; 2], radius: f64) -> MultiPolygon {
    starscript_core::land::stroke_region(&[centre], radius)
}

#[test]
fn an_erase_inside_land_previews_exactly_what_it_cuts() {
    let (mut map, land, island) = big_island_with_lake();
    // A hole well inside, then a stroke growing it, then one joining it to the lake.
    for region in [
        disc([300.0, 300.0], 30.0),
        starscript_core::land::stroke_region(&[[300.0, 300.0], [420.0, 360.0]], 30.0),
        starscript_core::land::stroke_region(&[[420.0, 360.0], [570.0, 570.0]], 25.0),
    ] {
        assert_preview_is_the_cut(&mut map, land, island, region);
    }
}

#[test]
fn a_ring_erase_previews_the_moat_and_not_the_island_it_leaves() {
    let (mut map, land, island) = big_island_with_lake();
    let outer = square([200.0, 200.0], 200.0).0.remove(0).exterior;
    let mut inner = square([240.0, 240.0], 120.0).0.remove(0).exterior;
    inner.reverse();
    let moat = MultiPolygon(vec![Polygon {
        exterior: outer,
        holes: vec![inner],
    }]);
    assert_preview_is_the_cut(&mut map, land, island, moat);
}

#[test]
fn an_erase_near_the_coast_still_previews_what_it_cuts() {
    // Within twice the Roughness of the coast, but not touching it.
    let (mut map, land, island) = big_island_with_lake();
    assert_preview_is_the_cut(&mut map, land, island, disc([400.0, 125.0], 10.0));
    // And across it.
    assert_preview_is_the_cut(&mut map, land, island, disc([400.0, 100.0], 30.0));
}

/// Asserts the add preview of `region`, into `island`, is what committing it adds to the rough
/// shore, then commits it.
fn assert_preview_is_the_addition(map: &mut Map, island: Id, region: MultiPolygon) {
    let mut cache = RoughnessCache::new();
    let before = cache.outline(map, island).unwrap();
    let region_for_check = region.clone();
    let command = Command::AddRegion { id: island, region };
    let preview = preview_area(map, &mut cache, &command).expect("the stroke adds land");
    map.execute(&command).unwrap();
    let after = cache.outline(map, island).unwrap();
    assert_matches_commit(&preview, &before, &after, true, region_for_check);
}

#[test]
fn adding_along_the_coast_previews_exactly_what_it_adds() {
    let (mut map, _, island) = big_island_with_lake();
    for region in [
        disc([400.0, 100.0], 30.0),
        starscript_core::land::stroke_region(
            &[[400.0, 100.0], [600.0, 90.0], [700.0, 200.0]],
            25.0,
        ),
        starscript_core::land::stroke_region(&[[100.0, 300.0], [100.0, 500.0]], 15.0),
    ] {
        assert_preview_is_the_addition(&mut map, island, region);
    }
}

#[test]
fn filling_a_lake_previews_the_lake() {
    let (mut map, _, island) = big_island_with_lake();
    assert_preview_is_the_addition(&mut map, island, square([550.0, 550.0], 80.0));
}

#[test]
fn land_added_apart_from_the_coast_previews_as_a_new_island() {
    let (mut map, _, island) = big_island_with_lake();
    assert_preview_is_the_addition(&mut map, island, disc([850.0, 400.0], 30.0));
}

#[test]
fn closing_a_bay_previews_what_it_adds() {
    let (mut map, land, island) = big_island_with_lake();
    // Bite a bay out of the bottom coast, then close its mouth with a bar.
    assert_preview_is_the_cut(&mut map, land, island, square([350.0, 60.0], 100.0));
    let bar = MultiPolygon(vec![Polygon {
        exterior: vec![[330.0, 95.0], [470.0, 95.0], [470.0, 105.0], [330.0, 105.0]],
        holes: Vec::new(),
    }]);
    assert_preview_is_the_addition(&mut map, island, bar);
}

#[test]
fn an_erase_across_the_coast_previews_exactly_what_it_cuts() {
    let (mut map, land, island) = big_island_with_lake();
    for region in [
        disc([400.0, 100.0], 40.0),
        starscript_core::land::stroke_region(&[[700.0, 300.0], [700.0, 500.0]], 30.0),
    ] {
        assert_preview_is_the_cut(&mut map, land, island, region);
    }
}
