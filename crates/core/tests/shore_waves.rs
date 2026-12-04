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
        ShoreStyle::landmass_default(),
        ShoreStyle::lake_default(),
        ShoreStyle::plain(),
        ShoreStyle::soft_glow(),
    ] {
        assert_eq!(style.waves.density, 0.0);
        assert!(shore_json(&style).get("waves").is_none());
    }
}

#[test]
fn a_style_from_before_waves_reads_with_none() {
    let mut old = shore_json(&ShoreStyle::hand_drawn());
    assert!(old.as_object_mut().unwrap().remove("waves").is_some());
    let style: ShoreStyle = serde_json::from_value(old).unwrap();
    assert_eq!(style.waves, ShoreWaves::default());
}

#[test]
fn the_hand_drawn_preset_has_the_look_and_is_valid() {
    let style = ShoreStyle::hand_drawn();
    assert_eq!(style.problem(), None);
    // Pen hatching (issue 861): a thin dark outline and many thin, short, uneven water lines
    // close together that taper, with no ripples.
    assert!((1.0..=1.5).contains(&style.outline.width));
    assert_eq!(style.ripples.count, 0);
    let lines = style.lines;
    assert!(lines.width <= 1.0 && lines.width <= style.outline.width);
    assert!((3.0..=5.0).contains(&lines.spacing));
    assert!(lines.taper > 0.0 && lines.taper < 1.0);
    assert!(lines.variation > 0.0 && lines.length_spread > 0.0);
    assert!(lines.color.a >= 0xc0, "dark ink");
    // A narrow faint teal glow on the water and a soft warm shade on the land.
    assert!((6.0..=10.0).contains(&style.glow.width));
    assert!(style.glow.color.g > style.glow.color.r && style.glow.color.a < 0xc0);
    assert!((12.0..=20.0).contains(&style.shading.width));
    assert!(style.shading.color.r > style.shading.color.b);
    assert_eq!(style.waves.density, 0.0, "no wave marks");
    assert_ne!(style.waves.color, ShoreWaves::default().color);
    // It is offered for Landmasses after Soft glow (Inked follows it), not for Lakes, and Soft glow is unchanged.
    let names: Vec<_> = ShoreStyle::presets(ShoreKind::Landmass)
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    assert_eq!(
        names,
        [
            "Default",
            "Gradient",
            "Classic",
            "Soft glow",
            "Hand drawn",
            "Inked"
        ]
    );
    assert_eq!(style.preset_name(ShoreKind::Landmass), Some("Hand drawn"));
    let picked = ShoreStyle::picked(ShoreKind::Landmass, "Hand drawn").unwrap();
    assert!(picked.same_look(&style));
    assert_eq!(picked.preset_name(ShoreKind::Landmass), Some("Hand drawn"));
    assert_eq!(ShoreStyle::picked(ShoreKind::Lake, "Hand drawn"), None);
    assert_eq!(ShoreStyle::soft_glow().waves, ShoreWaves::default());
    assert_eq!(ShoreStyle::soft_glow().lines.length, 44.0);
}

#[test]
fn waves_round_trip_through_json_and_the_file() {
    let mut style = ShoreStyle::hand_drawn();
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
        let mut style = ShoreStyle::hand_drawn();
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
    let mut bad = ShoreStyle::hand_drawn();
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
    // A firm dark outline, heavier than Hand drawn's, and no ripples or wave marks.
    assert!(style.outline.width > ShoreStyle::hand_drawn().outline.width);
    assert!(style.outline.color.r < 0x50 && style.outline.color.r > style.outline.color.b);
    assert_eq!(style.ripples.count, 0);
    assert_eq!(style.waves.density, 0.0);
    // A strong, wide brown shade on the land.
    assert!((25.0..=35.0).contains(&style.shading.width));
    assert!(style.shading.color.r > style.shading.color.b && style.shading.color.a >= 0x70);
    // A wide pale mint glow on the water.
    let glow = style.glow;
    assert!((25.0..=40.0).contains(&glow.width));
    assert!(glow.color.g > glow.color.r && glow.color.g > glow.color.b);
    assert!(glow.color.r > 0x70, "pale, not deep teal");
    // Thick, short, well-spaced dark hatching, heavier than the outline and than Hand drawn's.
    let lines = style.lines;
    assert!((15.0..=35.0).contains(&lines.length) && (6.0..=12.0).contains(&lines.spacing));
    assert!(lines.width > style.outline.width);
    assert!(lines.spacing > 2.0 * ShoreStyle::hand_drawn().lines.spacing);
    assert!(lines.taper < ShoreStyle::hand_drawn().lines.taper);
    assert!(lines.variation > 0.0 && lines.length_spread > 0.0);
    assert!(lines.color.a >= 0xc0, "dark ink");
    // Offered for Landmasses only, and it reads back as itself.
    assert_eq!(style.preset_name(ShoreKind::Landmass), Some("Inked"));
    let picked = ShoreStyle::picked(ShoreKind::Landmass, "Inked").unwrap();
    assert!(picked.same_look(&style));
    assert_eq!(ShoreStyle::picked(ShoreKind::Lake, "Inked"), None);
}
