//! A Map's scale in leagues: saved as miles plus `leagues` (format 1.27), so an app from before
//! leagues still opens the Map and reads it in miles, and this version reads it back in leagues.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use serde_json::json;
use starscript_core::file::MapFile;
use starscript_core::{Canvas, DistanceUnit, Map, Scale};

fn scale(value: serde_json::Value) -> Scale {
    serde_json::from_value(value).unwrap()
}

#[test]
fn a_scale_in_leagues_is_written_as_miles_with_the_leagues_beside_it() {
    let leagues = Scale::new(0.25, DistanceUnit::Leagues);
    let written = serde_json::to_value(&leagues).unwrap();
    assert_eq!(
        written,
        json!({ "distance_per_unit": 0.75, "unit": "miles", "leagues": 0.25 })
    );
    assert_eq!(scale(written), leagues);
}

#[test]
fn miles_and_kilometres_are_written_as_before() {
    for unit in [DistanceUnit::Miles, DistanceUnit::Kilometres] {
        let written = serde_json::to_value(Scale::new(2.0, unit)).unwrap();
        assert!(written.get("leagues").is_none(), "{unit:?}");
        assert_eq!(scale(written), Scale::new(2.0, unit));
    }
}

#[test]
fn an_older_app_changing_the_miles_moves_the_leagues_with_them() {
    // An older app reads 0.75 miles and keeps `leagues` as an unknown field; the user then
    // sets 1.5 miles.
    let edited = scale(json!({ "distance_per_unit": 1.5, "unit": "miles", "leagues": 0.25 }));
    assert_eq!(edited, Scale::new(0.5, DistanceUnit::Leagues));
}

#[test]
fn an_older_app_choosing_another_unit_drops_the_leagues() {
    let edited = scale(json!({ "distance_per_unit": 2.0, "unit": "kilometres", "leagues": 0.25 }));
    assert_eq!(edited, Scale::new(2.0, DistanceUnit::Kilometres));
    assert!(
        serde_json::to_value(&edited)
            .unwrap()
            .get("leagues")
            .is_none()
    );
}

#[test]
fn a_command_may_name_leagues_as_the_unit() {
    let named = scale(json!({ "distance_per_unit": 0.25, "unit": "leagues" }));
    assert_eq!(named, Scale::new(0.25, DistanceUnit::Leagues));
}

#[test]
fn a_map_in_leagues_round_trips_through_its_file() {
    let map = Map::new(Canvas::new(
        800,
        600,
        Scale::new(0.1, DistanceUnit::Leagues),
    ));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("realm.ssmap");
    MapFile::create(&path, &map, None).unwrap();
    let (file, opened) = MapFile::open(&path).unwrap();
    assert_eq!(file.format_version().to_string(), "1.31");
    assert_eq!(
        opened.canvas().scale,
        Scale::new(0.1, DistanceUnit::Leagues)
    );
}

#[test]
fn the_schema_offers_leagues() {
    let schema = serde_json::to_string(&schemars::schema_for!(Scale)).unwrap();
    assert!(schema.contains("leagues"), "{schema}");
    assert!(schema.contains("distance_per_unit"), "{schema}");
}

/// `Scale` as apps before format 1.27 define it.
#[derive(serde::Deserialize, serde::Serialize)]
struct OlderScale {
    distance_per_unit: f64,
    unit: String,
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,
}

#[test]
fn an_older_app_reads_leagues_as_miles_and_keeps_them() {
    let written = serde_json::to_value(Scale::new(0.25, DistanceUnit::Leagues)).unwrap();
    let older: OlderScale = serde_json::from_value(written).unwrap();
    assert_eq!(
        (older.distance_per_unit, older.unit.as_str()),
        (0.75, "miles")
    );
    // Saved again unchanged, it comes back in leagues.
    let saved_again = serde_json::to_value(&older).unwrap();
    assert_eq!(scale(saved_again), Scale::new(0.25, DistanceUnit::Leagues));
}
