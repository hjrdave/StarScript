use starscript_core::{
    CLASSIC_GLOW_FALLOFF, Canvas, Color, Command, DistanceUnit, FillStyle, Id, Landmass, Map,
    MultiPolygon, Polygon, Roughness, Scale, ShoreGlow, ShoreKind, ShoreLines, ShoreOutline,
    ShoreRipples, ShoreShading, ShoreStyle,
};
use starscript_render::View;

use super::land::{land_and_water, land_and_water_view, scene_of};
use super::{Gpu, assert_matches_golden, env_flag, golden_path, gpu, pixel, render};

#[test]
fn rough_coastlines() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let mut map = land_and_water();
    map.execute(&Command::SetDefaultRoughness {
        roughness: Roughness::new(14.0, 60.0, 3),
    })
    .expect("valid Roughness");
    let scene = scene_of(&map);
    let image = render(headless, &scene, &land_and_water_view());
    let smooth = render(
        headless,
        &scene_of(&land_and_water()),
        &land_and_water_view(),
    );
    assert_ne!(image.pixels, smooth.pixels, "Roughness changes the coast");
    if let Gpu::Software(_) = gpu {
        assert_matches_golden("rough_coastlines", &image);
    }
}

/// The Deep Lake look, dropped as a preset in issue 970: an outline and a wide, pale
/// shallow-water shading, so over `Lake::DEEP_FILL` a Lake is light at its shore.
pub(super) fn deep_lake() -> ShoreStyle {
    ShoreStyle {
        outline: ShoreOutline {
            width: 1.0,
            color: Color::rgb(0x3a, 0x6a, 0x8a),
        },
        shading: ShoreShading {
            width: 24.0,
            color: Color::rgba(0xa8, 0xd8, 0xea, 0xb0),
            falloff: 0.0,
            bands: 0,
        },
        glow: ShoreGlow::default(),
        ..ShoreStyle::lake_default()
    }
}

/// The Hand drawn look, dropped as a preset in issue 916: pen hatching of many thin, short,
/// tapered water lines close together.
fn hand_drawn() -> ShoreStyle {
    ShoreStyle {
        outline: ShoreOutline {
            width: 1.25,
            color: Color::rgb(0x1e, 0x18, 0x12),
        },
        shading: ShoreShading {
            width: 16.0,
            color: Color::rgba(0x8a, 0x6a, 0x38, 0x60),
            falloff: 0.0,
            bands: 0,
        },
        glow: ShoreGlow {
            width: 9.0,
            color: Color::rgba(0x3c, 0x96, 0x8c, 0x80),
            falloff: CLASSIC_GLOW_FALLOFF,
        },
        lines: ShoreLines {
            spacing: 3.0,
            length: 40.0,
            width: 1.0,
            color: Color::rgba(0x2a, 0x20, 0x16, 0xe0),
            taper: 0.8,
            variation: 0.4,
            length_spread: 0.95,
            seed: 1,
            hug: 0.0,
            wobble: 0.0,
        },
        preset: None,
        ..ShoreStyle::inked()
    }
}

/// The Hand drawn Shore look (a preset until issue 916) on every Landmass: a thin dark
/// outline, dense short tapered water lines, a narrow glow and a soft inner shade, and no wave
/// marks, none of which may cover the middle of the land.
#[test]
fn hand_drawn_shore() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let mut map = land_and_water();
    map.execute(&Command::SetDefaultShore {
        kind: ShoreKind::Landmass,
        shore: hand_drawn(),
    })
    .expect("a valid Shore style");
    let image = render(headless, &scene_of(&map), &land_and_water_view());
    let plain = render(
        headless,
        &scene_of(&land_and_water()),
        &land_and_water_view(),
    );
    assert_ne!(image.pixels, plain.pixels, "the preset draws something");
    let at = |x: f64, y: f64| pixel(&image, (16.0 + x * 0.4) as u32, (16.0 + y * 0.4) as u32);
    assert_eq!(
        at(450.0, 650.0),
        pixel(
            &plain,
            (16.0 + 450.0 * 0.4) as u32,
            (16.0 + 650.0 * 0.4) as u32
        ),
        "the middle of the land is unchanged"
    );
    // The image is not committed until it has been rendered on a software GPU.
    if let Gpu::Software(_) = gpu
        && (env_flag("STARSCRIPT_GOLDEN_UPDATE") || golden_path("hand_drawn_shore").exists())
    {
        assert_matches_golden("hand_drawn_shore", &image);
    }
}

/// The Inked Shore preset, the Landmass default, on every Landmass: a firm dark outline,
/// thick short hatching, a pale glow and a strong inner shade, none of which may cover the
/// middle of the land.
#[test]
fn inked_shore() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let mut map = land_and_water();
    map.execute(&Command::SetDefaultShore {
        kind: ShoreKind::Landmass,
        shore: ShoreStyle::landmass_default(),
    })
    .expect("a valid Shore style");
    let image = render(headless, &scene_of(&map), &land_and_water_view());
    let plain = render(
        headless,
        &scene_of(&land_and_water()),
        &land_and_water_view(),
    );
    assert_ne!(image.pixels, plain.pixels, "the preset draws something");
    let at = |x: f64, y: f64| pixel(&image, (16.0 + x * 0.4) as u32, (16.0 + y * 0.4) as u32);
    assert_eq!(
        at(450.0, 650.0),
        pixel(
            &plain,
            (16.0 + 450.0 * 0.4) as u32,
            (16.0 + 650.0 * 0.4) as u32
        ),
        "the middle of the land is unchanged"
    );
    // The image is not committed until it has been rendered on a software GPU.
    if let Gpu::Software(_) = gpu
        && (env_flag("STARSCRIPT_GOLDEN_UPDATE") || golden_path("inked_shore").exists())
    {
        assert_matches_golden("inked_shore", &image);
    }
}

/// A wide, soft Outer glow and Inner shade fade smoothly: along a row out from the coast, no
/// pixel differs much from its neighbour and the strength never dips, at two zooms (issue 859,
/// ADR 0023). Stepped bands jumped by about 20 levels from one band to the next.
#[test]
fn wide_shore_gradients_have_no_steps() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let mut canvas = Canvas::new(1000, 600, Scale::new(1.0, DistanceUnit::Miles));
    canvas.background.texture.strength = 0.0;
    let mut map = Map::new(canvas);
    let group = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id: group,
        parent: None,
        index: None,
        name: "Land".into(),
    })
    .expect("a Layer");
    let (min, max) = ([300.0, 60.0], [1000.0, 540.0]);
    map.execute(&Command::CreateLandmass {
        id: Id::new(),
        parent: Some(group),
        index: None,
        geometry: MultiPolygon(vec![Polygon {
            exterior: vec![min, [max[0], min[1]], max, [min[0], max[1]]],
            holes: Vec::new(),
        }]),
        fill: None,
    })
    .expect("a Landmass");
    let mut shore = ShoreStyle::plain();
    shore.glow.width = 250.0;
    shore.glow.color = Color::rgba(0xf0, 0xf8, 0xf0, 0xd0);
    shore.glow.falloff = 1.0;
    shore.shading.width = 160.0;
    shore.shading.color = Color::rgba(0x40, 0x30, 0x20, 0xd0);
    shore.shading.falloff = 1.0;
    map.execute(&Command::SetDefaultShore {
        kind: ShoreKind::Landmass,
        shore,
    })
    .expect("a valid Shore style");
    // Flat, so the mottle doesn't read as steps.
    map.execute(&Command::SetDefaultFillStyle {
        style: FillStyle::FLAT,
    })
    .expect("a valid Fill style");
    let scene = scene_of(&map);
    for (zoom, from, to) in [(1.0, 0.0, 600.0), (3.0, 150.0, 450.0)] {
        let view = View {
            origin: [from, 200.0],
            zoom,
            size: [((to - from) * zoom) as u32, 200],
        };
        let image = render(headless, &scene, &view);
        let x_of = |canvas_x: f64| ((canvas_x - from) * zoom) as u32;
        // Clear of the glow's far edge, the coast and the shade's inner edge by a pixel or two.
        let spans = [
            (x_of(55.0f64.max(from)) + 2, x_of(300.0) - 2),
            (x_of(300.0) + 2, x_of(460.0f64.min(to)) - 2),
        ];
        let row = 100;
        let mut steepest = 0;
        for (start, end) in spans {
            for x in start..end {
                let (a, b) = (pixel(&image, x, row), pixel(&image, x + 1, row));
                let step = (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap();
                steepest = steepest.max(step);
                // Lighter towards the coast over the water and away from it over the land:
                // no dips between the rings, beyond a level of rounding.
                assert!(
                    b[0] + 1 >= a[0],
                    "a dip at {x} at zoom {zoom}: {a:?} then {b:?}"
                );
            }
        }
        eprintln!("zoom {zoom}: steepest step {steepest}");
        assert!(steepest <= 4, "a step of {steepest} at zoom {zoom}");
        // The gradient is there: the glow lightens the water near the coast.
        let water = pixel(&image, 0, row);
        let near = pixel(&image, x_of(296.0), row);
        assert!(near[0] > water[0] + 60, "{near:?} against {water:?}");
    }
    if let Gpu::Software(_) = gpu
        && (env_flag("STARSCRIPT_GOLDEN_UPDATE") || golden_path("smooth_shore_gradients").exists())
    {
        let view = View {
            origin: [0.0, 0.0],
            zoom: 0.5,
            size: [500, 300],
        };
        assert_matches_golden("smooth_shore_gradients", &render(headless, &scene, &view));
    }
}

/// Two islands a few ripple-widths apart, in one Group, with ripples but no outline or shading.
/// Ripples draw beneath every fill of the Group, so neither island's ripples may cover the
/// other island: every pixel inside either island is the land color.
#[test]
fn ripples_of_nearby_islands_never_cover_land() {
    let Some(gpu) = gpu() else { return };
    let (Gpu::Software(headless) | Gpu::Hardware(headless)) = &gpu;
    let mut map = Map::new(Canvas::new(400, 200, Scale::new(1.0, DistanceUnit::Miles)));
    let group = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id: group,
        parent: None,
        index: None,
        name: "Land".into(),
    })
    .expect("a Layer");
    let square = |min: [f64; 2], max: [f64; 2]| {
        starscript_core::MultiPolygon(vec![starscript_core::Polygon {
            exterior: vec![min, [max[0], min[1]], max, [min[0], max[1]]],
            holes: Vec::new(),
        }])
    };
    for geometry in [
        square([40.0, 50.0], [160.0, 150.0]),
        square([180.0, 50.0], [300.0, 150.0]),
    ] {
        map.execute(&Command::CreateLandmass {
            id: Id::new(),
            parent: Some(group),
            index: None,
            geometry,
            fill: None,
        })
        .expect("a Landmass");
    }
    let ripples = ShoreRipples {
        count: 4,
        spacing: 10.0,
        width: 3.0,
        color: starscript_core::Color::rgb(255, 255, 255),
        fade: 0.0,
    };
    map.execute(&Command::SetDefaultShore {
        kind: ShoreKind::Landmass,
        shore: ShoreStyle {
            ripples,
            ..ShoreStyle::plain()
        },
    })
    .expect("a valid Shore style");
    map.execute(&Command::SetDefaultFillStyle {
        style: FillStyle::FLAT,
    })
    .expect("a valid Fill style");

    let scene = scene_of(&map);
    let view = View {
        origin: [0.0, 0.0],
        zoom: 2.0,
        size: [800, 400],
    };
    let image = render(headless, &scene, &view);
    let land = Landmass::DEFAULT_FILL;
    let mut ripple_pixels = 0;
    for y in (60..140).step_by(3) {
        for x in (50..290).step_by(3) {
            let inside = (40..=160).contains(&x) || (180..=300).contains(&x);
            let px = pixel(&image, x * 2, y * 2);
            if inside && !(150..=190).contains(&x) {
                assert!(
                    px[0].abs_diff(land.r) <= 2 && px[1].abs_diff(land.g) <= 2,
                    "land at ({x}, {y}) is {px:?}"
                );
            } else if !inside && px[0] > 200 && px[1] > 200 && px[2] > 200 {
                ripple_pixels += 1;
            }
        }
    }
    // The gap is 20 units wide: ripples from both islands show in it.
    assert!(ripple_pixels > 0, "ripples are drawn over the water");
    let plain = {
        let mut map = map.clone();
        map.execute(&Command::SetDefaultShore {
            kind: ShoreKind::Landmass,
            shore: ShoreStyle::plain(),
        })
        .expect("valid");
        render(headless, &scene_of(&map), &view)
    };
    assert_ne!(image.pixels, plain.pixels, "ripples change the picture");
}
