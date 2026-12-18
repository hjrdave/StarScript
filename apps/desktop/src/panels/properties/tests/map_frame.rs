use super::*;
use starscript_core::{Frame, FrameStyle};

fn frame(harness: &Harness<'static, Fixture>) -> Option<Frame> {
    harness.state().editor.map().frame().cloned()
}

#[test]
fn the_frame_tab_starts_on_none_and_a_pick_frames_the_canvas_in_one_undo_step() {
    let mut harness = map_harness(parchment_fixture());
    click(&mut harness, "Frame");
    assert!(preset_picked(&harness, "None"));
    for name in [
        "Line",
        "Double Line",
        "Checkered",
        "Stepped",
        "Scooped",
        "Diamonds",
        "Greek Key",
        "Rope",
        "Waves",
        "Gilded",
    ] {
        harness.get_by_role_and_label(egui::accesskit::Role::RadioButton, name);
    }
    assert!(harness.query_by_label("Width").is_none());

    pick_preset(&mut harness, "Greek Key");
    let canvas = harness.state().editor.map().canvas().clone();
    assert_eq!(
        frame(&harness),
        Some(Frame::preset(FrameStyle::GreekKey, &canvas))
    );
    assert!(preset_picked(&harness, "Greek Key"));

    pick_preset(&mut harness, "None");
    assert_eq!(frame(&harness), None);
    harness.state_mut().editor.undo();
    assert_eq!(
        frame(&harness),
        Some(Frame::preset(FrameStyle::GreekKey, &canvas))
    );
    harness.state_mut().editor.undo();
    assert_eq!(frame(&harness), None);
}

#[test]
fn customize_shows_the_frame_s_fields_and_the_second_color_only_where_it_is_used() {
    let mut harness = map_harness(parchment_fixture());
    click(&mut harness, "Frame");
    pick_preset(&mut harness, "Line");
    open_customize(&mut harness);
    for label in ["Width", "Inset", "Opacity", "Color", "Margin"] {
        assert!(harness.get_all_by_label(label).count() >= 1, "{label}");
    }
    assert!(harness.query_by_label("Second color").is_none());
    pick_preset(&mut harness, "Checkered");
    open_customize(&mut harness);
    assert!(harness.get_all_by_label("Second color").count() >= 1);
}

#[test]
fn the_chosen_thumbnail_opens_customize_and_only_the_reset_puts_the_preset_back() {
    let mut harness = map_harness(parchment_fixture());
    click(&mut harness, "Frame");
    pick_preset(&mut harness, "Line");
    let preset = frame(&harness).expect("a Frame");
    // Clicking the chosen thumbnail opens Customize.
    pick_preset(&mut harness, "Line");
    let width = format!("{}", preset.width);
    type_into_nth(&mut harness, &width, 0, "9");
    assert_eq!(frame(&harness).map(|frame| frame.width), Some(9.0));
    harness.get_by_label("Customized");
    // Clicking it again closes Customize and keeps the change.
    pick_preset(&mut harness, "Line");
    assert!(harness.query_by_label("Width").is_none());
    assert_eq!(frame(&harness).map(|frame| frame.width), Some(9.0));
    harness.get_by_label("Customized");
    click(&mut harness, "Reset Line");
    assert_eq!(frame(&harness), Some(preset));
    assert!(harness.query_by_label("Customized").is_none());
}
