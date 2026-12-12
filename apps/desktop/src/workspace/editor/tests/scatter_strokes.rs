//! Scatter strokes and the Stamp eraser.

use super::*;

/// The Stamps directly in `group` and in the Groups inside it, where scatter strokes put them.
fn stamps_in(editor: &Editor, group: Id) -> Vec<Stamp> {
    editor
        .map()
        .children(Some(group))
        .iter()
        .flat_map(|&id| match editor.map().node(id) {
            Some(Node::Group(_)) => stamps_in(editor, id),
            _ => editor.stamp(id).cloned().into_iter().collect(),
        })
        .collect()
}

#[test]
fn a_scatter_stroke_that_places_nothing_leaves_no_group() {
    let (mut editor, group) = editor_with_island();
    editor.scatter.placement = starscript_core::scatter::Placement::Water;
    editor.brush_size = 10.0;
    let before = editor.map().children(Some(group)).len();
    let undo_steps = editor.session().undo_len();
    assert!(
        !editor.scatter_stamps(&[[40.0, 40.0]]),
        "all land, no water"
    );
    assert_eq!(editor.map().children(Some(group)).len(), before);
    assert_eq!(editor.session().undo_len(), undo_steps);
}

#[test]
fn a_scatter_stroke_is_one_undo_step_and_land_only_keeps_off_water_and_lakes() {
    let (mut editor, group) = editor_with_island();
    let before = editor.map().children(Some(group)).len();
    assert!(editor.scatter_stamps(&[[20.0, 100.0], [180.0, 100.0]]));
    assert_eq!(editor.undo_label(), Some("Scatter Stamps"));
    let placed = stamps_in(&editor, group);
    assert!(placed.len() > 10, "{}", placed.len());
    let lake = square(80.0, 120.0);
    for stamp in &placed {
        let [x, y] = stamp.position;
        assert!((0.0..=200.0).contains(&x) && (0.0..=200.0).contains(&y));
        assert!(!lake.contains(stamp.position), "{:?}", stamp.position);
    }
    editor.undo();
    assert_eq!(editor.map().children(Some(group)).len(), before);
}

#[test]
fn a_scatter_stroke_places_its_stamps_around_the_stamp_tool_scale() {
    let (mut editor, group) = editor_with_island();
    editor.stamp_scale = 3.0;
    editor.scatter.size_jitter = 0.2;
    assert!(editor.scatter_stamps(&[[20.0, 100.0], [180.0, 100.0]]));
    let placed = stamps_in(&editor, group);
    assert!(placed.len() > 10, "{}", placed.len());
    for stamp in &placed {
        assert!(
            (3.0 * 0.8..=3.0 * 1.2).contains(&stamp.scale),
            "{}",
            stamp.scale
        );
    }
    // The jitter does vary them, around 300% rather than 100%.
    assert!(placed.iter().any(|s| s.scale != 3.0));
    let mean = placed.iter().map(|s| s.scale).sum::<f64>() / placed.len() as f64;
    assert!((mean - 3.0).abs() < 0.2, "{mean}");
}

#[test]
fn scatter_size_still_sets_the_scatter_radius() {
    let (mut editor, group) = editor_with_island();
    editor.scatter.placement = starscript_core::scatter::Placement::Anywhere;
    let center = [100.0, 100.0];
    let distance = |stamp: &Stamp| {
        let [x, y] = stamp.position;
        (x - center[0]).hypot(y - center[1])
    };
    editor.brush_size = 40.0;
    editor.stamp_scale = 4.0;
    assert!(editor.scatter_stamps(&[center]));
    let small = stamps_in(&editor, group);
    assert!(!small.is_empty());
    assert!(small.iter().all(|s| distance(s) <= 20.0 + 1e-9));
    editor.undo();

    editor.brush_size = 200.0;
    assert!(editor.scatter_stamps(&[center]));
    let large = stamps_in(&editor, group);
    assert!(large.iter().all(|s| distance(s) <= 100.0 + 1e-9));
    assert!(large.iter().any(|s| distance(s) > 20.0));
}

#[test]
fn water_only_scatters_off_the_land() {
    let (mut editor, group) = editor_with_island();
    editor.scatter.placement = starscript_core::scatter::Placement::Water;
    assert!(editor.scatter_stamps(&[[100.0, 100.0], [300.0, 300.0]]));
    let land = square(0.0, 200.0);
    let lake = square(80.0, 120.0);
    for stamp in stamps_in(&editor, group) {
        assert!(!land.contains(stamp.position) || lake.contains(stamp.position));
    }
}

#[test]
fn the_stamp_eraser_only_touches_the_active_group() {
    let (mut editor, group) = editor_with_island();
    editor.scatter.placement = starscript_core::scatter::Placement::Anywhere;
    assert!(editor.scatter_stamps(&[[100.0, 100.0]]));
    let other = editor.new_empty_group().unwrap();
    assert!(editor.scatter_stamps(&[[100.0, 100.0]]));
    assert_eq!(editor.active_group(), Some(other));
    let (here, there) = (
        stamps_in(&editor, other).len(),
        stamps_in(&editor, group).len(),
    );
    assert!(here > 0 && there > 0);

    assert!(editor.erase_stamps(&[[100.0, 100.0]]));
    assert_eq!(editor.undo_label(), Some("Delete"));
    assert_eq!(stamps_in(&editor, other).len(), 0);
    assert_eq!(
        stamps_in(&editor, group).len(),
        there,
        "the other Layer is intact"
    );
    editor.undo();
    assert_eq!(stamps_in(&editor, other).len(), here);
}
