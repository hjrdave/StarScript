//! The wave marks of a Shore style and the Hand drawn preset (ADR 0016).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use starscript_core::file::MapFile;
use starscript_core::{
    Canvas, Command, CommandError, DistanceUnit, Id, Map, MultiPolygon, Polygon, Scale, ShoreKind,
    ShoreStyle, ShoreWaves,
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

fn shore_json(style: &ShoreStyle) -> serde_json::Value {
    serde_json::to_value(style).unwrap()
}

#[test]
fn waves_are_off_by_default_and_left_out_of_the_file() {
    for style in [
        ShoreStyle::landmass_waves(),
        ShoreStyle::landmass_gradient(),
        ShoreStyle::lake_default(),
        ShoreStyle::plain(),
    ] {
        assert_eq!(style.waves.density, 0.0);
        assert!(shore_json(&style).get("waves").is_none());
    }
}

#[test]
fn a_style_from_before_waves_reads_with_none() {
    let mut old = shore_json(&ShoreStyle::inked());
    assert!(old.as_object_mut().unwrap().remove("waves").is_some());
    let style: ShoreStyle = serde_json::from_value(old).unwrap();
    assert_eq!(style.waves, ShoreWaves::default());
}

#[test]
fn waves_round_trip_through_json_and_the_file() {
    let mut style = ShoreStyle::inked();
    style.waves.seed = 77;
    style.waves.size = 22.0;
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
fn out_of_range_waves_are_problems_and_the_command_refuses_them() {
    let with = |change: &dyn Fn(&mut ShoreWaves)| {
        let mut style = ShoreStyle::inked();
        change(&mut style.waves);
        style.problem()
    };
    assert!(with(&|w| w.density = -1.0).is_some());
    assert!(with(&|w| w.density = 1000.0).is_some());
    assert!(with(&|w| w.density = f64::NAN).is_some());
    assert!(with(&|w| w.size = 0.0).is_some());
    assert!(with(&|w| w.size = 500.0).is_some());
    assert_eq!(with(&|w| w.density = 0.0), None);

    let (mut map, land) = map_with_land();
    let mut bad = ShoreStyle::inked();
    bad.waves.size = f64::INFINITY;
    let result = map.execute(&Command::SetShore {
        ids: vec![land],
        shore: Some(bad),
    });
    assert!(matches!(result, Err(CommandError::InvalidShore(_))));
}

#[test]
fn the_inked_preset_has_the_look_and_is_valid() {
    let style = ShoreStyle::inked();
    assert_eq!(style.problem(), None);
    // A thin dark outline, and no ripples or wave marks.
    assert!((1.0..=2.5).contains(&style.outline.width));
    assert!(style.outline.color.r < 0x50 && style.outline.color.r > style.outline.color.b);
    assert_eq!(style.ripples.count, 0);
    assert_eq!(style.waves.density, 0.0);
    // Its wave marks are off, but in a matching dark ink for when they are turned on.
    assert_ne!(style.waves.color, ShoreWaves::default().color);
    // A brown shade on the land, fading in flat steps (issue 921).
    assert!((20.0..=40.0).contains(&style.shading.width));
    assert!(style.shading.color.r > style.shading.color.b && style.shading.color.a >= 0x70);
    assert!(style.shading.bands > 0);
    // A wide pale mint glow on the water.
    let glow = style.glow;
    assert!((35.0..=55.0).contains(&glow.width));
    assert!(glow.color.g > glow.color.r && glow.color.g > glow.color.b);
    assert!(glow.color.r > 0x70, "pale, not deep teal");
    // Dark water lines that hug the coast, heavier than the outline, broken up and tapering.
    let lines = style.lines;
    assert!((30.0..=60.0).contains(&lines.length) && (6.0..=12.0).contains(&lines.spacing));
    assert!(lines.hug > 0.0 && lines.wobble > 0.0);
    assert!(lines.width > style.outline.width);
    assert!(lines.taper > 0.0 && lines.taper < 1.0);
    assert!(lines.variation > 0.0 && lines.length_spread > 0.0);
    assert!(lines.color.a >= 0xa0, "dark ink");
    // Offered for Landmasses only, and it reads back as itself.
    assert_eq!(style.preset_name(ShoreKind::Landmass), Some("Inked"));
    let picked = ShoreStyle::picked(ShoreKind::Landmass, "Inked").unwrap();
    assert!(picked.same_look(&style));
    assert_eq!(ShoreStyle::picked(ShoreKind::Lake, "Inked"), None);
}
