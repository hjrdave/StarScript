//! The Grid in the scene: where its group sits in the Stacking order, and what a change of view
//! or an edit rebuilds.

use super::*;
use starscript_core::{Grid, GridDraws, GridShape};

/// A Map with a Landmass, then a Group of two Stamps, then a Label, and a Grid drawn at
/// `draws`. Returns the Landmass, the Stamps' Group and the Label.
fn map_with_grid(draws: GridDraws) -> (Map, Id, Id, Id) {
    let mut map = Map::new(Canvas::new(800, 600, Scale::new(1.0, DistanceUnit::Miles)));
    let land = Id::new();
    map.execute(&Command::CreateLandmass {
        id: land,
        parent: None,
        index: None,
        geometry: square(0.0, 300.0),
        fill: None,
    })
    .unwrap();
    let trees = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id: trees,
        parent: None,
        index: None,
        name: "Trees".into(),
    })
    .unwrap();
    for x in [50.0, 150.0] {
        add_stamp(&mut map, trees, x);
    }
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
    map.execute(&Command::SetGrid {
        grid: Some(Box::new(Grid {
            draws,
            ..Grid::new(GridShape::Square, 40.0)
        })),
    })
    .unwrap();
    (map, land, trees, label)
}

fn add_stamp(map: &mut Map, parent: Id, x: f64) {
    map.execute(&Command::CreateStamp {
        id: Id::new(),
        parent: Some(parent),
        index: None,
        stamp: Box::new(Stamp::new("base/tree".parse().unwrap(), [x, 150.0])),
    })
    .unwrap();
}

/// Where the Grid's group is among the content's, and how many there are.
fn grid_at(scene: &MapScene, content: &Content) -> Option<usize> {
    let found: Vec<usize> = (0..content.groups().len())
        .filter(|&i| scene.grid.is_grid(&content.groups()[i]))
        .collect();
    assert!(found.len() <= 1, "one Grid group at most: {found:?}");
    found.first().copied()
}

/// The places of the groups drawing `id`.
fn groups_of(content: &Content, id: Id) -> Vec<usize> {
    (0..content.groups().len())
        .filter(|&i| content.groups()[i].object.is_some_and(|o| o.id == id))
        .collect()
}

fn built(draws: GridDraws) -> (MapScene, Content, Id, Id) {
    let (map, land, _, label) = map_with_grid(draws);
    let mut scene = MapScene::new(Fonts::bundled());
    let content = scene.content(&map, &mut RoughnessCache::new());
    (scene, content, land, label)
}

#[test]
fn under_labels_the_grid_draws_over_land_and_stamps_and_under_the_label() {
    let (scene, content, land, label) = built(GridDraws::UnderLabels);
    let at = grid_at(&scene, &content).unwrap();
    assert!(groups_of(&content, land).iter().all(|&i| i < at));
    assert!(content.stamps().iter().all(|stamp| stamp.after <= at));
    assert!(groups_of(&content, label).iter().all(|&i| i > at));
}

#[test]
fn under_stamps_the_grid_draws_over_land_and_under_stamps_and_the_label() {
    let (scene, content, land, label) = built(GridDraws::UnderStamps);
    let at = grid_at(&scene, &content).unwrap();
    assert!(groups_of(&content, land).iter().all(|&i| i < at));
    assert!(content.stamps().iter().all(|stamp| stamp.after > at));
    assert!(groups_of(&content, label).iter().all(|&i| i > at));
}

#[test]
fn over_everything_the_grid_is_the_last_group() {
    let (scene, content, _, _) = built(GridDraws::OverEverything);
    assert_eq!(grid_at(&scene, &content), Some(content.groups().len() - 1));
    assert!(
        content
            .stamps()
            .iter()
            .all(|stamp| stamp.after < content.groups().len())
    );
}

#[test]
fn the_grid_draws_under_the_frame() {
    let (mut map, ..) = map_with_grid(GridDraws::OverEverything);
    map.execute(&Command::SetFrame {
        frame: Some(Box::default()),
    })
    .unwrap();
    let mut scene = MapScene::new(Fonts::bundled());
    let content = scene.content(&map, &mut RoughnessCache::new());
    let at = grid_at(&scene, &content).unwrap();
    assert!(
        at < content.groups().len() - 1,
        "the Frame's groups come after"
    );
}

#[test]
fn a_hidden_grid_or_none_draws_no_group() {
    let (mut map, ..) = map_with_grid(GridDraws::UnderLabels);
    let hidden = Grid {
        shown: false,
        ..map.grid().unwrap().clone()
    };
    map.execute(&Command::SetGrid {
        grid: Some(Box::new(hidden)),
    })
    .unwrap();
    let mut scene = MapScene::new(Fonts::bundled());
    let content = scene.content(&map, &mut RoughnessCache::new());
    assert_eq!(grid_at(&scene, &content), None);
    map.execute(&Command::SetGrid { grid: None }).unwrap();
    let content = scene.content(&map, &mut RoughnessCache::new());
    assert_eq!(grid_at(&scene, &content), None);
}

#[test]
fn leaving_the_window_replaces_only_the_grid_group() {
    let (map, ..) = map_with_grid(GridDraws::UnderLabels);
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    scene.set_view(Some(Rect {
        min: [0.0, 0.0],
        max: [100.0, 100.0],
    }));
    let before = scene.content(&map, &mut roughness);
    let at = grid_at(&scene, &before).unwrap();
    scene.set_view(Some(Rect {
        min: [10.0, 5.0],
        max: [110.0, 105.0],
    }));
    let nudged = scene.content(&map, &mut roughness);
    assert!(std::ptr::eq(nudged.groups(), before.groups()), "same build");
    scene.set_view(Some(Rect {
        min: [600.0, 400.0],
        max: [700.0, 500.0],
    }));
    let moved = scene.content(&map, &mut roughness);
    assert_eq!(moved.groups().len(), before.groups().len());
    for i in 0..before.groups().len() {
        if i == at {
            assert_ne!(moved.groups()[i], before.groups()[i], "the Grid's lines");
        } else {
            assert_eq!(moved.groups()[i], before.groups()[i], "group {i}");
        }
    }
    assert!(std::ptr::eq(moved.stamps(), before.stamps()), "Stamps kept");
}

#[test]
fn complete_content_draws_the_whole_grid_whatever_the_view() {
    let (map, ..) = map_with_grid(GridDraws::UnderLabels);
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    scene.set_view(Some(Rect {
        min: [0.0, 0.0],
        max: [100.0, 100.0],
    }));
    let near = scene.content(&map, &mut roughness);
    let whole = scene.complete_content(&map, &mut roughness);
    let lines = |scene: &MapScene, content: &Content| {
        let group = &content.groups()[grid_at(scene, content).unwrap()];
        group.shapes[0].path.iter().count()
    };
    assert!(lines(&scene, &near) < lines(&scene, &whole));
    // The editor's view is kept for the next frame.
    let again = scene.content(&map, &mut roughness);
    assert_eq!(lines(&scene, &again), lines(&scene, &near));
}

#[test]
fn a_stamp_added_under_a_grid_under_the_stamps_keeps_the_grid_under_it() {
    let (mut map, _, trees, _) = map_with_grid(GridDraws::UnderStamps);
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    scene.content(&map, &mut roughness);
    add_stamp(&mut map, trees, 250.0);
    let added = scene.content(&map, &mut roughness);
    let at = grid_at(&scene, &added).unwrap();
    assert_eq!(added.stamps().len(), 3);
    assert!(added.stamps().iter().all(|stamp| stamp.after > at));
}

#[test]
fn editing_the_land_under_the_grid_patches_around_it() {
    let (mut map, land, _, label) = map_with_grid(GridDraws::UnderLabels);
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    scene.content(&map, &mut roughness);
    map.execute(&Command::SetFill {
        ids: vec![land],
        fill: starscript_core::Color::rgb(0x40, 0x80, 0x20),
    })
    .unwrap();
    let edited = scene.content(&map, &mut roughness);
    let at = grid_at(&scene, &edited).unwrap();
    assert!(groups_of(&edited, land).iter().all(|&i| i < at));
    assert!(groups_of(&edited, label).iter().all(|&i| i > at));
    assert!(edited.stamps().iter().all(|stamp| stamp.after <= at));
}

#[test]
fn editing_the_grid_changes_only_its_group() {
    let (mut map, ..) = map_with_grid(GridDraws::UnderLabels);
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let before = scene.content(&map, &mut roughness);
    let at = grid_at(&scene, &before).unwrap();
    let recolored = Grid {
        color: starscript_core::Color::rgb(0x10, 0x60, 0x10),
        cell_size: 30.0,
        ..map.grid().unwrap().clone()
    };
    map.execute(&Command::SetGrid {
        grid: Some(Box::new(recolored)),
    })
    .unwrap();
    let after = scene.content(&map, &mut roughness);
    assert_eq!(grid_at(&scene, &after), Some(at));
    assert_eq!(after.groups().len(), before.groups().len());
    for i in 0..before.groups().len() {
        let (old, new) = (&before.groups()[i], &after.groups()[i]);
        if i == at {
            assert_ne!(old.object, new.object, "the Grid's mesh is new");
        } else {
            // The same Object at the same version keeps its cached mesh (ADR 0019).
            assert_eq!(old.object, new.object, "group {i}");
            assert_eq!(old, new, "group {i}");
        }
    }
}
