use super::*;

/// A map with a Landmass from x 0 to 300 and a Lake straddling its east coast, both in one
/// Group, and Stamps on top in a Group above. The Stamps are the last of the Objects.
fn map_with_a_lake_on_the_coast() -> (Map, Id, Id, Vec<Id>) {
    let (mut map, trees, stamps) = map_with_stamps(5);
    let layer = Id::new();
    map.execute(&Command::CreateEmptyGroup {
        id: layer,
        parent: None,
        index: Some(0),
        name: "Land".into(),
    })
    .unwrap();
    let (land, lake) = (Id::new(), Id::new());
    map.execute(&Command::CreateLandmass {
        id: land,
        parent: Some(layer),
        index: None,
        geometry: square(0.0, 300.0),
        fill: None,
    })
    .unwrap();
    map.execute(&Command::CreateLake {
        id: lake,
        parent: Some(layer),
        index: None,
        geometry: square(250.0, 100.0),
        fill: None,
    })
    .unwrap();
    assert_eq!(map.children(None), [layer, trees]);
    (map, land, lake, stamps)
}

/// A Lake is clipped to the land under it, less the Coastline's stroke, so it shows
/// nothing over the sea and the Coastline draws unbroken across it (#948).
#[test]
fn a_lake_shows_only_on_land_and_leaves_the_coastline_whole() {
    let (map, land, lake, _) = map_with_a_lake_on_the_coast();
    let content = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
    let [clip] = content.clips() else {
        panic!("one scope, the Lake's: {:?}", content.clips().len())
    };
    let drawn: Vec<usize> = (0..content.groups().len())
        .filter(|&i| content.groups()[i].object.is_some_and(|o| o.id == lake))
        .collect();
    assert!(!drawn.is_empty());
    assert!(drawn.iter().all(|i| clip.groups.contains(i)), "{drawn:?}");
    // The Landmass itself is not clipped.
    let first_land = content
        .groups()
        .iter()
        .position(|g| g.object.is_some_and(|o| o.id == land))
        .unwrap();
    assert!(!clip.groups.contains(&first_land));
    assert_eq!(clip.land.len(), 1, "the Landmass's fill");
    let width = map.shore(land).unwrap().outline.width as f32;
    let [hole] = clip.holes.as_slice() else {
        panic!("the Coastline: {:?}", clip.holes.len())
    };
    assert!(
        hole.shapes
            .iter()
            .all(|shape| shape.paint == Paint::Stroke { width })
    );
}

/// A Lake with no land under it is clipped to nothing, so it does not show.
#[test]
fn a_lake_on_open_sea_shows_nothing() {
    let mut map = Map::new(Canvas::new(400, 400, Scale::new(1.0, DistanceUnit::Miles)));
    let lake = Id::new();
    map.execute(&Command::CreateLake {
        id: lake,
        parent: None,
        index: None,
        geometry: square(50.0, 100.0),
        fill: None,
    })
    .unwrap();
    let content = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
    let [clip] = content.clips() else {
        panic!("{:?}", content.clips().len())
    };
    assert!(clip.land.is_empty());
    assert_eq!(clip.groups, 0..content.groups().len());
}

/// The Lake's scope does not stop the Stamps above from being patched and added in place.
#[test]
fn stamps_on_a_map_with_a_lake_are_still_patched() {
    let (mut map, _, _, stamps) = map_with_a_lake_on_the_coast();
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let before = scene.content(&map, &mut roughness);
    move_stamp(&mut map, stamps[2], [5.0, 60.0]);
    let patched = scene.content(&map, &mut roughness);
    assert!(std::ptr::eq(patched.groups(), before.groups()), "patched");
    let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
    assert_same_content(&patched, &fresh);
    assert_same_clips(&patched, &fresh);
    map.execute(&Command::CreateStamp {
        id: Id::new(),
        parent: map.parent(stamps[0]),
        index: None,
        stamp: Box::new(starscript_core::Stamp::new(
            "base/tree".parse().unwrap(),
            [70.0, 50.0],
        )),
    })
    .unwrap();
    let added = scene.content(&map, &mut roughness);
    assert!(std::ptr::eq(added.groups(), before.groups()), "patched");
    let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
    assert_same_content(&added, &fresh);
    assert_same_clips(&added, &fresh);
}

/// Editing the land under a Lake builds the Lake's scope again, from the new outline.
#[test]
fn moving_the_land_under_a_lake_moves_its_scope() {
    let (mut map, land, _, _) = map_with_a_lake_on_the_coast();
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let before = scene.content(&map, &mut roughness);
    map.execute(&Command::Translate {
        ids: vec![land],
        offset: [40.0, 0.0],
    })
    .unwrap();
    let after = scene.content(&map, &mut roughness);
    assert_ne!(after.clips()[0].land, before.clips()[0].land);
    let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
    assert_same_content(&after, &fresh);
    assert_same_clips(&after, &fresh);
}

/// A Stamp added to the top of an attached Group joins the Group's scope in place.
#[test]
fn a_stamp_added_to_an_attached_group_joins_its_scope() {
    let (mut map, _) = map_with_land();
    let layers: Vec<Id> = map.children(None).to_vec();
    map.execute(&Command::SetAttached {
        id: layers[2],
        attached: true,
    })
    .unwrap();
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    scene.content(&map, &mut roughness);
    map.execute(&Command::CreateStamp {
        id: Id::new(),
        parent: Some(layers[2]),
        index: None,
        stamp: Box::new(starscript_core::Stamp::new(
            "base/tree".parse().unwrap(),
            [40.0, 10.0],
        )),
    })
    .unwrap();
    let added = scene.content(&map, &mut roughness);
    let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
    assert_same_content(&added, &fresh);
    assert_same_clips(&added, &fresh);
    assert_eq!(
        added.stamps().iter().filter(|s| s.clip.is_some()).count(),
        3
    );
}

/// `map_with_land` in the Inked Shore look, so its Landmasses draw hugging water lines.
fn map_with_inked_land() -> (Map, Vec<Id>) {
    let (mut map, lands) = map_with_land();
    map.execute(&Command::SetDefaultShore {
        kind: starscript_core::ShoreKind::Landmass,
        shore: ShoreStyle::landmass_default(),
    })
    .unwrap();
    (map, lands)
}

/// The groups that draw `id`, in order.
fn groups_of(content: &Content, id: Id) -> Vec<VectorGroup> {
    content
        .groups()
        .iter()
        .filter(|g| g.object.is_some_and(|o| o.id == id))
        .cloned()
        .collect()
}

/// Whether `after` draws the very paths of `before`, shape for shape.
fn same_paths(before: &[VectorGroup], after: &[VectorGroup]) -> bool {
    before.len() == after.len()
        && before.iter().zip(after).all(|(x, y)| {
            x.shapes.len() == y.shapes.len()
                && x.shapes
                    .iter()
                    .zip(&y.shapes)
                    .all(|(a, b)| Arc::ptr_eq(&a.path, &b.path))
        })
}

fn translate(map: &mut Map, id: Id, offset: [f64; 2]) {
    map.execute(&Command::Translate {
        ids: vec![id],
        offset,
    })
    .unwrap();
}

/// While a gesture is live, a moved Landmass draws its fill, shading, coast, ripples and
/// water lines from the paths it had, moved by the drag; the others are left alone.
#[test]
fn a_live_move_draws_the_last_groups_moved() {
    let (mut map, lands) = map_with_inked_land();
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let before = scene.content(&map, &mut roughness);
    scene.set_live(true);
    translate(&mut map, lands[1], [30.0, 20.0]);
    let first = scene.content(&map, &mut roughness);
    translate(&mut map, lands[1], [5.0, -4.0]);
    let after = scene.content(&map, &mut roughness);
    let (moved, now) = (groups_of(&before, lands[1]), groups_of(&after, lands[1]));
    assert!(moved.len() >= 4, "ripples, fill, shading and coast");
    assert!(
        moved.iter().any(|g| g.effect),
        "the Inked water lines or wave marks"
    );
    assert!(same_paths(&moved, &now));
    assert!(now.iter().all(|g| g.offset == [35.0, 16.0]));
    assert!(
        groups_of(&first, lands[1])
            .iter()
            .all(|g| g.offset == [30.0, 20.0])
    );
    for &other in [lands[0], lands[2]].iter() {
        assert_eq!(groups_of(&before, other), groups_of(&after, other));
    }
    assert_eq!(before.groups().len(), after.groups().len());
}

/// Without a live gesture a moved Landmass draws new paths where it is.
#[test]
fn a_move_that_is_not_live_draws_anew() {
    let (mut map, lands) = map_with_inked_land();
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let before = scene.content(&map, &mut roughness);
    translate(&mut map, lands[1], [30.0, 20.0]);
    let after = assert_matches_fresh(&mut scene, &map, &mut roughness);
    let now = groups_of(&after, lands[1]);
    assert!(now.iter().all(|g| g.offset == [0.0, 0.0]));
    let fills = |groups: &[VectorGroup]| -> Vec<Arc<Path>> {
        groups
            .iter()
            .filter(|g| !g.effect)
            .map(|g| g.shapes[0].path.clone())
            .collect()
    };
    let (old, new) = (fills(&groups_of(&before, lands[1])), fills(&now));
    assert!(old.iter().zip(&new).all(|(a, b)| !Arc::ptr_eq(a, b)));
}

/// Once the gesture ends the moved Landmass is drawn anew, as a scene that was never live
/// draws it.
#[test]
fn ending_a_live_gesture_draws_moved_objects_anew() {
    let (mut map, lands) = map_with_inked_land();
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    scene.content(&map, &mut roughness);
    scene.set_live(true);
    for step in [[30.0, 20.0], [12.5, -7.25]] {
        translate(&mut map, lands[1], step);
        scene.content(&map, &mut roughness);
    }
    assert!(scene.offset_ids.contains(&lands[1]));
    scene.set_live(false);
    let settled = assert_matches_fresh(&mut scene, &map, &mut roughness);
    assert!(settled.groups().iter().all(|g| g.offset == [0.0, 0.0]));
    assert!(scene.offset_ids.is_empty());
    // Nothing left to settle: the content stands.
    let again = scene.content(&map, &mut roughness);
    assert!(same_paths(settled.groups(), again.groups()));
}

/// Export is never live: during a live move it draws the moved Landmass anew where it is,
/// as a scene that was never live draws it.
#[test]
fn complete_content_during_a_live_move_is_not_live() {
    let (mut map, lands) = map_with_inked_land();
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    scene.content(&map, &mut roughness);
    scene.set_live(true);
    translate(&mut map, lands[1], [30.0, 20.0]);
    let live = scene.content(&map, &mut roughness);
    assert!(
        groups_of(&live, lands[1])
            .iter()
            .all(|g| g.offset == [30.0, 20.0])
    );
    let exported = scene.complete_content(&map, &mut roughness);
    let fresh = MapScene::new(Fonts::bundled()).complete_content(&map, &mut RoughnessCache::new());
    assert_same_content(&exported, &fresh);
    assert!(exported.groups().iter().all(|g| g.offset == [0.0, 0.0]));
    assert!(scene.live, "the gesture is still live after export");
}

/// A live full build that reuses an unmoved Landmass's groups does not mark it moved.
#[test]
fn a_live_build_does_not_mark_unmoved_objects_moved() {
    let (map, lands) = map_with_inked_land();
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    scene.content(&map, &mut roughness);
    scene.set_live(true);
    scene.invalidate();
    let live = scene.content(&map, &mut roughness);
    assert!(
        groups_of(&live, lands[1])
            .iter()
            .all(|g| g.offset == [0.0, 0.0])
    );
    assert!(scene.offset_ids.is_empty());
}

/// A live gesture that does more than move a Landmass, or changes how it draws, draws it
/// anew: only its fill and coast may still be drawn from the paths it had, moved, until
/// the gesture ends.
#[test]
fn a_live_reshape_or_restyle_draws_anew() {
    let edits: [fn(&mut Map, Id); 3] = [
        |map, id| {
            map.execute(&Command::MoveNodes {
                id,
                nodes: vec![starscript_core::NodeRef {
                    part: 0,
                    ring: 0,
                    index: 0,
                }],
                offset: [-10.0, -5.0],
            })
            .unwrap();
        },
        |map, id| {
            let mut shore = map.shore(id).unwrap().clone();
            shore.outline.width += 1.0;
            map.execute(&Command::SetShore {
                ids: vec![id],
                shore: Some(shore),
            })
            .unwrap();
            translate(map, id, [3.0, 0.0]);
        },
        |map, id| {
            map.execute(&Command::SetOpacity { id, opacity: 0.5 })
                .unwrap();
            translate(map, id, [3.0, 0.0]);
        },
    ];
    for edit in edits {
        let (mut map, lands) = map_with_inked_land();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        let before = scene.content(&map, &mut roughness);
        scene.set_live(true);
        edit(&mut map, lands[1]);
        let after = scene.content(&map, &mut roughness);
        let now = groups_of(&after, lands[1]);
        assert!(!same_paths(&groups_of(&before, lands[1]), &now));
        // Its shading, water lines and ripples are drawn anew where it is; at most its
        // fill and coast are moved.
        let moved = now.iter().filter(|g| g.offset != [0.0, 0.0]).count();
        assert!(moved <= 2 && moved < now.len(), "{moved} of {}", now.len());
        scene.set_live(false);
        let settled = assert_matches_fresh(&mut scene, &map, &mut roughness);
        assert!(settled.groups().iter().all(|g| g.offset == [0.0, 0.0]));
    }
}

/// An Option-drag copies the Landmass anew each frame; from its second frame the copy
/// draws its first frame's groups, moved.
#[test]
fn a_live_copy_draws_its_first_frame_moved() {
    let (mut map, lands) = map_with_inked_land();
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    scene.content(&map, &mut roughness);
    scene.set_live(true);
    let copy = Id::new();
    let duplicate = |map: &mut Map, offset: [f64; 2]| {
        map.execute(&Command::Duplicate {
            ids: vec![lands[1]],
            new_ids: vec![copy],
            offset,
        })
        .unwrap()
    };
    let undo = duplicate(&mut map, [10.0, 300.0]);
    let first = groups_of(&scene.content(&map, &mut roughness), copy);
    assert!(!first.is_empty());
    assert!(first.iter().all(|g| g.offset == [0.0, 0.0]));
    map.revert(undo);
    duplicate(&mut map, [25.0, 310.0]);
    let second = groups_of(&scene.content(&map, &mut roughness), copy);
    assert!(same_paths(&first, &second));
    assert!(second.iter().all(|g| g.offset == [15.0, 10.0]));
    scene.set_live(false);
    assert_matches_fresh(&mut scene, &map, &mut roughness);
}
/// The paths of every shape of `groups`, in order.
fn paths_of(groups: &[VectorGroup]) -> Vec<Arc<Path>> {
    groups
        .iter()
        .flat_map(|g| g.shapes.iter().map(|shape| shape.path.clone()))
        .collect()
}

/// Whether every path of `masks` is one of the paths `id` draws in `content`.
fn masks_share_paths(content: &Content, id: Id, masks: &[VectorGroup]) -> bool {
    let own = paths_of(&groups_of(content, id));
    paths_of(masks)
        .iter()
        .all(|path| own.iter().any(|drawn| Arc::ptr_eq(drawn, path)))
}

/// A Lake's scope is masked with the very paths of the Landmass's fill and Coastline, and
/// names the Landmass, so the masks' tessellation is cached with it.
#[test]
fn a_scopes_masks_share_the_outline_paths_of_their_landmass() {
    let (map, land, _, _) = map_with_a_lake_on_the_coast();
    let content = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
    let [clip] = content.clips() else {
        panic!("{:?}", content.clips().len())
    };
    assert!(masks_share_paths(&content, land, &clip.land));
    assert!(masks_share_paths(&content, land, &clip.holes));
    let version = map.version(land);
    assert!(
        clip.land
            .iter()
            .chain(&clip.holes)
            .all(|g| g.object.map(|o| (o.id, Some(o.version))) == Some((land, version)))
    );
}

/// While a gesture is live, moving the land under a Lake patches the content: the Lake's
/// scope is masked by the Landmass's last paths, moved, and once it ends, anew.
#[test]
fn a_live_move_of_the_land_under_a_lake_moves_its_masks() {
    let (mut map, land, lake, _) = map_with_a_lake_on_the_coast();
    let mut scene = MapScene::new(Fonts::bundled());
    let mut roughness = RoughnessCache::new();
    let before = scene.content(&map, &mut roughness);
    let build = scene.build;
    scene.set_live(true);
    translate(&mut map, land, [30.0, 20.0]);
    scene.content(&map, &mut roughness);
    translate(&mut map, land, [5.0, -4.0]);
    let after = scene.content(&map, &mut roughness);
    assert_eq!(scene.build, build, "patched, not built again");
    assert!(std::ptr::eq(after.stamps(), before.stamps()), "Stamps kept");
    assert!(same_paths(
        &groups_of(&before, lake),
        &groups_of(&after, lake)
    ));
    let (was, now) = (&before.clips()[0], &after.clips()[0]);
    assert_eq!(was.groups, now.groups);
    assert!(!now.land.is_empty() && !now.holes.is_empty());
    assert!(same_paths(&was.land, &now.land));
    assert!(same_paths(&was.holes, &now.holes));
    assert!(
        now.land
            .iter()
            .chain(&now.holes)
            .all(|g| g.offset == [35.0, 16.0])
    );
    scene.set_live(false);
    let settled = assert_matches_fresh(&mut scene, &map, &mut roughness);
    let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
    assert_same_clips(&settled, &fresh);
    assert!(scene.offset_ids.is_empty());
}

/// Without a live gesture, an edit to the land under a Lake, or to the Lake, patches the
/// content and masks the scope anew, as a fresh build would.
#[test]
fn editing_land_or_water_on_a_clipped_map_patches_it() {
    let edits: [fn(&mut Map, Id, Id); 3] = [
        |map, land, _| {
            map.execute(&Command::MoveNodes {
                id: land,
                nodes: vec![starscript_core::NodeRef {
                    part: 0,
                    ring: 0,
                    index: 0,
                }],
                offset: [-10.0, -5.0],
            })
            .unwrap();
        },
        |map, land, _| translate(map, land, [12.0, 3.0]),
        |map, _, lake| translate(map, lake, [-20.0, 6.0]),
    ];
    for edit in edits {
        let (mut map, land, lake, _) = map_with_a_lake_on_the_coast();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        scene.content(&map, &mut roughness);
        let build = scene.build;
        edit(&mut map, land, lake);
        let patched = assert_matches_fresh(&mut scene, &map, &mut roughness);
        assert_eq!(scene.build, build, "patched, not built again");
        let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        assert_same_clips(&patched, &fresh);
        let clip = &patched.clips()[0];
        assert!(masks_share_paths(&patched, land, &clip.land));
        assert!(masks_share_paths(&patched, land, &clip.holes));
    }
}
