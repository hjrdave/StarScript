//! The Falloff of a Shore style's Inner shade and Outer glow (issue 859, ADR 0023).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use starscript_core::{CLASSIC_GLOW_FALLOFF, ShoreGlow, ShoreKind, ShoreStyle, falloff_strength};

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-12
}

#[test]
fn a_falloff_of_zero_is_linear() {
    for i in 0..=20 {
        let t = f64::from(i) / 20.0;
        assert!(close(falloff_strength(0.0, t), 1.0 - t), "at {t}");
    }
}

#[test]
fn the_classic_glow_falloff_is_the_fade_the_glow_was_drawn_with() {
    for i in 0..=20 {
        let t = f64::from(i) / 20.0;
        assert!(
            close(
                falloff_strength(CLASSIC_GLOW_FALLOFF, t),
                (1.0 - t).powf(1.5)
            ),
            "at {t}"
        );
    }
}

#[test]
fn every_falloff_runs_from_full_at_the_coast_to_nothing_and_never_rises() {
    for f in 0..=10 {
        let falloff = f64::from(f) / 10.0;
        assert!(close(falloff_strength(falloff, 0.0), 1.0));
        assert!(close(falloff_strength(falloff, 1.0), 0.0));
        let mut last = 1.0;
        for i in 1..=100 {
            let strength = falloff_strength(falloff, f64::from(i) / 100.0);
            assert!(strength <= last + 1e-12, "falloff {falloff} rises at {i}%");
            last = strength;
        }
    }
}

#[test]
fn a_soft_falloff_is_slow_at_the_coast_and_has_no_edge() {
    // Over the first 5%, the soft fade loses far less than the linear one.
    assert!(1.0 - falloff_strength(1.0, 0.05) < 0.5 * 0.05);
    // And it reaches its far edge flat, so the edge doesn't show.
    assert!(falloff_strength(1.0, 0.95) < 1e-3);
}

#[test]
fn out_of_range_values_are_clamped() {
    assert!(close(
        falloff_strength(-1.0, 0.3),
        falloff_strength(0.0, 0.3)
    ));
    assert!(close(
        falloff_strength(2.0, 0.3),
        falloff_strength(1.0, 0.3)
    ));
    assert!(close(falloff_strength(0.5, -0.2), 1.0));
    assert!(close(falloff_strength(0.5, 1.5), 0.0));
}

/// A Landmass style with an Outer glow, and both Falloffs at the look from before they existed.
fn glowing() -> ShoreStyle {
    ShoreStyle {
        glow: ShoreGlow {
            width: 26.0,
            ..ShoreGlow::default()
        },
        ..ShoreStyle::landmass_waves()
    }
}

#[test]
fn a_falloff_survives_a_round_trip() {
    let mut style = glowing();
    style.shading.falloff = 0.7;
    style.glow.falloff = 0.9;
    let json = serde_json::to_value(&style).unwrap();
    assert_eq!(json["shading"]["falloff"], 0.7);
    assert_eq!(json["glow"]["falloff"], 0.9);
    let back: ShoreStyle = serde_json::from_value(json).unwrap();
    assert_eq!(back, style);
}

#[test]
fn the_falloff_is_left_out_of_the_file_at_the_old_look() {
    let json = serde_json::to_value(glowing()).unwrap();
    assert!(json["shading"].get("falloff").is_none());
    assert!(json["glow"].get("falloff").is_none());
}

#[test]
fn a_style_saved_before_the_falloff_reads_the_old_look() {
    let mut json = serde_json::to_value(glowing()).unwrap();
    json["shading"].as_object_mut().unwrap().remove("falloff");
    json["glow"].as_object_mut().unwrap().remove("falloff");
    let style: ShoreStyle = serde_json::from_value(json).unwrap();
    assert_eq!(style.shading.falloff, 0.0);
    assert_eq!(style.glow.falloff, CLASSIC_GLOW_FALLOFF);
    assert_eq!(style, glowing());

    // A file with no glow at all reads the default one, Falloff included.
    let mut json = serde_json::to_value(ShoreStyle::landmass_default()).unwrap();
    json.as_object_mut().unwrap().remove("glow");
    let style: ShoreStyle = serde_json::from_value(json).unwrap();
    assert_eq!(style.glow.falloff, CLASSIC_GLOW_FALLOFF);
}

#[test]
fn a_changed_falloff_is_no_longer_its_preset() {
    for kind in [ShoreKind::Landmass, ShoreKind::Lake] {
        for (name, preset) in ShoreStyle::presets(kind) {
            let picked = ShoreStyle::picked(kind, name).unwrap();
            assert_eq!(picked.preset_name(kind), Some(name));

            let mut shaded = ShoreStyle::picked(kind, name).unwrap();
            shaded.shading.falloff = 1.0;
            assert!(!shaded.same_look(&preset));
            assert_eq!(shaded.preset_name(kind), None, "{name}");
            assert!(shaded.changed_from_preset(kind).is_some());

            let mut glowing = ShoreStyle::picked(kind, name).unwrap();
            glowing.glow.falloff = 1.0;
            assert_eq!(glowing.preset_name(kind), None, "{name}");
        }
    }
}

#[test]
fn a_falloff_outside_zero_to_one_is_refused() {
    let mut style = ShoreStyle::landmass_default();
    style.shading.falloff = 1.5;
    assert!(style.problem().unwrap().contains("shading falloff"));
    let mut style = ShoreStyle::landmass_default();
    style.glow.falloff = f64::NAN;
    assert!(style.problem().unwrap().contains("glow falloff"));
    let mut style = ShoreStyle::landmass_default();
    style.glow.falloff = 1.0;
    style.shading.falloff = 0.0;
    assert_eq!(style.problem(), None);
}
