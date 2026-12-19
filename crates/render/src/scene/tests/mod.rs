//! Tests of [`MapScene`](super::MapScene): what a build draws and what an edit rebuilds.

mod grid;
mod live;
mod patch;
mod path;
mod scale_bar;
mod shore;
mod windrose;

use super::*;
use crate::vector::{Paint, VectorGroup};
use starscript_core::{Canvas, Command, DistanceUnit, Label, MultiPolygon, Polygon, Scale, Stamp};

fn map_with_label() -> (Map, Id, Id) {
    let mut map = Map::new(Canvas::new(800, 600, Scale::new(1.0, DistanceUnit::Miles)));
    let layer = Id::new();
    let label = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id: layer,
        parent: None,
        index: None,
        name: "Labels".into(),
    })
    .unwrap();
    map.execute(&Command::CreateLabel {
        id: label,
        parent: Some(layer),
        index: None,
        label: Box::new(Label {
            text: "Thule".into(),
            ..Label::default()
        }),
    })
    .unwrap();
    (map, layer, label)
}

#[test]
fn content_is_rebuilt_only_after_an_edit() {
    let (mut map, layer, _) = map_with_label();
    let mut scene = MapScene::new(Fonts::bundled());
    let first = scene.content(&map, &mut RoughnessCache::new());
    assert_eq!(first.groups().len(), 1);
    assert_eq!(
        scene.content(&map, &mut RoughnessCache::new()),
        first,
        "same build"
    );
    map.execute(&Command::SetOpacity {
        id: layer,
        opacity: 0.5,
    })
    .unwrap();
    let faded = scene.content(&map, &mut RoughnessCache::new());
    assert_ne!(faded, first);
    assert_eq!(faded.groups()[0].shapes[0].color.a, 128);
}

#[test]
fn moving_a_label_reuses_its_layout() {
    let (mut map, _, id) = map_with_label();
    let mut scene = MapScene::new(Fonts::bundled());
    let Some(Node::Object(object)) = map.node(id) else {
        panic!()
    };
    let ObjectKind::Label(label) = &object.kind else {
        panic!()
    };
    let mut label = (**label).clone();
    let before = scene.label_layout(id, &label.resolve(map.label_styles()));
    label.position = [400.0, 300.0];
    label.rotation = 30.0;
    map.execute(&Command::SetLabel {
        id,
        label: Box::new(label.clone()),
    })
    .unwrap();
    let moved = label.resolve(map.label_styles());
    assert!(Arc::ptr_eq(&before, &scene.label_layout(id, &moved)));
    label.size = Some(96.0);
    let bigger = label.resolve(map.label_styles());
    assert!(!Arc::ptr_eq(&before, &scene.label_layout(id, &bigger)));
}

#[test]
fn content_is_rebuilt_when_background_rings_land() {
    let mut map = Map::new(Canvas::new(800, 600, Scale::new(1.0, DistanceUnit::Miles)));
    let layer = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id: layer,
        parent: None,
        index: None,
        name: "Land".into(),
    })
    .unwrap();
    map.execute(&Command::SetDefaultRoughness {
        roughness: starscript_core::Roughness::new(8.0, 16.0, 3),
    })
    .unwrap();
    // Ripples and shade, which wait for rings; Inked's water lines would draw at once.
    map.execute(&Command::SetDefaultShore {
        kind: starscript_core::ShoreKind::Landmass,
        shore: ShoreStyle::landmass_waves(),
    })
    .unwrap();
    map.execute(&Command::CreateLandmass {
        id: Id::new(),
        parent: Some(layer),
        index: None,
        geometry: MultiPolygon(vec![Polygon {
            exterior: vec![
                [100.0, 100.0],
                [500.0, 100.0],
                [500.0, 400.0],
                [100.0, 400.0],
            ],
            holes: Vec::new(),
        }]),
        fill: None,
    })
    .unwrap();
    let (sender, landed) = std::sync::mpsc::channel();
    let sender = std::sync::Mutex::new(sender);
    let mut scene = MapScene::new(Fonts::bundled());
    scene.compute_rings_in_background(move || {
        let _ = sender.lock().unwrap().send(());
    });
    let mut roughness = RoughnessCache::new();
    let effects = |content: &Content| content.groups().iter().filter(|g| g.effect).count();
    let before = scene.content(&map, &mut roughness);
    assert_eq!(effects(&before), 0, "no rings yet, and none to stand in");
    landed
        .recv_timeout(std::time::Duration::from_secs(30))
        .expect("the rings land");
    let after = scene.content(&map, &mut roughness);
    assert!(
        effects(&after) > effects(&before),
        "the same Map revision is rebuilt with its rings"
    );
}

#[test]
fn hidden_groups_draw_nothing() {
    let (mut map, layer, _) = map_with_label();
    map.execute(&Command::SetVisible {
        id: layer,
        visible: false,
    })
    .unwrap();
    let mut scene = MapScene::new(Fonts::bundled());
    assert!(
        scene
            .content(&map, &mut RoughnessCache::new())
            .groups()
            .is_empty()
    );
}

/// A Map with a Group of `count` Stamps in a row; returns the Group and the Stamps.
fn map_with_stamps(count: usize) -> (Map, Id, Vec<Id>) {
    let mut map = Map::new(Canvas::new(800, 600, Scale::new(1.0, DistanceUnit::Miles)));
    let layer = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id: layer,
        parent: None,
        index: None,
        name: "Trees".into(),
    })
    .unwrap();
    let ids: Vec<Id> = (0..count).map(|_| Id::new()).collect();
    for (i, &id) in ids.iter().enumerate() {
        map.execute(&Command::CreateStamp {
            id,
            parent: Some(layer),
            index: None,
            stamp: Box::new(starscript_core::Stamp::new(
                "base/tree".parse().unwrap(),
                [i as f64 * 10.0, 50.0],
            )),
        })
        .unwrap();
    }
    (map, layer, ids)
}

fn move_stamp(map: &mut Map, id: Id, to: [f64; 2]) {
    let Some(Node::Object(object)) = map.node(id) else {
        panic!()
    };
    let ObjectKind::Stamp(stamp) = &object.kind else {
        panic!()
    };
    let mut stamp = stamp.clone();
    stamp.position = to;
    map.execute(&Command::SetStamp {
        id,
        stamp: Box::new(stamp),
    })
    .unwrap();
}

#[test]
fn an_edit_rebuilds_only_the_stamps_it_touched() {
    let (mut map, _, ids) = map_with_stamps(5);
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let before = scene.content(&map, &mut roughness);
    move_stamp(&mut map, ids[2], [300.0, 70.0]);
    let after = scene.content(&map, &mut roughness);
    for (i, (old, new)) in before.stamps().iter().zip(after.stamps()).enumerate() {
        assert_eq!(
            Arc::ptr_eq(&old.draw, &new.draw),
            i != 2,
            "Stamp {i}: only the moved one is rebuilt"
        );
    }
    assert_eq!(after.stamps()[2].draw.position, [300.0, 70.0]);
}

#[test]
fn a_groups_opacity_rebuilds_its_stamps() {
    let (mut map, layer, _) = map_with_stamps(3);
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let before = scene.content(&map, &mut roughness);
    map.execute(&Command::SetOpacity {
        id: layer,
        opacity: 0.5,
    })
    .unwrap();
    let after = scene.content(&map, &mut roughness);
    assert!(
        after
            .stamps()
            .iter()
            .all(|placed| placed.draw.opacity == 0.5)
    );
    assert!(
        before
            .stamps()
            .iter()
            .all(|placed| placed.draw.opacity == 1.0)
    );
}

#[test]
fn a_cached_build_equals_a_fresh_one_through_edits_and_deletes() {
    let (mut map, _, ids) = map_with_stamps(6);
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    scene.content(&map, &mut roughness);
    let edits: [(usize, [f64; 2]); 3] = [(1, [5.0, 5.0]), (4, [90.0, 9.0]), (1, [7.0, 1.0])];
    for (which, to) in edits {
        move_stamp(&mut map, ids[which], to);
        let cached = scene.content(&map, &mut roughness);
        let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        assert_eq!(cached.stamps().len(), fresh.stamps().len());
        for (a, b) in cached.stamps().iter().zip(fresh.stamps()) {
            assert_eq!(a, b);
        }
    }
    map.execute(&Command::Delete {
        ids: vec![ids[0], ids[3]],
    })
    .unwrap();
    let cached = scene.content(&map, &mut roughness);
    let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
    assert_eq!(cached.stamps().len(), 4);
    for (a, b) in cached.stamps().iter().zip(fresh.stamps()) {
        assert_eq!(a, b);
    }
    assert_eq!(
        scene.stamps.len(),
        4,
        "the cache forgets the Stamps that are gone"
    );
}

fn assert_same_stamps(a: &Content, b: &Content) {
    assert_eq!(a.stamps().len(), b.stamps().len());
    for (x, y) in a.stamps().iter().zip(b.stamps()) {
        assert_eq!(x, y);
    }
}

#[test]
fn editing_only_stamps_patches_their_slots_and_shares_the_rest() {
    let (mut map, _, ids) = map_with_stamps(200);
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let before = scene.content(&map, &mut roughness);
    for step in 0..3 {
        for &id in &ids[10..20] {
            move_stamp(&mut map, id, [f64::from(step), 99.0]);
        }
        let patched = scene.content(&map, &mut roughness);
        assert!(
            std::ptr::eq(patched.groups(), before.groups()),
            "the groups are shared, not rebuilt"
        );
        let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        assert_same_stamps(&patched, &fresh);
    }
}

#[test]
fn a_patched_build_follows_undo() {
    let (mut map, _, ids) = map_with_stamps(5);
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let before = scene.content(&map, &mut roughness);
    let inverse = map
        .execute(&Command::SetStamp {
            id: ids[3],
            stamp: Box::new(starscript_core::Stamp::new(
                "base/tree".parse().unwrap(),
                [1.0, 1.0],
            )),
        })
        .unwrap();
    let moved = scene.content(&map, &mut roughness);
    assert_eq!(moved.stamps()[3].draw.position, [1.0, 1.0]);
    map.revert(inverse);
    let undone = scene.content(&map, &mut roughness);
    assert_same_stamps(&undone, &before);
}

#[test]
fn other_edits_are_not_patched() {
    let (mut map, layer, ids) = map_with_stamps(4);
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let before = scene.content(&map, &mut roughness);
    // A Group property, a deleted Stamp, and a Stamp edit together with an added one.
    map.execute(&Command::SetOpacity {
        id: layer,
        opacity: 0.25,
    })
    .unwrap();
    let faded = scene.content(&map, &mut roughness);
    assert!(faded.stamps().iter().all(|s| s.draw.opacity == 0.25));
    map.execute(&Command::Delete { ids: vec![ids[1]] }).unwrap();
    let fewer = scene.content(&map, &mut roughness);
    assert_eq!(fewer.stamps().len(), before.stamps().len() - 1);
    move_stamp(&mut map, ids[0], [3.0, 3.0]);
    map.execute(&Command::CreateStamp {
        id: Id::new(),
        parent: Some(layer),
        index: None,
        stamp: Box::new(starscript_core::Stamp::new(
            "base/tree".parse().unwrap(),
            [8.0, 8.0],
        )),
    })
    .unwrap();
    let both = scene.content(&map, &mut roughness);
    let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
    assert_same_stamps(&both, &fresh);
    assert_eq!(both.stamps().len(), 4);
}

#[test]
fn a_stamp_in_a_hidden_group_is_not_patched_in() {
    let (mut map, layer, ids) = map_with_stamps(3);
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    scene.content(&map, &mut roughness);
    map.execute(&Command::SetVisible {
        id: layer,
        visible: false,
    })
    .unwrap();
    assert!(scene.content(&map, &mut roughness).stamps().is_empty());
    move_stamp(&mut map, ids[0], [5.0, 5.0]);
    assert!(
        scene.content(&map, &mut roughness).stamps().is_empty(),
        "still hidden"
    );
}

#[test]
fn moving_a_stamp_in_a_depth_sorted_group_rebuilds_the_order() {
    let (mut map, layer, ids) = map_with_stamps(4);
    map.execute(&Command::SetDepthSort {
        id: layer,
        depth_sort: true,
    })
    .unwrap();
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    scene.content(&map, &mut roughness);
    // The first Stamp moves below the rest, so it must now draw last.
    move_stamp(&mut map, ids[0], [0.0, 500.0]);
    let patched = scene.content(&map, &mut roughness);
    let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
    assert_same_stamps(&patched, &fresh);
    assert_eq!(patched.stamps()[3].draw.position, [0.0, 500.0]);
}

fn square(x: f64, size: f64) -> MultiPolygon {
    MultiPolygon(vec![Polygon {
        exterior: vec![
            [x, 100.0],
            [x + size, 100.0],
            [x + size, 100.0 + size],
            [x, 100.0 + size],
        ],
        holes: Vec::new(),
    }])
}

/// Stamps under, three Landmasses in the middle and Stamps above with a Label, in the
/// Waves Shore look and a flat fill these tests were written for.
fn map_with_land() -> (Map, Vec<Id>) {
    let mut map = Map::new(Canvas::new(800, 600, Scale::new(1.0, DistanceUnit::Miles)));
    map.execute(&Command::SetDefaultShore {
        kind: starscript_core::ShoreKind::Landmass,
        shore: ShoreStyle::landmass_waves(),
    })
    .unwrap();
    map.execute(&Command::SetDefaultFillStyle {
        style: starscript_core::FillStyle::FLAT,
    })
    .unwrap();
    let layer = |map: &mut Map, name: &str| {
        let id = Id::new();
        map.execute(&Command::CreateEmptyGroup {
            id,
            parent: None,
            index: None,
            name: name.into(),
        })
        .unwrap();
        id
    };
    let stamp = |map: &mut Map, parent: Id, x: f64| {
        map.execute(&Command::CreateStamp {
            id: Id::new(),
            parent: Some(parent),
            index: None,
            stamp: Box::new(starscript_core::Stamp::new(
                "base/tree".parse().unwrap(),
                [x, 10.0],
            )),
        })
        .unwrap();
    };
    let (below, land, above) = (
        layer(&mut map, "Below"),
        layer(&mut map, "Land"),
        layer(&mut map, "Above"),
    );
    for x in [1.0, 2.0] {
        stamp(&mut map, below, x);
    }
    let lands: Vec<Id> = (0..3).map(|_| Id::new()).collect();
    for (i, &id) in lands.iter().enumerate() {
        map.execute(&Command::CreateLandmass {
            id,
            parent: Some(land),
            index: None,
            geometry: square(i as f64 * 200.0, 100.0),
            fill: None,
        })
        .unwrap();
        map.execute(&Command::SetMoveLocked { id, locked: false })
            .unwrap();
    }
    for x in [3.0, 4.0] {
        stamp(&mut map, above, x);
    }
    map.execute(&Command::CreateLabel {
        id: Id::new(),
        parent: Some(above),
        index: None,
        label: Box::new(Label {
            text: "Thule".into(),
            ..Label::default()
        }),
    })
    .unwrap();
    (map, lands)
}

fn assert_same_content(a: &Content, b: &Content) {
    assert_eq!(a.groups().len(), b.groups().len(), "group count");
    for (i, (x, y)) in a.groups().iter().zip(b.groups()).enumerate() {
        assert_eq!(x, y, "group {i}");
    }
    assert_same_stamps(a, b);
}

fn assert_matches_fresh(
    scene: &mut MapScene,
    map: &Map,
    roughness: &mut RoughnessCache,
) -> Content {
    let content = scene.content(map, roughness);
    let fresh = MapScene::new(Fonts::bundled()).content(map, &mut RoughnessCache::new());
    assert_same_content(&content, &fresh);
    content
}

fn assert_same_clips(a: &Content, b: &Content) {
    assert_eq!(a.clips().len(), b.clips().len(), "clip count");
    for (x, y) in a.clips().iter().zip(b.clips()) {
        assert_eq!(x.groups, y.groups);
        assert_eq!(x.land, y.land);
        assert_eq!(x.holes, y.holes);
    }
}
