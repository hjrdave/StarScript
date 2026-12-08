//! The Lake Shore presets: the flat default (issue 947), and Deep, light at the shore and
//! darker toward the middle (issue 753).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use starscript_core::{
    Canvas, Color, Command, DistanceUnit, Id, Lake, Map, MapDefaults, MultiPolygon, Node, Polygon,
    River, RiverPoint, Scale, ShoreKind, ShoreStyle,
};

/// How light a colour looks, from its channels weighted as the eye sees them.
fn lightness(color: Color) -> f64 {
    0.299 * f64::from(color.r) + 0.587 * f64::from(color.g) + 0.114 * f64::from(color.b)
}

/// `top` over `bottom`, by `top`'s alpha.
fn over(top: Color, bottom: Color) -> Color {
    let a = f64::from(top.a) / 255.0;
    let mix = |t: u8, b: u8| (f64::from(t) * a + f64::from(b) * (1.0 - a)).round() as u8;
    Color::rgb(
        mix(top.r, bottom.r),
        mix(top.g, bottom.g),
        mix(top.b, bottom.b),
    )
}

#[test]
fn a_deep_lake_is_lighter_at_its_shore_than_in_its_middle() {
    let style = ShoreStyle::lake_deep();
    let middle = Lake::DEEP_FILL;
    let shore = over(style.shading.color, middle);
    assert!(
        lightness(shore) > lightness(middle) + 30.0,
        "shore {shore:?} should be clearly lighter than the middle {middle:?}"
    );
}

#[test]
fn the_lake_default_is_flat_with_a_thin_outline_and_a_shadow_on_the_land() {
    let style = ShoreStyle::lake_default();
    assert_eq!(Lake::DEFAULT_FILL, Color::rgba(171, 196, 191, 0xf0));
    assert_eq!(style.outline.color, Color::rgb(104, 122, 116));
    assert!((1.0..=1.2).contains(&style.outline.width));
    // A narrow dark edge inside, not a band that reads as depth.
    assert!((2.0..=3.0).contains(&style.shading.width));
    assert!(lightness(style.shading.color) < lightness(Lake::DEFAULT_FILL));
    // A soft brown shadow over the land.
    assert_eq!(
        Color::rgb(style.glow.color.r, style.glow.color.g, style.glow.color.b),
        Color::rgb(150, 112, 70)
    );
    assert!((10.0..=14.0).contains(&style.glow.width));
    assert_eq!(style.ripples.count, 0);
    assert_eq!(style.lines, ShoreStyle::lake_deep().lines);
    assert_eq!(style.waves, ShoreStyle::lake_deep().waves);
    assert_eq!(style.problem(), None);
    assert_eq!(MapDefaults::default().lake_shore, style);
}

#[test]
fn the_deep_preset_has_the_issue_753_values() {
    let style = ShoreStyle::lake_deep();
    assert_eq!(Lake::DEEP_FILL, Color::rgb(0x3f, 0x7a, 0xa3));
    assert_eq!(style.shading.width, 24.0);
    assert_eq!(style.shading.color, Color::rgba(0xa8, 0xd8, 0xea, 0xb0));
    assert_eq!(style.outline.width, 1.0);
    assert_eq!(style.outline.color, Color::rgb(0x3a, 0x6a, 0x8a));
    assert_eq!(style.glow.width, 0.0);
    assert_eq!(style.ripples.count, 0);
    assert_eq!(style.problem(), None);
    // A narrow band reads as an edge, not as shallow water.
    assert!(style.shading.width >= 20.0);
}

#[test]
fn a_map_saved_without_a_lake_default_reads_as_deep() {
    let mut defaults = serde_json::to_value(MapDefaults::default()).unwrap();
    defaults.as_object_mut().unwrap().remove("lake_shore");
    let read: MapDefaults = serde_json::from_value(defaults).unwrap();
    assert_eq!(read.lake_shore, ShoreStyle::lake_deep());
    assert_eq!(read.lake_shore.preset_name(ShoreKind::Lake), Some("Deep"));
}

#[test]
fn a_lake_saved_without_a_fill_keeps_the_deep_water() {
    let lake: Lake = serde_json::from_str("{}").unwrap();
    assert_eq!(lake.fill, Lake::DEEP_FILL);
    assert_eq!(Lake::default().fill, Lake::DEFAULT_FILL);
}

/// The fill of a Lake created in `map` without one of its own.
fn new_lake_fill(mut map: Map) -> Color {
    let id = Id::new();
    let square = Polygon {
        exterior: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]],
        holes: Vec::new(),
    };
    map.execute(&Command::CreateLake {
        id,
        parent: None,
        index: None,
        geometry: MultiPolygon(vec![square]),
        fill: None,
    })
    .unwrap();
    match map.node(id) {
        Some(Node::Object(object)) => object.kind.fill().unwrap(),
        _ => panic!("no Lake"),
    }
}

fn map() -> Map {
    Map::new(Canvas::new(100, 100, Scale::new(1.0, DistanceUnit::Miles)))
}

#[test]
fn a_lake_painted_in_a_new_map_takes_the_flat_fill() {
    assert_eq!(MapDefaults::default().lake_fill, Lake::DEFAULT_FILL);
    assert_eq!(new_lake_fill(map()), Lake::DEFAULT_FILL);
}

#[test]
fn a_lake_painted_in_a_map_saved_before_the_lake_fill_matches_its_deep_lakes() {
    let mut defaults = serde_json::to_value(MapDefaults::default()).unwrap();
    assert!(
        defaults
            .as_object_mut()
            .unwrap()
            .remove("lake_fill")
            .is_some()
    );
    let read: MapDefaults = serde_json::from_value(defaults).unwrap();
    assert_eq!(read.lake_fill, Lake::DEEP_FILL);
    // Deep is the value a file without one reads as, so it is left out on save.
    let saved = serde_json::to_value(&read).unwrap();
    assert!(saved.get("lake_fill").is_none());
    let mut view = map().view();
    view.defaults = read;
    assert_eq!(
        new_lake_fill(Map::from_view(view).unwrap()),
        Lake::DEEP_FILL
    );
}

#[test]
fn a_new_river_keeps_the_deep_water() {
    let river = River::new(vec![
        RiverPoint {
            position: [0.0, 0.0],
            width: 4.0,
            straight: false,
        },
        RiverPoint {
            position: [50.0, 0.0],
            width: 8.0,
            straight: false,
        },
    ]);
    assert_eq!(river.fill(), Lake::DEEP_FILL);
}

#[test]
fn the_old_lake_defaults_still_read_as_presets() {
    // Maps saved before issue 753 keep the old Lake default in their file.
    let mut old = ShoreStyle::lake_deep();
    old.shading.width = 8.0;
    old.shading.color = Color::rgba(0x2a, 0x5a, 0x7a, 0x60);
    assert_eq!(old, ShoreStyle::lake_classic());
    assert_eq!(old.preset_name(ShoreKind::Lake), Some("Classic"));
    assert_eq!(
        ShoreStyle::lake_deep().preset_name(ShoreKind::Lake),
        Some("Deep")
    );
    assert_eq!(
        ShoreStyle::lake_default().preset_name(ShoreKind::Lake),
        Some("Default")
    );
}

#[test]
fn a_lake_style_saved_as_default_before_issue_947_reads_as_deep() {
    // Until issue 947 the Lake "Default" preset was the look now called Deep.
    let saved = ShoreStyle {
        preset: Some("Default".to_owned()),
        ..ShoreStyle::lake_deep()
    };
    assert_eq!(saved.last_preset(ShoreKind::Lake), Some("Deep"));
    assert_eq!(saved.preset_name(ShoreKind::Lake), Some("Deep"));
    // Not changed from its preset, so nothing offers a reset to the flat look.
    assert_eq!(saved.changed_from_preset(ShoreKind::Lake), None);
    // A Default that looks like the flat look is still Default.
    let flat = ShoreStyle::picked(ShoreKind::Lake, "Default").unwrap();
    assert_eq!(flat.last_preset(ShoreKind::Lake), Some("Default"));
    assert_eq!(flat.changed_from_preset(ShoreKind::Lake), None);
}

#[test]
fn a_map_saved_with_an_old_default_keeps_it() {
    for old in [ShoreStyle::lake_classic(), ShoreStyle::lake_deep()] {
        let mut defaults = serde_json::to_value(MapDefaults::default()).unwrap();
        defaults["lake_shore"] = serde_json::to_value(&old).unwrap();
        let read: MapDefaults = serde_json::from_value(defaults).unwrap();
        assert_eq!(read.lake_shore, old);
    }
}

#[test]
fn the_lake_presets_list_default_then_deep_then_classic() {
    let names: Vec<_> = ShoreStyle::presets(ShoreKind::Lake)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names, ["Default", "Deep", "Classic"]);
    for (name, style) in [
        ("Deep", ShoreStyle::lake_deep()),
        ("Classic", ShoreStyle::lake_classic()),
    ] {
        let picked = ShoreStyle::picked(ShoreKind::Lake, name).unwrap();
        assert_eq!(picked.preset.as_deref(), Some(name));
        assert!(picked.same_look(&style));
    }
}
