//! Select Same Asset, Select Inverse, and picking that switches tools.

use super::*;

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
