//! Scale bars in the scene: what one draws, where it sits in the Stacking order, and that its
//! length follows the Map's scale.

use super::*;
use crate::vector::{FillRule, VectorShape};
use starscript_core::{ScaleBar, ScaleBarLabels, ScaleBarStyle};

/// A Map at `miles_per_unit` with a Label, then a Scale bar above it.
fn map_with_bar(miles_per_unit: f64, bar: ScaleBar) -> (Map, Id, Id) {
    let mut map = Map::new(Canvas::new(
        800,
        600,
        Scale::new(miles_per_unit, DistanceUnit::Miles),
    ));
    let label = Id::new();
    map.execute(&Command::CreateLabel {
        id: label,
        parent: None,
        index: None,
        label: Box::new(Label {
            text: "Thule".into(),
            ..Label::default()
        }),
    })
    .unwrap();
    let id = Id::new();
    map.execute(&Command::CreateScaleBar {
        id,
        parent: None,
        index: None,
        scale_bar: Box::new(bar),
    })
    .unwrap();
    (map, label, id)
}

fn bar() -> ScaleBar {
    ScaleBar::new([100.0, 300.0], 100.0, DistanceUnit::Miles)
}

fn content(map: &Map) -> Content {
    MapScene::new(Fonts::bundled()).content(map, &mut RoughnessCache::new())
}

/// The one group drawing `id`.
fn group_of(content: &Content, id: Id) -> &VectorGroup {
    let groups: Vec<&VectorGroup> = content
        .groups()
        .iter()
        .filter(|group| group.object.is_some_and(|o| o.id == id))
        .collect();
    assert_eq!(groups.len(), 1, "one group per Scale bar");
    groups[0]
}

/// The left and right ends of the shape's path on the Canvas.
fn x_range(shape: &VectorShape) -> (f32, f32) {
    shape
        .path
        .iter()
        .flat_map(|event| [event.from(), event.to()])
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p.x), hi.max(p.x))
        })
}

fn stroke(group: &VectorGroup) -> &VectorShape {
    let strokes: Vec<&VectorShape> = group
        .shapes
        .iter()
        .filter(|shape| matches!(shape.paint, Paint::Stroke { .. }))
        .collect();
    assert_eq!(strokes.len(), 1, "one stroke for every line");
    strokes[0]
}

#[test]
fn blocks_draw_numbers_lines_then_both_colors_of_block() {
    let (map, label, id) = map_with_bar(1.0, bar());
    let content = content(&map);
    let group = group_of(&content, id);
    let label_at = content
        .groups()
        .iter()
        .position(|g| g.object.is_some_and(|o| o.id == label));
    let bar_at = content
        .groups()
        .iter()
        .position(|g| g.object.is_some_and(|o| o.id == id));
    assert!(
        label_at < bar_at,
        "drawn at its place in the Stacking order"
    );
    let (black, white) = (Color::BLACK, Color::WHITE);
    let paints: Vec<(Paint, Color)> = group.shapes.iter().map(|s| (s.paint, s.color)).collect();
    assert_eq!(
        paints,
        [
            (Paint::Fill(FillRule::NonZero), black),
            (Paint::Stroke { width: 2.0 }, black),
            (Paint::Fill(FillRule::NonZero), black),
            (Paint::Fill(FillRule::NonZero), white),
        ],
        "the numbers, the lines, the colored blocks and the filled ones, top first"
    );
}

#[test]
fn ticks_and_double_lines_draw_no_blocks_and_no_numbers_draws_no_text() {
    for style in [ScaleBarStyle::Ticks, ScaleBarStyle::DoubleLine] {
        let (map, _, id) = map_with_bar(
            1.0,
            ScaleBar {
                style,
                labels: ScaleBarLabels::None,
                ..bar()
            },
        );
        let content = content(&map);
        let group = group_of(&content, id);
        assert_eq!(group.shapes.len(), 1, "{style:?}: only the lines");
        stroke(group);
    }
}

#[test]
fn a_scale_bar_is_its_length_at_the_maps_scale() {
    // 100 miles at 1 mile per Canvas unit, then at 2.
    let (near, _, a) = map_with_bar(1.0, bar());
    let (far, _, b) = map_with_bar(2.0, bar());
    let (near, far) = (content(&near), content(&far));
    let (lo, hi) = x_range(stroke(group_of(&near, a)));
    assert!(
        (lo - 100.0).abs() < 1e-3 && (hi - 200.0).abs() < 1e-3,
        "{lo}..{hi}"
    );
    let (lo, hi) = x_range(stroke(group_of(&far, b)));
    assert!(
        (lo - 100.0).abs() < 1e-3 && (hi - 150.0).abs() < 1e-3,
        "{lo}..{hi}"
    );
}

#[test]
fn numbers_sit_above_the_bar_centered_on_their_divisions() {
    let (map, _, id) = map_with_bar(
        1.0,
        ScaleBar {
            labels: ScaleBarLabels::Ends,
            show_unit: false,
            ..bar()
        },
    );
    let content = content(&map);
    let text = &group_of(&content, id).shapes[0];
    let points: Vec<_> = text
        .path
        .iter()
        .flat_map(|event| [event.from(), event.to()])
        .collect();
    // The bar is 12 tall about y = 300, so its top is at 294; the baseline is 4 above that.
    assert!(points.iter().all(|p| p.y <= 290.5), "above the bar");
    let (lo, hi) = x_range(text);
    // `0` is centered on x = 100 and `100` on x = 200.
    assert!(lo < 100.0 && lo > 90.0, "{lo}");
    assert!(hi > 200.0 && hi < 220.0, "{hi}");
}

#[test]
fn a_scale_bar_fades_with_its_opacity() {
    let (mut map, _, id) = map_with_bar(1.0, bar());
    map.execute(&Command::SetOpacity { id, opacity: 0.5 })
        .unwrap();
    let content = content(&map);
    assert!(
        group_of(&content, id)
            .shapes
            .iter()
            .all(|shape| shape.color.a == 128)
    );
}

#[test]
fn editing_a_scale_bar_patches_only_its_group() {
    let (mut map, label, id) = map_with_bar(1.0, bar());
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let before = scene.content(&map, &mut roughness);
    map.execute(&Command::SetScaleBar {
        id,
        scale_bar: Box::new(ScaleBar {
            rotation: 30.0,
            style: ScaleBarStyle::DoubleLine,
            ..bar()
        }),
    })
    .unwrap();
    let after = assert_matches_fresh(&mut scene, &map, &mut roughness);
    assert_ne!(group_of(&after, id), group_of(&before, id));
    assert_eq!(group_of(&after, label), group_of(&before, label));
    assert!(
        map.changes_since(map.revision() - 1)
            .is_some_and(|changes| !changes.other),
        "an edit in place, which the scene patches"
    );
}
