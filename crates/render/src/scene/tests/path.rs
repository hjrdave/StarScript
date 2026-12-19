//! Paths in the scene (ADR 0033): what one draws in each Path style, where it sits in the
//! Stacking order, and what an edit rebuilds.

use super::*;
use crate::vector::VectorShape;
use lyon::path::Event;
use starscript_core::{Path, PathPattern, PathPoint, PathStyle};

/// A Map with a Label, then a Path above it. Returns the Map, the Label and the Path.
fn map_with_path(path: Path) -> (Map, Id, Id) {
    let mut map = Map::new(Canvas::new(800, 600, Scale::new(1.0, DistanceUnit::Miles)));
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
    map.execute(&Command::CreatePath {
        id,
        parent: None,
        index: None,
        path: Box::new(path),
    })
    .unwrap();
    (map, label, id)
}

/// A straight Path 100 long from (100, 300) to (200, 300).
fn straight(pattern: PathPattern, width: f64) -> Path {
    Path::new(vec![
        PathPoint::new([100.0, 300.0]),
        PathPoint::new([200.0, 300.0]),
    ])
    .with_style(PathStyle {
        pattern,
        width,
        color: Color::rgb(0x6b, 0x4a, 0x2b),
        ..PathStyle::default()
    })
}

fn triangle() -> Path {
    Path::new(vec![
        PathPoint::new([100.0, 100.0]),
        PathPoint::new([300.0, 100.0]),
        PathPoint::new([200.0, 250.0]),
    ])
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
    assert_eq!(groups.len(), 1, "one group per Path");
    groups[0]
}

/// The subpaths of the shape, each as the points it passes through.
fn subpaths(shape: &VectorShape) -> Vec<(Vec<[f32; 2]>, bool)> {
    let mut out = Vec::new();
    for event in shape.path.iter() {
        match event {
            Event::Begin { at } => out.push((vec![[at.x, at.y]], false)),
            Event::Line { to, .. } => {
                if let Some((points, _)) = out.last_mut() {
                    points.push([to.x, to.y]);
                }
            }
            Event::End { close, .. } => {
                if let Some((_, closed)) = out.last_mut() {
                    *closed = close;
                }
            }
            _ => {}
        }
    }
    out
}

/// The subpaths of the shape as their ends, each on the line `y`, and whether they close.
fn runs_along(shape: &VectorShape, y: f32) -> Vec<([f32; 2], bool)> {
    subpaths(shape)
        .into_iter()
        .map(|(points, closed)| {
            assert!(points.iter().all(|p| p[1] == y), "{points:?}");
            let xs = (points[0][0], points[points.len() - 1][0]);
            ([xs.0, xs.1], closed)
        })
        .collect()
}

#[test]
fn a_solid_path_is_one_stroke_at_its_width_in_its_color_above_what_is_beneath() {
    let (map, label, id) = map_with_path(straight(PathPattern::Solid, 4.0));
    let content = content(&map);
    let at = |id: Id| {
        content
            .groups()
            .iter()
            .position(|g| g.object.is_some_and(|o| o.id == id))
    };
    assert!(
        at(label) < at(id),
        "drawn at its place in the Stacking order"
    );
    let group = group_of(&content, id);
    assert_eq!(group.shapes.len(), 1);
    let shape = &group.shapes[0];
    assert_eq!(shape.paint, Paint::Stroke { width: 4.0 });
    assert_eq!(shape.color, Color::rgb(0x6b, 0x4a, 0x2b));
    assert_eq!(
        runs_along(shape, 300.0),
        vec![([100.0, 200.0], false)],
        "the whole line, open"
    );
}

#[test]
fn dashes_follow_cores_pattern_inset_for_their_round_caps() {
    // Width 2: dashes [0, 8], [12, 20] ... along the 100-long line, the last [96, 100]. Each
    // is drawn 1 shorter at both ends, so its round caps reach the span's ends.
    let path = straight(PathPattern::Dashed, 2.0);
    let spans = path.style.spans(100.0);
    let (map, _, id) = map_with_path(path);
    let content = content(&map);
    let group = group_of(&content, id);
    assert_eq!(group.shapes.len(), 1);
    let dashes = runs_along(&group.shapes[0], 300.0);
    assert_eq!(dashes.len(), spans.len());
    assert_eq!(dashes[0], ([101.0, 107.0], false));
    assert_eq!(dashes[1], ([113.0, 119.0], false));
    assert_eq!(dashes.last(), Some(&([197.0, 199.0], false)));
}

#[test]
fn dots_are_round_caps_on_single_points() {
    // Width 2: dots [0, 2], [5, 7] ... each drawn as one point at its middle, which a round
    // cap turns into a dot 2 across.
    let (map, _, id) = map_with_path(straight(PathPattern::Dotted, 2.0));
    let content = content(&map);
    let dots = subpaths(&group_of(&content, id).shapes[0]);
    assert_eq!(dots[0], (vec![[101.0, 300.0]; 2], false));
    assert_eq!(dots[1], (vec![[106.0, 300.0]; 2], false));
}

#[test]
fn every_dot_tessellates_into_a_round_cap() {
    use lyon::tessellation::{
        LineCap, StrokeOptions, StrokeTessellator, VertexBuffers, geometry_builder::simple_builder,
    };
    let (map, _, id) = map_with_path(straight(PathPattern::Dotted, 2.0));
    let content = content(&map);
    let shape = &group_of(&content, id).shapes[0];
    let mut buffers: VertexBuffers<lyon::math::Point, u16> = VertexBuffers::new();
    StrokeTessellator::new()
        .tessellate_path(
            &*shape.path,
            &StrokeOptions::default()
                .with_line_width(2.0)
                .with_line_cap(LineCap::Round),
            &mut simple_builder(&mut buffers),
        )
        .unwrap();
    // Every dot is a disc about its point: some vertex lies 1 to its left.
    for (points, _) in subpaths(shape) {
        let [x, y] = points[0];
        assert!(
            buffers
                .vertices
                .iter()
                .any(|v| (v.x - (x - 1.0)).abs() < 1e-3 && (v.y - y).abs() < 1e-3),
            "no dot at {x}, {y}"
        );
    }
}

#[test]
fn a_dot_cut_short_at_the_end_stays_inside_the_line() {
    // Width 2 on a line 101 long: the last dot is [100, 101], cut short. Drawn at its middle,
    // its cap would reach 101.5, past the end, so it is drawn at 100.
    let mut path = straight(PathPattern::Dotted, 2.0);
    path.points[1].position = [201.0, 300.0];
    let (map, _, id) = map_with_path(path);
    let content = content(&map);
    let dots = subpaths(&group_of(&content, id).shapes[0]);
    assert_eq!(dots.last(), Some(&(vec![[200.0, 300.0]; 2], false)));
}

#[test]
fn a_double_path_is_two_thin_strokes_either_side_of_its_line() {
    // Width 6: two strokes 2 wide, 2 either side. Right of a line running east is south,
    // down the Canvas.
    let (map, _, id) = map_with_path(straight(PathPattern::Double, 6.0));
    let content = content(&map);
    let group = group_of(&content, id);
    let lines: Vec<_> = group
        .shapes
        .iter()
        .zip([298.0, 302.0])
        .map(|(shape, y)| (shape.paint, runs_along(shape, y)))
        .collect();
    let stroke = Paint::Stroke { width: 2.0 };
    assert_eq!(
        lines,
        vec![
            (stroke, vec![([100.0, 200.0], false)]),
            (stroke, vec![([100.0, 200.0], false)]),
        ]
    );
}

#[test]
fn a_closed_path_joins_back_to_its_start() {
    let (map, _, id) = map_with_path(triangle().with_closed(true).with_style(PathStyle {
        pattern: PathPattern::Solid,
        ..PathStyle::default()
    }));
    let content = content(&map);
    let lines = subpaths(&group_of(&content, id).shapes[0]);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].1, "closed, so its ends join instead of capping");
}

#[test]
fn a_closed_double_path_is_offset_all_the_way_round() {
    // A clockwise square on the Canvas (y down): right of each side is inside, so the second
    // stroke is the inner square and the first the outer.
    let square = Path::new(vec![
        PathPoint::new([100.0, 100.0]),
        PathPoint::straight([200.0, 100.0]),
        PathPoint::straight([200.0, 200.0]),
        PathPoint::straight([100.0, 200.0]),
    ])
    .with_straight(0, true)
    .with_closed(true)
    .with_style(PathStyle {
        pattern: PathPattern::Double,
        width: 6.0,
        ..PathStyle::default()
    });
    let (map, _, id) = map_with_path(square);
    let content = content(&map);
    let group = group_of(&content, id);
    let corners = |shape: &VectorShape| {
        let lines = subpaths(shape);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].1, "closed");
        lines[0].0.clone()
    };
    let near = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3;
    let outer = corners(&group.shapes[0]);
    let inner = corners(&group.shapes[1]);
    assert!(outer.iter().any(|&p| near(p, [98.0, 98.0])), "{outer:?}");
    assert!(outer.iter().any(|&p| near(p, [202.0, 202.0])), "{outer:?}");
    assert!(inner.iter().any(|&p| near(p, [102.0, 102.0])), "{inner:?}");
    assert!(inner.iter().any(|&p| near(p, [198.0, 198.0])), "{inner:?}");
}

#[test]
fn a_path_fades_with_its_opacity() {
    let (mut map, _, id) = map_with_path(triangle());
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
fn editing_a_paths_points_or_style_patches_only_its_group() {
    let (mut map, label, id) = map_with_path(triangle());
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let mut before = scene.content(&map, &mut roughness);
    let edits = [
        Command::SetPath {
            id,
            path: Box::new(triangle().translated([10.0, 20.0])),
        },
        Command::SetPathStyle {
            ids: vec![id],
            style: PathStyle {
                pattern: PathPattern::Double,
                ..PathStyle::default()
            },
        },
    ];
    for edit in edits {
        map.execute(&edit).unwrap();
        assert!(
            map.changes_since(map.revision() - 1)
                .is_some_and(|changes| !changes.other),
            "an edit in place, which the scene patches"
        );
        let after = assert_matches_fresh(&mut scene, &map, &mut roughness);
        assert_ne!(group_of(&after, id), group_of(&before, id));
        assert_eq!(group_of(&after, label), group_of(&before, label));
        before = after;
    }
}
