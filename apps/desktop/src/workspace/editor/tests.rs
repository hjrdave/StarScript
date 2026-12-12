//! Editor tests. One file because they share the helpers below; each test drives the Editor
//! the way a tool would.

use super::*;
use starscript_core::{Canvas, DistanceUnit, Membership, Scale};

fn editor() -> Editor {
    Editor::new(Map::new(Canvas::new(
        100,
        100,
        Scale::new(1.0, DistanceUnit::Miles),
    )))
}

#[test]
fn new_groups_go_above_the_active_one_and_get_selected() {
    let mut editor = editor();
    let first = editor.new_empty_group().unwrap();
    let second = editor.new_empty_group().unwrap();
    editor.select(vec![first]);
    let third = editor.new_empty_group().unwrap();
    assert_eq!(editor.map().children(None), &[first, third, second]);
    assert_eq!(editor.selection(), &[third]);
    assert_eq!(editor.active_group(), Some(third));
}

#[test]
fn duplicating_selects_the_copy_and_is_one_named_undo_step() {
    let mut editor = editor();
    let first = editor.new_empty_group().unwrap();
    let second = editor.new_empty_group().unwrap();
    editor.select(vec![first]);
    let copy = editor.duplicate_selection().unwrap();
    assert_eq!(editor.map().children(None), &[first, copy[0], second]);
    assert_eq!(editor.selection(), &copy[..]);
    assert_eq!(editor.undo_label(), Some("Duplicate Group"));
    editor.undo();
    assert_eq!(editor.map().children(None), &[first, second]);
}

fn add_stamp(editor: &mut Editor, group: Id, x: f64, y: f64) -> Id {
    let id = Id::new();
    assert!(
        editor
            .run(Command::CreateStamp {
                id,
                parent: Some(group),
                index: None,
                stamp: Box::new(Stamp::new("pack/asset".parse().unwrap(), [x, y])),
            })
            .is_ok()
    );
    id
}

fn stamp_position(editor: &Editor, id: Id) -> [f64; 2] {
    editor.stamp(id).unwrap().position
}

#[test]
fn a_paste_puts_the_middle_of_the_copied_objects_under_the_point() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    let a = add_stamp(&mut editor, group, 10.0, 10.0);
    let b = add_stamp(&mut editor, group, 30.0, 20.0);
    editor.select(vec![a, b]);
    assert!(editor.copy_selection());
    // The middle of the two Stamps is (20, 15).
    let pasted = editor.paste([100.0, 200.0]).unwrap();
    assert_eq!(pasted.len(), 2);
    assert_eq!(stamp_position(&editor, pasted[0]), [90.0, 195.0]);
    assert_eq!(stamp_position(&editor, pasted[1]), [110.0, 205.0]);
    assert_eq!(editor.selection(), &pasted[..]);
    // The originals stay where they were, and one undo removes the paste.
    assert_eq!(stamp_position(&editor, a), [10.0, 10.0]);
    assert_eq!(editor.undo_label(), Some("Paste"));
    editor.undo();
    assert_eq!(editor.map().children(Some(group)), &[a, b]);
}

fn member(editor: &Editor, id: Id) -> Membership {
    match editor.map().node(id) {
        Some(Node::Object(object)) => object.membership,
        _ => panic!("an Object"),
    }
}

#[test]
fn a_paste_joins_the_board_under_the_paste_point_in_one_undo_step() {
    let mut editor = editor();
    let board = editor.new_art_board().unwrap();
    let group = editor.new_empty_group().unwrap();
    let a = add_stamp(&mut editor, group, 10.0, 10.0);
    editor.select(vec![a]);
    assert!(editor.copy_selection());
    assert_eq!(member(&editor, a), Membership::Canvas);

    // The Artboard starts 256 units right of the 100 wide Canvas.
    let on_board = editor.paste([400.0, 50.0]).unwrap();
    assert_eq!(member(&editor, on_board[0]), Membership::Board(board));
    assert_eq!(editor.undo_label(), Some("Paste"));
    editor.undo();
    assert!(
        editor.map().node(on_board[0]).is_none(),
        "one undo removes it"
    );

    let on_canvas = editor.paste([20.0, 20.0]).unwrap();
    assert_eq!(member(&editor, on_canvas[0]), Membership::Canvas);
    let off = editor.paste([200.0, 50.0]).unwrap();
    assert_eq!(member(&editor, off[0]), Membership::OffCanvas);
    // The original did not change.
    assert_eq!(member(&editor, a), Membership::Canvas);
}

#[test]
fn pasted_groups_go_above_the_selected_group_and_keep_their_structure() {
    let mut editor = editor();
    let first = editor.new_empty_group().unwrap();
    let stamp = add_stamp(&mut editor, first, 5.0, 5.0);
    let second = editor.new_empty_group().unwrap();
    editor.select(vec![first]);
    editor.copy_selection();
    let pasted = editor.paste([0.0, 0.0]).unwrap();
    assert_eq!(editor.map().children(None), &[first, pasted[0], second]);
    assert_eq!(editor.map().children(Some(pasted[0])).len(), 1);
    assert_ne!(editor.map().children(Some(pasted[0])), &[stamp]);
    assert_eq!(node_name(editor.map(), pasted[0]), "Group 001 copy");
    // With nothing selected a paste lands on top.
    editor.deselect();
    let top = editor.paste([0.0, 0.0]).unwrap();
    assert_eq!(editor.map().children(None).last(), Some(&top[0]));
}

#[test]
fn cut_removes_the_originals_in_one_step_and_skips_locked_groups() {
    let mut editor = editor();
    let open = editor.new_empty_group().unwrap();
    let locked = editor.new_empty_group().unwrap();
    assert!(
        editor
            .run(Command::SetLocked {
                id: locked,
                locked: true
            })
            .is_ok()
    );
    editor.select(vec![open, locked]);
    editor.cut_selection();
    assert_eq!(editor.map().children(None), &[locked]);
    assert_eq!(editor.undo_label(), Some("Delete"));
    // Both were copied, the locked one with its lock.
    let pasted = editor.paste([0.0, 0.0]).unwrap();
    assert_eq!(pasted.len(), 2);
    editor.undo();
    editor.undo();
    assert_eq!(editor.map().children(None), &[open, locked]);
}

#[test]
fn pasting_objects_needs_a_group() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    let a = add_stamp(&mut editor, group, 1.0, 1.0);
    editor.select(vec![a]);
    editor.copy_selection();
    let pasted = editor.paste([1.0, 1.0]).unwrap();
    assert_eq!(editor.map().parent(pasted[0]), Some(group));
    assert_eq!(editor.map().children(Some(group)).len(), 2);
}

fn add_label(editor: &mut Editor, group: Id, mut label: Label) -> Id {
    label.text = "Hello".into();
    let id = Id::new();
    assert!(
        editor
            .run(Command::CreateLabel {
                id,
                parent: Some(group),
                index: None,
                label: Box::new(label),
            })
            .is_ok()
    );
    id
}

fn label_of(editor: &Editor, id: Id) -> Label {
    match editor.map().node(id) {
        Some(Node::Object(object)) => match &object.kind {
            ObjectKind::Label(label) => (**label).clone(),
            _ => panic!("not a Label"),
        },
        _ => panic!("not an Object"),
    }
}

/// Copies `ids` in one Map and hands the copy to a second, empty one.
fn copy_into_another_map(from: &mut Editor, ids: Vec<Id>) -> (Editor, Id) {
    from.select(ids);
    assert!(from.copy_selection());
    let text = from.take_clipboard_text().unwrap();
    let mut to = editor();
    let group = to.new_empty_group().unwrap();
    to.set_clipboard(Clipboard::from_text(&text).unwrap());
    (to, group)
}

#[test]
fn pasting_into_another_map_needs_nothing_when_it_has_it_all() {
    let mut from = editor();
    let group = from.new_empty_group().unwrap();
    let label = add_label(&mut from, group, Label::default());
    let (mut to, target) = copy_into_another_map(&mut from, vec![label]);
    assert_eq!(to.paste_gaps(), Some(PasteGaps::default()));
    let pasted = to.paste([5.0, 5.0]).unwrap();
    assert_eq!(to.map().parent(pasted[0]), Some(target));
    // Canceling the popup is not pasting: the Map is as it was.
    assert_eq!(to.undo_label(), Some("Paste"));
    to.undo();
    assert!(to.map().children(Some(target)).is_empty());
}

#[test]
fn a_label_style_the_other_map_lacks_falls_back_to_its_default() {
    let mut from = editor();
    let group = from.new_empty_group().unwrap();
    let style = Id::new();
    assert!(
        from.run(Command::CreateLabelStyle {
            style: starscript_core::LabelStyle::new(style, "Realm"),
        })
        .is_ok()
    );
    let label = add_label(
        &mut from,
        group,
        Label {
            style,
            size: Some(33.0),
            ..Label::default()
        },
    );
    let (mut to, _) = copy_into_another_map(&mut from, vec![label]);
    assert_eq!(to.paste_gaps().unwrap().label_styles, 1);
    let pasted = to.paste([0.0, 0.0]).unwrap();
    let label = label_of(&to, pasted[0]);
    assert_eq!(label.style, starscript_core::LabelStyle::DEFAULT_ID);
    assert_eq!(label.size, Some(33.0));
    assert_eq!(to.map().label_styles().iter().count(), 1);
}

#[test]
fn a_font_the_other_map_cannot_draw_gets_the_fallback_font() {
    let mut from = editor();
    let group = from.new_empty_group().unwrap();
    let label = add_label(
        &mut from,
        group,
        Label {
            font: Some(starscript_core::FontFace {
                family: "Papyrus".into(),
                ..Default::default()
            }),
            ..Label::default()
        },
    );
    let (mut to, _) = copy_into_another_map(&mut from, vec![label]);
    assert_eq!(to.paste_gaps().unwrap().fonts, vec!["Papyrus".to_owned()]);
    let pasted = to.paste([0.0, 0.0]).unwrap();
    let font = label_of(&to, pasted[0]).font.unwrap();
    assert_eq!(font.family, FALLBACK_FAMILY);
}

#[test]
fn an_asset_the_other_map_lacks_pastes_as_a_placeholder_and_cancel_pastes_nothing() {
    let mut from = editor();
    let group = from.new_empty_group().unwrap();
    let stamp = add_stamp(&mut from, group, 1.0, 1.0);
    let (mut to, target) = copy_into_another_map(&mut from, vec![stamp]);
    // No pack is installed here, and nothing is embedded.
    to.set_sprites(SpriteStore::new(Arc::new(
        starscript_core::asset::PackLibrary::default(),
    )));
    let gaps = to.paste_gaps().unwrap();
    assert_eq!(gaps.assets, vec!["pack/asset".parse::<AssetRef>().unwrap()]);
    // Canceling the popup never reaches paste: the Map is untouched.
    assert!(to.map().children(Some(target)).is_empty());
    assert_ne!(to.undo_label(), Some("Paste"));
    // Pasting anyway keeps the Stamp, which draws as a placeholder.
    let pasted = to.paste([0.0, 0.0]).unwrap();
    assert_eq!(
        to.stamp(pasted[0]).unwrap().asset,
        "pack/asset".parse::<AssetRef>().unwrap()
    );
    assert_eq!(to.undo_label(), Some("Paste"));
}

#[test]
fn a_paste_with_nothing_copied_does_nothing() {
    let mut editor = editor();
    editor.new_empty_group().unwrap();
    assert!(editor.paste([0.0, 0.0]).is_none());
    editor.deselect();
    assert!(!editor.copy_selection());
}

#[test]
fn a_duplicate_with_nothing_selected_does_nothing() {
    let mut editor = editor();
    editor.new_empty_group().unwrap();
    editor.deselect();
    assert!(editor.duplicate_selection().is_none());
}

#[test]
fn a_land_stroke_on_a_map_with_no_group_makes_a_top_level_landmass() {
    let mut editor = editor();
    assert!(editor.map().children(None).is_empty());
    let stroke = BrushStroke {
        region: land::stroke_region(&[[10.0, 10.0], [60.0, 10.0]], 5.0),
        start: [10.0, 10.0],
        erase: false,
    };
    let gesture = editor.begin_gesture(editor.brush_label(false));
    editor.finish_brush_stroke(gesture, stroke);
    assert_eq!(editor.undo_label(), Some("Paint Land"));
    let top = editor.map().children(None).to_vec();
    assert_eq!(top.len(), 1);
    assert!(matches!(editor.map().node(top[0]), Some(Node::Object(_))));
    assert_eq!(editor.active_group(), None);

    editor.undo();
    assert!(editor.map().children(None).is_empty());
}

fn land_stroke(from: [f64; 2], to: [f64; 2]) -> BrushStroke {
    BrushStroke {
        region: land::stroke_region(&[from, to], 5.0),
        start: from,
        erase: false,
    }
}

fn paint_land(editor: &mut Editor, stroke: BrushStroke) {
    let gesture = editor.begin_gesture(editor.brush_label(false));
    editor.finish_brush_stroke(gesture, stroke);
}

fn landmass_of(editor: &Editor, id: Id) -> starscript_core::Landmass {
    match editor.map().node(id) {
        Some(Node::Object(o)) => match &o.kind {
            ObjectKind::Landmass(landmass) => landmass.clone(),
            other => panic!("not a Landmass: {other:?}"),
        },
        other => panic!("not an Object: {other:?}"),
    }
}

/// A "new Landmass" draft with every setting changed from the Map default.
fn set_every_new_landmass_setting(editor: &mut Editor) {
    let mut shore = editor.map().defaults().shore.clone();
    shore.outline.width += 3.0;
    let draft = editor.new_landmass_mut();
    draft.fill = Some(starscript_core::Color::rgb(0x12, 0x34, 0x56));
    draft.fill_style = Some(starscript_core::FillStyle {
        grain: Some(starscript_core::Grain::DEFAULT),
        ..starscript_core::FillStyle::FLAT
    });
    draft.roughness = Some(starscript_core::Roughness::new(4.0, 16.0, 7));
    draft.shore = Some(shore);
}

#[test]
fn a_land_stroke_gives_its_new_landmass_the_new_landmass_settings_in_one_undo_step() {
    let mut editor = editor();
    set_every_new_landmass_setting(&mut editor);
    let draft = editor.new_landmass().clone();

    paint_land(&mut editor, land_stroke([10.0, 10.0], [60.0, 10.0]));
    assert_eq!(editor.undo_label(), Some("Paint Land"));
    let top = editor.map().children(None).to_vec();
    assert_eq!(top.len(), 1);
    let landmass = landmass_of(&editor, top[0]);
    assert_eq!(Some(landmass.fill), draft.fill);
    assert_eq!(landmass.fill_style, draft.fill_style);
    assert_eq!(landmass.roughness, draft.roughness);
    assert_eq!(landmass.shore, draft.shore);

    editor.undo();
    assert!(editor.map().children(None).is_empty());
    assert!(!editor.can_undo());

    editor.redo();
    editor.deselect();
    paint_land(&mut editor, land_stroke([10.0, 80.0], [60.0, 80.0]));
    let top = editor.map().children(None).to_vec();
    assert_eq!(top.len(), 2);
    let second = landmass_of(&editor, top[1]);
    assert_eq!(Some(second.fill), draft.fill);
    assert_eq!(second.fill_style, draft.fill_style);
    assert_eq!(second.roughness, draft.roughness);
    assert_eq!(second.shore, draft.shore);
    assert_eq!(editor.new_landmass(), &draft);
}

#[test]
fn with_no_new_landmass_settings_a_new_landmass_follows_the_map_defaults() {
    let mut editor = editor();
    paint_land(&mut editor, land_stroke([10.0, 10.0], [60.0, 10.0]));
    let top = editor.map().children(None).to_vec();
    let landmass = landmass_of(&editor, top[0]);
    assert_eq!(landmass.fill, editor.map().defaults().land_fill);
    assert_eq!(landmass.fill_style, None);
    assert_eq!(landmass.roughness, None);
    assert_eq!(landmass.shore, None);
}

#[test]
fn with_a_landmass_selected_a_land_stroke_adds_to_it() {
    let mut editor = editor();
    paint_land(&mut editor, land_stroke([10.0, 10.0], [40.0, 10.0]));
    let top = editor.map().children(None).to_vec();
    let id = top[0];
    assert_eq!(editor.selection(), &[id]);
    let before = landmass_of(&editor, id).geometry.bounds().unwrap();
    set_every_new_landmass_setting(&mut editor);

    paint_land(&mut editor, land_stroke([40.0, 10.0], [80.0, 10.0]));
    assert_eq!(editor.map().children(None), &top[..]);
    let landmass = landmass_of(&editor, id);
    let after = landmass.geometry.bounds().unwrap();
    assert!(after.max[0] > before.max[0]);
    assert_eq!(landmass.roughness, None);
    assert_eq!(landmass.shore, None);
}

#[test]
fn the_land_brush_preview_uses_the_new_landmass_roughness() {
    let mut editor = editor();
    let roughness = starscript_core::Roughness::new(4.0, 16.0, 7);
    editor.new_landmass_mut().roughness = Some(roughness.clone());
    let stroke = land_stroke([10.0, 10.0], [60.0, 10.0]);
    let expected = starscript_core::roughen(&stroke.region, &roughness);
    assert_ne!(expected, stroke.region);
    assert_eq!(editor.brush_preview(stroke, false), Some(expected));
}

#[test]
fn a_land_stroke_goes_to_the_top_level_when_no_group_is_active() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    editor.deselect();
    editor.session_mut().set_active_group(None);
    let gesture = editor.begin_gesture("Paint Land");
    editor.finish_brush_stroke(
        gesture,
        BrushStroke {
            region: land::stroke_region(&[[10.0, 10.0], [60.0, 10.0]], 5.0),
            start: [10.0, 10.0],
            erase: false,
        },
    );
    let top = editor.map().children(None).to_vec();
    assert_eq!(top.len(), 2);
    assert_eq!(top[0], group);
    assert!(editor.map().children(Some(group)).is_empty());
}

#[test]
fn a_river_on_a_map_with_no_group_goes_to_the_top_level() {
    use starscript_core::RiverPoint;
    let mut editor = editor();
    let path = [
        RiverPoint::new([10.0, 10.0], 6.0),
        RiverPoint::new([90.0, 90.0], 6.0),
    ];
    assert!(editor.finish_river(&path, 1));
    let top = editor.map().children(None).to_vec();
    assert_eq!(top.len(), 1);
    assert!(matches!(editor.map().node(top[0]), Some(Node::Object(_))));
    assert_eq!(editor.active_group(), None);
    editor.undo();
    assert!(editor.map().children(None).is_empty());
}

#[test]
fn with_no_group_a_water_stroke_makes_a_top_level_lake_in_one_undo_step() {
    let mut editor = editor();
    let stroke = |erase| BrushStroke {
        region: land::stroke_region(&[[10.0, 10.0], [60.0, 10.0]], 5.0),
        start: [10.0, 10.0],
        erase,
    };
    let gesture = editor.begin_gesture(Editor::water_label(false));
    editor.finish_water_stroke(gesture, stroke(false));
    assert_eq!(editor.undo_label(), Some("Paint Water"));
    let lakes = editor.map().children(None).to_vec();
    assert_eq!(lakes.len(), 1);
    assert!(matches!(editor.map().node(lakes[0]), Some(Node::Object(_))));
    assert_eq!(editor.selection(), lakes);
    assert_eq!(editor.active_group(), None);

    // A second stroke extends the Lake.
    let gesture = editor.begin_gesture(Editor::water_label(false));
    editor.finish_water_stroke(gesture, stroke(false));
    assert_eq!(editor.map().children(None), lakes);

    // Undoing both steps removes the Lake.
    editor.undo();
    assert!(editor.map().contains(lakes[0]));
    editor.undo();
    assert!(editor.map().children(None).is_empty());
}

#[test]
fn undo_restores_the_selection_and_redo_reapplies() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    editor.undo();
    assert!(!editor.map().contains(group));
    assert!(editor.selection().is_empty());
    assert_eq!(editor.active_group(), None);
    editor.redo();
    assert_eq!(editor.selection(), &[group]);
}

#[test]
fn refusals_show_a_message_and_change_nothing() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    editor
        .run(Command::SetLocked {
            id: group,
            locked: true,
        })
        .unwrap();
    let before = editor.map().view();
    assert_eq!(
        editor.run(Command::RenameGroup {
            id: group,
            name: "Nope".into(),
        }),
        Err(ExecuteError::Command(CommandError::Locked(group)))
    );
    assert_eq!(editor.map().view(), before);
    let notice = editor.notice().expect("a visible message");
    assert!(notice.is_error());
    assert_eq!(notice.text, "“Group 001” is locked");
}

#[test]
fn a_gesture_is_one_undo_step_and_cancel_restores() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    let gesture = editor.begin_gesture("Change Opacity");
    for opacity in [0.8, 0.5, 0.2] {
        editor.gesture(&gesture, Command::SetOpacity { id: group, opacity });
    }
    editor.end_gesture(gesture);
    assert_eq!(editor.undo_label(), Some("Change Opacity"));
    editor.undo();
    assert_eq!(opacity(&editor, group), 1.0);

    let gesture = editor.begin_gesture("Change Opacity");
    editor.gesture(
        &gesture,
        Command::SetOpacity {
            id: group,
            opacity: 0.3,
        },
    );
    editor.cancel_gesture(gesture);
    assert_eq!(opacity(&editor, group), 1.0);
    assert_eq!(editor.redo_label(), Some("Change Opacity"));
}

#[test]
fn placing_a_label_creates_a_group_and_is_one_undo_step() {
    let mut editor = editor();
    let (id, gesture) = editor.place_label([50.0, 50.0]).unwrap();
    let mut label = editor.label(id).unwrap().clone();
    label.text = "Thule".into();
    editor.gesture(
        &gesture,
        Command::SetLabel {
            id,
            label: Box::new(label),
        },
    );
    editor.end_gesture(gesture);
    assert_eq!(editor.selection(), &[id]);
    assert_eq!(editor.label(id).unwrap().text, "Thule");
    assert_eq!(editor.undo_label(), Some("Add Label"));
    editor.undo();
    assert!(editor.map().children(None).is_empty());
    assert!(editor.selection().is_empty());
}

#[test]
fn canceling_a_placement_restores_the_selection() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    let (_, gesture) = editor.place_label([50.0, 50.0]).unwrap();
    editor.cancel_gesture(gesture);
    assert_eq!(editor.map().children(Some(group)).len(), 0);
    assert_eq!(editor.selection(), &[group]);
}

#[test]
fn picking_finds_the_topmost_unlocked_visible_label() {
    let mut editor = editor();
    editor.new_empty_group().unwrap();
    let (below, gesture) = editor.place_label([50.0, 50.0]).unwrap();
    editor.end_gesture(gesture);
    let (above, gesture) = editor.place_label([52.0, 50.0]).unwrap();
    editor.end_gesture(gesture);
    assert_eq!(editor.pick([50.0, 50.0]), Some(above));
    assert_eq!(editor.pick([-500.0, 50.0]), None);
    editor
        .run(Command::SetLocked {
            id: above,
            locked: true,
        })
        .unwrap();
    assert_eq!(editor.pick([50.0, 50.0]), Some(below));
    let group = editor.map().parent(below).unwrap();
    editor
        .run(Command::SetVisible {
            id: group,
            visible: false,
        })
        .unwrap();
    assert_eq!(editor.pick([50.0, 50.0]), None);
}

fn opacity(editor: &Editor, id: Id) -> f32 {
    match editor.map().node(id) {
        Some(Node::Group(group)) => group.opacity,
        _ => panic!("a Layer"),
    }
}

fn editor_with_square() -> (Editor, Id) {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    let id = Id::new();
    editor
        .run(Command::CreateLandmass {
            id,
            parent: Some(group),
            index: None,
            geometry: MultiPolygon(vec![starscript_core::Polygon {
                exterior: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]],
                holes: Vec::new(),
            }]),
            fill: None,
        })
        .unwrap();
    (editor, id)
}

/// [`editor_with_square`] with a Lake instead: Landmasses have no node-edit mode.
fn editor_with_square_lake() -> (Editor, Id) {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    let id = Id::new();
    editor
        .run(Command::CreateLake {
            id,
            parent: Some(group),
            index: None,
            geometry: square(0.0, 10.0),
            fill: None,
        })
        .unwrap();
    (editor, id)
}

#[test]
fn a_landmass_has_no_node_edit_mode() {
    let (mut editor, id) = editor_with_square();
    editor.select(Vec::new());
    assert!(!editor.enter_node_edit(id));
    assert!(editor.node_edit().is_none());
    // Refused outright: the Selection is untouched.
    assert!(editor.selection().is_empty());
}

fn node(index: usize) -> NodeRef {
    NodeRef {
        part: 0,
        ring: 0,
        index,
    }
}

#[test]
fn node_edit_mode_follows_the_selection_and_edits_undo_cleanly() {
    let (mut editor, id) = editor_with_square_lake();
    assert!(editor.enter_node_edit(id));
    assert_eq!(editor.selection(), &[id]);

    // A drag is one gesture and one Undo step, however many frames it takes.
    editor.select_nodes(vec![node(2)]);
    let gesture = editor.begin_gesture("Move Points");
    for step in 1..=5 {
        editor.gesture_replace(
            &gesture,
            Command::MoveNodes {
                id,
                nodes: vec![node(2)],
                offset: [f64::from(step), 0.0],
            },
        );
    }
    editor.end_gesture(gesture);
    assert_eq!(
        editor.edited_outline().unwrap().node(node(2)),
        Some([15.0, 10.0])
    );
    editor.undo();
    assert_eq!(
        editor.edited_outline().unwrap().node(node(2)),
        Some([10.0, 10.0])
    );
    assert!(editor.node_edit().is_some_and(|edit| edit.nodes.is_empty()));

    editor.insert_node(node(0), [5.0, -2.0]);
    assert_eq!(editor.node_edit().unwrap().nodes, vec![node(1)]);
    assert_eq!(editor.edited_shape(), vec![5]);
    editor.delete_selected_nodes();
    assert_eq!(editor.edited_shape(), vec![4]);

    // Leaving, or selecting something else, ends the mode.
    editor.select(Vec::new());
    assert!(editor.node_edit().is_none());
}

#[test]
fn deleting_offers_an_undo_that_undoes_it() {
    let (mut editor, id) = editor_with_square();
    editor.select(vec![id]);
    let before = editor.map().view();
    editor.delete_selection();
    assert_ne!(editor.map().view(), before);
    let toast = editor.notice().expect("a toast").clone();
    assert!(!toast.is_error());
    let action = toast.action.expect("an Undo action");
    editor.drop_stale_toast_actions();
    let live = editor.toasts.items()[0].action.clone();
    assert_eq!(live, Some(action.clone()));
    editor.run_toast_action(action);
    assert_eq!(editor.map().view(), before);
}

#[test]
fn the_undo_action_goes_once_the_history_moves_on() {
    let (mut editor, id) = editor_with_square();
    editor.select(vec![id]);
    editor.delete_selection();
    let action = editor.notice().unwrap().action.clone().unwrap();
    editor.new_empty_group();
    editor.drop_stale_toast_actions();
    assert!(editor.toasts.items()[0].action.is_none());
    let after = editor.map().view();
    editor.run_toast_action(action);
    assert_eq!(editor.map().view(), after);
}

#[test]
fn deleting_nodes_offers_an_undo() {
    let (mut editor, id) = editor_with_square_lake();
    assert!(editor.enter_node_edit(id));
    editor.select_nodes(vec![node(0)]);
    editor.delete_selected_nodes();
    let toast = editor.notice().expect("a toast");
    assert_eq!(toast.text, "Deleted 1 point");
    assert!(toast.action.is_some());
}

#[test]
fn deleting_nodes_that_would_leave_fewer_than_three_is_refused() {
    let (mut editor, id) = editor_with_square_lake();
    assert!(editor.enter_node_edit(id));
    editor.select_nodes(vec![node(0), node(1)]);
    editor.delete_selected_nodes();
    assert_eq!(editor.edited_shape(), vec![4]);
    assert!(editor.notice().is_some_and(|notice| notice.is_error()));
}

#[test]
fn union_and_split_apart_work_on_the_selection_in_one_undo_step() {
    let (mut editor, a) = editor_with_square();
    let group = editor.map().parent(a).unwrap();
    let b = Id::new();
    editor
        .run(Command::CreateLandmass {
            id: b,
            parent: Some(group),
            index: None,
            geometry: MultiPolygon(vec![starscript_core::Polygon {
                exterior: vec![[5.0, 5.0], [20.0, 5.0], [20.0, 20.0], [5.0, 20.0]],
                holes: Vec::new(),
            }]),
            fill: None,
        })
        .unwrap();
    editor.select(vec![a, b]);
    assert!(editor.can_combine() && !editor.can_split());
    editor.union_selection();
    assert_eq!(editor.selection(), &[b]);
    assert!(!editor.map().contains(a));

    editor.undo();
    assert!(editor.map().contains(a) && editor.map().contains(b));

    // Two islands split into two Landmasses with one Undo step.
    editor.select(vec![a]);
    editor
        .run(Command::AddRegion {
            id: a,
            region: MultiPolygon(vec![starscript_core::Polygon {
                exterior: vec![[50.0, 50.0], [60.0, 50.0], [60.0, 60.0], [50.0, 60.0]],
                holes: Vec::new(),
            }]),
        })
        .unwrap();
    assert!(editor.can_split());
    let before = editor.map().children(Some(group)).len();
    editor.split_selection();
    assert_eq!(editor.map().children(Some(group)).len(), before + 1);
    assert_eq!(editor.selection().len(), 2);
    editor.undo();
    assert_eq!(editor.map().children(Some(group)).len(), before);
}
/// An Editor whose sprites come from the core crate's test pack.
fn editor_with_assets() -> Editor {
    use starscript_core::asset::{PackLibrary, PackRoots};
    let roots = PackRoots {
        built_in: std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/core/tests/it/packs"),
        user: None,
    };
    let (library, problems) = PackLibrary::load(&roots);
    assert!(problems.is_empty(), "{problems:?}");
    let mut editor = editor();
    editor.set_sprites(SpriteStore::new(Arc::new(library)));
    editor
}

fn asset(reference: &str) -> AssetRef {
    reference.parse().unwrap()
}

/// An Editor whose only pack asks for attribution, with one Stamp of it placed.
fn editor_using_credited_asset() -> Editor {
    use starscript_core::asset::{PackLibrary, PackSource, parse_manifest};
    let manifest = "[pack]\nid = \"icons\"\nname = \"Icons\"\nlicense = \"CC-BY-3.0\"\n\
                    credits = \"Icons made by Lorc.\"\nattribution_required = true\n\
                    modified = \"2026-01-01\"\n\n[[asset]]\nid = \"sword\"\nname = \"Sword\"\n\
                    category = \"c\"\nfile = \"sword.svg\"\nanchor = [0.5, 0.5]\nwidth = 8\n\
                    author = \"Lorc\"\n";
    let pack = parse_manifest(
        std::path::Path::new("icons/pack.toml"),
        manifest,
        PackSource::BuiltIn,
    )
    .unwrap();
    let mut library = PackLibrary::default();
    library.add(pack, &mut Vec::new());
    let mut editor = editor();
    editor.set_sprites(SpriteStore::new(Arc::new(library)));
    editor.selected_asset = Some(asset("icons/sword"));
    editor.place_stamp([40.0, 50.0]).unwrap();
    editor
}

#[test]
fn a_map_without_credited_assets_has_no_credit_lines() {
    let mut editor = editor_with_assets();
    editor.selected_asset = Some(asset("test-pack/castle"));
    editor.place_stamp([40.0, 50.0]).unwrap();
    assert!(editor.credit_lines().is_empty());
    assert_eq!(editor.credit_required_asset_count(), 0);
    assert_eq!(editor.add_credits_label(), None);
}

#[test]
fn the_credited_asset_count_leaves_out_the_pack_credit_line() {
    let editor = editor_using_credited_asset();
    // A line for the Sword, then the pack's own credit line.
    assert_eq!(editor.credit_lines().len(), 2);
    assert_eq!(editor.credit_required_asset_count(), 1);
}

#[test]
fn adding_the_credits_as_a_label_is_one_undo_step() {
    let mut editor = editor_using_credited_asset();
    let lines = editor.credit_lines();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].starts_with("Sword by Lorc, Icons (CC-BY-3.0)"));

    let id = editor.add_credits_label().unwrap();
    assert_eq!(editor.label(id).unwrap().text, lines.join("\n"));
    assert_eq!(editor.undo_label(), Some("Add Credits Label"));
    editor.undo();
    assert!(!editor.map().contains(id));
    editor.redo();
    assert!(editor.map().contains(id));
}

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
fn the_stamp_tool_places_the_selected_asset_in_one_undo_step() {
    let mut editor = editor_with_assets();
    assert_eq!(editor.place_stamp([40.0, 50.0]), None, "no Asset chosen");
    assert!(
        editor.map().children(None).is_empty(),
        "and nothing was made"
    );

    editor.selected_asset = Some(asset("test-pack/castle"));
    let id = editor.place_stamp([40.0, 50.0]).unwrap();
    let stamp = editor.stamp(id).unwrap();
    assert_eq!(stamp.asset, asset("test-pack/castle"));
    assert_eq!(stamp.position, [40.0, 50.0]);
    assert_eq!(editor.selection(), &[id]);
    // With no Group, the Stamp sits at the top level.
    assert_eq!(editor.map().children(None), &[id]);
    assert_eq!(editor.undo_label(), Some("Add Stamp"));
    editor.undo();
    assert!(editor.map().children(None).is_empty());
}

#[test]
fn a_variant_group_gives_its_members_and_stamps_keep_what_they_got() {
    let mut editor = editor_with_assets();
    editor.selected_asset = Some(asset("test-pack/mountain-1"));
    let mut seen = std::collections::HashSet::new();
    for i in 0..60 {
        let id = editor.place_stamp([f64::from(i), 0.0]).unwrap();
        let got = editor.stamp(id).unwrap().asset.to_string();
        assert!(
            got == "test-pack/mountain-1" || got == "test-pack/mountain-2",
            "{got}"
        );
        seen.insert(got);
    }
    assert_eq!(seen.len(), 2, "both variants turn up in 60 tries");
}

#[test]
fn picking_goes_by_silhouette_and_the_topmost_stamp_wins() {
    let mut editor = editor_with_assets();
    editor.selected_asset = Some(asset("test-pack/castle"));
    let below = editor.place_stamp([200.0, 200.0]).unwrap();
    let above = editor.place_stamp([210.0, 200.0]).unwrap();
    // The Anchor is on the art, so a point just above it is inside the Silhouette.
    assert_eq!(editor.pick([205.0, 190.0]), Some(above));
    assert_eq!(editor.pick([-50.0, -50.0]), None);
    // The box's corner, outside the outline, finds nothing.
    let bounds = editor.stamp_bounds(below).unwrap();
    assert_eq!(
        editor.pick([bounds.min[0] + 0.1, bounds.min[1] + 0.1]),
        None
    );

    // A locked Stamp can't be picked there, so what's beneath is.
    editor
        .run(Command::SetLocked {
            id: above,
            locked: true,
        })
        .unwrap();
    assert_eq!(editor.pick([205.0, 190.0]), Some(below));
}

fn square(min: f64, max: f64) -> MultiPolygon {
    MultiPolygon(vec![starscript_core::Polygon {
        exterior: vec![[min, min], [max, min], [max, max], [min, max]],
        holes: Vec::new(),
    }])
}

/// An Editor with a Landmass over (0,0)-(200,200) holding a Lake over (80,80)-(120,120).
fn editor_with_island() -> (Editor, Id) {
    let mut editor = editor_with_assets();
    let group = editor.new_empty_group().unwrap();
    editor
        .run(Command::CreateLandmass {
            id: Id::new(),
            parent: Some(group),
            index: None,
            geometry: square(0.0, 200.0),
            fill: None,
        })
        .unwrap();
    editor
        .run(Command::CreateLake {
            id: Id::new(),
            parent: Some(group),
            index: None,
            geometry: square(80.0, 120.0),
            fill: None,
        })
        .unwrap();
    editor.selected_asset = Some(asset("test-pack/mountain-1"));
    editor.brush_size = 400.0;
    editor.scatter.density = 40.0;
    editor.scatter.spacing = 0.0;
    (editor, group)
}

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

/// The name of the Group or Object `id`; empty when it has none.
fn name_of(editor: &Editor, id: Id) -> String {
    match editor.map().node(id) {
        Some(Node::Group(group)) => group.name.clone(),
        Some(Node::Object(object)) => object.name.clone().unwrap_or_default(),
        None => panic!("no node {id:?}"),
    }
}

/// The names of the Stamps directly in `group`, in Stacking order.
fn stamp_names_in(editor: &Editor, group: Id) -> Vec<String> {
    editor
        .map()
        .children(Some(group))
        .iter()
        .filter(|&&id| editor.stamp(id).is_some())
        .map(|&id| name_of(editor, id))
        .collect()
}

#[test]
fn each_scatter_stroke_puts_its_stamps_in_a_new_group_named_after_the_asset() {
    let (mut editor, group) = editor_with_island();
    let before = editor.map().children(Some(group)).len();
    assert!(editor.scatter_stamps(&[[20.0, 100.0], [180.0, 100.0]]));
    assert!(editor.scatter_stamps(&[[20.0, 50.0], [180.0, 50.0]]));
    let children = editor.map().children(Some(group));
    assert_eq!(children.len(), before + 2);
    let (first, second) = (children[before], children[before + 1]);
    assert_eq!(name_of(&editor, first), "Mountain-1");
    assert_eq!(name_of(&editor, second), "Mountain-2");
    // Stamps count on their own, from 1, and the second stroke carries on from the first.
    let in_first = stamp_names_in(&editor, first);
    let in_second = stamp_names_in(&editor, second);
    assert!(!in_first.is_empty() && !in_second.is_empty());
    let expected: Vec<String> = (1..=in_first.len() + in_second.len())
        .map(|n| format!("Mountain-{n}"))
        .collect();
    assert_eq!([in_first, in_second].concat(), expected);
    for id in [first, second] {
        assert!(matches!(editor.map().node(id), Some(Node::Group(_))));
    }
    editor.undo();
    assert_eq!(editor.map().children(Some(group)).len(), before + 1);
    // Undo took the second stroke's names away with it, so the next stroke reuses them.
    assert!(editor.scatter_stamps(&[[20.0, 50.0], [180.0, 50.0]]));
    let again = editor.map().children(Some(group))[before + 1];
    assert_eq!(name_of(&editor, again), "Mountain-2");
    let next = stamp_names_in(&editor, first).len() + 1;
    assert_eq!(
        stamp_names_in(&editor, again).first().map(String::as_str),
        Some(format!("Mountain-{next}").as_str())
    );
}

#[test]
fn each_asset_counts_on_its_own_and_a_click_names_its_stamp_too() {
    let mut editor = editor_with_assets();
    editor.selected_asset = Some(asset("test-pack/castle"));
    let castles: Vec<Id> = (0..2)
        .map(|i| editor.place_stamp([f64::from(i), 0.0]).unwrap())
        .collect();
    editor.selected_asset = Some(asset("test-pack/tree"));
    let tree = editor.place_stamp([5.0, 0.0]).unwrap();
    editor.selected_asset = Some(asset("test-pack/castle"));
    let third = editor.place_stamp([6.0, 0.0]).unwrap();
    assert_eq!(name_of(&editor, castles[0]), "Castle-1");
    assert_eq!(name_of(&editor, castles[1]), "Castle-2");
    assert_eq!(name_of(&editor, tree), "Tree-1");
    assert_eq!(name_of(&editor, third), "Castle-3");
    // The name is part of the one "Add Stamp" step.
    assert_eq!(editor.undo_label(), Some("Add Stamp"));
    editor.undo();
    assert!(!editor.map().contains(third));
    editor.redo();
    assert_eq!(name_of(&editor, third), "Castle-3");
}

#[test]
fn the_count_goes_on_from_the_highest_left_after_a_gap_or_a_deletion() {
    let mut editor = editor_with_assets();
    editor.selected_asset = Some(asset("test-pack/castle"));
    let ids: Vec<Id> = (0..3)
        .map(|i| editor.place_stamp([f64::from(i), 0.0]).unwrap())
        .collect();
    // Deleting a middle one leaves a gap that is not refilled.
    editor.run(Command::Delete { ids: vec![ids[1]] }).unwrap();
    let fourth = editor.place_stamp([4.0, 0.0]).unwrap();
    assert_eq!(name_of(&editor, fourth), "Castle-4");
    // Deleting the highest lets its number be used again.
    editor.run(Command::Delete { ids: vec![fourth] }).unwrap();
    let again = editor.place_stamp([4.0, 0.0]).unwrap();
    assert_eq!(name_of(&editor, again), "Castle-4");
    // A name the user gave that reads as a count counts too.
    editor
        .run(Command::RenameObject {
            id: ids[0],
            name: "Castle-10".into(),
        })
        .unwrap();
    let next = editor.place_stamp([5.0, 0.0]).unwrap();
    assert_eq!(name_of(&editor, next), "Castle-11");
}

/// An Editor whose only pack has a Variant group with differently named members.
fn editor_with_named_variants() -> Editor {
    use starscript_core::asset::{PackLibrary, PackSource, parse_manifest};
    let entry = |id: &str, name: &str| {
        format!(
            "[[asset]]\nid = \"{id}\"\nname = \"{name}\"\ncategory = \"forests\"\n\
             file = \"{id}.svg\"\nanchor = [0.5, 0.9]\nwidth = 16\nvariant_group = \"pines\"\n"
        )
    };
    let manifest = format!(
        "[pack]\nid = \"woods\"\nname = \"Woods\"\nlicense = \"CC0-1.0\"\n\
         credits = \"Test art.\"\nauthor = \"Tests\"\nmodified = \"2026-01-01\"\n\n{}\n{}",
        entry("pine", "Pine Tree"),
        entry("pine-tall", "Tall Pine"),
    );
    let pack = parse_manifest(
        std::path::Path::new("woods/pack.toml"),
        &manifest,
        PackSource::BuiltIn,
    )
    .unwrap();
    let mut library = PackLibrary::default();
    library.add(pack, &mut Vec::new());
    let mut editor = editor();
    editor.set_sprites(SpriteStore::new(Arc::new(library)));
    editor.selected_asset = Some(asset("woods/pine"));
    editor
}

#[test]
fn with_random_variants_the_name_is_the_picked_assets() {
    let mut editor = editor_with_named_variants();
    let mut seen = std::collections::HashSet::new();
    for i in 0..40 {
        let id = editor.place_stamp([f64::from(i), 0.0]).unwrap();
        seen.insert(editor.stamp(id).unwrap().asset.to_string());
        assert_eq!(name_of(&editor, id), format!("Pine Tree-{}", i + 1));
    }
    assert_eq!(seen.len(), 2, "both variants turn up in 40 tries");

    let group = editor.new_empty_group().unwrap();
    editor.scatter.variant = VariantMode::Random;
    editor.scatter.placement = starscript_core::scatter::Placement::Anywhere;
    editor.scatter.density = 40.0;
    editor.scatter.spacing = 0.0;
    editor.brush_size = 400.0;
    assert!(editor.scatter_stamps(&[[100.0, 100.0], [300.0, 100.0]]));
    let stroke = *editor.map().children(Some(group)).last().unwrap();
    assert_eq!(name_of(&editor, stroke), "Pine Tree-1");
    let names = stamp_names_in(&editor, stroke);
    assert!(names.len() > 1, "{names:?}");
    let expected: Vec<String> = (41..41 + names.len())
        .map(|n| format!("Pine Tree-{n}"))
        .collect();
    assert_eq!(names, expected);
}

#[test]
fn a_single_click_takes_the_chosen_asset_in_cycle_and_fixed() {
    for mode in [VariantMode::Cycle, VariantMode::Fixed] {
        let mut editor = editor_with_named_variants();
        editor.scatter.variant = mode;
        for i in 0..20 {
            let id = editor.place_stamp([f64::from(i), 0.0]).unwrap();
            assert_eq!(
                editor.stamp(id).unwrap().asset,
                asset("woods/pine"),
                "{mode:?}"
            );
        }
    }
}

#[test]
fn a_cycle_stroke_alternates_the_group_and_a_fixed_one_keeps_the_chosen_asset() {
    for (mode, chosen) in [
        (VariantMode::Cycle, "woods/pine-tall"),
        (VariantMode::Fixed, "woods/pine-tall"),
    ] {
        let mut editor = editor_with_named_variants();
        editor.selected_asset = Some(asset(chosen));
        let group = editor.new_empty_group().unwrap();
        editor.scatter.variant = mode;
        editor.scatter.placement = starscript_core::scatter::Placement::Anywhere;
        editor.scatter.density = 40.0;
        editor.scatter.spacing = 0.0;
        editor.brush_size = 400.0;
        assert!(editor.scatter_stamps(&[[100.0, 100.0], [300.0, 100.0]]));
        let stroke = *editor.map().children(Some(group)).last().unwrap();
        let assets: Vec<AssetRef> = editor
            .map()
            .children(Some(stroke))
            .iter()
            .map(|&id| editor.stamp(id).unwrap().asset.clone())
            .collect();
        assert!(assets.len() > 2);
        let expected: Vec<AssetRef> = match mode {
            VariantMode::Cycle => ["woods/pine-tall", "woods/pine"]
                .iter()
                .cycle()
                .take(assets.len())
                .map(|a| asset(a))
                .collect(),
            _ => vec![asset(chosen); assets.len()],
        };
        assert_eq!(assets, expected, "{mode:?}");
    }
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
fn a_click_places_a_stamp_at_the_stamp_tool_scale() {
    let mut editor = editor_with_assets();
    editor.selected_asset = Some(asset("test-pack/castle"));
    let id = editor.place_stamp([40.0, 50.0]).unwrap();
    assert_eq!(editor.stamp(id).unwrap().scale, DEFAULT_STAMP_SCALE);

    editor.stamp_scale = 2.5;
    let id = editor.place_stamp([60.0, 50.0]).unwrap();
    assert_eq!(editor.stamp(id).unwrap().scale, 2.5);
    // Scale changes only Stamps placed afterwards.
    let first = editor.map().children(None)[0];
    assert_eq!(editor.stamp(first).unwrap().scale, DEFAULT_STAMP_SCALE);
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

#[test]
fn shuffle_variant_is_one_undo_step() {
    let mut editor = editor_with_assets();
    editor.selected_asset = Some(asset("test-pack/mountain-1"));
    let ids: Vec<Id> = (0..20)
        .map(|i| editor.place_stamp([f64::from(i), 0.0]).unwrap())
        .collect();
    editor.select(ids.clone());
    let before: Vec<AssetRef> = ids
        .iter()
        .map(|&id| editor.stamp(id).unwrap().asset.clone())
        .collect();
    assert!(editor.can_shuffle());
    assert!(editor.shuffle_variants());
    assert_eq!(editor.undo_label(), Some("Shuffle Variant"));
    let after: Vec<AssetRef> = ids
        .iter()
        .map(|&id| editor.stamp(id).unwrap().asset.clone())
        .collect();
    assert_ne!(before, after);
    editor.undo();
    let restored: Vec<AssetRef> = ids
        .iter()
        .map(|&id| editor.stamp(id).unwrap().asset.clone())
        .collect();
    assert_eq!(before, restored);
    assert_ne!(editor.undo_label(), Some("Shuffle Variant"));
}

fn create_stamp(group: Id) -> (Id, Command) {
    let id = Id::new();
    let command = Command::CreateStamp {
        id,
        parent: Some(group),
        index: None,
        stamp: Box::new(Stamp::new("pack/asset".parse().unwrap(), [1.0, 2.0])),
    };
    (id, command)
}

#[test]
fn a_gesture_commits_one_undo_step() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    let undo_steps = editor.session().undo_len();
    let id = editor.begin_gesture("Two Stamps");
    assert!(editor.gesture_open());
    let (a, first) = create_stamp(group);
    let (b, second) = create_stamp(group);
    assert!(editor.gesture(&id, first));
    assert!(editor.gesture(&id, second));
    assert!(editor.end_gesture(id));
    assert!(!editor.gesture_open());
    assert_eq!(editor.session().undo_len(), undo_steps + 1);
    assert_eq!(editor.undo_label(), Some("Two Stamps"));
    editor.undo();
    assert!(editor.stamp(a).is_none() && editor.stamp(b).is_none());
}

#[test]
fn canceling_a_gesture_rolls_it_back() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    let undo_steps = editor.session().undo_len();
    let selection = editor.selection().to_vec();
    let id = editor.begin_gesture("Stamp");
    let (stamp, command) = create_stamp(group);
    assert!(editor.gesture(&id, command));
    editor.select(vec![stamp]);
    assert!(editor.cancel_gesture(id));
    assert!(editor.stamp(stamp).is_none());
    assert_eq!(editor.selection(), &selection[..]);
    assert_eq!(editor.session().undo_len(), undo_steps);
}

#[test]
fn replacing_in_a_gesture_keeps_one_commands_worth() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    let id = editor.begin_gesture("Stamp");
    let (first, command) = create_stamp(group);
    assert!(editor.gesture(&id, command));
    let (second, command) = create_stamp(group);
    assert!(editor.gesture_replace(&id, command));
    assert!(editor.end_gesture(id));
    assert!(editor.stamp(first).is_none());
    assert!(editor.stamp(second).is_some());
}

#[test]
fn a_stale_token_is_a_no_op() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    let old = editor.begin_gesture("First");
    assert!(editor.cancel_open_gesture());
    let current = editor.begin_gesture("Second");
    let (stamp, command) = create_stamp(group);
    assert!(!editor.gesture(&old, command.clone()));
    assert!(!editor.gesture_replace(&old, command));
    assert!(editor.stamp(stamp).is_none());
    assert!(!editor.end_gesture(old));
    assert!(editor.gesture_open());
    assert!(editor.end_gesture(current));
    // Stale again once its own gesture is over, and so is a foreign Editor's token.
    // Both Editors issue the same number of tokens, so per-Editor counters would collide.
    let mut other = self::tests::editor();
    for label in ["One", "Two"] {
        let token = other.begin_gesture(label);
        assert!(other.end_gesture(token));
    }
    let foreign = other.begin_gesture("Three");
    let own = editor.begin_gesture("Third");
    assert!(!editor.cancel_gesture(foreign));
    assert!(editor.gesture_open());
    assert!(editor.cancel_gesture(own));
    assert!(other.cancel_open_gesture());
}

#[test]
fn cancel_open_gesture_invalidates_the_token() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    assert!(!editor.cancel_open_gesture());
    let id = editor.begin_gesture("Stamp");
    let (stamp, command) = create_stamp(group);
    assert!(editor.gesture(&id, command));
    assert!(editor.cancel_open_gesture());
    assert!(!editor.gesture_open());
    assert!(editor.stamp(stamp).is_none());
    let (_, command) = create_stamp(group);
    assert!(!editor.gesture(&id, command));
    assert!(!editor.end_gesture(id));
}

#[test]
fn in_gesture_commits_on_ok_and_rolls_back_on_err() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    let undo_steps = editor.session().undo_len();
    let (kept, command) = create_stamp(group);
    let result = editor.in_gesture("Keep", |g| {
        assert!(g.run(command));
        Ok::<_, &str>(7)
    });
    assert_eq!(result, Some(Ok(7)));
    assert!(editor.stamp(kept).is_some());
    assert_eq!(editor.session().undo_len(), undo_steps + 1);

    let (dropped, command) = create_stamp(group);
    let result = editor.in_gesture("Drop", |g| {
        assert!(g.run(command));
        Err::<(), _>("nope")
    });
    assert_eq!(result, Some(Err("nope")));
    assert!(editor.stamp(dropped).is_none());
    assert!(!editor.gesture_open());
    assert_eq!(editor.session().undo_len(), undo_steps + 1);
}

#[test]
fn in_gesture_does_not_open_inside_another_gesture() {
    let mut editor = editor();
    let outer = editor.begin_gesture("Outer");
    assert!(editor.in_gesture("Inner", |_| Ok::<(), ()>(())).is_none());
    assert!(editor.gesture_open());
    editor.cancel_gesture(outer);
}

#[test]
fn history_begin_refuses_while_a_transaction_is_open() {
    let mut editor = editor();
    let id = editor.begin_gesture("Open");
    assert_eq!(
        editor.session_mut().begin_step("Second"),
        Err(starscript_core::HistoryError::TransactionOpen)
    );
    // The editor shows a refusal instead of panicking, and the first gesture survives.
    let second = editor.begin_gesture("Second");
    assert!(!editor.end_gesture(second));
    assert!(editor.end_gesture(id));
}

#[test]
fn pinning_the_selection_is_one_named_undo_step_and_a_lock_refuses_it() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    let a = add_stamp(&mut editor, group, 10.0, 10.0);
    let b = add_stamp(&mut editor, group, 30.0, 20.0);
    let pinned = |editor: &Editor, id: Id| matches!(editor.map().node(id), Some(Node::Object(o)) if o.move_locked);
    editor.select(vec![a, b]);
    editor.set_selection_pinned(true);
    assert!(pinned(&editor, a) && pinned(&editor, b));
    assert_eq!(editor.undo_label(), Some("Pin to Canvas"));
    editor.undo();
    assert!(!pinned(&editor, a) && !pinned(&editor, b));

    // A locked Object refuses every Command, the pin included, and nothing is half done.
    editor.select(vec![b]);
    editor.set_selection_locked(true);
    editor.select(vec![a, b]);
    editor.set_selection_pinned(true);
    assert!(!pinned(&editor, a) && !pinned(&editor, b));

    editor.set_selection_locked(false);
    assert_eq!(editor.undo_label(), Some("Unlock"));
}

#[test]
fn a_refused_move_of_a_pinned_object_shows_no_toast() {
    let (mut editor, land) = editor_with_square();
    editor
        .run(Command::SetMoveLocked {
            id: land,
            locked: true,
        })
        .unwrap();
    let err = editor
        .run(Command::Translate {
            ids: vec![land],
            offset: [1.0, 1.0],
        })
        .unwrap_err();
    assert!(matches!(
        err,
        ExecuteError::Command(CommandError::MoveLocked(_))
    ));
    assert!(err.to_string().contains("is pinned to the Canvas"));
    assert!(editor.toasts.items().is_empty());
}

#[test]
fn a_refused_drag_of_a_locked_object_shows_no_toast() {
    let (mut editor, land) = editor_with_square();
    editor
        .run(Command::SetLocked {
            id: land,
            locked: true,
        })
        .unwrap();
    let gesture = editor.begin_gesture("Move");
    for step in 1..=3 {
        let offset = [f64::from(step); 2];
        assert!(!editor.gesture(
            &gesture,
            Command::Translate {
                ids: vec![land],
                offset,
            },
        ));
    }
    editor.cancel_gesture(gesture);
    assert!(editor.toasts.items().is_empty());
}

#[test]
fn the_land_brush_mode_is_one_of_three_and_b_returns_to_the_stroke_mode() {
    let mut editor = editor();
    assert_eq!(editor.land_mode(), LandMode::Paint);

    editor.set_land_mode(LandMode::Erase);
    assert!(editor.erase_default);
    // The lasso paints; Option on it erases (the tool reads the modifier).
    editor.set_land_mode(LandMode::PaintLasso);
    assert_eq!(editor.land_mode(), LandMode::PaintLasso);
    assert!(!editor.erase_default);

    // B goes back to the stroke mode used before the lasso.
    editor.use_stroke_mode();
    assert_eq!(editor.land_mode(), LandMode::Erase);
    // And does nothing when already in a stroke mode.
    editor.set_land_mode(LandMode::Paint);
    editor.use_stroke_mode();
    assert_eq!(editor.land_mode(), LandMode::Paint);
}

#[test]
fn empty_groups_groups_and_stamps_get_numbered_names() {
    let mut editor = editor_with_assets();
    let first = editor.new_empty_group().unwrap();
    let second = editor.new_empty_group().unwrap();
    assert_eq!(node_name(editor.map(), first), "Group 001");
    assert_eq!(node_name(editor.map(), second), "Group 002");
    let group = editor.new_group().unwrap();
    assert_eq!(node_name(editor.map(), group), "Group 003");
    // A Stamp placed in the active Group is named after its Asset: "Mountain-1", then
    // "Mountain-2".
    editor.selected_asset = Some(asset("test-pack/mountain-1"));
    editor.select(vec![first]);
    let a = editor.place_stamp([1.0, 1.0]).unwrap();
    let b = editor.place_stamp([2.0, 2.0]).unwrap();
    assert_eq!(node_name(editor.map(), a), "Mountain-1");
    assert_eq!(node_name(editor.map(), b), "Mountain-2");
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

#[test]
fn the_land_brush_adds_to_the_last_selected_landmass() {
    let mut editor = editor();
    let island = Id::new();
    assert!(
        editor
            .run(Command::CreateLandmass {
                id: island,
                parent: None,
                index: None,
                geometry: square(0.0, 50.0),
                fill: None,
            })
            .is_ok()
    );
    editor.select(Vec::new());
    assert_eq!(editor.land_brush_target(), None);
    let lake = Id::new();
    assert!(
        editor
            .run(Command::CreateLake {
                id: lake,
                parent: None,
                index: None,
                geometry: square(10.0, 5.0),
                fill: None,
            })
            .is_ok()
    );
    // A Lake is not land: the Landmass before it is the one painted into.
    editor.select(vec![island, lake]);
    assert_eq!(editor.land_brush_target(), Some(island));
    editor.select(vec![lake]);
    assert_eq!(editor.land_brush_target(), None);
}

#[test]
fn the_land_brush_s_select_mode_selects_only_the_landmass_it_paints_into() {
    let mut editor = editor();
    let [island, other, lake] = [Id::new(), Id::new(), Id::new()];
    for (id, x) in [(island, 0.0), (other, 100.0)] {
        assert!(
            editor
                .run(Command::CreateLandmass {
                    id,
                    parent: None,
                    index: None,
                    geometry: square(x, 50.0),
                    fill: None,
                })
                .is_ok()
        );
    }
    assert!(
        editor
            .run(Command::CreateLake {
                id: lake,
                parent: None,
                index: None,
                geometry: square(10.0, 5.0),
                fill: None,
            })
            .is_ok()
    );
    editor.active_tool = ToolId::LandBrush;
    editor.select(vec![other, island, lake]);
    let steps = editor.history_steps();
    editor.set_land_mode(LandMode::Select);
    assert_eq!(editor.land_mode(), LandMode::Select);
    assert!(editor.selects());
    // Only the Landmass a stroke would add to, and no Undo step for the mode.
    assert_eq!(editor.selection(), [island]);
    assert_eq!(editor.history_steps(), steps);

    // Paint hides the box; the Landmass stays the one painted into.
    editor.set_land_mode(LandMode::Paint);
    assert!(!editor.selects());
    assert_eq!(editor.land_brush_target(), Some(island));

    // With no Landmass to paint into there is nothing to select.
    editor.select(vec![lake]);
    editor.set_land_mode(LandMode::Select);
    assert!(editor.selection().is_empty());
    // B goes back to the stroke mode.
    editor.use_stroke_mode();
    assert_eq!(editor.land_mode(), LandMode::Paint);
}

/// A Group holding `n` Stamps, bottom first.
fn group_of_stamps(editor: &mut Editor, n: usize) -> (Id, Vec<Id>) {
    let group = editor.new_empty_group().unwrap();
    let ids = (0..n)
        .map(|i| add_stamp(editor, group, i as f64, 0.0))
        .collect();
    (group, ids)
}

#[test]
fn arrange_moves_one_place_or_to_the_end_as_one_named_undo_step() {
    let mut editor = editor();
    let (group, s) = group_of_stamps(&mut editor, 4);
    let order = |editor: &Editor| editor.map().children(Some(group)).to_vec();
    editor.select(vec![s[1]]);
    assert!(editor.arrange_selection(Arrange::Forward));
    assert_eq!(order(&editor), [s[0], s[2], s[1], s[3]]);
    assert_eq!(editor.undo_label(), Some("Bring Forward"));
    assert!(editor.arrange_selection(Arrange::Back));
    assert_eq!(order(&editor), [s[1], s[0], s[2], s[3]]);
    assert_eq!(editor.undo_label(), Some("Send to Back"));
    assert!(editor.arrange_selection(Arrange::Front));
    assert_eq!(order(&editor), [s[0], s[2], s[3], s[1]]);
    assert_eq!(editor.undo_label(), Some("Bring to Front"));
    assert!(editor.arrange_selection(Arrange::Backward));
    assert_eq!(editor.undo_label(), Some("Send Backward"));
    assert_eq!(order(&editor), [s[0], s[2], s[1], s[3]]);
    editor.undo();
    assert_eq!(order(&editor), [s[0], s[2], s[3], s[1]]);
}

#[test]
fn arrange_does_nothing_at_the_edge() {
    let mut editor = editor();
    let (group, s) = group_of_stamps(&mut editor, 3);
    let steps = editor.session().undo_len();
    editor.select(vec![s[2]]);
    assert!(!editor.can_arrange(Arrange::Forward) && !editor.can_arrange(Arrange::Front));
    assert!(editor.can_arrange(Arrange::Backward) && editor.can_arrange(Arrange::Back));
    assert!(!editor.arrange_selection(Arrange::Front));
    editor.select(vec![s[0]]);
    assert!(!editor.can_arrange(Arrange::Backward) && !editor.can_arrange(Arrange::Back));
    // The whole Group selected has nowhere to go either.
    editor.select(s.clone());
    assert!(!editor.can_arrange(Arrange::Forward) && !editor.can_arrange(Arrange::Back));
    assert_eq!(editor.session().undo_len(), steps);
    assert_eq!(editor.map().children(Some(group)), &s[..]);
}

#[test]
fn arrange_keeps_the_relative_order_of_a_multiple_selection() {
    let mut editor = editor();
    let (group, s) = group_of_stamps(&mut editor, 5);
    let order = |editor: &Editor| editor.map().children(Some(group)).to_vec();
    editor.select(vec![s[3], s[1]]);
    assert!(editor.arrange_selection(Arrange::Forward));
    assert_eq!(order(&editor), [s[0], s[2], s[1], s[4], s[3]]);
    editor.undo();
    assert!(editor.arrange_selection(Arrange::Front));
    assert_eq!(order(&editor), [s[0], s[2], s[4], s[1], s[3]]);
    editor.undo();
    assert!(editor.arrange_selection(Arrange::Back));
    assert_eq!(order(&editor), [s[1], s[3], s[0], s[2], s[4]]);
    // A block already at the top only moves down.
    editor.undo();
    editor.select(vec![s[3], s[4]]);
    assert!(!editor.can_arrange(Arrange::Forward));
    assert!(editor.arrange_selection(Arrange::Backward));
    assert_eq!(order(&editor), [s[0], s[1], s[3], s[4], s[2]]);
}

#[test]
fn arrange_moves_each_node_within_its_own_group_in_one_undo_step() {
    let mut editor = editor();
    let (first, a) = group_of_stamps(&mut editor, 3);
    let (second, b) = group_of_stamps(&mut editor, 3);
    editor.select(vec![a[0], b[1]]);
    let steps = editor.session().undo_len();
    assert!(editor.arrange_selection(Arrange::Front));
    assert_eq!(editor.session().undo_len(), steps + 1);
    assert_eq!(editor.map().children(Some(first)), &[a[1], a[2], a[0]]);
    assert_eq!(editor.map().children(Some(second)), &[b[0], b[2], b[1]]);
    editor.undo();
    assert_eq!(editor.map().children(Some(first)), &a[..]);
    assert_eq!(editor.map().children(Some(second)), &b[..]);
}

#[test]
fn arrange_leaves_locked_nodes_alone() {
    let mut editor = editor();
    let (group, s) = group_of_stamps(&mut editor, 3);
    editor.select(vec![s[0]]);
    editor.set_selection_locked(true);
    assert!(!editor.can_arrange(Arrange::Front));
    assert!(!editor.arrange_selection(Arrange::Front));
    editor.select(vec![s[0], s[1]]);
    assert!(editor.arrange_selection(Arrange::Front));
    assert_eq!(editor.map().children(Some(group)), &[s[0], s[2], s[1]]);
    // Inside a locked Group nothing moves.
    editor.select(vec![s[1]]);
    editor.undo();
    editor.select(vec![group]);
    editor.set_selection_locked(true);
    editor.select(vec![s[1]]);
    assert!(!editor.can_arrange(Arrange::Back));
}

/// Places one Stamp of `reference` exactly, with no random Variant.
fn place_fixed(editor: &mut Editor, reference: &str, at: [f64; 2]) -> Id {
    editor.scatter.variant = VariantMode::Fixed;
    editor.selected_asset = Some(asset(reference));
    editor.place_stamp(at).unwrap()
}

#[test]
fn select_same_asset_selects_the_variant_group_and_nothing_else() {
    let mut editor = editor_with_assets();
    let a = place_fixed(&mut editor, "test-pack/mountain-1", [0.0, 0.0]);
    let b = place_fixed(&mut editor, "test-pack/mountain-1", [100.0, 0.0]);
    let variant = place_fixed(&mut editor, "test-pack/mountain-2", [200.0, 0.0]);
    let castle = place_fixed(&mut editor, "test-pack/castle", [300.0, 0.0]);
    let (label, gesture) = editor.place_label([400.0, 0.0]).unwrap();
    editor.end_gesture(gesture);
    let steps = editor.undo_label().map(str::to_owned);

    editor.select(vec![b, label]);
    assert!(editor.can_select_same_asset());
    assert!(editor.select_same_asset());
    let mut selected = editor.selection().to_vec();
    selected.sort();
    let mut expected = vec![a, b, variant];
    expected.sort();
    assert_eq!(
        selected, expected,
        "the Label is dropped, the castle left out"
    );
    assert!(!selected.contains(&castle));
    assert_eq!(
        editor.undo_label().map(str::to_owned),
        steps,
        "no Undo step"
    );
}

#[test]
fn select_same_asset_leaves_out_hidden_and_locked_stamps() {
    let mut editor = editor_with_assets();
    let shown = place_fixed(&mut editor, "test-pack/mountain-1", [0.0, 0.0]);
    let hidden = place_fixed(&mut editor, "test-pack/mountain-1", [100.0, 0.0]);
    let grouped = place_fixed(&mut editor, "test-pack/mountain-2", [200.0, 0.0]);
    editor
        .run(Command::SetVisible {
            id: hidden,
            visible: false,
        })
        .unwrap();
    editor.select(vec![grouped]);
    let group = editor.group_selection().unwrap();
    editor
        .run(Command::SetLocked {
            id: group,
            locked: true,
        })
        .unwrap();

    editor.select(vec![shown]);
    assert!(editor.select_same_asset());
    assert_eq!(editor.selection(), [shown]);
}

#[test]
fn select_same_asset_needs_a_stamp_in_the_selection() {
    let mut editor = editor_with_assets();
    place_fixed(&mut editor, "test-pack/mountain-1", [0.0, 0.0]);
    let (label, gesture) = editor.place_label([400.0, 0.0]).unwrap();
    editor.end_gesture(gesture);
    editor.select(vec![label]);
    assert!(!editor.can_select_same_asset());
    assert!(!editor.select_same_asset());
    assert_eq!(editor.selection(), [label]);
}

#[test]
fn select_inverse_swaps_what_is_selected_in_the_active_group() {
    let mut editor = editor_with_assets();
    editor.selected_asset = Some(asset("test-pack/castle"));
    let group = editor.new_empty_group().unwrap();
    let ids: Vec<Id> = (0..3)
        .map(|i| editor.place_stamp([f64::from(i) * 100.0, 0.0]).unwrap())
        .collect();
    assert!(ids.iter().all(|&id| editor.map().parent(id) == Some(group)));
    let steps = editor.undo_label().map(str::to_owned);

    editor.select(vec![ids[1]]);
    editor.select_inverse();
    assert_eq!(editor.selection(), [ids[0], ids[2]]);

    editor.select_all();
    editor.select_inverse();
    assert!(editor.selection().is_empty());
    editor.select_inverse();
    assert_eq!(editor.selection(), ids.as_slice());
    assert_eq!(
        editor.undo_label().map(str::to_owned),
        steps,
        "no Undo step"
    );
}

#[test]
fn select_inverse_drops_what_is_outside_the_active_group() {
    let mut editor = editor_with_assets();
    editor.selected_asset = Some(asset("test-pack/castle"));
    let top = editor.place_stamp([0.0, 0.0]).unwrap();
    let group = editor.new_empty_group().unwrap();
    let inside = editor.place_stamp([100.0, 0.0]).unwrap();
    editor.session_mut().select(vec![top]);
    editor.session_mut().set_active_group(Some(group));
    editor.select_inverse();
    assert_eq!(editor.selection(), [inside]);
}

#[test]
fn a_fresh_new_landmass_follows_every_map_default() {
    let editor = editor();
    let draft = editor.new_landmass();
    assert_eq!(draft.fill, None);
    assert_eq!(draft.fill_style, None);
    assert_eq!(draft.roughness, None);
    assert_eq!(draft.shore, None);
    assert!(editor.map().node(draft.id()).is_none());
}

#[test]
fn new_landmass_edits_change_the_draft_and_not_the_map() {
    use starscript_core::{Color, FillStyle, Roughness, ShoreStyle};
    let mut editor = editor();
    let id = editor.new_empty_group().unwrap();
    let label = editor.undo_label().map(str::to_owned);
    let revision = editor.map().revision();
    let draft = editor.new_landmass().id();
    let fill = Color::rgb(1, 2, 3);
    let roughness = Roughness::default();
    let shore = ShoreStyle::landmass_waves();
    assert!(editor.edit_draft(&[
        Command::SetFill {
            ids: vec![draft],
            fill,
        },
        Command::SetFillStyle {
            ids: vec![draft],
            style: Some(FillStyle::FLAT),
        },
        Command::SetRoughness {
            ids: vec![draft],
            roughness: Some(roughness.clone()),
        },
        Command::SetShore {
            ids: vec![draft],
            shore: Some(shore.clone()),
        },
    ]));
    let new = editor.new_landmass();
    assert_eq!(new.fill, Some(fill));
    assert_eq!(new.fill_style, Some(FillStyle::FLAT));
    assert_eq!(new.roughness, Some(roughness));
    assert_eq!(new.shore, Some(shore));
    assert_eq!(editor.map().revision(), revision);
    assert_eq!(editor.undo_label().map(str::to_owned), label);

    // `None` returns a field to the Map default.
    assert!(editor.edit_draft(&[Command::SetShore {
        ids: vec![draft],
        shore: None,
    }]));
    assert_eq!(editor.new_landmass().shore, None);

    // Another id, more ids than the draft's, a mixed slice or another kind: not taken.
    let before = editor.new_landmass().clone();
    for commands in [
        vec![Command::SetFill {
            ids: vec![id],
            fill: Color::BLACK,
        }],
        vec![Command::SetFill {
            ids: vec![draft, id],
            fill: Color::BLACK,
        }],
        vec![
            Command::SetShore {
                ids: vec![draft],
                shore: None,
            },
            Command::SetRoughness {
                ids: vec![id],
                roughness: None,
            },
        ],
        vec![Command::SetDefaultRoughness {
            roughness: Roughness::default(),
        }],
        vec![],
    ] {
        assert!(!editor.edit_draft(&commands));
        assert_eq!(editor.new_landmass(), &before);
    }
    assert_eq!(editor.map().revision(), revision);
}

#[test]
fn picking_one_landmass_makes_the_land_brush_active_without_an_undo_step() {
    let mut editor = editor();
    let group = editor.new_empty_group().unwrap();
    let island = Id::new();
    let square = MultiPolygon(vec![starscript_core::Polygon {
        exterior: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]],
        holes: Vec::new(),
    }]);
    let created = editor.run(Command::CreateLandmass {
        id: island,
        parent: Some(group),
        index: None,
        geometry: square,
        fill: None,
    });
    assert!(created.is_ok());
    editor.select(Vec::new());
    let undo = editor.undo_label().map(str::to_owned);

    // A Group, or the Landmass with the Group, leaves the tool alone.
    editor.pick_selection(vec![group]);
    assert_eq!(editor.active_tool, ToolId::Select);
    editor.pick_selection(vec![group, island]);
    assert_eq!(editor.active_tool, ToolId::Select);
    // The Landmass alone: the Land Brush in Paint, whatever mode it was left in, painting
    // into it.
    editor.set_land_mode(crate::editor::LandMode::Lower);
    editor.pick_selection(vec![island]);
    assert_eq!(editor.land_mode(), crate::editor::LandMode::Paint);
    assert_eq!(editor.active_tool, ToolId::LandBrush);
    assert_eq!(editor.land_brush_target(), Some(island));
    assert_eq!(editor.undo_label().map(str::to_owned), undo);
    // Select chosen again stays while the same Landmass is picked again.
    editor.active_tool = ToolId::Select;
    editor.pick_selection(vec![island]);
    assert_eq!(editor.active_tool, ToolId::Select);
    assert_eq!(editor.selection(), [island]);
    // A plain select (undo, paste, a new Object) never switches.
    editor.select(Vec::new());
    editor.select(vec![island]);
    assert_eq!(editor.active_tool, ToolId::Select);
}

#[test]
fn picking_a_landmass_while_drawing_an_export_region_keeps_that_tool() {
    let mut editor = editor();
    let island = Id::new();
    let square = MultiPolygon(vec![starscript_core::Polygon {
        exterior: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]],
        holes: Vec::new(),
    }]);
    let created = editor.run(Command::CreateLandmass {
        id: island,
        parent: None,
        index: None,
        geometry: square,
        fill: None,
    });
    assert!(created.is_ok());
    editor.select(Vec::new());
    editor.active_tool = ToolId::ExportRegion;
    editor.pick_selection(vec![island]);
    assert_eq!(editor.selection(), [island]);
    assert_eq!(editor.active_tool, ToolId::ExportRegion);
}

#[test]
fn choosing_select_from_another_tool_clears_the_selection() {
    let mut editor = editor();
    let island = Id::new();
    let square = MultiPolygon(vec![starscript_core::Polygon {
        exterior: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]],
        holes: Vec::new(),
    }]);
    let created = editor.run(Command::CreateLandmass {
        id: island,
        parent: None,
        index: None,
        geometry: square,
        fill: None,
    });
    assert!(created.is_ok());
    editor.select(Vec::new());
    // Picking the Landmass makes the Land Brush the active tool, painting into it.
    editor.pick_selection(vec![island]);
    assert_eq!(editor.active_tool, ToolId::LandBrush);
    let undo = editor.undo_label().map(str::to_owned);
    // Choosing Select from there starts it fresh, with no Undo step.
    editor.choose_tool(ToolId::Select);
    assert_eq!(editor.active_tool, ToolId::Select);
    assert!(editor.selection().is_empty());
    assert_eq!(editor.undo_label().map(str::to_owned), undo);
    // Choosing Select while it is already active keeps the Selection.
    editor.select(vec![island]);
    editor.choose_tool(ToolId::Select);
    assert_eq!(editor.selection(), [island]);
    // Choosing another tool keeps it too.
    editor.choose_tool(ToolId::Label);
    assert_eq!(editor.selection(), [island]);
}
