//! The glow and water lines of a Shore style (ADR 0016).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use starscript_core::file::MapFile;
use starscript_core::{
    Canvas, Color, Command, CommandError, DistanceUnit, Id, Map, MapDefaults, MultiPolygon,
    Polygon, Scale, ShoreGlow, ShoreKind, ShoreLines, ShoreStyle,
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

fn shore_json(style: &ShoreStyle) -> serde_json::Value {
    serde_json::to_value(style).unwrap()
}

#[test]
fn the_existing_styles_have_neither_glow_nor_lines() {
    for style in [
        ShoreStyle::landmass_waves(),
        ShoreStyle::lake_deep(),
        ShoreStyle::lake_classic(),
        ShoreStyle::plain(),
    ] {
        assert_eq!(style.glow.width, 0.0);
        assert_eq!(style.lines.length, 0.0);
    }
}

#[test]
fn the_inked_preset_has_both_and_is_valid() {
    let style = ShoreStyle::inked();
    assert!(style.glow.width > 0.0 && style.lines.length > 0.0);
    assert_eq!(style.ripples.count, 0);
    assert_eq!(style.problem(), None);
}

#[test]
fn an_off_glow_and_off_lines_are_left_out_of_the_file() {
    let json = shore_json(&ShoreStyle::landmass_waves());
    assert!(json.get("glow").is_none() && json.get("lines").is_none());
    let json = shore_json(&ShoreStyle::inked());
    assert!(json.get("glow").is_some() && json.get("lines").is_some());
    let back: ShoreStyle = serde_json::from_value(json).unwrap();
    assert_eq!(back, ShoreStyle::inked());
}

#[test]
fn a_shore_style_from_before_glow_and_lines_reads_as_having_neither() {
    let mut json = shore_json(&ShoreStyle::landmass_waves());
    json.as_object_mut().unwrap().remove("glow");
    let style: ShoreStyle = serde_json::from_value(json).unwrap();
    assert_eq!(style, ShoreStyle::landmass_waves());
}

#[test]
fn out_of_range_glow_and_lines_are_problems() {
    let with = |change: &dyn Fn(&mut ShoreStyle)| {
        let mut style = ShoreStyle::inked();
        change(&mut style);
        style.problem()
    };
    assert!(with(&|s| s.glow.width = -1.0).is_some());
    assert!(with(&|s| s.glow.width = 9_999.0).is_some());
    assert!(with(&|s| s.glow.width = f64::NAN).is_some());
    assert!(with(&|s| s.lines.length = -1.0).is_some());
    assert!(with(&|s| s.lines.length = 9_999.0).is_some());
    assert!(with(&|s| s.lines.spacing = 0.0).is_some());
    assert!(with(&|s| s.lines.spacing = 0.5).is_some());
    assert!(with(&|s| s.lines.spacing = f64::INFINITY).is_some());
    assert!(with(&|s| s.lines.width = -0.1).is_some());
    assert!(with(&|s| s.lines.width = 99.0).is_some());
    assert_eq!(with(&|s| s.glow.width = 0.0), None);
    assert_eq!(with(&|s| s.lines.length = 0.0), None);
}

#[test]
fn a_landmass_can_take_the_inked_look_and_undo_it() {
    let (mut map, land) = map_with_land();
    let inverses = map
        .execute(&Command::SetShore {
            ids: vec![land],
            shore: Some(ShoreStyle::inked()),
        })
        .unwrap();
    assert_eq!(map.shore(land), Some(&ShoreStyle::inked()));
    map.revert(inverses);
    assert_eq!(map.shore(land), Some(&ShoreStyle::landmass_default()));
}

#[test]
fn an_invalid_glow_is_refused_by_the_command() {
    let (mut map, land) = map_with_land();
    let mut bad = ShoreStyle::inked();
    bad.lines.spacing = 0.1;
    let result = map.execute(&Command::SetShore {
        ids: vec![land],
        shore: Some(bad.clone()),
    });
    assert!(matches!(result, Err(CommandError::InvalidShore(_))));
    let result = map.execute(&Command::SetDefaultShore {
        kind: ShoreKind::Landmass,
        shore: bad,
    });
    assert!(matches!(result, Err(CommandError::InvalidShore(_))));
}

#[test]
fn the_map_wide_default_and_a_landmass_override_survive_the_file() {
    let (mut map, land) = map_with_land();
    let own = ShoreStyle {
        glow: ShoreGlow {
            width: 12.0,
            color: Color::rgba(1, 2, 3, 4),
            falloff: 0.6,
        },
        lines: ShoreLines {
            spacing: 7.0,
            length: 30.0,
            width: 1.5,
            color: Color::rgba(9, 8, 7, 6),
            taper: 0.8,
            variation: 0.4,
            length_spread: 0.6,
            seed: 11,
            hug: 0.0,
            wobble: 0.0,
        },
        ..ShoreStyle::landmass_default()
    };
    map.execute(&Command::SetShore {
        ids: vec![land],
        shore: Some(own.clone()),
    })
    .unwrap();
    map.execute(&Command::SetDefaultShore {
        kind: ShoreKind::Lake,
        shore: ShoreStyle::inked(),
    })
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("map.ssmap");
    MapFile::create(&path, &map, None).unwrap();
    let (_, reopened) = MapFile::open(&path).unwrap();
    assert_eq!(reopened.shore(land), Some(&own));
    assert_eq!(
        reopened.defaults().shore_for(ShoreKind::Lake),
        &ShoreStyle::inked()
    );
}

#[test]
fn every_preset_is_valid_and_named_once_and_lakes_have_no_water_lines() {
    for kind in [ShoreKind::Landmass, ShoreKind::Lake] {
        let presets = ShoreStyle::presets(kind);
        assert!(!presets.is_empty());
        for (i, (name, style)) in presets.iter().enumerate() {
            assert_eq!(style.problem(), None, "{name}");
            let picked = ShoreStyle::picked(kind, name).unwrap();
            assert_eq!(picked.preset_name(kind), Some(*name));
            assert!(presets[..i].iter().all(|(n, s)| n != name && s != style));
        }
    }
    assert!(
        ShoreStyle::presets(ShoreKind::Lake)
            .iter()
            .all(|(_, s)| s.lines.length == 0.0)
    );
    let names: Vec<_> = ShoreStyle::presets(ShoreKind::Landmass)
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    assert_eq!(names, ["Waves", "Inked"]);
}

#[test]
fn the_landmass_default_is_the_inked_preset_picked() {
    let kind = ShoreKind::Landmass;
    let style = ShoreStyle::landmass_default();
    assert!(style.same_look(&ShoreStyle::inked()));
    assert_eq!(style, ShoreStyle::picked(kind, "Inked").unwrap());
    assert_eq!(style.preset_name(kind), Some("Inked"));
    assert_eq!(style.changed_from_preset(kind), None);
    assert_eq!(Map::new(square_canvas()).defaults().shore, style);
}

fn square_canvas() -> Canvas {
    Canvas::new(400, 400, Scale::new(1.0, DistanceUnit::Miles))
}

#[test]
fn the_gradient_look_is_valid_and_no_longer_a_preset() {
    let style = ShoreStyle::landmass_gradient();
    // A wide soft inner shade and a wide soft dark glow; no ripples, water lines or marks.
    assert!((25.0..=35.0).contains(&style.shading.width));
    assert!((30.0..=40.0).contains(&style.glow.width));
    assert!(style.shading.falloff > 0.5 && style.glow.falloff > 0.5);
    assert!((1.0..=1.5).contains(&style.outline.width));
    assert_eq!(style.ripples.count, 0);
    assert_eq!(style.lines.length, 0.0);
    assert_eq!(style.waves.density, 0.0);
    assert_eq!(style.problem(), None);
    assert_eq!(style.preset_name(ShoreKind::Landmass), None);
    assert_eq!(ShoreStyle::picked(ShoreKind::Landmass, "Gradient"), None);
}

#[test]
fn map_defaults_saved_without_a_landmass_shore_read_the_gradient_look() {
    let mut json = serde_json::to_value(Map::new(square_canvas()).defaults()).unwrap();
    json.as_object_mut().unwrap().remove("shore");
    let defaults: MapDefaults = serde_json::from_value(json).unwrap();
    assert_eq!(defaults.shore, ShoreStyle::landmass_gradient());
}

#[test]
fn a_landmass_style_saved_as_classic_reads_as_waves() {
    let kind = ShoreKind::Landmass;
    let mut saved = ShoreStyle::landmass_waves();
    saved.preset = Some("Classic".into());
    assert_eq!(saved.preset_name(kind), Some("Waves"));
    assert_eq!(saved.last_preset(kind), Some("Waves"));
    assert_eq!(saved.changed_from_preset(kind), None);
    let picked = ShoreStyle::picked(kind, "Classic").unwrap();
    assert_eq!(picked.preset.as_deref(), Some("Waves"));
    assert!(picked.same_look(&ShoreStyle::landmass_waves()));
    // Edited, it is changed from Waves, and going back gives Waves by its new name.
    saved.outline.width += 1.0;
    assert_eq!(saved.preset_name(kind), None);
    assert_eq!(saved.changed_from_preset(kind), Some(picked));
    // A Lake's "Classic" keeps its name.
    let mut lake = ShoreStyle::lake_classic();
    lake.preset = Some("Classic".into());
    assert_eq!(lake.last_preset(ShoreKind::Lake), Some("Classic"));
    assert_eq!(lake.preset_name(ShoreKind::Lake), Some("Classic"));
}

#[test]
fn a_style_from_a_dropped_preset_keeps_its_name_and_look() {
    let kind = ShoreKind::Landmass;
    let mut style = ShoreStyle::landmass_gradient();
    style.preset = Some("Gradient".into());
    assert_eq!(style.preset_name(kind), None);
    assert_eq!(style.last_preset(kind), Some("Gradient"));
    assert_eq!(style.changed_from_preset(kind), None);
    let back: ShoreStyle = serde_json::from_value(shore_json(&style)).unwrap();
    assert_eq!(back, style);
    // A preset name that no longer looks like its preset falls back to the one it looks like.
    let mut named_inked = ShoreStyle::landmass_waves();
    named_inked.preset = Some("Inked".into());
    assert_eq!(named_inked.preset_name(kind), Some("Waves"));
}

#[test]
fn a_style_matching_no_preset_has_no_name() {
    let mut style = ShoreStyle::inked();
    assert_eq!(style.preset_name(ShoreKind::Landmass), Some("Inked"));
    assert_eq!(style.preset_name(ShoreKind::Lake), None);
    style.outline.width += 1.0;
    assert_eq!(style.preset_name(ShoreKind::Landmass), None);
}
