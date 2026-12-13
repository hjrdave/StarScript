//! The Heightmap Importer: Landmasses traced from a grayscale image, added to the Map as one
//! Command.

use starscript_core::land::{
    Heightmap, HeightmapError, HeightmapLand, HeightmapSettings, MAX_GRID, heightmap_command,
    signed_area,
};
use starscript_core::{
    Canvas, Command, DistanceUnit, History, Id, Map, MultiPolygon, Node, ObjectKind, Point, Rect,
    Scale,
};

const WIDTH: f64 = 1000.0;
const HEIGHT: f64 = 500.0;

/// A grayscale PNG `w` by `h` pixels, each pixel's value from `pixel(x, y)`.
fn png(w: u32, h: u32, pixel: impl Fn(u32, u32) -> u8) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, w, h);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    let data: Vec<u8> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| pixel(x, y))
        .collect();
    writer.write_image_data(&data).unwrap();
    writer.finish().unwrap();
    bytes
}

/// A 200 by 100 image: black, with a white square from (20, 20) to (60, 60) and a mid-gray
/// one from (120, 20) to (180, 80).
fn two_squares() -> Vec<u8> {
    png(200, 100, |x, y| {
        if (20..60).contains(&x) && (20..60).contains(&y) {
            255
        } else if (120..180).contains(&x) && (20..80).contains(&y) {
            128
        } else {
            0
        }
    })
}

fn settings(sea_level: f64, land: HeightmapLand) -> HeightmapSettings {
    HeightmapSettings {
        sea_level,
        land,
        smoothing: 0.0,
        area: Rect {
            min: [0.0, 0.0],
            max: [WIDTH, HEIGHT],
        },
        min_area: 0.0,
    }
}

fn bounds(outline: &MultiPolygon) -> Rect {
    outline.bounds().unwrap()
}

fn area(outlines: &[MultiPolygon]) -> f64 {
    outlines
        .iter()
        .flat_map(|outline| &outline.0)
        .map(|polygon| signed_area(&polygon.exterior))
        .sum()
}

/// Whether `a` and `b` are within `tolerance` of each other on both axes.
fn near(a: Point, b: Point, tolerance: f64) -> bool {
    (a[0] - b[0]).abs() <= tolerance && (a[1] - b[1]).abs() <= tolerance
}

#[test]
fn light_land_traces_the_light_squares_scaled_to_the_area() {
    let heightmap = Heightmap::decode(&two_squares()).unwrap();
    // Each pixel is 5 by 5 Canvas units; the coast runs within a pixel of the square's edge.
    let mut outlines = heightmap.landmasses(&settings(0.25, HeightmapLand::Light));
    outlines.sort_by(|a, b| bounds(a).min[0].total_cmp(&bounds(b).min[0]));
    assert_eq!(outlines.len(), 2, "{outlines:?}");
    let [white, gray] = [bounds(&outlines[0]), bounds(&outlines[1])];
    assert!(near(white.min, [100.0, 100.0], 5.0), "{white:?}");
    assert!(near(white.max, [300.0, 300.0], 5.0), "{white:?}");
    assert!(near(gray.min, [600.0, 100.0], 5.0), "{gray:?}");
    assert!(near(gray.max, [900.0, 400.0], 5.0), "{gray:?}");
}

#[test]
fn dark_land_traces_the_dark_squares_of_the_inverted_image() {
    let inverted = png(200, 100, |x, y| {
        255 - if (20..60).contains(&x) && (20..60).contains(&y) {
            255
        } else if (120..180).contains(&x) && (20..80).contains(&y) {
            128
        } else {
            0
        }
    });
    let heightmap = Heightmap::decode(&inverted).unwrap();
    let mut dark = heightmap.landmasses(&settings(0.25, HeightmapLand::Dark));
    let mut light = Heightmap::decode(&two_squares())
        .unwrap()
        .landmasses(&settings(0.25, HeightmapLand::Light));
    for outlines in [&mut dark, &mut light] {
        outlines.sort_by(|a, b| bounds(a).min[0].total_cmp(&bounds(b).min[0]));
    }
    assert_eq!(dark.len(), 2, "{dark:?}");
    for (d, l) in dark.iter().zip(&light) {
        assert!(near(bounds(d).min, bounds(l).min, 0.01));
        assert!(near(bounds(d).max, bounds(l).max, 0.01));
    }
    // As light land, the background is one Landmass over the whole area, the dark squares
    // inside it filled in as the Landmass Wizard fills its holes.
    let background = heightmap.landmasses(&settings(0.25, HeightmapLand::Light));
    assert_eq!(background.len(), 1, "{background:?}");
    assert!(background[0].0[0].holes.is_empty());
    assert!((area(&background) - WIDTH * HEIGHT).abs() < 0.01 * WIDTH * HEIGHT);
}

#[test]
fn raising_the_sea_level_moves_the_coast_inland() {
    // Brightness rises from left to right: land is on the right, past the sea level.
    let ramp = Heightmap::decode(&png(256, 64, |x, _| x as u8)).unwrap();
    let mut last = f64::INFINITY;
    for sea in [0.1, 0.3, 0.5, 0.7, 0.9] {
        let outlines = ramp.landmasses(&settings(sea, HeightmapLand::Light));
        assert_eq!(outlines.len(), 1, "sea {sea}: {outlines:?}");
        let coast = bounds(&outlines[0]).min[0];
        // The coast is where the brightness crosses the sea level.
        assert!(
            (coast / WIDTH - sea).abs() < 0.02,
            "sea {sea}: coast at {coast}"
        );
        let land = area(&outlines);
        assert!(land < last, "sea {sea}: {land} not below {last}");
        last = land;
    }
    // The gray square sinks when the sea rises past its brightness.
    let squares = Heightmap::decode(&two_squares()).unwrap();
    assert_eq!(
        squares
            .landmasses(&settings(0.6, HeightmapLand::Light))
            .len(),
        1
    );
    assert!(
        squares
            .landmasses(&settings(1.0, HeightmapLand::Light))
            .is_empty()
    );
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

/// Rolling hills, with coasts in every direction, some running off the image's edges.
fn hills(w: u32, h: u32) -> Vec<u8> {
    png(w, h, |x, y| {
        let (x, y) = (f64::from(x), f64::from(y));
        let height = (x / 9.0).sin() + (y / 13.0).cos() + ((x + y) / 5.0).sin() * 0.5;
        ((height + 2.5) / 5.0 * 255.0) as u8
    })
}

#[test]
fn outlines_are_closed_never_cross_and_fit_the_area() {
    let heightmap = Heightmap::decode(&hills(160, 120)).unwrap();
    let area = Rect {
        min: [-300.0, 40.0],
        max: [500.0, 640.0],
    };
    for (sea, smoothing) in [(0.6, 0.0), (0.62, 0.5), (0.65, 1.0)] {
        let outlines = heightmap.landmasses(&HeightmapSettings {
            sea_level: sea,
            land: HeightmapLand::Light,
            smoothing,
            area,
            min_area: 0.0,
        });
        assert!(
            outlines.len() > 3,
            "sea {sea}: {} Landmasses",
            outlines.len()
        );
        let mut all = Vec::new();
        for outline in &outlines {
            assert_eq!(outline.problem(), None);
            for polygon in &outline.0 {
                assert!(polygon.holes.is_empty());
                assert!(signed_area(&polygon.exterior) > 0.0);
                // Stored rings are implicitly closed: the first point is not repeated.
                assert_ne!(polygon.exterior.first(), polygon.exterior.last());
                for &[x, y] in &polygon.exterior {
                    assert!((area.min[0]..=area.max[0]).contains(&x), "{x}");
                    assert!((area.min[1]..=area.max[1]).contains(&y), "{y}");
                }
                all.extend(edges(&polygon.exterior));
            }
        }
        for (i, &e) in all.iter().enumerate() {
            for &f in &all[i + 1..] {
                assert!(!crosses(e, f), "{e:?} crosses {f:?}");
            }
        }
    }
}

#[test]
fn specks_below_the_minimum_area_are_dropped() {
    // A 40 by 40 pixel island and a 3 by 3 pixel speck; a pixel is 5 by 5 Canvas units.
    let heightmap = Heightmap::decode(&png(200, 100, |x, y| {
        let island = (20..60).contains(&x) && (20..60).contains(&y);
        let speck = (120..123).contains(&x) && (50..53).contains(&y);
        if island || speck { 255 } else { 0 }
    }))
    .unwrap();
    let mut keep = settings(0.5, HeightmapLand::Light);
    assert_eq!(heightmap.landmasses(&keep).len(), 2);
    keep.min_area = 20.0 * 20.0 * 5.0 * 5.0;
    let outlines = heightmap.landmasses(&keep);
    assert_eq!(outlines.len(), 1);
    assert!(bounds(&outlines[0]).min[0] < 200.0);
}

#[test]
fn smoothing_blurs_away_noise_finer_than_its_radius() {
    // A patch of one-pixel stripes: alone, each stripe is an islet; blurred, they average to
    // mid-gray, above the sea level, and make one Landmass.
    let heightmap = Heightmap::decode(&png(200, 100, |x, y| {
        let patch = (40..160).contains(&x) && (20..80).contains(&y);
        if patch && x % 2 == 0 { 255 } else { 0 }
    }))
    .unwrap();
    let mut sharp = settings(0.3, HeightmapLand::Light);
    assert!(heightmap.landmasses(&sharp).len() > 50);
    sharp.smoothing = 1.0;
    assert_eq!(heightmap.landmasses(&sharp).len(), 1);
}

#[test]
fn a_large_image_is_averaged_down_to_the_grid() {
    let heightmap = Heightmap::decode(&hills(2048, 1024)).unwrap();
    let [w, h] = heightmap.size();
    assert!(w <= MAX_GRID && h <= MAX_GRID, "{w} by {h}");
    assert_eq!(w, 2 * h);
    assert!(
        !heightmap
            .landmasses(&settings(0.5, HeightmapLand::Light))
            .is_empty()
    );
}

#[test]
fn a_jpeg_decodes_to_grayscale_in_gray_or_color() {
    for image in [
        include_bytes!("heightmaps/square.jpg").as_slice(),
        include_bytes!("heightmaps/square-color.jpg").as_slice(),
    ] {
        // 40 by 20 pixels, white from (8, 4) to (20, 16): a pixel is 25 by 25 Canvas units.
        let heightmap = Heightmap::decode(image).unwrap();
        assert_eq!(heightmap.size(), [40, 20]);
        let outlines = heightmap.landmasses(&settings(0.5, HeightmapLand::Light));
        assert_eq!(outlines.len(), 1, "{outlines:?}");
        let square = bounds(&outlines[0]);
        assert!(near(square.min, [200.0, 100.0], 25.0), "{square:?}");
        assert!(near(square.max, [500.0, 400.0], 25.0), "{square:?}");
    }
}

#[test]
fn a_color_png_is_weighed_by_brightness() {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 4, 1);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    // White, pure green, pure blue and black: green is far brighter than blue.
    writer
        .write_image_data(&[
            255, 255, 255, 255, 0, 255, 0, 255, 0, 0, 255, 255, 0, 0, 0, 0,
        ])
        .unwrap();
    writer.finish().unwrap();
    let heightmap = Heightmap::decode(&bytes).unwrap();
    let wide = settings(0.4, HeightmapLand::Light);
    let outlines = heightmap.landmasses(&wide);
    assert_eq!(outlines.len(), 1);
    // Land runs from white through green and ends before blue.
    let land = bounds(&outlines[0]);
    assert!(
        land.max[0] > 0.4 * WIDTH && land.max[0] < 0.6 * WIDTH,
        "{land:?}"
    );
}

#[test]
fn a_corrupt_or_unsupported_image_is_an_error() {
    let good = two_squares();
    let jpeg = include_bytes!("heightmaps/square.jpg");
    assert_eq!(Heightmap::decode(&[]), Err(HeightmapError::Unsupported));
    assert_eq!(
        Heightmap::decode(b"GIF89a\x01\x00\x01\x00"),
        Err(HeightmapError::Unsupported)
    );
    for broken in [
        &good[..good.len() / 2],
        &good[..12],
        &jpeg[..jpeg.len() / 3],
        &jpeg[..4],
    ] {
        assert!(
            matches!(Heightmap::decode(broken), Err(HeightmapError::Corrupt(_))),
            "{:?}",
            Heightmap::decode(broken)
        );
    }
    // A JPEG whose frame header claims 65535 by 65535 pixels: refused before decoding.
    let mut huge = jpeg.to_vec();
    let frame = huge.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
    huge[frame + 5..frame + 9].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF]);
    assert_eq!(
        Heightmap::decode(&huge),
        Err(HeightmapError::Size {
            width: 65535,
            height: 65535
        })
    );
}

fn empty_map() -> Map {
    Map::new(Canvas::new(
        WIDTH as u32,
        HEIGHT as u32,
        Scale::new(1.0, DistanceUnit::Miles),
    ))
}

#[test]
fn the_command_adds_the_landmasses_in_one_step_and_undo_removes_them() {
    let mut map = empty_map();
    let outlines = Heightmap::decode(&two_squares())
        .unwrap()
        .landmasses(&settings(0.25, HeightmapLand::Light));
    let command = heightmap_command(&outlines, None, Id::new).unwrap();
    let Command::CreateLandmasses { landmasses, .. } = &command else {
        panic!("not CreateLandmasses: {command:?}");
    };
    let ids: Vec<Id> = landmasses.iter().map(|landmass| landmass.id).collect();

    let mut history = History::default();
    history.execute_step(&mut map, &command, vec![]).unwrap();
    assert_eq!(history.undo_len(), 1);
    assert_eq!(map.children(None), ids.as_slice());
    for (&id, outline) in ids.iter().zip(&outlines) {
        let Some(Node::Object(object)) = map.node(id) else {
            panic!("no Landmass {id:?}");
        };
        let ObjectKind::Landmass(landmass) = &object.kind else {
            panic!("not a Landmass");
        };
        assert_eq!(&landmass.geometry, outline);
    }

    history.undo(&mut map).unwrap();
    assert!(map.children(None).is_empty());
    assert!(heightmap_command(&[], None, Id::new).is_none());
}
