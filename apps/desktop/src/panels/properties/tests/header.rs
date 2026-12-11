use super::*;

#[test]
fn a_landmass_keeps_the_properties_title() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    let harness = harness(fixture);
    assert!(harness.query_all_by_label("Label").next().is_none());
}

#[test]
fn a_selected_landmass_has_a_lock_in_its_header_and_no_locked_checkbox() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    assert!(harness.query_by_label("Lock Landmass").is_some());
    open_tab(&mut harness, "Fill");
    assert!(harness.query_by_label("Fill color").is_some());
    open_tab(&mut harness, "Shore");
    for label in ["Roughness", "Amount", "Re-roll"] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    // Union, Subtract and Split Apart are icon buttons with their names.
    for label in ["Union", "Subtract", "Split Apart"] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    assert!(harness.query_by_label("Locked").is_none());

    harness.get_by_label("Lock Landmass").click();
    harness.run();
    assert!(harness.query_by_label("Unlock Landmass").is_some());
    assert_eq!(harness.state().editor.undo_label(), Some("Lock"));
    harness.state_mut().editor.undo();
    harness.run();
    assert!(harness.query_by_label("Lock Landmass").is_some());
}

fn pinned(harness: &Harness<'_, Fixture>, id: Id) -> bool {
    matches!(harness.state().editor.map().node(id), Some(starscript_core::Node::Object(o)) if o.move_locked)
}

#[test]
fn the_header_pin_button_pins_and_unpins_and_a_lock_disables_it() {
    let (mut fixture, group, _) = fixture();
    install_test_pack(&mut fixture.editor, false);
    let stamp = add_stamp(&mut fixture, group, 10.0);
    fixture.editor.select(vec![stamp]);
    let mut harness = harness(fixture);
    // The checkbox is gone; the pin button sits beside the padlock.
    assert!(harness.query_by_label("Locked for movement").is_none());

    harness.get_by_label("Pin to Canvas").click();
    harness.run();
    assert!(pinned(&harness, stamp));
    assert_eq!(harness.state().editor.undo_label(), Some("Pin to Canvas"));

    harness.get_by_label("Unpin from Canvas").click();
    harness.run();
    assert!(!pinned(&harness, stamp));
    assert_eq!(
        harness.state().editor.undo_label(),
        Some("Unpin from Canvas")
    );

    // A locked Object refuses the pin: the button is there but does nothing.
    harness.get_by_label("Lock Stamp").click();
    harness.run();
    harness.get_by_label("Pin to Canvas").click();
    harness.run();
    assert!(!pinned(&harness, stamp));
}

fn rename(fixture: &mut Fixture, id: Id, name: &str) {
    assert!(
        fixture
            .editor
            .run(Command::RenameObject {
                id,
                name: name.into(),
            })
            .is_ok()
    );
}

#[test]
fn an_object_in_a_group_shows_the_group_then_its_name_with_a_group_icon() {
    let (mut fixture, _, island) = fixture();
    rename(&mut fixture, island, "Landmass 001");
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    for part in ["Group 001", "›", "Landmass 001"] {
        harness.get_by_label(part);
    }
    // The icon in front says Group, to assistive tools and in its tooltip.
    let icon = harness.get_by_label("Group");
    icon.hover();
    harness.run();
    assert!(
        harness.get_all_by_label("Group").count() >= 2,
        "the tooltip says Group too"
    );
    assert!(harness.query_by_label("Layer").is_none());
}

#[test]
fn an_object_at_the_top_level_shows_only_its_own_name() {
    let (mut fixture, ..) = fixture();
    let island = Id::new();
    assert!(
        fixture
            .editor
            .run(Command::CreateLandmass {
                id: island,
                parent: None,
                index: None,
                geometry: square(50.0, 20.0),
                fill: None,
            })
            .is_ok()
    );
    rename(&mut fixture, island, "Landmass 001");
    fixture.editor.select(vec![island]);
    let harness = harness(fixture);
    harness.get_by_label("Landmass 001");
    for label in ["Group", "Group 001", "›", "Layer"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
}

#[test]
fn every_object_breadcrumb_has_a_group_icon_while_the_selection_shares_a_group() {
    let (mut fixture, group, island) = fixture();
    install_test_pack(&mut fixture.editor, false);
    let stamp = add_stamp(&mut fixture, group, 10.0);
    // One Object: the breadcrumb shows its Group, so it has the icon.
    fixture.editor.select(vec![stamp]);
    let harness = harness(fixture);
    harness.get_by_label("Group");
    let (mut fixture, ..) = (harness.into_state(), ());
    // Objects in the same Group still share it.
    fixture.editor.select(vec![stamp, island]);
    let harness = self::harness(fixture);
    harness.get_by_label("Group");
    // Objects in different Groups have no Group to show, and no icon.
    let mut fixture = harness.into_state();
    let other = fixture.editor.new_empty_group().expect("a Group");
    let apart = add_stamp(&mut fixture, other, 30.0);
    fixture.editor.select(vec![stamp, apart]);
    let harness = self::harness(fixture);
    assert!(harness.query_by_label("Group").is_none());
}
