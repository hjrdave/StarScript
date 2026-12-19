use super::*;
use starscript_core::{Path, PathPattern, PathPoint, PathStyle};

/// The Closed switch's name.
const CLOSED: &str = "Closed (joins the last point to the first)";

/// Adds a three-point Path in `style` to the fixture's Group.
fn add_path(fixture: &mut Fixture, group: Id, style: PathStyle) -> Id {
    let id = Id::new();
    let points = [[10.0, 10.0], [30.0, 20.0], [50.0, 10.0]].map(PathPoint::new);
    fixture
        .editor
        .run(Command::CreatePath {
            id,
            parent: Some(group),
            index: None,
            path: Box::new(Path::new(points.to_vec()).with_style(style)),
        })
        .expect("a Path is made");
    id
}

/// The fixture with a Path in the default style (Trail), selected, on the Properties panel.
fn selected_path() -> (Harness<'static, Fixture>, Id) {
    let (mut fixture, group, _) = fixture();
    let id = add_path(&mut fixture, group, PathStyle::default());
    fixture.editor.select(vec![id]);
    (closed_harness(fixture), id)
}

fn path(harness: &Harness<'static, Fixture>, id: Id) -> Path {
    match harness.state().editor.map().node(id) {
        Some(Node::Object(object)) => match &object.kind {
            ObjectKind::Path(path) => (**path).clone(),
            _ => panic!("not a Path"),
        },
        _ => panic!("no such Object"),
    }
}

fn steps(harness: &Harness<'static, Fixture>) -> usize {
    harness.state().editor.history_steps().0.len()
}

fn picked(name: &str) -> PathStyle {
    PathStyle::picked(name).expect("a Path preset")
}

/// Opens the color swatch `swatch` and types `hex` into its picker's Hex box.
fn type_hex(harness: &mut Harness<'static, Fixture>, swatch: &str, hex: &str) {
    harness.get_by_label(swatch).click();
    harness.run();
    harness.get_by_label("Hex color").click();
    harness.run();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.run();
    harness.get_by_label("Hex color").type_text(hex);
    harness.run();
    harness.key_press(egui::Key::Enter);
    harness.run();
}

#[test]
fn a_selected_path_shows_the_style_gallery_customize_style_and_the_closed_switch() {
    let (harness, _) = selected_path();
    for label in [
        "Lock Path",
        "Road",
        "Trail",
        "Sea Route",
        "Border",
        "Customize Style",
        CLOSED,
    ] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    assert!(preset_picked(&harness, "Trail"));
    assert!(!preset_picked(&harness, "Road"));
    assert!(harness.query_by_label("Customized").is_none());
    // Customize starts closed.
    assert!(harness.query_by_label("Pattern").is_none());
}

#[test]
fn picking_a_preset_gives_the_path_its_style_as_one_undo_step() {
    let (mut harness, id) = selected_path();
    let before = steps(&harness);
    pick_preset(&mut harness, "Border");
    assert_eq!(path(&harness, id).style, picked("Border"));
    assert_eq!(steps(&harness), before + 1);
    assert_eq!(
        harness.state().editor.undo_label(),
        Some("Change Path Style")
    );
    assert!(preset_picked(&harness, "Border"));

    harness.state_mut().editor.undo();
    harness.run();
    assert_eq!(path(&harness, id).style, PathStyle::default());
}

#[test]
fn each_customize_field_changes_the_style_as_one_undo_step_and_shows_the_pencil() {
    let (mut harness, id) = selected_path();
    // Clicking the chosen thumbnail opens Customize Style.
    pick_preset(&mut harness, "Trail");
    for label in [
        "Pattern", "Width", "Color", "Solid", "Dashed", "Dotted", "Double",
    ] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    let before = steps(&harness);

    click(&mut harness, "Dotted");
    assert_eq!(path(&harness, id).style.pattern, PathPattern::Dotted);
    assert_eq!(steps(&harness), before + 1);
    harness.get_by_label("Customized");

    type_into(&mut harness, "3.00u", "7");
    assert_eq!(path(&harness, id).style.width, 7.0);
    assert_eq!(steps(&harness), before + 2);

    type_hex(&mut harness, "Color", "123456");
    assert_eq!(path(&harness, id).style.color, Color::rgb(0x12, 0x34, 0x56));
    assert_eq!(steps(&harness), before + 3);
    assert_eq!(
        harness.state().editor.undo_label(),
        Some("Change Path Style")
    );
    // The changed style is still Trail's, customized.
    assert!(preset_picked(&harness, "Trail"));

    click(&mut harness, "Reset Style");
    assert_eq!(path(&harness, id).style, picked("Trail"));
    assert_eq!(steps(&harness), before + 4);
    assert!(harness.query_by_label("Customized").is_none());
    assert!(harness.query_by_label("Reset Style").is_none());
}

#[test]
fn with_two_paths_selected_a_change_applies_to_both_as_one_undo_step() {
    let (mut fixture, group, _) = fixture();
    let trail = add_path(&mut fixture, group, PathStyle::default());
    let road = add_path(&mut fixture, group, picked("Road"));
    fixture.editor.select(vec![trail, road]);
    let mut harness = closed_harness(fixture);
    harness.get_by_label("Lock Paths");
    // They came from different presets, so none is ringed.
    for name in ["Road", "Trail"] {
        assert!(!preset_picked(&harness, name), "{name}");
    }

    let before = steps(&harness);
    click(&mut harness, "Customize Style");
    click(&mut harness, "Double");
    // Each keeps its own width and color: only the pattern changed.
    let trail_style = path(&harness, trail).style;
    let road_style = path(&harness, road).style;
    assert_eq!(trail_style.pattern, PathPattern::Double);
    assert_eq!(trail_style.width, picked("Trail").width);
    assert_eq!(road_style.pattern, PathPattern::Double);
    assert_eq!(road_style.color, picked("Road").color);
    assert_eq!(steps(&harness), before + 1);

    pick_preset(&mut harness, "Sea Route");
    assert_eq!(path(&harness, trail).style, picked("Sea Route"));
    assert_eq!(path(&harness, road).style, picked("Sea Route"));
    assert_eq!(steps(&harness), before + 2);
    assert!(preset_picked(&harness, "Sea Route"));

    harness.state_mut().editor.undo();
    harness.state_mut().editor.undo();
    harness.run();
    assert_eq!(path(&harness, trail).style, PathStyle::default());
    assert_eq!(path(&harness, road).style, picked("Road"));
}

#[test]
fn the_closed_switch_closes_and_opens_the_path_as_one_undo_step() {
    let (mut harness, id) = selected_path();
    let before = steps(&harness);
    click(&mut harness, CLOSED);
    assert!(path(&harness, id).closed);
    assert_eq!(steps(&harness), before + 1);
    assert_eq!(harness.state().editor.undo_label(), Some("Close Path"));

    click(&mut harness, CLOSED);
    assert!(!path(&harness, id).closed);
    assert_eq!(steps(&harness), before + 2);
    assert_eq!(harness.state().editor.undo_label(), Some("Open Path"));

    harness.state_mut().editor.undo();
    harness.run();
    assert!(path(&harness, id).closed);
    // Its points and style are kept.
    assert_eq!(path(&harness, id).points.len(), 3);
    assert_eq!(path(&harness, id).style, PathStyle::default());
}

#[test]
fn the_first_paths_pattern_can_be_given_to_every_selected_path() {
    let (mut fixture, group, _) = fixture();
    let road = add_path(&mut fixture, group, picked("Road"));
    let trail = add_path(&mut fixture, group, PathStyle::default());
    fixture.editor.select(vec![road, trail]);
    let mut harness = closed_harness(fixture);
    harness.get_by_label("Mixed presets");
    click(&mut harness, "Customize Style");
    // The Paths differ in Pattern, so none shows chosen and Solid (the Road's) can be picked.
    let before = steps(&harness);
    click(&mut harness, "Solid");
    assert_eq!(path(&harness, trail).style.pattern, PathPattern::Solid);
    assert_eq!(path(&harness, road).style, picked("Road"));
    assert_eq!(steps(&harness), before + 1);
}
