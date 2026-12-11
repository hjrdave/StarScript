use super::*;

/// Moves `ids` off the boards.
fn move_off_the_boards(fixture: &mut Fixture, ids: Vec<Id>) {
    fixture
        .editor
        .run(Command::SetMembership {
            ids,
            membership: starscript_core::Membership::OffCanvas,
        })
        .expect("the Objects move off the boards");
}

#[test]
fn an_object_off_the_boards_shows_the_warning_and_no_board_row() {
    let (mut fixture, group, island) = fixture();
    install_test_pack(&mut fixture.editor, false);
    let stamp = add_stamp(&mut fixture, group, 10.0);
    let label = Id::new();
    fixture
        .editor
        .run(Command::CreateLabel {
            id: label,
            parent: Some(group),
            index: None,
            label: Box::new(Label {
                text: "Hello".to_owned(),
                ..Label::default()
            }),
        })
        .expect("a Label is made");
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    // On the Canvas: no warning.
    for id in [island, stamp, label] {
        harness.state_mut().editor.select(vec![id]);
        harness.run();
        assert_no_board_row(&harness);
    }
    move_off_the_boards(harness.state_mut(), vec![island, stamp, label]);
    for id in [island, stamp, label] {
        harness.state_mut().editor.select(vec![id]);
        harness.run();
        let warning = harness.get_by_label("Off the boards · Not exported");
        assert_eq!(
            warning.accesskit_node().role(),
            egui::accesskit::Role::Label
        );
        assert!(harness.query_by_label("Board").is_none());
    }
    harness.state_mut().editor.select(vec![island]);
    harness.run();
    open_tab(&mut harness, "Shore");
    harness.get_by_label_contains("Not exported");
    assert!(harness.query_by_label("Board").is_none());
}

#[test]
fn the_warning_counts_the_objects_off_the_boards_in_a_selection() {
    let (mut fixture, group, island) = fixture();
    let lake = add_lake(&mut fixture, group);
    move_off_the_boards(&mut fixture, vec![lake]);
    fixture.editor.select(vec![island, lake]);
    let harness = harness(fixture);
    harness.get_by_label("1 of 2 off the boards · Not exported");
}

fn geometry_of(fixture: &Fixture, id: Id) -> String {
    format!("{:?}", fixture.editor.map().node(id))
}

#[test]
fn resizing_from_each_anchor_keeps_that_point_fixed_and_moves_no_object() {
    for y in 0..3u8 {
        for x in 0..3u8 {
            let (fixture, _, island) = fixture();
            let before = geometry_of(&fixture, island);
            let mut harness = boards_harness(fixture);
            click(&mut harness, &anchor_name(x, y));
            // The width box is the first showing 100, the height box the second.
            type_into_nth(&mut harness, "100", 0, "90");
            type_into_nth(&mut harness, "100", 0, "110");
            let state = harness.state();
            let canvas = &state.editor.map().canvas();
            assert_eq!((canvas.width, canvas.height), (90, 110));
            let expected = [f64::from(x) * 10.0 / 2.0, f64::from(y) * -10.0 / 2.0];
            assert_eq!(canvas.origin, expected, "anchor {x},{y}");
            assert_eq!(geometry_of(state, island), before);
        }
    }
}

#[test]
fn shrinking_past_objects_and_growing_back_then_undo_and_redo_touch_no_object() {
    let (fixture, _, island) = fixture();
    let before = geometry_of(&fixture, island);
    let mut harness = boards_harness(fixture);
    // Anchor bottom-right: shrinking pulls the left edge past the Landmass at 0..40.
    click(&mut harness, &anchor_name(2, 2));
    type_into_nth(&mut harness, "100", 0, "30");
    let state = harness.state();
    assert_eq!(state.editor.map().canvas().width, 30);
    assert_eq!(state.editor.map().canvas().origin[0], 70.0);
    assert_eq!(geometry_of(state, island), before);
    type_into_nth(&mut harness, "30", 0, "100");
    let state = harness.state();
    assert_eq!(state.editor.map().canvas().width, 100);
    assert_eq!(state.editor.map().canvas().origin[0], 0.0);
    assert_eq!(geometry_of(state, island), before);

    // Each typed size was one undo step, and undo only moves the Canvas.
    harness.state_mut().editor.undo();
    assert_eq!(harness.state().editor.map().canvas().width, 30);
    assert_eq!(geometry_of(harness.state(), island), before);
    harness.state_mut().editor.undo();
    assert_eq!(harness.state().editor.map().canvas().width, 100);
    assert_eq!(geometry_of(harness.state(), island), before);
    for _ in 0..2 {
        harness.state_mut().editor.redo();
        assert_eq!(geometry_of(harness.state(), island), before);
    }
    assert_eq!(harness.state().editor.map().canvas().width, 100);
}

#[test]
fn scrubbing_the_canvas_width_is_one_undo_step_that_holds_the_anchor() {
    let (fixture, _, island) = fixture();
    let before = geometry_of(&fixture, island);
    let mut harness = boards_harness(fixture);
    click(&mut harness, &anchor_name(2, 1));
    let steps = harness.state().editor.history_steps().0.len();
    let start = harness
        .get_by_role_and_label(egui::accesskit::Role::SpinButton, "Canvas width")
        .rect()
        .center();
    harness.event(egui::Event::PointerMoved(start));
    harness.run();
    let button = |pressed| egui::Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    harness.event(button(true));
    harness.run();
    for step in 1..=4 {
        harness.event(egui::Event::PointerMoved(
            start - egui::vec2(step as f32, 0.0),
        ));
        harness.run();
    }
    harness.event(egui::Event::PointerButton {
        pos: start - egui::vec2(4.0, 0.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run();
    // Four points left at ten per point is 40 narrower, with the right edge held still.
    let canvas = harness.state().editor.map().canvas();
    assert_eq!(canvas.width, 60);
    assert_eq!(canvas.origin[0], 40.0);
    assert_eq!(geometry_of(harness.state(), island), before);
    assert_eq!(harness.state().editor.history_steps().0.len(), steps + 1);
    harness.state_mut().editor.undo();
    assert_eq!(harness.state().editor.map().canvas().width, 100);
}

fn board_size(harness: &Harness<'static, Fixture>) -> (u32, u32) {
    let canvas = harness.state().editor.map().canvas();
    (canvas.width, canvas.height)
}

#[test]
fn the_boards_settings_cover_the_canvas_and_an_art_board() {
    let (fixture, _, _) = fixture();
    let canvas = fixture.editor.map().primary_board();
    let harness = boards_harness(fixture);
    for label in [
        "Name",
        "Size",
        "Scale",
        "Resize from",
        "Position",
        "Background",
    ] {
        assert!(
            harness.query_all_by_label(label).next().is_some(),
            "{label}"
        );
    }
    // The Canvas has no Set as Canvas or Delete, and its name is read-only.
    assert!(harness.query_by_label("Set as Canvas").is_none());
    assert!(harness.query_by_label("Delete").is_none());
    harness.get_by_label("Duplicate");

    let mut fixture = harness.into_state();
    let board = fixture.editor.new_art_board().unwrap();
    fixture.editor.select_board(Some(board));
    let mut harness = boards_harness(fixture);
    assert!(harness.query_by_label("Scale").is_none());
    harness.get_by_label("Set as Canvas");
    harness.get_by_label("Delete").click();
    harness.run();
    harness.get_by_label("Duplicate").click();
    harness.run();
    let requests = harness.state_mut().panel.take_board_requests();
    assert_eq!(
        requests,
        [BoardRequest::Delete(board), BoardRequest::Duplicate(board)]
    );
    assert_ne!(board, canvas);
}

#[test]
fn the_background_color_row_is_in_the_boards_panel_and_a_board_has_no_properties_section() {
    let (mut fixture, _, _) = fixture();
    let board = fixture.editor.new_art_board().unwrap();
    fixture.editor.select_board(Some(board));
    let harness = harness(fixture);
    // Properties no longer shows the selected board's settings.
    for label in ["Size", "Position", "Background", "Set as Canvas"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
}

#[test]
fn the_chain_is_off_at_first_and_keeps_the_aspect_ratio_once_on() {
    let (mut fixture, _, _) = fixture();
    fixture
        .editor
        .run(Command::ResizeCanvas {
            origin: [0.0, 0.0],
            width: 200,
            height: 100,
        })
        .unwrap();
    let mut harness = boards_harness(fixture);
    assert!(harness.query_by_label("Unlink width and height").is_none());

    // Off: the two fields are independent.
    type_into(&mut harness, "200", "300");
    assert_eq!(board_size(&harness), (300, 100));

    // On: the ratio is the one at this moment (3 : 1), so a new width sets the height.
    click(&mut harness, "Keep aspect ratio");
    harness.get_by_label("Unlink width and height");
    type_into(&mut harness, "300", "600");
    assert_eq!(board_size(&harness), (600, 200));
    assert_eq!(harness.state().editor.undo_label(), Some("Resize Canvas"));

    // The height changes the width the same way, and one Undo step puts both back.
    type_into(&mut harness, "200", "100");
    assert_eq!(board_size(&harness), (300, 100));
    harness.state_mut().editor.undo();
    assert_eq!(board_size(&harness), (600, 200));
}
