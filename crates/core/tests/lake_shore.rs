//! The Lake Shore preset: light at the shore, darker toward the deep middle (issue 753).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use starscript_core::{Color, Lake, MapDefaults, ShoreKind, ShoreStyle};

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
fn a_new_lake_is_lighter_at_its_shore_than_in_its_middle() {
    let style = ShoreStyle::lake_default();
    let middle = Lake::DEFAULT_FILL;
    let shore = over(style.shading.color, middle);
    assert!(
        lightness(shore) > lightness(middle) + 30.0,
        "shore {shore:?} should be clearly lighter than the middle {middle:?}"
    );
}

#[test]
fn the_lake_default_has_the_new_values() {
    let style = ShoreStyle::lake_default();
    assert_eq!(Lake::DEFAULT_FILL, Color::rgb(0x3f, 0x7a, 0xa3));
    assert_eq!(style.shading.width, 24.0);
    assert_eq!(style.shading.color, Color::rgba(0xa8, 0xd8, 0xea, 0xb0));
    assert_eq!(style.outline.width, 1.0);
    assert_eq!(style.ripples.count, 0);
    assert_eq!(style.problem(), None);
    assert_eq!(MapDefaults::default().lake_shore, style);
}

#[test]
fn the_shading_reaches_far_enough_to_read_as_depth() {
    // A narrow band reads as an edge, not as shallow water.
    assert!(ShoreStyle::lake_default().shading.width >= 20.0);
}

#[test]
fn the_old_lake_default_still_reads_as_a_preset() {
    // Maps saved before issue 753 keep the old Lake default in their file.
    let mut old = ShoreStyle::lake_default();
    old.shading.width = 8.0;
    old.shading.color = Color::rgba(0x2a, 0x5a, 0x7a, 0x60);
    assert_eq!(old, ShoreStyle::lake_classic());
    assert_eq!(old.preset_name(ShoreKind::Lake), Some("Classic"));
    assert_eq!(
        ShoreStyle::lake_default().preset_name(ShoreKind::Lake),
        Some("Default")
    );
}

#[test]
fn a_map_saved_with_the_old_default_keeps_it() {
    let mut defaults = serde_json::to_value(MapDefaults::default()).unwrap();
    defaults["lake_shore"] = serde_json::to_value(ShoreStyle::lake_classic()).unwrap();
    let read: MapDefaults = serde_json::from_value(defaults).unwrap();
    assert_eq!(read.lake_shore, ShoreStyle::lake_classic());
}

#[test]
fn the_lake_presets_list_default_first_then_classic() {
    let names: Vec<_> = ShoreStyle::presets(ShoreKind::Lake)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names, ["Default", "Classic"]);
    let picked = ShoreStyle::picked(ShoreKind::Lake, "Classic").unwrap();
    assert_eq!(picked.preset.as_deref(), Some("Classic"));
    assert!(picked.same_look(&ShoreStyle::lake_classic()));
}
