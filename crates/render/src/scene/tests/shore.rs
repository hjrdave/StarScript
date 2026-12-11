use super::*;
use crate::scene::shore::{HAND_SLICES, INK_LEVELS, LINE_FADE, faded, hand_strength, hand_width};
use crate::shore_rings::{GLOW_BANDS, glow_rings, shading_rings};

#[test]
fn editing_a_landmass_redraws_only_it() {
    let (mut map, lands) = map_with_land();
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let before = scene.content(&map, &mut roughness);
    map.execute(&Command::Translate {
        ids: vec![lands[1]],
        offset: [30.0, 20.0],
    })
    .unwrap();
    let after = scene.content(&map, &mut roughness);
    let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
    assert_same_content(&after, &fresh);
    // The others' paths are the very ones built before; the moved one's are new.
    let shared = |id: Id| {
        let own = |content: &Content| {
            content
                .groups()
                .iter()
                .filter(|g| g.object.is_some_and(|o| o.id == id) && !g.effect)
                .map(|g| g.shapes[0].path.clone())
                .collect::<Vec<_>>()
        };
        own(&before)
            .iter()
            .zip(own(&after))
            .all(|(x, y)| Arc::ptr_eq(x, &y))
    };
    assert!(shared(lands[0]) && shared(lands[2]));
    assert!(!shared(lands[1]));
}

/// A Shore change leaves every outline alone, so each Landmass draws its fill and coast
/// from the very paths it had: the tessellation cache then sees them unchanged without
/// walking their points (#692).
#[test]
fn a_shore_change_keeps_every_outlines_paths() {
    let (mut map, lands) = map_with_land();
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let paths = |content: &Content| {
        content
            .groups()
            .iter()
            .filter(|g| g.object.is_some_and(|o| lands.contains(&o.id)) && !g.effect)
            .flat_map(|g| g.shapes.iter().map(|shape| shape.path.clone()))
            .collect::<Vec<_>>()
    };
    let before = paths(&scene.content(&map, &mut roughness));
    let mut shore = map.shore(lands[0]).unwrap().clone();
    shore.outline.width += 1.5;
    map.execute(&Command::SetDefaultShore {
        kind: starscript_core::ShoreKind::Landmass,
        shore,
    })
    .unwrap();
    let content = scene.content(&map, &mut roughness);
    let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
    assert_same_content(&content, &fresh);
    let after = paths(&content);
    assert_eq!(before.len(), after.len());
    assert!(before.len() >= 2 * lands.len(), "a fill and a coast each");
    assert!(before.iter().zip(&after).all(|(a, b)| Arc::ptr_eq(a, b)));
}

#[test]
fn a_deleted_object_forgets_its_outline_paths() {
    let (mut map, lands) = map_with_land();
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    scene.content(&map, &mut roughness);
    assert!(scene.outline_paths.contains_key(&lands[1]));
    map.execute(&Command::Delete {
        ids: vec![lands[1]],
    })
    .unwrap();
    scene.invalidate();
    scene.content(&map, &mut roughness);
    assert!(!scene.outline_paths.contains_key(&lands[1]));
    assert_eq!(scene.outline_paths.len(), lands.len() - 1);
}

#[test]
fn a_landmass_fill_carries_its_style_and_nothing_else_does() {
    let (mut map, lands) = map_with_land();
    let style = starscript_core::FillStyle {
        grain: Some(starscript_core::Grain {
            amount: 0.3,
            size: 2.5,
        }),
        mottle: Some(starscript_core::Mottle::DEFAULT),
        texture: None,
    };
    map.execute(&Command::SetFillStyle {
        ids: vec![lands[1]],
        style: Some(style.clone()),
    })
    .unwrap();
    let mut scene = MapScene::new(Fonts::bundled());
    let content = scene.content(&map, &mut RoughnessCache::new());
    let styles = |id: Id| -> Vec<starscript_core::FillStyle> {
        content
            .groups()
            .iter()
            .filter(|g| g.object.is_some_and(|o| o.id == id))
            .flat_map(|g| g.shapes.iter().map(|shape| shape.style.clone()))
            .collect()
    };
    let styled = styles(lands[1]);
    // Its fill has the style; its outline and shore effects do not.
    assert!(styled.contains(&style));
    assert!(styled.contains(&starscript_core::FillStyle::FLAT));
    assert!(styles(lands[0]).iter().all(|s| s.is_flat()));
    // Switching back to flat draws the same as a Map that never had a style.
    map.execute(&Command::SetFillStyle {
        ids: vec![lands[1]],
        style: Some(starscript_core::FillStyle::FLAT),
    })
    .unwrap();
    let flat = scene.content(&map, &mut RoughnessCache::new());
    assert!(
        flat.groups()
            .iter()
            .flat_map(|g| &g.shapes)
            .all(|shape| shape.style.is_flat())
    );
}

#[test]
fn a_glow_and_lines_add_their_bands_and_lines_beneath_the_land_and_nothing_else_changes() {
    let (mut map, lands) = map_with_land();
    let mut scene = MapScene::new(Fonts::bundled());
    let before = scene.content(&map, &mut RoughnessCache::new());
    let effects = |content: &Content, id: Id| {
        content
            .groups()
            .iter()
            .filter(|g| g.object.is_some_and(|o| o.id == id) && g.effect)
            .count()
    };
    let style = glow_and_lines();
    map.execute(&Command::SetShore {
        ids: vec![lands[1]],
        shore: Some(style.clone()),
    })
    .unwrap();
    let mut scene = MapScene::new(Fonts::bundled());
    let after = scene.content(&map, &mut RoughnessCache::new());
    // A fill between each Inner shade and glow ring and the next, a fill of the land and
    // the water each first ring rounds over, and the stretches of the lines, and no ripples.
    let expected = shading_rings(&style, true).len() + glow_rings(&style).len() + LINE_FADE.len();
    assert_eq!(effects(&after, lands[1]), expected);
    // The others are as they were.
    assert_eq!(effects(&after, lands[0]), effects(&before, lands[0]));
    assert_eq!(effects(&after, lands[2]), effects(&before, lands[2]));
    // The glow and shade fade in shaded fills.
    assert!(after.groups().iter().any(|g| {
        g.object.is_some_and(|o| o.id == lands[1]) && matches!(g.shapes[0].paint, Paint::Shaded(_))
    }));
    // The styles from before glow and lines draw neither.
    let plain = ShoreStyle::landmass_waves();
    assert!(glow_rings(&plain).is_empty());
}

/// A Lake's glow lies on the land around it, beneath its fill and without the closed
/// coast's fill; a River draws none though it shares the Lake's Shore style, and a
/// Landmass's glow is as it was (#947).
#[test]
fn a_lakes_glow_draws_before_its_fill_and_a_river_has_none() {
    let mut map = Map::new(Canvas::new(800, 600, Scale::new(1.0, DistanceUnit::Miles)));
    let layer = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id: layer,
        parent: None,
        index: None,
        name: "Land".into(),
    })
    .unwrap();
    let (land, lake, river) = (Id::new(), Id::new(), Id::new());
    map.execute(&Command::CreateLandmass {
        id: land,
        parent: Some(layer),
        index: None,
        geometry: square(0.0, 600.0),
        fill: None,
    })
    .unwrap();
    map.execute(&Command::SetShore {
        ids: vec![land],
        shore: Some(glow_and_lines()),
    })
    .unwrap();
    map.execute(&Command::CreateLake {
        id: lake,
        parent: Some(layer),
        index: None,
        geometry: square(100.0, 150.0),
        fill: None,
    })
    .unwrap();
    map.execute(&Command::CreateRiver {
        id: river,
        parent: Some(layer),
        index: None,
        river: Box::new(starscript_core::River::new(vec![
            starscript_core::RiverPoint::new([350.0, 200.0], 6.0),
            starscript_core::RiverPoint::new([500.0, 400.0], 14.0),
        ])),
    })
    .unwrap();
    let shore = map.shore(lake).unwrap().clone();
    assert_eq!(
        map.shore(river),
        Some(&shore),
        "a River shares the Lake's style"
    );
    assert!(!glow_rings(&shore).is_empty(), "the Lake default glows");
    let content = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
    // Each of an Object's groups in drawing order, as whether it is a glow fill.
    let drawn = |id: Id, glow: Color| -> Vec<(bool, bool)> {
        content
            .groups()
            .iter()
            .filter(|g| g.object.is_some_and(|o| o.id == id))
            .map(|g| (g.effect && g.shapes[0].color == glow, g.effect))
            .collect()
    };
    let lake_groups = drawn(lake, shore.glow.color);
    let glows = lake_groups.iter().filter(|(glow, _)| *glow).count();
    // A fill between each glow ring and the next, and none of the closed coast.
    assert_eq!(glows, glow_rings(&shore).len() - 1);
    // All of them first, then the Lake's fill.
    assert!(lake_groups[..glows].iter().all(|(glow, _)| *glow));
    assert_eq!(lake_groups[glows], (false, false), "the fill");
    let river_groups = drawn(river, shore.glow.color);
    assert!(!river_groups.is_empty());
    assert!(river_groups.iter().all(|(glow, _)| !glow));
    // The Landmass's glow still fills its closed coast too.
    let style = glow_and_lines();
    let land_glows = drawn(land, style.glow.color)
        .iter()
        .filter(|(glow, _)| *glow)
        .count();
    assert_eq!(land_glows, glow_rings(&style).len());
}

/// A thin outline, a little inner shade, an Outer glow and plain water lines (no taper,
/// variation or seed), with no ripples.
fn glow_and_lines() -> ShoreStyle {
    let waves = ShoreStyle::landmass_waves();
    ShoreStyle {
        ripples: starscript_core::ShoreRipples {
            count: 0,
            ..waves.ripples
        },
        shading: starscript_core::ShoreShading {
            width: 12.0,
            ..waves.shading
        },
        glow: starscript_core::ShoreGlow {
            width: 26.0,
            ..Default::default()
        },
        lines: starscript_core::ShoreLines {
            length: 44.0,
            ..Default::default()
        },
        ..waves
    }
}

/// The strengths at the points of each of `id`'s shaded fills of `color`, in drawing
/// order, each fill's as the distinct values it has, nearest the coast (strongest) first.
fn gradients(content: &Content, id: Id, color: Color) -> Vec<Vec<f32>> {
    content
        .groups()
        .iter()
        .filter(|g| g.object.is_some_and(|o| o.id == id) && g.effect)
        .filter(|g| {
            let c = g.shapes[0].color;
            matches!(g.shapes[0].paint, Paint::Shaded(_))
                && (c.r, c.g, c.b) == (color.r, color.g, color.b)
        })
        .map(|g| {
            let mut values: Vec<f32> = g.shapes[0]
                .path
                .iter_with_attributes()
                .filter_map(|event| match event {
                    lyon::path::Event::Begin { at } => Some(at.1[0]),
                    lyon::path::Event::Line { to, .. } => Some(to.1[0]),
                    _ => None,
                })
                .collect();
            values.sort_by(|a, b| b.total_cmp(a));
            values.dedup();
            values
        })
        .collect()
}

#[test]
fn inner_shade_and_outer_glow_fade_in_fills_between_rings() {
    let (mut map, lands) = map_with_land();
    let mut style = glow_and_lines();
    style.glow.width = 300.0;
    style.shading.width = 24.0;
    let mut fills = |style: &ShoreStyle| {
        map.execute(&Command::SetShore {
            ids: vec![lands[1]],
            shore: Some(style.clone()),
        })
        .unwrap();
        let content = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        (
            gradients(&content, lands[1], style.glow.color),
            gradients(&content, lands[1], style.shading.color),
        )
    };
    let (glow, shading) = fills(&style);
    assert_eq!(glow.len(), GLOW_BANDS as usize);
    assert_eq!(shading.len(), crate::shore_rings::SHADING_BANDS as usize);
    for fills in [&glow, &shading] {
        // Full at the coast, nothing at the far edge, and each fill starts where the one
        // before it ends.
        assert_eq!(fills[0][0], 1.0);
        assert_eq!(*fills.last().unwrap().last().unwrap(), 0.0);
        for fill in fills.iter() {
            assert_eq!(fill.len(), 2, "two rings, each at one strength: {fill:?}");
        }
        for pair in fills.windows(2) {
            assert_eq!(pair[0][1], pair[1][0]);
        }
    }

    // A soft Falloff keeps more of the strength near the coast than a linear one.
    style.glow.falloff = 0.0;
    style.shading.falloff = 0.0;
    let (linear_glow, linear_shading) = fills(&style);
    style.glow.falloff = 1.0;
    style.shading.falloff = 1.0;
    let (soft_glow, soft_shading) = fills(&style);
    assert!(soft_glow[0][1] > linear_glow[0][1]);
    assert!(soft_shading[0][1] > linear_shading[0][1]);
}

#[test]
fn tapered_irregular_water_lines_are_filled_and_follow_the_seed() {
    let (mut map, lands) = map_with_land();
    let mut style = glow_and_lines();
    // Without the shade and glow, whose inlets and points are filled too.
    style.shading.width = 0.0;
    style.glow.width = 0.0;
    let mut effect_shapes = |style: &ShoreStyle| {
        map.execute(&Command::SetShore {
            ids: vec![lands[1]],
            shore: Some(style.clone()),
        })
        .unwrap();
        let content = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        content
            .groups()
            .iter()
            .filter(|g| g.object.is_some_and(|o| o.id == lands[1]) && g.effect)
            .flat_map(|g| g.shapes.iter())
            .filter(|s| matches!(s.paint, Paint::Fill(_)))
            .map(|s| format!("{:?}", s.path))
            .collect::<Vec<_>>()
    };
    // Plain lines are strokes: nothing is filled by an effect.
    assert!(effect_shapes(&style).is_empty());
    style.lines.taper = 1.0;
    style.lines.variation = 0.5;
    style.lines.seed = 1;
    let first = effect_shapes(&style);
    // One filled shape for each slice of the smooth fade.
    assert_eq!(first.len(), HAND_SLICES);
    assert_eq!(effect_shapes(&style), first);
    style.lines.seed = 2;
    assert_ne!(effect_shapes(&style), first);
}

/// Issue 921: a banded Inner shade is flat fills, one per band, each at the strength of
/// its coast side, stepping down from full at the coast.
#[test]
fn a_banded_inner_shade_steps_down_in_flat_fills() {
    let (mut map, lands) = map_with_land();
    let mut style = glow_and_lines();
    style.shading.width = 24.0;
    style.shading.bands = 4;
    map.execute(&Command::SetShore {
        ids: vec![lands[1]],
        shore: Some(style.clone()),
    })
    .unwrap();
    let content = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
    let shading = gradients(&content, lands[1], style.shading.color);
    assert_eq!(shading.len(), 4);
    assert!(shading.iter().all(|fill| fill.len() == 1), "{shading:?}");
    assert_eq!(shading[0][0], 1.0);
    assert!(shading.windows(2).all(|w| w[1][0] < w[0][0]), "{shading:?}");
}

/// Issue 921: hugging water lines are filled quads at a few ink levels, never strokes; the
/// same seed draws the same lines and another seed other ones.
#[test]
fn hugging_lines_are_filled_at_ink_levels() {
    let (mut map, lands) = map_with_land();
    let mut style = ShoreStyle::inked();
    style.shading.width = 0.0;
    style.glow.width = 0.0;
    style.lines.color.a = 255;
    let mut ink = |style: &ShoreStyle| {
        map.execute(&Command::SetShore {
            ids: vec![lands[1]],
            shore: Some(style.clone()),
        })
        .unwrap();
        let content = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        content
            .groups()
            .iter()
            .filter(|g| g.object.is_some_and(|o| o.id == lands[1]) && g.effect)
            .flat_map(|g| g.shapes.iter())
            .filter(|s| {
                let ink = style.lines.color;
                (s.color.r, s.color.g, s.color.b) == (ink.r, ink.g, ink.b)
            })
            .map(|s| {
                assert!(matches!(s.paint, Paint::Fill(_)), "filled, not stroked");
                (s.color.a, format!("{:?}", s.path))
            })
            .collect::<Vec<_>>()
    };
    let first = ink(&style);
    assert!(!first.is_empty() && first.len() <= INK_LEVELS);
    assert!(
        first.windows(2).all(|w| w[0].0 < w[1].0),
        "one fill per level"
    );
    assert_eq!(ink(&style), first);
    style.lines.seed = 2;
    assert_ne!(ink(&style), first);
}

/// Issue #636: only hand-drawn lines fade smoothly. Plain lines (no taper and no
/// variation) are still three strokes at [`LINE_FADE`]'s strengths, and
/// hand-drawn ink fades from full at the coast, slice by slice, with no slice brighter
/// than the one before.
#[test]
fn plain_lines_keep_the_three_step_fade_and_hand_drawn_ink_fades_smoothly() {
    let (mut map, lands) = map_with_land();
    let mut line_colors = |style: &ShoreStyle| {
        map.execute(&Command::SetShore {
            ids: vec![lands[1]],
            shore: Some(style.clone()),
        })
        .unwrap();
        let content = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        content
            .groups()
            .iter()
            .filter(|g| g.object.is_some_and(|o| o.id == lands[1]) && g.effect)
            .flat_map(|g| g.shapes.iter())
            .filter(|s| {
                let ink = style.lines.color;
                (s.color.r, s.color.g, s.color.b) == (ink.r, ink.g, ink.b)
            })
            .map(|s| (s.color, matches!(s.paint, Paint::Stroke { .. })))
            .collect::<Vec<_>>()
    };
    let plain = glow_and_lines();
    let strokes = line_colors(&plain);
    let expected: Vec<_> = LINE_FADE
        .iter()
        .map(|&strength| (faded(plain.lines.color, strength), true))
        .collect();
    assert_eq!(strokes, expected);

    // Opaque ink, so the fade alone sets each slice's alpha; lines that cross the coast,
    // not hugging ones.
    let mut hand = ShoreStyle::inked();
    hand.lines.color.a = 255;
    hand.lines.hug = 0.0;
    let slices = line_colors(&hand);
    assert_eq!(slices.len(), HAND_SLICES);
    assert!(
        slices.iter().all(|&(_, stroke)| !stroke),
        "filled, not stroked"
    );
    let alphas: Vec<u8> = slices.iter().map(|(c, _)| c.a).collect();
    assert!(alphas[0] >= 250, "full ink at the coast: {alphas:?}");
    assert!(alphas.windows(2).all(|w| w[1] <= w[0]), "{alphas:?}");
    // Small steps: no jump like the three-step fade's 40% drop.
    assert!(alphas.windows(2).all(|w| w[0] - w[1] <= 30), "{alphas:?}");
    assert!(alphas[HAND_SLICES - 1] < alphas[0] / 3, "{alphas:?}");
}

#[test]
fn hand_drawn_width_and_ink_are_continuous_curves() {
    // The ends of the curves, and no step anywhere along them.
    assert_eq!(hand_width(0.0, 0.9), 1.0);
    assert!((hand_width(1.0, 0.9) - 0.1).abs() < 1e-12);
    assert_eq!(hand_strength(0.0), 1.0);
    assert!((hand_strength(1.0) - 0.15).abs() < 1e-12);
    let samples: Vec<f64> = (0..=1000).map(|i| f64::from(i) / 1000.0).collect();
    for pair in samples.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        assert!(hand_width(b, 0.9) <= hand_width(a, 0.9));
        assert!((hand_width(a, 0.9) - hand_width(b, 0.9)).abs() < 0.002);
        assert!(hand_strength(b) <= hand_strength(a));
        assert!((hand_strength(a) - hand_strength(b)).abs() < 0.002);
    }
}

#[test]
fn wave_marks_are_one_effect_stroke_that_follows_the_seed_and_density() {
    let (mut map, lands) = map_with_land();
    let mut style = ShoreStyle::inked();
    style.waves.density = 6.0;
    let mut marks = |style: &ShoreStyle| {
        map.execute(&Command::SetShore {
            ids: vec![lands[1]],
            shore: Some(style.clone()),
        })
        .unwrap();
        let content = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        content
            .groups()
            .iter()
            .filter(|g| g.object.is_some_and(|o| o.id == lands[1]) && g.effect)
            .flat_map(|g| g.shapes.iter())
            .filter(|s| matches!(s.paint, Paint::Stroke { .. }) && s.color == style.waves.color)
            .map(|s| format!("{:?}", s.path))
            .collect::<Vec<_>>()
    };
    let first = marks(&style);
    assert_eq!(first.len(), 1);
    assert_eq!(marks(&style), first);
    style.waves.seed = 99;
    assert_ne!(marks(&style), first);
    style.waves.density = 0.0;
    assert!(marks(&style).is_empty());
}
