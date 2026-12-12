use super::*;

#[test]
fn command_equals_minus_and_plus_zoom_the_canvas() {
    let press = |key| {
        let ctx = egui::Context::default();
        let mut raw = egui::RawInput::default();
        raw.events.push(egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        });
        let mut found = None;
        let mut output = ctx.run_ui(raw, |ui| {
            found = ui.ctx().input_mut(canvas_zoom_keys);
        });
        output.textures_delta.clear();
        found
    };
    assert_eq!(press(egui::Key::Equals), Some(menu::Command::ZoomIn));
    assert_eq!(press(egui::Key::Plus), Some(menu::Command::ZoomIn));
    assert_eq!(press(egui::Key::Minus), Some(menu::Command::ZoomOut));
    assert_eq!(press(egui::Key::A), None);
}

/// The Stacking order of `editor`'s only Group after `key` with `modifiers`, the tool
/// being `tool`, with the middle of three Landmasses selected; and the brush size.
fn after_key(
    tool: ToolId,
    key: egui::Key,
    modifiers: egui::Modifiers,
) -> (Vec<starscript_core::Id>, Vec<starscript_core::Id>, f64) {
    use starscript_core::{Canvas, DistanceUnit, Map, MultiPolygon, Polygon, Scale};
    let mut editor = Editor::new(Map::new(Canvas::new(
        100,
        100,
        Scale::new(1.0, DistanceUnit::Miles),
    )));
    let Some(group) = editor.new_empty_group() else {
        panic!("a Group")
    };
    let ids: Vec<starscript_core::Id> = (0..3)
        .map(|i| {
            let id = starscript_core::Id::new();
            let min = f64::from(i) * 20.0;
            let created = editor.run(starscript_core::Command::CreateLandmass {
                id,
                parent: Some(group),
                index: None,
                geometry: MultiPolygon(vec![Polygon {
                    exterior: vec![[min, 0.0], [min + 10.0, 0.0], [min + 10.0, 10.0]],
                    holes: vec![],
                }]),
                fill: None,
            });
            assert!(created.is_ok());
            id
        })
        .collect();
    editor.select(vec![ids[1]]);
    editor.active_tool = tool;
    let ctx = egui::Context::default();
    let mut raw = egui::RawInput::default();
    raw.events.push(egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    });
    let mut output = ctx.run_ui(raw, |ui| {
        ui.ctx()
            .input_mut(|input| edit_shortcuts(&mut editor, input, &HashSet::new(), false));
    });
    output.textures_delta.clear();
    let size = *editor.brush_size_mut(ToolId::LandBrush, false);
    (ids, editor.map().children(Some(group)).to_vec(), size)
}

#[test]
fn command_brackets_arrange_and_bare_brackets_size_the_brush() {
    let command = egui::Modifiers::COMMAND;
    let shifted = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
    let (ids, order, _) = after_key(ToolId::Select, egui::Key::CloseBracket, command);
    assert_eq!(order, [ids[0], ids[2], ids[1]], "⌘] brings forward");
    let (ids, order, _) = after_key(ToolId::Select, egui::Key::OpenBracket, command);
    assert_eq!(order, [ids[1], ids[0], ids[2]], "⌘[ sends backward");
    // ⇧⌘] reaches egui as ] or as the } it types.
    for key in [egui::Key::CloseBracket, egui::Key::CloseCurlyBracket] {
        let (ids, order, _) = after_key(ToolId::Select, key, shifted);
        assert_eq!(order, [ids[0], ids[2], ids[1]], "⇧⌘{key:?} brings to front");
    }
    for key in [egui::Key::OpenBracket, egui::Key::OpenCurlyBracket] {
        let (ids, order, _) = after_key(ToolId::Select, key, shifted);
        assert_eq!(order, [ids[1], ids[0], ids[2]], "⇧⌘{key:?} sends to back");
    }
    // A } without ⌘ does nothing.
    let (ids, order, _) = after_key(
        ToolId::Select,
        egui::Key::CloseCurlyBracket,
        egui::Modifiers::SHIFT,
    );
    assert_eq!(order, ids);
    // With the Land Brush, ⌘] arranges and leaves the size; bare ] grows the brush.
    let (_, _, before) = after_key(ToolId::LandBrush, egui::Key::A, egui::Modifiers::NONE);
    let (ids, order, size) = after_key(ToolId::LandBrush, egui::Key::CloseBracket, command);
    assert_eq!((order, size), (vec![ids[0], ids[2], ids[1]], before));
    let (ids, order, size) = after_key(
        ToolId::LandBrush,
        egui::Key::CloseBracket,
        egui::Modifiers::NONE,
    );
    assert_eq!(order, ids);
    assert!(size > before, "{size} > {before}");
}
/// How many Objects are selected after `key` with `tool` active and one Landmass selected.
fn selection_after_key(tool: ToolId, key: egui::Key) -> usize {
    use starscript_core::{Canvas, DistanceUnit, Map, MultiPolygon, Polygon, Scale};
    let mut editor = Editor::new(Map::new(Canvas::new(
        100,
        100,
        Scale::new(1.0, DistanceUnit::Miles),
    )));
    let id = starscript_core::Id::new();
    let created = editor.run(starscript_core::Command::CreateLandmass {
        id,
        parent: None,
        index: None,
        geometry: MultiPolygon(vec![Polygon {
            exterior: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]],
            holes: vec![],
        }]),
        fill: None,
    });
    assert!(created.is_ok());
    editor.select(vec![id]);
    editor.active_tool = tool;
    let ctx = egui::Context::default();
    let mut raw = egui::RawInput::default();
    raw.events.push(egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    });
    let mut output = ctx.run_ui(raw, |ui| {
        ui.ctx()
            .input_mut(|input| edit_shortcuts(&mut editor, input, &HashSet::new(), false));
    });
    output.textures_delta.clear();
    assert_eq!(editor.active_tool, ToolId::Select);
    editor.selection().len()
}

#[test]
fn v_from_another_tool_clears_the_selection_but_not_from_select() {
    assert_eq!(selection_after_key(ToolId::LandBrush, egui::Key::V), 0);
    assert_eq!(selection_after_key(ToolId::Select, egui::Key::V), 1);
}
