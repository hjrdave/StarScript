//! Water lines that hug the coast, a banded Inner shade and a cloudy mottle (issue 921).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use starscript_core::file::MapFile;
use starscript_core::{
    Canvas, Command, CommandError, DistanceUnit, FillStyle, Id, MAX_SHADING_BANDS, Map,
    MultiPolygon, Polygon, Scale, ShoreKind, ShoreLines, ShoreShading, ShoreStyle, land,
};

fn square() -> MultiPolygon {
    MultiPolygon(vec![Polygon {
        exterior: vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]],
        holes: vec![],
    }])
}

fn map_with_land() -> (Map, Id) {
    let mut map = Map::new(Canvas::new(400, 400, Scale::new(1.0, DistanceUnit::Miles)));
    let group = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id: group,
        parent: None,
        index: None,
        name: "Land".into(),
    })
    .unwrap();
    let land = Id::new();
    map.execute(&Command::CreateLandmass {
        id: land,
        parent: Some(group),
        index: None,
        geometry: square(),
        fill: None,
    })
    .unwrap();
    (map, land)
}

#[test]
fn files_saved_before_them_read_with_no_hug_no_bands_and_patches() {
    let lines: ShoreLines = serde_json::from_str(
        r##"{"spacing": 7.0, "length": 34.0, "width": 2.6, "color": "#342a1ef0"}"##,
    )
    .unwrap();
    assert_eq!((lines.hug, lines.wobble), (0.0, 0.0));
    let shading: ShoreShading =
        serde_json::from_str(r##"{"width": 30.0, "color": "#6a543698"}"##).unwrap();
    assert_eq!(shading.bands, 0);
    let fill: FillStyle = serde_json::from_str(
        r##"{"mottle": {"color": "#dcc49a", "scale": 140.0, "contrast": 0.45, "seed": 1}}"##,
    )
    .unwrap();
    assert!(!fill.mottle.unwrap().cloudy);
}

#[test]
fn they_are_left_out_of_the_file_when_off() {
    let json = serde_json::to_value(ShoreStyle::landmass_waves()).unwrap();
    assert!(json["lines"].get("hug").is_none() && json["lines"].get("wobble").is_none());
    assert!(json["shading"].get("bands").is_none());
    let json = serde_json::to_value(starscript_core::Mottle::DEFAULT).unwrap();
    assert!(json.get("cloudy").is_none());
}

#[test]
fn they_survive_saving_and_opening_the_file() {
    let (mut map, land) = map_with_land();
    let own = ShoreStyle {
        lines: ShoreLines {
            hug: 12.5,
            wobble: 0.3,
            ..ShoreStyle::inked().lines
        },
        shading: ShoreShading {
            bands: 4,
            ..ShoreStyle::inked().shading
        },
        ..ShoreStyle::inked()
    };
    map.execute(&Command::SetShore {
        ids: vec![land],
        shore: Some(own.clone()),
    })
    .unwrap();
    map.execute(&Command::SetFillStyle {
        ids: vec![land],
        style: Some(FillStyle::LANDMASS_DEFAULT),
    })
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("map.ssmap");
    MapFile::create(&path, &map, None).unwrap();
    let (_, reopened) = MapFile::open(&path).unwrap();
    assert_eq!(reopened.shore(land), Some(&own));
    assert_eq!(reopened.view(), map.view());
}

#[test]
fn out_of_range_values_are_refused() {
    let with = |change: &dyn Fn(&mut ShoreStyle)| {
        let mut style = ShoreStyle::inked();
        change(&mut style);
        style.problem()
    };
    assert_eq!(with(&|_| {}), None);
    assert!(with(&|s| s.lines.hug = -1.0).is_some());
    assert!(with(&|s| s.lines.hug = f64::NAN).is_some());
    assert!(with(&|s| s.lines.hug = 10_000.0).is_some());
    assert!(with(&|s| s.lines.wobble = 1.5).is_some());
    assert!(with(&|s| s.shading.bands = MAX_SHADING_BANDS + 1).is_some());
    assert_eq!(with(&|s| s.shading.bands = MAX_SHADING_BANDS), None);

    let (mut map, land) = map_with_land();
    let mut bad = ShoreStyle::inked();
    bad.lines.wobble = 2.0;
    let result = map.execute(&Command::SetShore {
        ids: vec![land],
        shore: Some(bad),
    });
    assert!(matches!(result, Err(CommandError::InvalidShore(_))));
}

#[test]
fn new_maps_hug_the_coast_with_a_banded_shade_and_cloudy_land() {
    let map = Map::new(Canvas::new(400, 400, Scale::new(1.0, DistanceUnit::Miles)));
    let defaults = map.defaults();
    let shore = defaults.shore_for(ShoreKind::Landmass);
    assert!(shore.lines.hug > 0.0 && shore.shading.bands > 0);
    assert!(defaults.fill_style.mottle.is_some_and(|m| m.cloudy));
    // Lakes keep their smooth shade and draw no water lines.
    let lake = defaults.shore_for(ShoreKind::Lake);
    assert_eq!((lake.shading.bands, lake.lines.length), (0, 0.0));
}

#[test]
fn the_inked_lines_fill_a_level_coast() {
    // A long flat-topped island: today's lines start only where a row crosses the coast, so
    // the top gets none; the Inked lines lie along it.
    let flat = MultiPolygon(vec![Polygon {
        exterior: vec![[0.0, 0.0], [800.0, 0.0], [800.0, 60.0], [0.0, 60.0]],
        holes: vec![],
    }]);
    let lines = ShoreStyle::inked().lines;
    let above: f64 = land::hugging_lines(&flat, &lines)
        .iter()
        .filter(|line| line.y < 0.0)
        .map(|line| line.points[line.points.len() - 1].x - line.points[0].x)
        .sum();
    assert!(above > 800.0, "{above} units of line above the coast");
    let crossing = land::shore_lines(&flat, lines.spacing, lines.length);
    assert!(crossing.iter().all(|line| line[0][1] > 0.0));
}
