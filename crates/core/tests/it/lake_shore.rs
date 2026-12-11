//! The Lake Shore preset: the flat default (issue 947), the only Lake preset, called Classic
//! (issue 970).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use starscript_core::{
    Canvas, Color, Command, DistanceUnit, Id, Lake, Map, MapDefaults, MultiPolygon, Node, Polygon,
    River, RiverPoint, Scale, ShoreKind, ShoreLines, ShoreStyle, ShoreWaves,
};

/// How light a color looks, from its channels weighted as the eye sees them.
fn lightness(color: Color) -> f64 {
    0.299 * f64::from(color.r) + 0.587 * f64::from(color.g) + 0.114 * f64::from(color.b)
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
    assert_eq!(style.lines, ShoreLines::default());
    assert_eq!(style.waves, ShoreWaves::default());
    assert_eq!(style.problem(), None);
    assert_eq!(MapDefaults::default().lake_shore, style);
}

#[test]
fn a_map_saved_without_a_lake_default_reads_as_classic() {
    let mut defaults = serde_json::to_value(MapDefaults::default()).unwrap();
    defaults.as_object_mut().unwrap().remove("lake_shore");
    let read: MapDefaults = serde_json::from_value(defaults).unwrap();
    assert_eq!(read.lake_shore, ShoreStyle::lake_default());
    assert_eq!(
        read.lake_shore.preset_name(ShoreKind::Lake),
        Some("Classic")
    );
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
fn classic_is_the_only_lake_preset() {
    let presets = ShoreStyle::presets(ShoreKind::Lake);
    let names: Vec<_> = presets.iter().map(|(name, _)| *name).collect();
    assert_eq!(names, ["Classic"]);
    assert_eq!(presets[0].1, ShoreStyle::lake_default());
    assert_eq!(
        ShoreStyle::lake_default().preset_name(ShoreKind::Lake),
        Some("Classic")
    );
    let picked = ShoreStyle::picked(ShoreKind::Lake, "Classic").unwrap();
    assert_eq!(picked.preset.as_deref(), Some("Classic"));
    assert!(picked.same_look(&ShoreStyle::lake_default()));
    assert_eq!(picked.changed_from_preset(ShoreKind::Lake), None);
    for gone in ["Default", "Deep"] {
        assert_eq!(ShoreStyle::picked(ShoreKind::Lake, gone), None, "{gone}");
    }
}
