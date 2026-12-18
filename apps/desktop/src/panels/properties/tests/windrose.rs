use super::*;
use starscript_core::{PathPattern, RhumbLines, RoseStyle, Windrose};

/// The fixture with a Windrose in its Group, selected, and the Properties panel showing it.
fn windrose_harness() -> (Harness<'static, Fixture>, Id) {
    let (mut fixture, group, _) = fixture();
    let id = Id::new();
    fixture
        .editor
        .run(Command::CreateWindrose {
            id,
            parent: Some(group),
            index: None,
            windrose: Box::new(Windrose::new([50.0, 50.0], 100.0, 8)),
        })
        .expect("a Windrose is made");
    fixture.editor.select(vec![id]);
    (closed_harness(fixture), id)
}

fn windrose(harness: &Harness<'static, Fixture>, id: Id) -> Windrose {
    super::super::windrose::windrose_of(harness.state().editor.map(), id).expect("a Windrose")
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

fn steps(harness: &Harness<'static, Fixture>) -> usize {
    harness.state().editor.history_steps().0.len()
}

#[test]
fn size_and_rotation_each_change_the_selected_windrose_as_one_step() {
    let (mut harness, id) = windrose_harness();
    harness.get_by_label("Lock Windrose");
    let before = steps(&harness);
    type_into(&mut harness, "100u", "240");
    assert_eq!(windrose(&harness, id).size, 240.0);
    assert_eq!(steps(&harness), before + 1);
    type_into(&mut harness, "0°", "45");
    assert_eq!(windrose(&harness, id).rotation, 45.0);
    assert_eq!(steps(&harness), before + 2);
    harness.state_mut().editor.undo();
    assert_eq!(windrose(&harness, id).rotation, 0.0);
    assert_eq!(windrose(&harness, id).size, 240.0);
}

fn pick(harness: &mut Harness<'static, Fixture>, name: &str) {
    harness
        .get_by_role_and_label(egui::accesskit::Role::RadioButton, name)
        .click();
    harness.run();
}

#[test]
fn a_rose_thumbnail_sets_the_points_and_customizing_shows_the_pencil_until_reset() {
    let (mut harness, id) = windrose_harness();
    assert!(preset_picked(&harness, "8 points"));
    let before = steps(&harness);
    pick(&mut harness, "16 points");
    assert_eq!(windrose(&harness, id).points, 16);
    assert!(preset_picked(&harness, "16 points"));
    assert_eq!(steps(&harness), before + 1);
    assert!(harness.query_by_label("Customized").is_none());
    assert!(harness.query_by_label("Light").is_none());

    // The chosen thumbnail opens Customize Rose.
    pick(&mut harness, "16 points");
    harness.get_by_label("Use an Asset…");
    let before = steps(&harness);
    type_hex(&mut harness, "Light", "#FFFFFF");
    let RoseStyle::Star { light, .. } = windrose(&harness, id).rose else {
        panic!("a star")
    };
    assert_eq!(light, Color::rgb(0xff, 0xff, 0xff));
    assert_eq!(steps(&harness), before + 1);
    harness.get_by_label("Customized");

    let before = steps(&harness);
    click(&mut harness, "Reset Rose");
    assert_eq!(windrose(&harness, id).rose, RoseStyle::default());
    assert_eq!(windrose(&harness, id).points, 16);
    assert!(harness.query_by_label("Customized").is_none());
    assert_eq!(steps(&harness), before + 1);
}

#[test]
fn the_rhumb_lines_switch_and_fields_change_the_selected_windrose() {
    let (mut harness, id) = windrose_harness();
    open_tab(&mut harness, "Rhumb Lines");
    let before = steps(&harness);
    click(&mut harness, "Rhumb lines");
    assert!(!windrose(&harness, id).rhumb_lines.shown);
    assert_eq!(steps(&harness), before + 1);

    // Custom Count starts at one per point, then takes a number of its own.
    harness
        .get_all_by_label("Custom")
        .next()
        .expect("Count")
        .click();
    harness.run();
    assert_eq!(windrose(&harness, id).rhumb_lines.count, Some(8));
    type_into(&mut harness, "8", "12");
    assert_eq!(windrose(&harness, id).rhumb_lines.count, Some(12));
    click(&mut harness, "One per point");
    assert_eq!(windrose(&harness, id).rhumb_lines.count, None);

    harness
        .get_all_by_label("Custom")
        .nth(1)
        .expect("Length")
        .click();
    harness.run();
    assert_eq!(windrose(&harness, id).rhumb_lines.length, Some(400.0));
    click(&mut harness, "To the edge");
    assert_eq!(windrose(&harness, id).rhumb_lines.length, None);
    assert_eq!(steps(&harness), before + 6);
}

#[test]
fn customize_rhumb_lines_changes_their_look_and_its_reset_puts_the_defaults_back() {
    let (mut harness, id) = windrose_harness();
    open_tab(&mut harness, "Rhumb Lines");
    assert!(harness.query_by_label("Reset Rhumb Lines").is_none());
    click(&mut harness, "Customize Rhumb Lines");
    let before = steps(&harness);
    click(&mut harness, "Dashed");
    assert_eq!(
        windrose(&harness, id).rhumb_lines.pattern,
        PathPattern::Dashed
    );
    type_into(&mut harness, "50%", "80");
    assert!((windrose(&harness, id).rhumb_lines.opacity - 0.8).abs() < 1e-6);
    type_into(&mut harness, "1.00u", "3");
    assert_eq!(windrose(&harness, id).rhumb_lines.thickness, 3.0);
    type_hex(&mut harness, "Color", "#7A2E2E");
    assert_eq!(
        windrose(&harness, id).rhumb_lines.color,
        Color::rgb(0x7a, 0x2e, 0x2e)
    );
    assert_eq!(steps(&harness), before + 4);

    let before = steps(&harness);
    click(&mut harness, "Reset Rhumb Lines");
    let lines = windrose(&harness, id).rhumb_lines;
    assert_eq!(lines, RhumbLines::default());
    assert_eq!(steps(&harness), before + 1);
}

#[test]
fn use_an_asset_asks_for_the_picker_and_the_pick_becomes_the_rose_as_one_step() {
    let (mut harness, id) = windrose_harness();
    pick(&mut harness, "8 points");
    assert!(!harness.state_mut().panel.take_pick_asset());
    click(&mut harness, "Use an Asset…");
    assert!(harness.state_mut().panel.take_pick_asset());
    assert!(!harness.state_mut().panel.take_pick_asset());

    let asset: starscript_core::AssetRef = "test-pack/tree".parse().expect("an Asset ref");
    let before = steps(&harness);
    let Fixture { editor, panel, .. } = harness.state_mut();
    panel.use_picked_asset(editor, asset.clone());
    harness.run();
    assert_eq!(
        windrose(&harness, id).rose,
        RoseStyle::Asset {
            asset: asset.clone()
        }
    );
    assert_eq!(steps(&harness), before + 1);
    // The Asset shows under Customize Rose, which its reset turns back into the star.
    harness.get_by_label("Customized");
    // A second pick with no request changes nothing.
    let Fixture { editor, panel, .. } = harness.state_mut();
    panel.use_picked_asset(editor, "test-pack/rock".parse().expect("an Asset ref"));
    assert_eq!(windrose(&harness, id).rose, RoseStyle::Asset { asset });
}
