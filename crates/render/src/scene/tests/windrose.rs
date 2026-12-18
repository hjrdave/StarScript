//! Windroses in the scene (ADR 0035): what one draws, where it sits in the Stacking order, and
//! what an edit or a change of view rebuilds.

use super::*;
use starscript_core::{AssetRef, PathPattern, RhumbLines, RoseStyle, Windrose};

/// A Map with a Landmass, a Windrose and a Label over it. Returns the Map and the three ids.
fn map_with_windrose(windrose: Windrose) -> (Map, Id, Id, Id) {
    let mut map = Map::new(Canvas::new(800, 600, Scale::new(1.0, DistanceUnit::Miles)));
    let (land, rose, label) = (Id::new(), Id::new(), Id::new());
    map.execute(&Command::CreateLandmass {
        id: land,
        parent: None,
        index: None,
        geometry: square(0.0, 300.0),
        fill: None,
    })
    .unwrap();
    map.execute(&Command::CreateWindrose {
        id: rose,
        parent: None,
        index: None,
        windrose: Box::new(windrose),
    })
    .unwrap();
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
    (map, land, rose, label)
}

fn asset_rose() -> Windrose {
    Windrose {
        rose: RoseStyle::Asset {
            asset: "base/rose".parse::<AssetRef>().unwrap(),
        },
        rotation: 30.0,
        ..Windrose::new([400.0, 300.0], 60.0, 8)
    }
}

/// The places of the groups drawing `id`.
fn groups_of(content: &Content, id: Id) -> Vec<usize> {
    (0..content.groups().len())
        .filter(|&i| content.groups()[i].object.is_some_and(|o| o.id == id))
        .collect()
}

fn windrose_of(map: &Map, id: Id) -> Windrose {
    match map.node(id) {
        Some(Node::Object(object)) => match &object.kind {
            ObjectKind::Windrose(windrose) => (**windrose).clone(),
            _ => panic!("a Windrose"),
        },
        _ => panic!("an Object"),
    }
}

fn line_count(group: &VectorGroup) -> usize {
    group.shapes[0]
        .path
        .iter()
        .filter(|event| matches!(event, lyon::path::Event::Line { .. }))
        .count()
}

#[test]
fn a_star_draws_its_rhumb_lines_then_its_points_between_the_land_and_the_label() {
    let windrose = Windrose::new([400.0, 300.0], 60.0, 8);
    let (map, land, rose, label) = map_with_windrose(windrose.clone());
    let mut scene = MapScene::new(Fonts::bundled());
    let content = scene.content(&map, &mut RoughnessCache::new());
    let drawn = groups_of(&content, rose);
    assert_eq!(drawn.len(), 2, "the rhumb lines, then the star");
    let (lines, star) = (&content.groups()[drawn[0]], &content.groups()[drawn[1]]);
    assert!(matches!(lines.shapes[0].paint, Paint::Stroke { width } if width == 1.0));
    assert_eq!(line_count(lines), 8, "one line per point");
    // Each point as a light and a dark triangle, the long points first so they win.
    assert_eq!(star.shapes.len(), 16);
    let first_tip = star.shapes[0].path.iter().nth(1);
    let star_points = windrose.star();
    let longest = star_points.last().unwrap().light[1];
    assert!(matches!(first_tip, Some(lyon::path::Event::Line { to, .. })
        if [f64::from(to.x), f64::from(to.y)] == longest));
    assert!(groups_of(&content, land).iter().all(|&i| i < drawn[0]));
    assert!(groups_of(&content, label).iter().all(|&i| i > drawn[1]));
    assert!(content.stamps().is_empty());
}

#[test]
fn hidden_rhumb_lines_draw_no_group_and_the_objects_opacity_fades_both() {
    let windrose = Windrose {
        rhumb_lines: RhumbLines {
            shown: false,
            ..RhumbLines::default()
        },
        ..Windrose::new([400.0, 300.0], 60.0, 4)
    };
    let (mut map, _, rose, _) = map_with_windrose(windrose);
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let content = scene.content(&map, &mut roughness);
    assert_eq!(groups_of(&content, rose).len(), 1, "the star only");

    let mut shown = windrose_of(&map, rose);
    shown.rhumb_lines.shown = true;
    map.execute(&Command::SetWindrose {
        id: rose,
        windrose: Box::new(shown),
    })
    .unwrap();
    map.execute(&Command::SetOpacity {
        id: rose,
        opacity: 0.5,
    })
    .unwrap();
    let content = scene.content(&map, &mut roughness);
    let drawn = groups_of(&content, rose);
    // The lines' own opacity of a half multiplies the Object's.
    assert_eq!(content.groups()[drawn[0]].shapes[0].color.a, 64);
    assert_eq!(content.groups()[drawn[1]].shapes[0].color.a, 128);
}

#[test]
fn an_asset_rose_draws_as_a_stamp_centered_and_twice_the_size_over_its_rhumb_lines() {
    let (map, _, rose, label) = map_with_windrose(asset_rose());
    let mut scene = MapScene::new(Fonts::bundled());
    let content = scene.content(&map, &mut RoughnessCache::new());
    let drawn = groups_of(&content, rose);
    assert_eq!(drawn.len(), 1, "the rhumb lines, and no star");
    let [placed] = content.stamps() else {
        panic!("one Stamp")
    };
    assert_eq!(placed.after, drawn[0] + 1, "over the rhumb lines");
    assert!(
        groups_of(&content, label)
            .iter()
            .all(|&i| i >= placed.after)
    );
    let draw = &placed.draw;
    assert_eq!(draw.asset, "base/rose".parse().unwrap());
    assert_eq!(draw.position, [400.0, 300.0]);
    assert_eq!(draw.rotation, 30.0);
    assert_eq!(draw.fit, Some(120.0));
}

#[test]
fn editing_a_windrose_redraws_only_its_groups_and_its_rose() {
    let (mut map, _, rose, _) = map_with_windrose(asset_rose());
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let before = scene.content(&map, &mut roughness);
    let drawn = groups_of(&before, rose);
    let mut edited = windrose_of(&map, rose);
    edited.rotation = 45.0;
    edited.size = 80.0;
    edited.rhumb_lines.pattern = PathPattern::Dashed;
    map.execute(&Command::SetWindrose {
        id: rose,
        windrose: Box::new(edited),
    })
    .unwrap();
    let builds = scene.build;
    let after = scene.content(&map, &mut roughness);
    assert_eq!(scene.build, builds, "patched, not built again");
    assert_eq!(after.groups().len(), before.groups().len());
    for i in 0..before.groups().len() {
        if drawn.contains(&i) {
            assert_ne!(after.groups()[i], before.groups()[i], "the rhumb lines");
        } else {
            // The same Object at the same version keeps its cached mesh (ADR 0019).
            assert_eq!(after.groups()[i], before.groups()[i], "group {i}");
        }
    }
    let [placed] = after.stamps() else {
        panic!("one Stamp")
    };
    assert_eq!(placed.after, before.stamps()[0].after);
    assert_eq!((placed.draw.rotation, placed.draw.fit), (45.0, Some(160.0)));
    // A full build draws the same.
    let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut roughness);
    assert_eq!(after.groups(), fresh.groups());
    assert_eq!(after.stamps(), fresh.stamps());
}

#[test]
fn a_star_turned_into_an_asset_rose_gains_its_stamp() {
    let (mut map, _, rose, _) = map_with_windrose(Windrose::new([400.0, 300.0], 60.0, 8));
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    assert!(scene.content(&map, &mut roughness).stamps().is_empty());
    map.execute(&Command::SetWindrose {
        id: rose,
        windrose: Box::new(asset_rose()),
    })
    .unwrap();
    let asset = scene.content(&map, &mut roughness);
    assert_eq!(asset.stamps().len(), 1);
    assert_eq!(groups_of(&asset, rose).len(), 1);
    map.execute(&Command::SetWindrose {
        id: rose,
        windrose: Box::new(Windrose::new([400.0, 300.0], 60.0, 8)),
    })
    .unwrap();
    let star = scene.content(&map, &mut roughness);
    assert!(star.stamps().is_empty());
    assert_eq!(groups_of(&star, rose).len(), 2);
}

#[test]
fn the_rhumb_lines_are_built_near_the_view_and_again_once_it_leaves() {
    let windrose = Windrose {
        rhumb_lines: RhumbLines {
            pattern: PathPattern::Dashed,
            ..RhumbLines::default()
        },
        ..Windrose::new([400.0, 300.0], 60.0, 8)
    };
    let (map, _, rose, _) = map_with_windrose(windrose);
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let view = |x: f64, y: f64| {
        Some(Rect {
            min: [x, y],
            max: [x + 100.0, y + 100.0],
        })
    };
    scene.set_view(view(0.0, 0.0));
    let before = scene.content(&map, &mut roughness);
    let lines_at = groups_of(&before, rose)[0];
    let near = line_count(&before.groups()[lines_at]);
    scene.set_view(view(10.0, 5.0));
    let nudged = scene.content(&map, &mut roughness);
    assert!(std::ptr::eq(nudged.groups(), before.groups()), "same build");
    scene.set_view(view(650.0, 450.0));
    let builds = scene.build;
    let moved = scene.content(&map, &mut roughness);
    assert_eq!(scene.build, builds, "patched, not built again");
    assert_eq!(moved.groups().len(), before.groups().len());
    for i in 0..before.groups().len() {
        if i == lines_at {
            assert_ne!(moved.groups()[i], before.groups()[i], "the rhumb lines");
        } else {
            assert_eq!(moved.groups()[i], before.groups()[i], "group {i}");
        }
    }
    let whole = scene.complete_content(&map, &mut roughness);
    assert!(
        near < line_count(&whole.groups()[lines_at]),
        "export draws them all"
    );
}
