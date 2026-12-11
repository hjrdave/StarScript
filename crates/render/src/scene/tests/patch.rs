use super::*;

#[test]
fn a_landmass_that_draws_more_groups_moves_the_stamps_after_it() {
    let (mut map, lands) = map_with_land();
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let before = scene.content(&map, &mut roughness);
    let mut shore = map.shore(lands[1]).unwrap().clone();
    shore.ripples.count += 3;
    map.execute(&Command::SetShore {
        ids: vec![lands[1]],
        shore: Some(shore),
    })
    .unwrap();
    let after = scene.content(&map, &mut roughness);
    assert!(after.groups().len() > before.groups().len());
    let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
    assert_same_content(&after, &fresh);
    // Edit again, to check the places it recorded moved too.
    map.execute(&Command::Translate {
        ids: vec![lands[0], lands[2]],
        offset: [5.0, 5.0],
    })
    .unwrap();
    let again = scene.content(&map, &mut roughness);
    let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
    assert_same_content(&again, &fresh);
}

#[test]
fn editing_land_and_stamps_together_patches_both() {
    let (mut map, lands) = map_with_land();
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let stamp_ids: Vec<Id> = map
        .draw_order()
        .into_iter()
        .filter(|&id| matches!(map.node(id), Some(Node::Object(o)) if matches!(o.kind, ObjectKind::Stamp(_))))
        .collect();
    scene.content(&map, &mut roughness);
    move_stamp(&mut map, stamp_ids[0], [77.0, 7.0]);
    map.execute(&Command::Translate {
        ids: vec![lands[2]],
        offset: [-20.0, 0.0],
    })
    .unwrap();
    move_stamp(&mut map, stamp_ids[3], [88.0, 8.0]);
    let patched = scene.content(&map, &mut roughness);
    let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
    assert_same_content(&patched, &fresh);
}

#[test]
fn editing_a_clipped_map_patches_its_scopes() {
    let (mut map, lands) = map_with_land();
    let layers: Vec<Id> = map.children(None).to_vec();
    map.execute(&Command::SetClip {
        id: layers[0],
        target: Some(lands[0]),
    })
    .unwrap();
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    scene.content(&map, &mut roughness);
    let build = scene.build;
    map.execute(&Command::Translate {
        ids: vec![lands[0]],
        offset: [10.0, 10.0],
    })
    .unwrap();
    let patched = scene.content(&map, &mut roughness);
    assert_eq!(scene.build, build, "patched, not built again");
    let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
    assert_same_content(&patched, &fresh);
    assert_same_clips(&patched, &fresh);
}

#[test]
fn a_layer_attached_to_the_layer_below_clips_to_all_its_landmasses() {
    let (mut map, lands) = map_with_land();
    let layers: Vec<Id> = map.children(None).to_vec();
    // Above (the Stamps on top) is attached to Land, which holds three Landmasses.
    map.execute(&Command::SetAttached {
        id: layers[2],
        attached: true,
    })
    .unwrap();
    let mut scene = MapScene::new(Fonts::bundled());
    let content = scene.content(&map, &mut RoughnessCache::new());
    assert_eq!(content.clips().len(), 1);
    assert_eq!(content.clips()[0].land.len(), lands.len());
    // Only the attached Group's Stamps are clipped, not those of the Layer below Land.
    let clipped = content.stamps().iter().filter(|s| s.clip.is_some()).count();
    assert_eq!(clipped, 2);
    // Editing a Landmass rebuilds the scope, which holds a copy of its outline.
    map.execute(&Command::Translate {
        ids: vec![lands[0]],
        offset: [10.0, 10.0],
    })
    .unwrap();
    let rebuilt = scene.content(&map, &mut RoughnessCache::new());
    let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
    assert_same_content(&rebuilt, &fresh);
}

#[test]
fn an_object_attached_to_the_landmass_below_clips_only_itself() {
    let mut map = Map::new(Canvas::new(400, 400, Scale::new(1.0, DistanceUnit::Miles)));
    let coast = Id::new();
    map.execute(&Command::CreateLandmass {
        id: coast,
        parent: None,
        index: None,
        geometry: MultiPolygon(vec![Polygon {
            exterior: vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]],
            holes: Vec::new(),
        }]),
        fill: None,
    })
    .unwrap();
    let stamps: Vec<Id> = (0..2)
        .map(|_| {
            let id = Id::new();
            map.execute(&Command::CreateStamp {
                id,
                parent: None,
                index: None,
                stamp: Box::new(Stamp::default()),
            })
            .unwrap();
            id
        })
        .collect();
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    assert!(scene.content(&map, &mut roughness).clips().is_empty());
    // The lower Stamp attaches to the Landmass; the upper one stays unclipped.
    map.execute(&Command::SetAttached {
        id: stamps[0],
        attached: true,
    })
    .unwrap();
    let content = scene.content(&map, &mut roughness);
    assert_eq!(content.clips().len(), 1);
    assert_eq!(content.clips()[0].land.len(), 1);
    let clipped = content.stamps().iter().filter(|s| s.clip.is_some()).count();
    assert_eq!(clipped, 1);
    let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
    assert_same_content(&content, &fresh);
}

/// Builds `scene`'s content until no background rings are left to draw, waking when
/// `landed` says some landed. Waits on that, not on a time or a count of landings, which a
/// busy machine can miss; fails after a minute rather than hang.
fn settle(
    scene: &mut MapScene,
    map: &Map,
    roughness: &mut RoughnessCache,
    landed: &std::sync::mpsc::Receiver<()>,
) -> Content {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        let content = scene.content(map, roughness);
        if !scene.rings_pending() {
            return content;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the rings land within a minute"
        );
        // A landing wakes the loop; the timeout only covers a wake-up it missed.
        let _ = landed.recv_timeout(std::time::Duration::from_millis(100));
    }
}

#[test]
fn rings_that_land_after_an_edit_patch_only_that_landmass() {
    let (mut map, lands) = map_with_land();
    map.execute(&Command::SetDefaultRoughness {
        roughness: starscript_core::Roughness::new(8.0, 16.0, 3),
    })
    .unwrap();
    let (sender, landed) = std::sync::mpsc::channel();
    let sender = std::sync::Mutex::new(sender);
    let mut scene = MapScene::new(Fonts::bundled());
    scene.compute_rings_in_background(move || {
        let _ = sender.lock().unwrap().send(());
    });
    let mut roughness = RoughnessCache::new();
    // Every Landmass's rings land before the edit, so a late one can't pass for the
    // edited Landmass's.
    let settled = settle(&mut scene, &map, &mut roughness, &landed);
    let mut shore = map.shore(lands[1]).unwrap().clone();
    shore.ripples.spacing += 7.0;
    map.execute(&Command::SetShore {
        ids: vec![lands[1]],
        shore: Some(shore),
    })
    .unwrap();
    scene.content(&map, &mut roughness);
    assert!(scene.rings_pending(), "the edit asks for new rings");
    let after = settle(&mut scene, &map, &mut roughness, &landed);
    let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
    assert_same_content(&after, &fresh);
    let first_path = |content: &Content, id: Id| {
        content
            .groups()
            .iter()
            .find(|g| g.object.is_some_and(|o| o.id == id) && !g.effect)
            .map(|g| g.shapes[0].path.clone())
            .unwrap()
    };
    assert!(
        Arc::ptr_eq(
            &first_path(&settled, lands[0]),
            &first_path(&after, lands[0])
        ),
        "the Landmass nobody touched was not drawn again"
    );
}

fn place(map: &mut Map, parent: Id, xs: &[f64]) -> Vec<Id> {
    let stamps: Vec<starscript_core::PlacedStamp> = xs
        .iter()
        .map(|&x| starscript_core::PlacedStamp {
            id: Id::new(),
            name: None,
            stamp: starscript_core::Stamp::new("base/tree".parse().unwrap(), [x, 33.0]),
        })
        .collect();
    let ids = stamps.iter().map(|placed| placed.id).collect();
    map.execute(&Command::PlaceStamps {
        parent: Some(parent),
        stamps,
    })
    .unwrap();
    ids
}

#[test]
fn stamps_placed_on_top_of_groups_are_patched_in() {
    let (mut map, lands) = map_with_land();
    let layers: Vec<Id> = map.children(None).to_vec();
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let before = scene.content(&map, &mut roughness);
    place(&mut map, layers[0], &[10.0, 11.0, 12.0]);
    let after = assert_matches_fresh(&mut scene, &map, &mut roughness);
    assert!(
        std::ptr::eq(after.groups(), before.groups()),
        "the groups are shared, not rebuilt"
    );
    assert_eq!(after.stamps().len(), before.stamps().len() + 3);
    // Another Group in the same patch, and one more patch after it.
    place(&mut map, layers[2], &[20.0]);
    place(&mut map, layers[0], &[30.0, 31.0]);
    assert_matches_fresh(&mut scene, &map, &mut roughness);
    // The places it recorded followed: edit land, a Stamp, and place again.
    map.execute(&Command::Translate {
        ids: vec![lands[0]],
        offset: [3.0, 3.0],
    })
    .unwrap();
    assert_matches_fresh(&mut scene, &map, &mut roughness);
    let stamp_ids: Vec<Id> = map
        .draw_order()
        .into_iter()
        .filter(|&id| matches!(map.node(id), Some(Node::Object(o)) if matches!(o.kind, ObjectKind::Stamp(_))))
        .collect();
    move_stamp(&mut map, stamp_ids[4], [5.0, 5.0]);
    place(&mut map, layers[2], &[40.0]);
    assert_matches_fresh(&mut scene, &map, &mut roughness);
}

/// `map` with the Groups `ids` dissolved, so what they held sits at the top level.
fn ungrouped(map: &Map, ids: Vec<Id>) -> Map {
    let mut map = map.clone();
    map.execute(&Command::Ungroup { ids }).unwrap();
    map
}

/// What a fresh build of `map` draws, without the versions that edits bumped.
fn drawn(map: &Map) -> (Vec<VectorGroup>, usize) {
    let content = MapScene::new(Fonts::bundled()).content(map, &mut RoughnessCache::new());
    let mut groups = content.groups().to_vec();
    for object in groups.iter_mut().filter_map(|group| group.object.as_mut()) {
        object.version = 0;
    }
    (groups, content.stamps().len())
}

#[test]
fn top_level_objects_draw_as_they_do_in_a_group() {
    let (map, _) = map_with_land();
    let layers: Vec<Id> = map.children(None).to_vec();
    let in_groups = drawn(&map);
    // The Landmasses' ripples still draw beneath all three fills, and only theirs.
    assert_eq!(drawn(&ungrouped(&map, vec![layers[1]])), in_groups);
    // Each stretch of top-level Objects between two Groups is a run of its own.
    assert_eq!(
        drawn(&ungrouped(&map, vec![layers[0], layers[1]])),
        in_groups
    );
    assert_eq!(drawn(&ungrouped(&map, layers)), in_groups);
}

#[test]
fn an_objects_own_opacity_draws_as_a_groups_does() {
    let (map, lands) = map_with_land();
    let layers: Vec<Id> = map.children(None).to_vec();
    let mut faded_group = map.clone();
    faded_group
        .execute(&Command::SetOpacity {
            id: layers[1],
            opacity: 0.5,
        })
        .unwrap();
    let mut faded_objects = ungrouped(&map, vec![layers[1]]);
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    scene.content(&faded_objects, &mut roughness);
    for &id in &lands {
        faded_objects
            .execute(&Command::SetOpacity { id, opacity: 0.5 })
            .unwrap();
        // Patched one Object at a time, the build stays the same as a fresh one.
        assert_matches_fresh(&mut scene, &faded_objects, &mut roughness);
    }
    assert_eq!(drawn(&faded_objects), drawn(&faded_group));
}

#[test]
fn a_hidden_object_is_left_out() {
    let (map, lands) = map_with_land();
    let mut map = ungrouped(&map, vec![map.children(None)[1]]);
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    scene.content(&map, &mut roughness);
    map.execute(&Command::SetVisible {
        id: lands[1],
        visible: false,
    })
    .unwrap();
    let content = assert_matches_fresh(&mut scene, &map, &mut roughness);
    assert!(
        content
            .groups()
            .iter()
            .all(|group| group.object.is_none_or(|object| object.id != lands[1]))
    );
}

#[test]
fn stamps_placed_on_top_of_the_top_level_are_patched_in() {
    let (map, _) = map_with_land();
    let mut map = ungrouped(&map, map.children(None).to_vec());
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let before = scene.content(&map, &mut roughness);
    let place_on_top = |map: &mut Map, xs: &[f64]| {
        let stamps = xs
            .iter()
            .map(|&x| starscript_core::PlacedStamp {
                id: Id::new(),
                name: None,
                stamp: starscript_core::Stamp::new("base/tree".parse().unwrap(), [x, 33.0]),
            })
            .collect();
        map.execute(&Command::PlaceStamps {
            parent: None,
            stamps,
        })
        .unwrap();
    };
    place_on_top(&mut map, &[10.0, 11.0]);
    let after = assert_matches_fresh(&mut scene, &map, &mut roughness);
    assert!(
        std::ptr::eq(after.groups(), before.groups()),
        "the groups are shared, not rebuilt"
    );
    assert_eq!(after.stamps().len(), before.stamps().len() + 2);
    // The Stamps just placed are part of the run the next ones go on top of.
    place_on_top(&mut map, &[12.0]);
    let again = assert_matches_fresh(&mut scene, &map, &mut roughness);
    assert!(std::ptr::eq(again.groups(), before.groups()));
}

#[test]
fn placing_under_other_things_rebuilds() {
    let (mut map, _) = map_with_land();
    let layers: Vec<Id> = map.children(None).to_vec();
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    scene.content(&map, &mut roughness);
    // Below the Group's other Stamps.
    map.execute(&Command::CreateStamp {
        id: Id::new(),
        parent: Some(layers[0]),
        index: Some(0),
        stamp: Box::new(starscript_core::Stamp::new(
            "base/tree".parse().unwrap(),
            [1.0, 2.0],
        )),
    })
    .unwrap();
    assert_matches_fresh(&mut scene, &map, &mut roughness);
    // Into a Group that holds a Group on top of its Objects.
    let inner = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id: inner,
        parent: Some(layers[0]),
        index: None,
        name: "Inner".into(),
    })
    .unwrap();
    scene.content(&map, &mut roughness);
    place(&mut map, layers[0], &[8.0]);
    assert_matches_fresh(&mut scene, &map, &mut roughness);
    // A Landmass is not a Stamp.
    map.execute(&Command::CreateLandmass {
        id: Id::new(),
        parent: Some(layers[1]),
        index: None,
        geometry: square(600.0, 50.0),
        fill: None,
    })
    .unwrap();
    assert_matches_fresh(&mut scene, &map, &mut roughness);
}

#[test]
fn changing_a_map_wide_default_redraws_the_land_and_leaves_the_stamps() {
    let (mut map, _) = map_with_land();
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let before = scene.content(&map, &mut roughness);
    for (amount, scale) in [(6.0, 12.0), (9.0, 18.0)] {
        map.execute(&Command::SetDefaultRoughness {
            roughness: starscript_core::Roughness::new(amount, scale, 3),
        })
        .unwrap();
        let after = assert_matches_fresh(&mut scene, &map, &mut roughness);
        assert!(
            std::ptr::eq(after.stamps(), before.stamps()),
            "no Stamp is copied when no group count changes"
        );
    }
    let mut shore = map
        .shore(map.children(Some(map.children(None)[1]))[0])
        .unwrap()
        .clone();
    shore.ripples.count += 2;
    map.execute(&Command::SetDefaultShore {
        kind: starscript_core::ShoreKind::Landmass,
        shore,
    })
    .unwrap();
    let grown = assert_matches_fresh(&mut scene, &map, &mut roughness);
    assert!(grown.groups().len() > before.groups().len());
}

#[test]
fn outlines_that_land_redraw_only_their_objects_and_until_then_the_last_ones_stand() {
    let (mut map, lands) = map_with_land();
    // One Landmass has its own Roughness, so a change to the default is not its.
    map.execute(&Command::SetRoughness {
        ids: vec![lands[0]],
        roughness: Some(starscript_core::Roughness::new(4.0, 20.0, 9)),
    })
    .unwrap();
    map.execute(&Command::SetDefaultRoughness {
        roughness: starscript_core::Roughness::new(6.0, 14.0, 2),
    })
    .unwrap();
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let before = scene.content(&map, &mut roughness);
    // The default changes, and a rebuild is started but not yet run.
    map.execute(&Command::SetDefaultRoughness {
        roughness: starscript_core::Roughness::new(11.0, 22.0, 4),
    })
    .unwrap();
    let rebuild = roughness.rebuild(&map);
    assert_eq!(rebuild.len(), 2, "the two without their own Roughness");
    let meanwhile = scene.content(&map, &mut roughness);
    assert_same_content(&meanwhile, &before);
    // The outlines land.
    rebuild.run(|| {});
    let after = scene.content(&map, &mut roughness);
    let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
    assert_same_content(&after, &fresh);
    let first_path = |content: &Content, id: Id| {
        content
            .groups()
            .iter()
            .find(|g| g.object.is_some_and(|o| o.id == id) && !g.effect)
            .map(|g| g.shapes[0].path.clone())
            .unwrap()
    };
    assert!(
        Arc::ptr_eq(
            &first_path(&meanwhile, lands[0]),
            &first_path(&after, lands[0])
        ),
        "the Landmass with its own Roughness was not drawn again"
    );
    assert!(!Arc::ptr_eq(
        &first_path(&meanwhile, lands[1]),
        &first_path(&after, lands[1])
    ));
}

#[test]
fn an_erase_inside_land_strokes_the_new_hole_apart_from_the_coast() {
    let (mut map, lands) = map_with_land();
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let outline = |content: &Content| -> Vec<Arc<Path>> {
        content
            .groups()
            .iter()
            .find(|g| {
                g.object.is_some_and(|o| o.id == lands[0])
                    && !g.effect
                    && g.shapes
                        .iter()
                        .all(|s| matches!(s.paint, Paint::Stroke { .. }))
            })
            .map(|g| g.shapes.iter().map(|s| s.path.clone()).collect())
            .unwrap()
    };
    let before = outline(&scene.content(&map, &mut roughness));
    assert_eq!(before.len(), 1, "no holes, one path");
    map.execute(&Command::SubtractRegion {
        ids: vec![lands[0]],
        region: MultiPolygon(vec![Polygon {
            exterior: vec![[40.0, 140.0], [60.0, 140.0], [60.0, 160.0], [40.0, 160.0]],
            holes: Vec::new(),
        }]),
    })
    .unwrap();
    let after = outline(&scene.content(&map, &mut roughness));
    assert_eq!(after.len(), 2, "the coast, then the hole");
    assert!(
        before[0].iter().eq(after[0].iter()),
        "the coast's path is as it was, so its mesh is kept"
    );
    // Begin, three lines and the close: the hole's four corners.
    assert_eq!(after[1].iter().count(), 5);
}
