//! Land Brush strokes and modes, Rivers and water strokes.

use super::*;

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
