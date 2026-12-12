//! Where new Objects go: the active Group or the top level.

use super::*;

#[test]
fn a_new_map_has_no_group_and_new_objects_go_to_the_top_level() {
    use starscript_core::{Canvas, DistanceUnit, Scale};
    let canvas = Canvas::new(1000, 800, Scale::new(1.0, DistanceUnit::Miles));
    let (map, groups, problem) = crate::new_map::start_map(canvas);
    assert_eq!(problem, None);
    let mut editor = editor_with_assets();
    *editor.map_mut() = map;
    editor.set_default_groups(groups);
    assert_eq!(editor.active_group(), None);
    assert!(editor.map().children(None).is_empty());

    editor.selected_asset = Some(asset("test-pack/castle"));
    let stamp = editor.place_stamp([40.0, 50.0]).unwrap();
    let (label, gesture) = editor.place_label([60.0, 50.0]).unwrap();
    editor.end_gesture(gesture);
    // Tools never create a Group.
    assert_eq!(editor.map().children(None), [stamp, label]);
    assert_eq!(editor.active_group(), None);
}

#[test]
fn new_objects_go_into_the_active_group_whatever_their_kind() {
    use starscript_core::{Canvas, DistanceUnit, Scale};
    let canvas = Canvas::new(1000, 800, Scale::new(1.0, DistanceUnit::Miles));
    let (map, groups, _) = crate::new_map::start_map(canvas);
    let mut editor = editor_with_assets();
    *editor.map_mut() = map;
    editor.set_default_groups(groups);
    let group = editor.new_empty_group().unwrap();
    assert_ne!(Some(group), groups.land);

    editor.selected_asset = Some(asset("test-pack/castle"));
    let stamp = editor.place_stamp([40.0, 50.0]).unwrap();
    assert_eq!(editor.map().parent(stamp), Some(group));
    let (label, gesture) = editor.place_label([60.0, 50.0]).unwrap();
    editor.end_gesture(gesture);
    assert_eq!(editor.map().parent(label), Some(group));
}

#[test]
fn with_no_group_active_select_all_eraser_and_paste_act_on_the_top_level() {
    let mut editor = editor_with_assets();
    editor.selected_asset = Some(asset("test-pack/castle"));
    let top = editor.place_stamp([40.0, 50.0]).unwrap();
    let group = editor.new_empty_group().unwrap();
    let inside = editor.place_stamp([40.0, 50.0]).unwrap();
    assert_eq!(editor.map().parent(inside), Some(group));
    editor.session_mut().set_active_group(None);

    // Select All takes the top-level Objects only, which a Group is not.
    editor.select_all();
    assert_eq!(editor.selection(), &[top]);

    // Paste with nothing selected goes on top of the top level.
    assert!(editor.copy_selection());
    editor.deselect();
    editor.session_mut().set_active_group(None);
    let pasted = editor.paste([300.0, 300.0]).unwrap();
    assert_eq!(pasted.len(), 1);
    assert_eq!(editor.map().parent(pasted[0]), None);
    assert_eq!(editor.map().children(None).last(), Some(&pasted[0]));

    // The Stamp eraser removes top-level Stamps and leaves the Group's.
    editor.session_mut().set_active_group(None);
    assert!(editor.erase_stamps(&[[40.0, 50.0]]));
    assert!(!editor.map().contains(top));
    assert!(editor.map().contains(inside));
}
