//! egui_kittest smoke tests: the real app, driven headlessly through its accessibility tree.
//! There is no GPU here, so the Canvas draws its flat placeholder.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use crate::common;
use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use starscript_core::{Canvas, DistanceUnit, Scale};
use starscript_desktop::DesktopApp;
use starscript_desktop::tools::ToolId;

fn app() -> Harness<'static, DesktopApp> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_eframe(|cc| DesktopApp::with_recovery_dir(cc, None));
    harness.run();
    // The app starts on Home with no Map; most tests here want one to work in.
    assert!(harness.state().tabs().is_empty());
    assert!(harness.state().home_active());
    harness.state_mut().new_map(Canvas::new(
        4096,
        3072,
        Scale::new(0.25, DistanceUnit::Miles),
    ));
    harness.run();
    common::expand_layers(&mut harness);
    harness
}

#[test]
fn escape_with_a_popup_open_leaves_the_selection_alone() {
    let mut harness = app();
    common::new_empty_group(&mut harness);
    let selected = harness.state().editor().selection().to_vec();
    assert!(!selected.is_empty());
    // The popup gets Escape first, as the color picker does.
    egui::Popup::open_id(&harness.ctx, egui::Id::unique("test popup"));
    harness.run();
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(harness.state().editor().selection(), selected);
}

#[test]
fn launches_and_creates_a_group() {
    let mut harness = app();
    // A new Map starts with no Group.
    assert!(harness.state().editor().map().children(None).is_empty());

    common::new_empty_group(&mut harness);
    let map = &harness.state().editor().map();
    assert_eq!(map.children(None).len(), 1);
    // The new Group shows in the tree (and in the Properties breadcrumb) and is selected.
    assert!(harness.query_all_by_label("Group 001").next().is_some());
    assert_eq!(harness.state().editor().selection(), map.children(None));

    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run();
    assert!(harness.state().editor().map().children(None).is_empty());
    harness.key_press_modifiers(
        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
        egui::Key::Z,
    );
    harness.run();
    assert_eq!(harness.state().editor().map().children(None).len(), 1);
}

#[test]
fn a_new_map_opens_with_no_group_and_label_styles() {
    let harness = app();
    let map = &harness.state().editor().map();
    let groups: Vec<String> = map
        .children(None)
        .iter()
        .map(|&id| match map.node(id) {
            Some(starscript_core::Node::Group(group)) => group.name.clone(),
            _ => panic!("an Object at the top level"),
        })
        .collect();
    assert!(groups.is_empty());
    assert_eq!(map.label_styles().len(), 5);
}

#[test]
fn the_theme_is_installed_dark_by_default() {
    let harness = app();
    let ctx = &harness.ctx;
    // The harness has no system theme, so the dark fallback applies.
    assert_eq!(ctx.theme(), egui::Theme::Dark);
    let style = ctx.style_of(ctx.theme());
    assert_eq!(
        style.visuals.panel_fill,
        starscript_desktop::theme::Palette::DARK.bg_panel
    );
    assert_eq!(
        ctx.style_of(egui::Theme::Light).visuals.panel_fill,
        starscript_desktop::theme::Palette::LIGHT.bg_panel
    );
    assert_eq!(style.text_styles[&egui::TextStyle::Body].size, 12.0);
}

/// The Layers panel's row for `label`. The Properties panel on the right names the active Group
/// too, so the same label can match twice; the Layers panel is the leftmost.
fn layers_row<'h>(harness: &'h Harness<'_, DesktopApp>, label: &'h str) -> egui_kittest::Node<'h> {
    harness
        .query_all_by_label(label)
        .min_by(|a, b| a.rect().min.x.total_cmp(&b.rect().min.x))
        .unwrap_or_else(|| panic!("no node labelled {label:?}"))
}

#[test]
fn a_locked_group_refuses_edits_with_a_visible_message() {
    let mut harness = app();
    common::new_empty_group(&mut harness);
    // Lock and eye show on hover; the Layers panel lists the new, topmost Group first.
    layers_row(&harness, "Group 001").hover();
    harness.run();
    harness.query_all_by_label("Lock").next().unwrap().click();
    harness.run();
    let group = *harness
        .state()
        .editor()
        .map()
        .children(None)
        .last()
        .unwrap();
    assert!(harness.state().editor().map().node(group).unwrap().locked());

    // The hide toggle is refused, and the reason shows as a toast.
    layers_row(&harness, "Group 001").hover();
    harness.run();
    harness.query_all_by_label("Hide").next().unwrap().click();
    harness.run();
    let editor = harness.state().editor();
    let message = "“Group 001” is locked";
    assert_eq!(editor.notice().map(|n| n.text.as_str()), Some(message));
    harness.get_by_label(&format!("Error: {message}"));
    assert!(matches!(
        editor.map().node(group),
        Some(starscript_core::Node::Group(l)) if l.visible
    ));
}

#[test]
fn a_group_with_100k_objects_lays_out_only_visible_rows() {
    use starscript_core::{
        Canvas, DistanceUnit, Group, Id, Map, Node, Object, ObjectKind, Op, Scale, Stamp, Subtree,
    };
    let mut map = Map::new(Canvas::new(
        1000,
        1000,
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    let stamps = (0..100_000)
        .map(|_| Subtree {
            id: Id::new(),
            node: Node::Object(Object::new(ObjectKind::Stamp(Stamp::default()))),
            children: Vec::new(),
        })
        .collect();
    map.apply(Op::Insert {
        parent: None,
        index: 0,
        subtree: Subtree {
            id: Id::new(),
            node: Node::Group(Group::new("Forest")),
            children: stamps,
        },
    })
    .unwrap();

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_eframe(|cc| DesktopApp::with_map(cc, map, None));
    harness.run();
    common::expand_layers(&mut harness);
    let started = std::time::Instant::now();
    harness.run();
    eprintln!("first frames with 100k rows: {:?}", started.elapsed());
    harness.get_by_label("Forest");
    // Only rows that fit on screen exist in the UI.
    let stamp_rows = harness.query_all_by_label("Stamp").count();
    assert!(
        (1..100).contains(&stamp_rows),
        "{stamp_rows} Stamp rows laid out"
    );
}

#[test]
fn save_as_then_open_round_trips_the_map() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("world");
    let mut harness = app();
    assert_eq!(harness.state().title(), "Untitled — StarScript");
    common::new_empty_group(&mut harness);
    assert!(harness.state().title().starts_with("Untitled •"));

    assert!(harness.state_mut().save_as_path(&path));
    harness.run();
    let saved = dir.path().join("world.ssmap");
    let editor = harness.state().editor();
    assert_eq!(harness.state().document().path(), Some(saved.as_path()));
    assert_eq!(
        editor.notice().map(|n| n.text.as_str()),
        Some("Saved “world.ssmap”")
    );
    assert_eq!(harness.state().title(), "world.ssmap — StarScript");
    let saved_view = editor.map().view();

    // More edits, then open the saved file again: it is already open, so its tab is shown as
    // it was left, edits and all.
    common::new_empty_group(&mut harness);
    assert!(harness.state().title().starts_with("world.ssmap •"));
    let edited_view = harness.state().editor().map().view();
    assert!(harness.state_mut().open_path(&saved));
    harness.run();
    assert_eq!(harness.state().tabs().len(), 1);
    assert_eq!(harness.state().editor().map().view(), edited_view);
    assert!(harness.state().editor().can_undo());
    assert_ne!(edited_view, saved_view);
    assert!(harness.query_all_by_label("Group 002").next().is_some());
    assert_eq!(harness.state().recent_files(), std::slice::from_ref(&saved));
    // Undo the extra edit so the Ctrl+S below leaves the file with one more Group.
    common::undo(&mut harness);

    // Ctrl+S saves to the open file.
    common::new_empty_group(&mut harness);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::S);
    harness.run();
    assert_eq!(harness.state().title(), "world.ssmap — StarScript");
    let (_, reopened) = starscript_core::file::MapFile::open(&saved).unwrap();
    assert_eq!(reopened.children(None).len(), 2);
}

#[test]
fn saving_an_untitled_map_asks_where() {
    let mut harness = app();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::S);
    harness.run();
    assert!(harness.state().document().path().is_none());
    assert!(harness.state().save_dialog_open());
}

#[test]
fn a_file_that_fails_to_open_shows_why() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.ssmap");
    std::fs::write(&path, "plain text ".repeat(100)).unwrap();
    let mut harness = app();
    assert!(!harness.state_mut().open_path(&path));
    harness.run();
    let message = "Couldn’t open “notes.ssmap”: this is not a StarScript Map file";
    assert_eq!(
        harness.state().editor().notice().map(|n| n.text.as_str()),
        Some(message)
    );
    harness.get_by_label(&format!("Error: {message}"));
    assert!(harness.state().document().path().is_none());
}

/// Clicks the Canvas at a screen point.
fn click_at(harness: &mut Harness<'static, DesktopApp>, pos: egui::Pos2) {
    harness.event(egui::Event::PointerMoved(pos));
    harness.run();
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
    }
}

#[test]
fn the_label_tool_places_a_label_and_types_its_text_in_one_undo_step() {
    let mut harness = app();
    harness.key_press(egui::Key::T);
    harness.run();
    // The middle of the Canvas panel, between the Layers and Properties panels.
    let canvas = egui::pos2(640.0, 400.0);
    click_at(&mut harness, canvas);
    assert!(harness.state().editing_label_text());
    // The placeholder text is selected, so typing replaces it.
    harness.event(egui::Event::Text("Ærendál".into()));
    harness.run();
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(!harness.state().editing_label_text());

    let editor = harness.state().editor();
    let [id] = editor.selection() else {
        panic!("the new Label is selected")
    };
    let id = *id;
    assert_eq!(editor.label(id).map(|l| l.text.as_str()), Some("Ærendál"));
    assert_eq!(editor.undo_label(), Some("Add Label"));
    // The Map had no Group, so the Label sits at the top level.
    assert_eq!(editor.map().parent(id), None);
    // Its first line names it in the Layers panel and, with the Select tool back, in the
    // Properties breadcrumb. The Properties title is "Label", not its name.
    assert_eq!(
        harness.state().editor().active_tool,
        starscript_desktop::tools::ToolId::Select
    );
    assert_eq!(harness.get_all_by_label("Ærendál").count(), 2);

    // Clicking empty Canvas deselects it, and clicking it picks it again.
    // Right of the 352 pt sidebar (issue 941).
    click_at(&mut harness, egui::pos2(420.0, 120.0));
    assert!(harness.state().editor().selection().is_empty());
    click_at(&mut harness, canvas);
    assert_eq!(harness.state().editor().selection(), &[id]);

    // Dragging it moves it, as one Undo step.
    let before = harness.state().editor().label(id).unwrap().position;
    harness.event(egui::Event::PointerButton {
        pos: canvas,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run();
    for step in 1..=5 {
        harness.event(egui::Event::PointerMoved(
            canvas + egui::vec2(10.0 * step as f32, 0.0),
        ));
        harness.run();
    }
    harness.event(egui::Event::PointerButton {
        pos: canvas + egui::vec2(50.0, 0.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run();
    let editor = harness.state().editor();
    let after = editor.label(id).unwrap().position;
    assert!(
        after[0] > before[0] && after[1] == before[1],
        "{before:?} -> {after:?}"
    );
    assert_eq!(editor.undo_label(), Some("Move"));

    for _ in 0..2 {
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run();
    }
    let editor = harness.state().editor();
    assert!(!editor.map().contains(id));
}

/// One Group holding an island with a hole (0..400) and a Lake (100..200) above it.
fn island_map() -> (
    starscript_core::Map,
    starscript_core::Id,
    starscript_core::Id,
) {
    use starscript_core::{Canvas, Command, DistanceUnit, Id, Map, MultiPolygon, Polygon, Scale};
    let square = |min: f64, size: f64| {
        vec![
            [min, min],
            [min + size, min],
            [min + size, min + size],
            [min, min + size],
        ]
    };
    let mut map = Map::new(Canvas::new(
        1000,
        1000,
        Scale::new(1.0, DistanceUnit::Miles),
    ));
    let (group, island, lake) = (Id::new(), Id::new(), Id::new());
    for command in [
        Command::CreateEmptyGroup {
            id: group,
            parent: None,
            index: None,
            name: "Land".into(),
        },
        Command::CreateLandmass {
            id: island,
            parent: Some(group),
            index: None,
            geometry: MultiPolygon(vec![Polygon {
                exterior: square(0.0, 400.0),
                holes: vec![square(250.0, 100.0)],
            }]),
            fill: None,
        },
        Command::CreateLake {
            id: lake,
            parent: Some(group),
            index: Some(0),
            geometry: MultiPolygon(vec![Polygon {
                exterior: square(100.0, 100.0),
                holes: Vec::new(),
            }]),
            fill: None,
        },
    ] {
        map.execute(&command).unwrap();
    }
    for id in [island, lake] {
        map.execute(&Command::SetMoveLocked { id, locked: false })
            .unwrap();
    }
    (map, island, lake)
}

fn outline_start(harness: &Harness<'_, DesktopApp>, id: starscript_core::Id) -> [f64; 2] {
    match harness.state().editor().map().node(id) {
        Some(starscript_core::Node::Object(object)) => {
            object.kind.geometry().unwrap().0[0].exterior[0]
        }
        _ => panic!("an Object"),
    }
}

/// Chooses the Select tool again: selecting a Landmass makes the Land Brush active.
fn use_select(harness: &mut Harness<'_, DesktopApp>) {
    harness.state_mut().active_editor_mut().unwrap().active_tool = ToolId::Select;
    harness.run();
}

/// Presses at `from`, moves through to `to` over a few frames, and optionally releases.
fn drag(harness: &mut Harness<'_, DesktopApp>, from: egui::Pos2, to: egui::Pos2, release: bool) {
    harness.hover_at(from);
    harness.run();
    harness.drag_at(from);
    harness.run();
    for step in 1..=4 {
        harness.hover_at(from + (to - from) * (step as f32 / 4.0));
        harness.run();
    }
    if release {
        harness.drop_at(to);
        harness.run();
    }
}

#[test]
fn select_move_and_resize_landmasses_and_lakes() {
    let (map, island, lake) = island_map();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_eframe(|cc| DesktopApp::with_map(cc, map, None));
    harness.run();
    let screen =
        |harness: &Harness<'_, DesktopApp>, point| harness.state().canvas_to_screen(point).unwrap();

    // A click picks the topmost fill: the Lake over the land, the land, nothing in the hole.
    for (point, expected) in [
        ([150.0, 150.0], vec![lake]),
        ([50.0, 300.0], vec![island]),
        ([300.0, 300.0], vec![]),
    ] {
        let at = screen(&harness, point);
        harness.hover_at(at);
        harness.run();
        harness.drag_at(at);
        harness.drop_at(at);
        harness.run();
        assert_eq!(
            harness.state().editor().selection(),
            expected,
            "at {point:?}"
        );
        // Only the Landmass switches to the Land Brush.
        let tool = harness.state().editor().active_tool;
        let landmass = expected == [island];
        assert_eq!(tool == ToolId::LandBrush, landmass, "at {point:?}");
        use_select(&mut harness);
    }

    // Dragging the island's body moves it by the pointer's Canvas distance. The island is
    // selected first: the toolbar is wider than this window once something is selected, which
    // resizes the Canvas, and the Canvas keeps its center through a resize.
    let at = screen(&harness, [50.0, 300.0]);
    harness.hover_at(at);
    harness.run();
    harness.drag_at(at);
    harness.drop_at(at);
    harness.run();
    use_select(&mut harness);
    let from = screen(&harness, [50.0, 300.0]);
    let to = screen(&harness, [150.0, 350.0]);
    drag(&mut harness, from, to, true);
    let moved = outline_start(&harness, island);
    assert!(
        (moved[0] - 100.0).abs() < 2.0 && (moved[1] - 50.0).abs() < 2.0,
        "moved to {moved:?}"
    );
    assert_eq!(harness.state().editor().selection(), [island]);
    assert_eq!(harness.state().editor().undo_label(), Some("Move"));

    // Dragging the bottom-right handle out doubles the island from its top-left corner. The
    // handles are there only while Show Bounds is on.
    harness.state_mut().shell_mut().set_show_bounds(true);
    harness.run();
    let corner = screen(&harness, [500.0, 450.0]);
    let far = screen(&harness, [900.0, 850.0]);
    drag(&mut harness, corner, far, true);
    let editor = harness.state().editor();
    assert_eq!(editor.undo_label(), Some("Resize"));
    let bounds = match editor.map().node(island) {
        Some(starscript_core::Node::Object(o)) => o.kind.geometry().unwrap().bounds().unwrap(),
        _ => unreachable!(),
    };
    assert!((bounds.width() - 800.0).abs() < 4.0, "{bounds:?}");
    assert!((bounds.min[0] - 100.0).abs() < 2.0, "{bounds:?}");

    // Escape mid-drag puts everything back and records nothing.
    let before = harness.state().editor().map().view();
    let undo_steps = harness.state().editor().undo_label().map(str::to_owned);
    let body = screen(&harness, [200.0, 600.0]);
    let away = screen(&harness, [300.0, 700.0]);
    drag(&mut harness, body, away, false);
    assert_ne!(harness.state().editor().map().view(), before);
    harness.key_press(egui::Key::Escape);
    harness.run();
    harness.drop_at(body);
    harness.run();
    assert_eq!(harness.state().editor().map().view(), before);
    assert_eq!(
        harness.state().editor().undo_label().map(str::to_owned),
        undo_steps
    );

    // Undo restores the outline exactly and the Selection with it.
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(harness.state().editor().selection().is_empty());
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run();
    assert_eq!(outline_start(&harness, island), [0.0, 0.0]);
    assert_eq!(harness.state().editor().selection(), [island]);
}

fn membership(
    harness: &Harness<'_, DesktopApp>,
    id: starscript_core::Id,
) -> starscript_core::Membership {
    match harness.state().editor().map().node(id) {
        Some(starscript_core::Node::Object(object)) => object.membership,
        _ => panic!("an Object"),
    }
}

#[test]
fn dragging_an_object_on_and_off_the_canvas_changes_its_membership_in_one_undo_step() {
    use starscript_core::Membership;
    let (map, island, _) = island_map();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_eframe(|cc| DesktopApp::with_map(cc, map, None));
    harness.run();
    let screen =
        |harness: &Harness<'_, DesktopApp>, point| harness.state().canvas_to_screen(point).unwrap();
    // Select the island first, as the toolbar resizes the Canvas once something is selected.
    let at = screen(&harness, [50.0, 300.0]);
    harness.hover_at(at);
    harness.run();
    harness.drag_at(at);
    harness.drop_at(at);
    harness.run();
    use_select(&mut harness);
    assert_eq!(membership(&harness, island), Membership::Canvas);

    // Across the right edge with its center still on the Canvas: it stays a member.
    let from = screen(&harness, [50.0, 300.0]);
    let to = screen(&harness, [700.0, 300.0]);
    drag(&mut harness, from, to, true);
    assert!(
        outline_start(&harness, island)[0] + 400.0 > 1000.0,
        "straddles the edge"
    );
    assert_eq!(membership(&harness, island), Membership::Canvas);

    // Its center past the edge: it becomes an off-Canvas object, in one undo step.
    let from = screen(&harness, [700.0, 300.0]);
    let off = screen(&harness, [900.0, 300.0]);
    drag(&mut harness, from, off, true);
    assert_eq!(membership(&harness, island), Membership::OffCanvas);
    assert_eq!(harness.state().editor().undo_label(), Some("Move"));
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run();
    assert_eq!(membership(&harness, island), Membership::Canvas);
    // Screen to Canvas conversion is in f32, so allow rounding noise.
    assert!(
        (outline_start(&harness, island)[0] - 650.0).abs() < 0.01,
        "undo is one step"
    );

    // Dropping it off the Canvas again, then back on, makes it a member again.
    let from = screen(&harness, [700.0, 300.0]);
    let off = screen(&harness, [900.0, 300.0]);
    drag(&mut harness, from, off, true);
    assert_eq!(membership(&harness, island), Membership::OffCanvas);
    let from = screen(&harness, [900.0, 300.0]);
    let on = screen(&harness, [500.0, 300.0]);
    drag(&mut harness, from, on, true);
    assert_eq!(membership(&harness, island), Membership::Canvas);
}

#[test]
fn a_landmass_gets_its_own_roughness_in_one_undo_step() {
    let (map, island, _) = island_map();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_eframe(|cc| DesktopApp::with_map(cc, map, None));
    harness.run();
    let roughness =
        |harness: &Harness<'_, DesktopApp>| match harness.state().editor().map().node(island) {
            Some(starscript_core::Node::Object(object)) => object.kind.roughness().cloned(),
            _ => panic!("an Object"),
        };

    let at = harness.state().canvas_to_screen([50.0, 300.0]).unwrap();
    harness.hover_at(at);
    harness.run();
    harness.drag_at(at);
    harness.drop_at(at);
    harness.run();
    assert_eq!(harness.state().editor().selection(), [island]);
    assert_eq!(roughness(&harness), None);

    // Re-rolling, on the Shore tab under "Customize Smooth", gives the island its own copy of
    // the default, with another seed.
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Shore")
        .click();
    harness.run();
    harness.get_by_label("Customize Smooth").click();
    harness.run();
    harness.get_by_label("Re-roll").click();
    harness.run();
    let default = harness.state().editor().map().defaults().roughness.clone();
    let own = roughness(&harness).expect("an override");
    assert_eq!((own.amount, own.scale), (default.amount, default.scale));
    assert_ne!(own.seed, default.seed);
    assert_eq!(
        harness.state().editor().undo_label(),
        Some("Change Roughness")
    );

    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run();
    assert_eq!(roughness(&harness), None);
}

#[test]
fn the_land_brush_paints_merges_and_erases_one_undo_step_per_stroke() {
    use starscript_core::{Node, ObjectKind};
    let (map, island, _) = island_map();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_eframe(|cc| DesktopApp::with_map(cc, map, None));
    harness.run();
    let screen =
        |harness: &Harness<'_, DesktopApp>, point| harness.state().canvas_to_screen(point).unwrap();
    let landmasses = |harness: &Harness<'_, DesktopApp>| {
        let map = &harness.state().editor().map();
        map.draw_order()
            .into_iter()
            .filter(|&id| {
                matches!(map.node(id), Some(Node::Object(o)) if matches!(o.kind, ObjectKind::Landmass(_)))
            })
            .collect::<Vec<_>>()
    };
    let outline =
        |harness: &Harness<'_, DesktopApp>, id| match harness.state().editor().map().node(id) {
            Some(Node::Object(o)) => o.kind.geometry().unwrap().clone(),
            _ => panic!("an Object"),
        };
    let stroke = |harness: &mut Harness<'_, DesktopApp>, from: [f64; 2], to: [f64; 2]| {
        let (from, to) = (screen(harness, from), screen(harness, to));
        drag(harness, from, to, true);
    };

    // Clicking the island with Select makes its Group the active one; then deselect.
    let at = screen(&harness, [50.0, 300.0]);
    harness.hover_at(at);
    harness.run();
    harness.drag_at(at);
    harness.drop_at(at);
    harness.run();
    harness.key_press(egui::Key::Escape);
    harness.key_press(egui::Key::B);
    harness.run();
    assert_eq!(
        harness.state().editor().active_tool,
        starscript_desktop::tools::ToolId::LandBrush
    );

    // A stroke on water creates a Landmass, selected so the next stroke merges into it.
    stroke(&mut harness, [600.0, 100.0], [800.0, 100.0]);
    let created = *landmasses(&harness)
        .iter()
        .find(|&&id| id != island)
        .expect("a new Landmass");
    assert_eq!(harness.state().editor().undo_label(), Some("Paint Land"));
    assert_eq!(harness.state().editor().selection(), [created]);
    let painted = outline(&harness, created);
    assert!(painted.contains([700.0, 100.0]) && !painted.contains([700.0, 200.0]));

    // With nothing selected, a stroke starting on the island merges into it.
    harness.key_press(egui::Key::Escape);
    harness.run();
    stroke(&mut harness, [50.0, 300.0], [50.0, 600.0]);
    assert_eq!(landmasses(&harness).len(), 2);
    assert!(outline(&harness, island).contains([50.0, 560.0]));

    // Option/Alt erases from the Landmasses it touches in the active Group: a cut across the
    // island leaves one Landmass in two parts.
    let before_erase = outline(&harness, island).0.len();
    harness.event(egui::Event::ModifiersChanged(egui::Modifiers::ALT));
    stroke(&mut harness, [180.0, 0.0], [180.0, 650.0]);
    harness.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    harness.run();
    assert_eq!(harness.state().editor().undo_label(), Some("Erase Land"));
    let cut = outline(&harness, island);
    assert!(!cut.contains([180.0, 50.0]));
    assert!(cut.0.len() > before_erase, "{} parts", cut.0.len());

    // Each stroke is one Undo step.
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run();
    assert!(outline(&harness, island).contains([180.0, 50.0]));

    // Escape drops a stroke in progress and records nothing.
    let before = harness.state().editor().map().view();
    let (from, to) = (
        screen(&harness, [700.0, 700.0]),
        screen(&harness, [900.0, 900.0]),
    );
    drag(&mut harness, from, to, false);
    harness.key_press(egui::Key::Escape);
    harness.run();
    harness.drop_at(to);
    harness.run();
    assert_eq!(harness.state().editor().map().view(), before);
    assert_eq!(harness.state().editor().undo_label(), Some("Paint Land"));
}

#[test]
fn a_landmass_gets_its_own_shore_style_in_one_undo_step() {
    let (map, island, _) = island_map();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        .build_eframe(|cc| DesktopApp::with_map(cc, map, None));
    harness.run();
    let shore =
        |harness: &Harness<'_, DesktopApp>| match harness.state().editor().map().node(island) {
            Some(starscript_core::Node::Object(object)) => object.kind.shore().cloned(),
            _ => panic!("an Object"),
        };

    let at = harness.state().canvas_to_screen([50.0, 300.0]).unwrap();
    harness.hover_at(at);
    harness.run();
    harness.drag_at(at);
    harness.drop_at(at);
    harness.run();
    assert_eq!(harness.state().editor().selection(), [island]);
    assert_eq!(shore(&harness), None);

    // Typing a new outline width gives the island its own copy of the default style.
    let default = harness.state().editor().map().defaults().shore.clone();
    let shown = format!("{:.1} u", default.outline.width);
    // The Shore settings sit behind the closed "Customize <preset>" row (docs/design/presets.md),
    // the last one on the Shore tab, after Roughness's.
    harness
        .get_all_by(|n| n.label().is_some_and(|l| l.starts_with("Customize ")))
        .last()
        .expect("a Customize row")
        .click();
    harness.run();
    harness
        .get_all_by_value(&shown)
        .next()
        .expect("a field")
        .click();
    harness.run();
    // The field being typed in has focus.
    harness.event(egui::Event::Text("+8.5".to_owned()));
    harness.run();
    harness.key_press(egui::Key::Enter);
    harness.run();
    let own = shore(&harness).expect("an override");
    assert_eq!(own.outline.width, default.outline.width + 8.5);
    assert_eq!(own.ripples, default.ripples);
    assert_eq!(
        harness.state().editor().undo_label(),
        Some("Change Shore Style")
    );

    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run();
    assert_eq!(shore(&harness), None);
}
