use starscript_core::scatter::Terrain;
use starscript_core::{
    Canvas, Command, DistanceUnit, FillStyle, Id, Lake, Landmass, Map, MultiPolygon, Node,
    ObjectKind, Polygon, River, RiverPoint, RoughnessCache, Scale, ShoreKind, ShoreStyle,
    ending_at_shore, starting_at_shore,
};
use starscript_render::{
    CanvasRenderer, CanvasScene, Fonts, GpuCapabilities, MapScene, View, render_to_image,
};

use super::shores::deep_lake;
use super::{Gpu, assert_matches_golden, env_flag, golden_path, gpu, pixel, render};

/// The Map built by `core`'s `land_and_water` Command script: an island with a hole and an
/// islet, plus a Lake listed beneath the island in the tree.
/// Everything `map` draws, as the editor and export build it.
pub(super) fn scene_of(map: &Map) -> CanvasScene {
    let content = MapScene::new(Fonts::bundled()).content(map, &mut RoughnessCache::new());
    CanvasScene::new(map.canvas()).with_content(content)
}

pub(super) fn land_and_water() -> Map {
    let text = include_str!("../../../core/tests/it/scripts/land_and_water.json");
    let script: serde_json::Value = serde_json::from_str(text).expect("the script is JSON");
    let mut map = Map::new(Canvas::new(
        1000,
        1000,
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    for step in script["steps"].as_array().expect("steps") {
        let command: Command =
            serde_json::from_value(step["step"].clone()).expect("every step is a Command");
        map.execute(&command).expect("the script's Commands apply");
    }
    // These scenes predate Shore and Fill styles: draw them as bare flat fills.
    for kind in [ShoreKind::Landmass, ShoreKind::Lake] {
        map.execute(&Command::SetDefaultShore {
            kind,
            shore: ShoreStyle::plain(),
        })
        .expect("a valid Shore style");
    }
    map.execute(&Command::SetDefaultFillStyle {
        style: FillStyle::FLAT,
    })
    .expect("a valid Fill style");
    // And with the opaque blue Lakes had before the flat Lake look (issue 947).
    let lakes = lakes_of(&map);
    map.execute(&Command::SetFill {
        ids: lakes,
        fill: Lake::DEEP_FILL,
    })
    .expect("a valid fill");
    map
}

/// Every Lake of `map`.
fn lakes_of(map: &Map) -> Vec<Id> {
    map.draw_order()
        .into_iter()
        .filter(|&id| matches!(map.node(id), Some(Node::Object(o)) if matches!(o.kind, ObjectKind::Lake(_))))
        .collect()
}

/// 0.4 px per unit: the 1000-unit Canvas is 400 px at (16, 16).
pub(super) fn land_and_water_view() -> View {
    View {
        origin: [-40.0, -40.0],
        zoom: 0.4,
        size: [432, 432],
    }
}

#[test]
fn island_with_a_hole_and_a_lake() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let scene = scene_of(&land_and_water());
    let view = land_and_water_view();
    let image = render(headless, &scene, &view);
    let at = |x: f64, y: f64| pixel(&image, (16.0 + x * 0.4) as u32, (16.0 + y * 0.4) as u32);
    let near = |actual: [u8; 4], expected: starscript_core::Color| {
        let expected = [expected.r, expected.g, expected.b, expected.a];
        actual.iter().zip(expected).all(|(a, e)| a.abs_diff(e) <= 2)
    };
    assert!(near(at(450.0, 650.0), Landmass::DEFAULT_FILL), "land");
    assert!(
        near(at(600.0, 400.0), Lake::DEEP_FILL),
        "the Lake draws above the land"
    );
    assert!(near(at(860.0, 850.0), Landmass::DEFAULT_FILL), "the islet");
    for (x, y) in [(320.0, 560.0), (50.0, 50.0)] {
        let water = at(x, y);
        assert!(water[2] > water[0], "ocean at ({x}, {y}): {water:?}");
    }
    if let Gpu::Software(_) = gpu {
        assert_matches_golden("island_with_a_hole_and_a_lake", &image);
    }
}

/// A Landmass with a Lake, two Rivers tapering into the Lake, one out to sea and one out of the
/// Lake to the coast, all with the default Shore styles.
fn rivers() -> Map {
    let mut map = Map::new(Canvas::new(
        1000,
        1000,
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    let group = Id::new();
    let run = |map: &mut Map, command: Command| {
        map.execute(&command).expect("the Command applies");
    };
    run(
        &mut map,
        Command::CreateEmptyGroup {
            id: group,
            parent: None,
            index: None,
            name: "Land".into(),
        },
    );
    let square = |points: &[[f64; 2]]| {
        MultiPolygon(vec![Polygon {
            exterior: points.to_vec(),
            holes: Vec::new(),
        }])
    };
    run(
        &mut map,
        Command::CreateLandmass {
            id: Id::new(),
            parent: Some(group),
            index: None,
            geometry: square(&[[80.0, 60.0], [920.0, 100.0], [880.0, 760.0], [120.0, 900.0]]),
            fill: None,
        },
    );
    run(
        &mut map,
        Command::CreateLake {
            id: Id::new(),
            parent: Some(group),
            index: None,
            geometry: square(&[
                [560.0, 420.0],
                [760.0, 400.0],
                [800.0, 560.0],
                [600.0, 600.0],
            ]),
            // The fill and look this scene was drawn with, before the flat Lake look (issue 947).
            fill: Some(Lake::DEEP_FILL),
        },
    );
    run(
        &mut map,
        Command::SetDefaultShore {
            kind: ShoreKind::Lake,
            shore: deep_lake(),
        },
    );
    // Each path runs on into the water, and is cut at the shore as the River tool does; one
    // that starts in the Lake begins at its shore with an open source.
    let terrain = Terrain::of(&map, &mut RoughnessCache::new());
    let river = |path: &[RiverPoint], seed| {
        let path = ending_at_shore(path, &terrain);
        let start = starting_at_shore(&path, &terrain);
        River::new(start.clone().unwrap_or(path))
            .with_seed(seed)
            .with_open_source(start.is_some())
    };
    let from_the_west = river(
        &[
            RiverPoint::new([180.0, 160.0], 4.0),
            RiverPoint::new([380.0, 300.0], 10.0),
            RiverPoint::new([600.0, 470.0], 22.0),
        ],
        5,
    );
    let from_the_north = river(
        &[
            RiverPoint::new([700.0, 160.0], 5.0),
            RiverPoint::new([640.0, 300.0], 9.0),
            RiverPoint::new([620.0, 460.0], 14.0),
        ],
        2,
    );
    // Starting in the Lake, it reaches land at the Lake's edge and runs out to sea.
    let to_the_sea = river(
        &[
            RiverPoint::new([660.0, 590.0], 12.0),
            RiverPoint::new([560.0, 720.0], 22.0),
            RiverPoint::new([520.0, 900.0], 36.0),
        ],
        11,
    );
    // Starting in the middle of the Lake, it flows out of it across the land to the east coast.
    let out_of_the_lake = river(
        &[
            RiverPoint::new([680.0, 500.0], 14.0),
            RiverPoint::new([790.0, 470.0], 14.0),
            RiverPoint::new([960.0, 380.0], 22.0),
        ],
        7,
    );
    for river in [from_the_west, from_the_north, to_the_sea, out_of_the_lake] {
        run(
            &mut map,
            Command::CreateRiver {
                id: Id::new(),
                parent: Some(group),
                index: None,
                river: Box::new(river),
            },
        );
    }
    pin_gradient_shore(&mut map);
    map
}

/// Sets the Landmass default to the one these scenes were drawn with before Inked became the
/// default (issue 916), so their golden images stay as they are.
pub(super) fn pin_gradient_shore(map: &mut Map) {
    map.execute(&Command::SetDefaultShore {
        kind: ShoreKind::Landmass,
        shore: ShoreStyle::landmass_gradient(),
    })
    .expect("a valid Shore style");
}

#[test]
fn rivers_taper_and_bend_into_the_water() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let image = render(headless, &scene_of(&rivers()), &land_and_water_view());
    let at = |x: f64, y: f64| pixel(&image, (16.0 + x * 0.4) as u32, (16.0 + y * 0.4) as u32);
    let water = at(380.0, 300.0);
    assert!(
        water[2] > water[0],
        "the River at a point it passes: {water:?}"
    );
    let land = at(300.0, 600.0);
    assert!(land[0] > land[2], "land beside it: {land:?}");
    if let Gpu::Software(_) = gpu {
        assert_matches_golden("rivers", &image);
    }
}

/// A Lake Brush click on Aged land, at the first seed that leaves droplets beside the Lake,
/// in the flat Lake look new Maps have (issue 947).
fn flat_lake_with_droplets() -> Map {
    use starscript_core::land::{LakeShape, lake_region};

    let mut map = Map::new(Canvas::new(
        1000,
        1000,
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    let group = Id::new();
    let run = |map: &mut Map, command: Command| {
        map.execute(&command).expect("the Command applies");
    };
    run(
        &mut map,
        Command::CreateEmptyGroup {
            id: group,
            parent: None,
            index: None,
            name: "Land".into(),
        },
    );
    run(
        &mut map,
        Command::CreateLandmass {
            id: Id::new(),
            parent: Some(group),
            index: None,
            geometry: MultiPolygon(vec![Polygon {
                exterior: vec![[60.0, 60.0], [940.0, 60.0], [940.0, 940.0], [60.0, 940.0]],
                holes: Vec::new(),
            }]),
            fill: None,
        },
    );
    let lake = (0..64)
        .map(|seed| {
            let shape = LakeShape {
                irregularity: 1.0,
                detail: 2,
                seed,
            };
            lake_region(&[[500.0, 500.0]], 220.0, 1.0, shape)
        })
        .find(|lake| lake.0.len() > 1)
        .expect("some seed leaves droplets");
    run(
        &mut map,
        Command::CreateLake {
            id: Id::new(),
            parent: Some(group),
            index: None,
            geometry: lake,
            fill: None,
        },
    );
    map.execute(&Command::SetDefaultFillStyle {
        style: FillStyle::AGED,
    })
    .expect("a valid Fill style");
    map
}

#[test]
fn a_flat_lake_with_droplets_glows_on_the_land_around_it() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let map = flat_lake_with_droplets();
    let image = render(headless, &scene_of(&map), &land_and_water_view());
    let at = |x: f64, y: f64| pixel(&image, (16.0 + x * 0.4) as u32, (16.0 + y * 0.4) as u32);
    let lake = at(500.0, 500.0);
    assert!(
        lake[2] > lake[0],
        "the pale water of the Lake at its middle: {lake:?}"
    );
    let land = at(120.0, 120.0);
    assert!(land[0] > land[2], "land far from the Lake: {land:?}");
    // Only on lavapipe at the Mesa in tests/golden/README.md can its golden image be made.
    if let Gpu::Software(_) = gpu {
        let name = "flat_lake_with_droplets";
        if golden_path(name).exists() || env_flag("STARSCRIPT_GOLDEN_UPDATE") {
            assert_matches_golden(name, &image);
        } else {
            eprintln!("no golden image {name} yet: make it with STARSCRIPT_GOLDEN_UPDATE=1");
        }
    }
}

/// A frame drawn mid-gesture skips ripples and inner shading; the redraw once the gesture
/// stops, on the same renderer, is the fully rendered frame.
#[test]
fn redraw_after_a_gesture_is_fully_rendered() {
    use starscript_render::Quality;

    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let mut map = land_and_water();
    for (kind, shore) in [
        (ShoreKind::Landmass, ShoreStyle::landmass_gradient()),
        // The Lake look this scene was drawn with, before the flat Lake look (issue 947).
        (ShoreKind::Lake, deep_lake()),
    ] {
        map.execute(&Command::SetDefaultShore { kind, shore })
            .expect("a valid Shore style");
    }
    let full = scene_of(&map);
    let gesture = full.clone().with_quality(Quality::Interactive);
    let mut view = land_and_water_view();

    let capabilities = GpuCapabilities::query(&headless.adapter, &headless.device);
    let mut renderer = CanvasRenderer::new(&headless.device, capabilities);
    let mut draw = |scene: &CanvasScene, view: &View| {
        render_to_image(
            &headless.device,
            &headless.queue,
            &mut renderer,
            scene,
            view,
        )
        .expect("the readback succeeds")
    };
    let before = draw(&full, &view);
    // Pan and zoom, drawing at gesture quality, then come back to where the view started.
    for step in 0..4 {
        view.pan([7.0, -3.0]);
        view.zoom_at([200.0, 200.0], if step % 2 == 0 { 1.2 } else { 1.0 / 1.2 });
        draw(&gesture, &view);
    }
    let start = land_and_water_view();
    let during = draw(&gesture, &start);
    let after = draw(&full, &start);
    assert_ne!(
        during.pixels, after.pixels,
        "the gesture frame has no effects"
    );
    assert_eq!(before.pixels, after.pixels, "the redraw is the full frame");
    if let Gpu::Software(_) = gpu {
        assert_matches_golden("shore_effects", &after);
    }
}
