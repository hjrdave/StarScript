use super::*;
use starscript_core::{ScaleBar, ScaleBarLabels, ScaleBarStyle};

/// The fixture with a default Scale bar in its Group, selected, on the Properties panel.
fn selected_scale_bar() -> (Harness<'static, Fixture>, Id) {
    let (mut fixture, group, _) = fixture();
    let id = Id::new();
    fixture
        .editor
        .run(Command::CreateScaleBar {
            id,
            parent: Some(group),
            index: None,
            scale_bar: Box::new(ScaleBar::default()),
        })
        .expect("a Scale bar is made");
    fixture.editor.select(vec![id]);
    (closed_harness(fixture), id)
}

fn bar(harness: &Harness<'static, Fixture>, id: Id) -> ScaleBar {
    match harness.state().editor.map().node(id) {
        Some(Node::Object(object)) => match &object.kind {
            ObjectKind::ScaleBar(bar) => (**bar).clone(),
            _ => panic!("not a Scale bar"),
        },
        _ => panic!("no such Object"),
    }
}

fn steps(harness: &Harness<'static, Fixture>) -> usize {
    harness.state().editor.history_steps().0.len()
}

#[test]
fn a_selected_scale_bar_shows_its_main_fields_and_the_style_tab() {
    let (harness, _) = selected_scale_bar();
    for label in [
        "Lock Scale Bar",
        "Length",
        "Miles",
        "Km",
        "Leagues",
        "Style",
        "Numbers",
        "Blocks",
        "Ticks",
        "Double line",
        "Customize Style",
    ] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    assert!(preset_picked(&harness, "Blocks"));
    assert!(harness.query_by_label("Customized").is_none());
    // Customize starts closed.
    assert!(harness.query_by_label("Divisions").is_none());
}

#[test]
fn length_and_unit_each_change_the_scale_bar_as_one_undo_step() {
    let (mut harness, id) = selected_scale_bar();
    let before = steps(&harness);
    type_into_nth(&mut harness, "100mi", 0, "250");
    assert_eq!(bar(&harness, id).length, 250.0);
    assert_eq!(steps(&harness), before + 1);
    assert_eq!(
        harness.state().editor.undo_label(),
        Some("Change Scale Bar")
    );

    click(&mut harness, "Km");
    assert_eq!(bar(&harness, id).unit, DistanceUnit::Kilometres);
    assert_eq!(steps(&harness), before + 2);

    harness.state_mut().editor.undo();
    assert_eq!(bar(&harness, id).unit, DistanceUnit::Miles);
    harness.state_mut().editor.undo();
    assert_eq!(bar(&harness, id), ScaleBar::default());
}

#[test]
fn picking_a_style_sets_it_and_the_reset_puts_the_preset_back() {
    let (mut harness, id) = selected_scale_bar();
    pick_preset(&mut harness, "Ticks");
    assert_eq!(bar(&harness, id).style, ScaleBarStyle::Ticks);
    assert!(preset_picked(&harness, "Ticks"));
    assert!(harness.query_by_label("Customized").is_none());

    // Clicking the chosen thumbnail opens Customize.
    pick_preset(&mut harness, "Ticks");
    for label in ["Divisions", "Rotation", "Color", "Fill"] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    let before = steps(&harness);
    type_into_nth(&mut harness, "4", 0, "6");
    type_into_nth(&mut harness, "0°", 0, "15");
    let changed = bar(&harness, id);
    assert_eq!((changed.divisions, changed.rotation), (6, 15.0));
    assert_eq!(steps(&harness), before + 2);
    harness.get_by_label("Customized");

    click(&mut harness, "Reset Style");
    let reset = bar(&harness, id);
    assert_eq!(
        reset,
        ScaleBar {
            style: ScaleBarStyle::Ticks,
            ..ScaleBar::default()
        }
    );
    assert!(harness.query_by_label("Customized").is_none());
    assert_eq!(steps(&harness), before + 3);
}

#[test]
fn the_numbers_tab_sets_the_labels_and_its_link_opens_the_artboards() {
    let (mut harness, id) = selected_scale_bar();
    open_tab(&mut harness, "Numbers");
    assert!(harness.query_by_label("Blocks").is_none());
    let before = steps(&harness);
    click(&mut harness, "Ends");
    assert_eq!(bar(&harness, id).labels, ScaleBarLabels::Ends);
    click(&mut harness, "None");
    assert_eq!(bar(&harness, id).labels, ScaleBarLabels::None);
    click(&mut harness, "Each");
    assert_eq!(bar(&harness, id).labels, ScaleBarLabels::Divisions);
    assert_eq!(steps(&harness), before + 3);

    // The fixture's Map is 1 mile per unit.
    harness.get_by_label("1 mi per unit");
    assert!(!harness.state_mut().panel.take_open_artboards());
    click(&mut harness, "Set the scale in Artboards");
    assert!(harness.state_mut().panel.take_open_artboards());
    assert!(!harness.state_mut().panel.take_open_artboards());
}
