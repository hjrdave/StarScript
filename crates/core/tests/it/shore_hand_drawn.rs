//! The taper, variation, length spread and seed of the water lines of a Shore style (ADR 0016).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use starscript_core::file::MapFile;
use starscript_core::{
    Canvas, Command, CommandError, DistanceUnit, Id, Map, MultiPolygon, Polygon, Scale, ShoreLines,
    ShoreStyle,
};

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
        geometry: MultiPolygon(vec![Polygon {
            exterior: vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]],
            holes: vec![],
        }]),
        fill: None,
    })
    .unwrap();
    (map, land)
}

/// A Landmass style with water lines that are even, untapered and unseeded.
fn plain_lines() -> ShoreStyle {
    ShoreStyle {
        lines: ShoreLines {
            length: 44.0,
            ..ShoreLines::default()
        },
        ..ShoreStyle::landmass_waves()
    }
}

fn shore_json(style: &ShoreStyle) -> serde_json::Value {
    serde_json::to_value(style).unwrap()
}

#[test]
fn taper_variation_and_seed_are_off_by_default_and_left_out_of_the_file() {
    let plain = plain_lines().lines;
    assert_eq!((plain.taper, plain.variation, plain.seed), (0.0, 0.0, 0));
    let json = shore_json(&plain_lines());
    let lines = json.get("lines").unwrap().as_object().unwrap();
    assert!(!lines.contains_key("taper"));
    assert!(!lines.contains_key("variation"));
    assert!(!lines.contains_key("seed"));
}

#[test]
fn lines_from_before_taper_variation_and_seed_read_with_defaults() {
    let mut old = shore_json(&plain_lines());
    let lines = old.get_mut("lines").unwrap().as_object_mut().unwrap();
    lines.remove("taper");
    lines.remove("variation");
    lines.remove("seed");
    let style: ShoreStyle = serde_json::from_value(old).unwrap();
    assert_eq!(style, plain_lines());
}

#[test]
fn taper_variation_and_seed_round_trip_through_json_and_the_file() {
    let mut style = plain_lines();
    style.lines.taper = 1.0;
    style.lines.variation = 0.5;
    style.lines.seed = 42;
    let back: ShoreStyle = serde_json::from_value(shore_json(&style)).unwrap();
    assert_eq!(back, style);

    let (mut map, land) = map_with_land();
    map.execute(&Command::SetShore {
        ids: vec![land],
        shore: Some(style.clone()),
    })
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("map.ssmap");
    MapFile::create(&path, &map, None).unwrap();
    let (_, reopened) = MapFile::open(&path).unwrap();
    assert_eq!(reopened.shore(land), Some(&style));
}

#[test]
fn out_of_range_taper_and_variation_are_problems_and_the_command_refuses_them() {
    let with = |change: &dyn Fn(&mut ShoreStyle)| {
        let mut style = plain_lines();
        change(&mut style);
        style.problem()
    };
    assert!(with(&|s| s.lines.taper = -0.1).is_some());
    assert!(with(&|s| s.lines.taper = 1.1).is_some());
    assert!(with(&|s| s.lines.taper = f64::NAN).is_some());
    assert!(with(&|s| s.lines.variation = -0.1).is_some());
    assert!(with(&|s| s.lines.variation = 2.0).is_some());
    assert_eq!(with(&|s| s.lines.variation = 1.0), None);
    assert_eq!(with(&|s| s.lines.taper = 0.0), None);

    let (mut map, land) = map_with_land();
    let mut bad = plain_lines();
    bad.lines.taper = 3.0;
    let result = map.execute(&Command::SetShore {
        ids: vec![land],
        shore: Some(bad),
    });
    assert!(matches!(result, Err(CommandError::InvalidShore(_))));
}

#[test]
fn length_spread_is_off_by_default_left_out_of_the_file_and_old_files_read_as_off() {
    assert_eq!(plain_lines().lines.length_spread, 0.0);
    let json = shore_json(&plain_lines());
    assert!(
        !json["lines"]
            .as_object()
            .unwrap()
            .contains_key("length_spread")
    );

    // Lines saved before it existed, uneven ones included, read with none.
    let mut old = shore_json(&ShoreStyle::inked());
    let lines = old.get_mut("lines").unwrap().as_object_mut().unwrap();
    assert!(lines.remove("length_spread").is_some());
    let style: ShoreStyle = serde_json::from_value(old).unwrap();
    assert_eq!(style.lines.length_spread, 0.0);
    assert_eq!(style.lines.variation, ShoreStyle::inked().lines.variation);
}

#[test]
fn length_spread_round_trips_through_json_and_the_file() {
    let mut style = plain_lines();
    style.lines.length_spread = 0.35;
    let json = shore_json(&style);
    assert_eq!(json["lines"]["length_spread"], 0.35);
    let back: ShoreStyle = serde_json::from_value(json).unwrap();
    assert_eq!(back, style);

    let (mut map, land) = map_with_land();
    map.execute(&Command::SetShore {
        ids: vec![land],
        shore: Some(style.clone()),
    })
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("map.ssmap");
    MapFile::create(&path, &map, None).unwrap();
    let (_, reopened) = MapFile::open(&path).unwrap();
    assert_eq!(reopened.shore(land), Some(&style));
}

#[test]
fn out_of_range_length_spread_is_a_problem_and_the_command_refuses_it() {
    let with = |spread: f64| {
        let mut style = plain_lines();
        style.lines.length_spread = spread;
        style.problem()
    };
    assert!(with(-0.1).is_some());
    assert!(with(1.5).is_some());
    assert!(with(f64::INFINITY).is_some());
    assert_eq!(with(0.0), None);
    assert_eq!(with(1.0), None);

    let (mut map, land) = map_with_land();
    let mut bad = plain_lines();
    bad.lines.length_spread = f64::NAN;
    let result = map.execute(&Command::SetShore {
        ids: vec![land],
        shore: Some(bad),
    });
    assert!(matches!(result, Err(CommandError::InvalidShore(_))));
}

#[test]
fn a_changed_length_spread_no_longer_matches_its_preset() {
    let mut style = ShoreStyle::inked();
    style.lines.length_spread = 0.1;
    assert_eq!(
        style.preset_name(starscript_core::ShoreKind::Landmass),
        None
    );
    assert!(!style.same_look(&ShoreStyle::inked()));
}
