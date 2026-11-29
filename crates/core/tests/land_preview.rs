//! The live preview of a land brush stroke: the rough shore shown while painting is the one the
//! stroke commits.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use ssmap_core::land::{BrushStroke, brush_command, difference, preview_area, signed_area};
use ssmap_core::{
    Canvas, Command, DistanceUnit, Id, Map, MultiPolygon, Polygon, Roughness, RoughnessCache, Scale,
};

fn square(min: [f64; 2], size: f64) -> MultiPolygon {
    let [x, y] = min;
    MultiPolygon(vec![Polygon {
        exterior: vec![[x, y], [x + size, y], [x + size, y + size], [x, y + size]],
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
        let changed = if erase {
            difference(&before, &after)
        } else {
            difference(&after, &before)
        };
        assert!(area(&changed) > 0.0, "erase = {erase}");
        assert!(
            (area(&preview) - area(&changed)).abs() < 1e-6 * area(&before),
            "erase = {erase}: preview {} vs committed {}",
            area(&preview),
            area(&changed),
        );
        // And it sits where the committed shore is: nothing of it lies outside the change.
        assert!(area(&difference(&preview, &changed)) < 1e-6 * area(&before));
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
    let stroke = BrushStroke {
        start: region.0[0].exterior[0],
        region,
        erase: true,
    };
    let command = brush_command(map, &mut cache, &[], Some(land), stroke, Id::new()).unwrap();
    let preview = preview_area(map, &mut cache, &command).expect("the stroke cuts land");
    map.execute(&command).unwrap();
    let after = cache.outline(map, island).unwrap();
    let cut = difference(&before, &after);
    let apart = area(&difference(&preview, &cut)) + area(&difference(&cut, &preview));
    assert!(area(&cut) > 0.0);
    assert!(
        apart < 1e-6 * area(&before),
        "preview {} vs committed {}, apart {apart}",
        area(&preview),
        area(&cut)
    );
}

fn disc(centre: [f64; 2], radius: f64) -> MultiPolygon {
    ssmap_core::land::stroke_region(&[centre], radius)
}

#[test]
fn an_erase_inside_land_previews_exactly_what_it_cuts() {
    let (mut map, land, island) = big_island_with_lake();
    // A hole well inside, then a stroke growing it, then one joining it to the lake.
    for region in [
        disc([300.0, 300.0], 30.0),
        ssmap_core::land::stroke_region(&[[300.0, 300.0], [420.0, 360.0]], 30.0),
        ssmap_core::land::stroke_region(&[[420.0, 360.0], [570.0, 570.0]], 25.0),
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
