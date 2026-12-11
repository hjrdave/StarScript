use super::*;
// A test below names the panel's `super::label::label_customize`; from here `super::label` is
// this file, so the name is brought in.
use super::super::label::label_customize;

#[test]
fn an_overridden_label_size_resets_to_the_styles_size() {
    let (mut fixture, group, _) = fixture();
    let style_size = Label::default()
        .resolve(fixture.editor.map().label_styles())
        .size;
    let label = Id::new();
    assert!(
        fixture
            .editor
            .run(Command::CreateLabel {
                id: label,
                parent: Some(group),
                index: None,
                label: Box::new(Label {
                    text: "Hello".to_owned(),
                    size: Some(style_size + 10.0),
                    ..Label::default()
                }),
            })
            .is_ok()
    );
    fixture.editor.select(vec![label]);
    let mut harness = harness(fixture);
    harness.get_by_label("Reset Size").click();
    harness.run();
    let editor = &harness.state().editor;
    let Some(Node::Object(object)) = editor.map().node(label) else {
        panic!("an Object")
    };
    let ObjectKind::Label(stored) = &object.kind else {
        panic!("a Label")
    };
    assert_eq!(stored.size, None);
    assert_eq!(stored.resolve(editor.map().label_styles()).size, style_size);
    // Inherited again: no reset arrow.
    assert!(harness.query_by_label("Reset Size").is_none());
}

/// Opens the Style heading's ⋯ menu and clicks its item `item`.
fn style_menu(harness: &mut Harness<'static, Fixture>, item: &str) {
    harness.get_by_label("Style actions").click();
    harness.run();
    harness.get_by_label(item).click();
    harness.run();
}

#[test]
fn manage_label_styles_asks_for_the_window() {
    let (mut fixture, group, _) = fixture();
    let label = Id::new();
    assert!(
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
            .is_ok()
    );
    fixture.editor.select(vec![label]);
    let mut harness = harness(fixture);
    style_menu(&mut harness, "Manage Label styles…");
    assert!(harness.state_mut().panel.take_manage_label_styles());
}

/// A Label that overrides every field the panel marks, selected, with the Select tool.
fn fixture_with_overridden_label() -> (Fixture, Id) {
    let (mut fixture, group, _) = fixture();
    let label = Id::new();
    assert!(
        fixture
            .editor
            .run(Command::CreateLabel {
                id: label,
                parent: Some(group),
                index: None,
                label: Box::new(Label {
                    text: "Hello".to_owned(),
                    size: Some(48.0),
                    line_height: Some(1.4),
                    letter_spacing: Some(0.05),
                    arch: Some(0.25),
                    fill: Some(Color::rgb(43, 33, 24)),
                    opacity: Some(0.8),
                    halo: Some(starscript_core::Halo {
                        width: 2.0,
                        color: Color::rgb(244, 234, 210),
                        ..starscript_core::Halo::default()
                    }),
                    ..Label::default()
                }),
            })
            .is_ok()
    );
    fixture.editor.select(vec![label]);
    (fixture, label)
}

#[test]
fn align_is_one_choice_and_format_is_two_independent_toggles() {
    let (fixture, id) = fixture_with_overridden_label();
    let mut harness = harness(fixture);
    let resolved = |harness: &Harness<'_, Fixture>| {
        let editor = &harness.state().editor;
        editor
            .label(id)
            .expect("a Label")
            .resolve(editor.map().label_styles())
    };
    let (italic, caps, align) = {
        let r = resolved(&harness);
        (r.font.italic, r.all_caps, r.align)
    };
    assert_ne!(align, Align::Right);

    harness.get_by_label("Align right").click();
    harness.run();
    assert_eq!(resolved(&harness).align, Align::Right);
    assert_eq!(harness.state().editor.undo_label(), Some("Edit Label"));

    // Italic and All caps flip on their own, each in one Undo step.
    harness.get_by_label("Italic").click();
    harness.run();
    let r = resolved(&harness);
    assert_eq!((r.font.italic, r.all_caps), (!italic, caps));
    harness.get_by_label("All caps").click();
    harness.run();
    let r = resolved(&harness);
    assert_eq!((r.font.italic, r.all_caps), (!italic, !caps));
    harness.get_by_label("Italic").click();
    harness.run();
    let r = resolved(&harness);
    assert_eq!((r.font.italic, r.all_caps), (italic, !caps));
    // Align is untouched by Format.
    assert_eq!(r.align, Align::Right);
}

#[test]
fn a_selected_label_is_titled_label_not_properties() {
    let (fixture, _) = fixture_with_overridden_label();
    let harness = harness(fixture);
    assert!(harness.query_by_label("Properties").is_none());
    assert!(harness.query_all_by_label("Label").next().is_some());
    // The Selected Layer section under the title: the name row and the Layer actions.
    harness.get_by_label("Group 001 › Hello");
    for action in [
        "Opacity",
        "Hide",
        "Lock",
        "Pin to Canvas",
        "Show bounds of the selected Layer",
    ] {
        harness.get_by_label(action);
    }
    assert!(harness.query_by_label("Lock Label").is_none());
}

#[test]
fn the_label_panel_fits_at_its_narrowest_width() {
    const NARROW: f32 = 240.0;
    let (fixture, _) = fixture_with_overridden_label();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(NARROW, 1600.0))
        .build_ui_state(
            |ui, fixture: &mut Fixture| {
                theme::install(&ui.ctx().clone());
                fixture
                    .panel
                    .show(ui, &mut fixture.editor, &mut fixture.show_bounds);
            },
            fixture,
        );
    harness
        .ctx
        .data_mut(|d| d.insert_temp(super::label::label_customize(), true));
    harness.run();
    // Every override shows its reset arrow here, the widest a row gets.
    harness.get_by_label("Reset Size");
    harness.get_by_label("Reset Halo color");
    let clipped: Vec<_> = harness
        .root()
        .children_recursive()
        .filter(|node| node.accesskit_node().bounding_box().is_some())
        .map(|node| node.rect())
        .filter(|rect| rect.right() > NARROW + 0.5 || rect.left() < -0.5)
        .collect();
    assert!(clipped.is_empty(), "outside the panel: {clipped:?}");
}

#[test]
fn a_labels_halo_is_off_without_a_width_and_overrides_reset_from_the_customize_row() {
    let (mut fixture, group, _) = fixture();
    let id = Id::new();
    fixture
        .editor
        .run(Command::CreateLabel {
            id,
            parent: Some(group),
            index: None,
            label: Box::new(Label {
                text: "Hello".to_owned(),
                size: Some(40.0),
                ..Label::default()
            }),
        })
        .expect("a Label is made");
    fixture.editor.select(vec![id]);
    let mut harness = harness(fixture);
    for label in [
        "Lock",
        "Style actions",
        "Italic",
        "All caps",
        "Align left",
        "Align center",
        "Align right",
    ] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    assert!(harness.query_by_label("Locked").is_none());
    // The halo has no width, so Halo is off and its size and color are hidden.
    let halo = harness.get_by_role_and_label(egui::accesskit::Role::Switch, "Halo");
    assert_eq!(
        halo.accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::False)
    );
    assert!(harness.query_by_label("Halo color").is_none());

    // One field is overridden, so the Customize row offers the reset.
    harness.get_by_label("Reset Default").click();
    harness.run();
    assert_eq!(
        harness.state().editor.label(id).expect("a Label").size,
        None
    );
    assert!(harness.query_by_label("Reset Default").is_none());
}

/// A Map with a Label overriding its style's size and fill, and another Label following the
/// style; the first is selected.
fn label_overriding_its_style() -> (Fixture, Id, Id) {
    let (mut fixture, group, _) = fixture();
    let (id, other) = (Id::new(), Id::new());
    for (id, label) in [
        (
            id,
            Label {
                text: "Hello".to_owned(),
                size: Some(40.0),
                fill: Some(starscript_core::Color::rgb(200, 0, 0)),
                ..Label::default()
            },
        ),
        (
            other,
            Label {
                text: "Other".to_owned(),
                ..Label::default()
            },
        ),
    ] {
        fixture
            .editor
            .run(Command::CreateLabel {
                id,
                parent: Some(group),
                index: None,
                label: Box::new(label),
            })
            .expect("a Label is made");
    }
    fixture.editor.select(vec![id]);
    (fixture, id, other)
}

#[test]
fn update_style_writes_a_labels_overrides_into_its_style_in_one_undo_step() {
    let (fixture, id, other) = label_overriding_its_style();
    let styles = fixture.editor.map().label_styles().clone();
    let look = fixture.editor.map().resolved_label(id);
    let mut harness = harness(fixture);
    style_menu(&mut harness, "Update style");
    let editor = &harness.state().editor;
    let style = editor.map().label_styles().default_style().clone();
    assert_eq!(style.size, 40.0);
    assert_eq!(style.fill, starscript_core::Color::rgb(200, 0, 0));
    assert!(!editor.label(id).expect("a Label").has_overrides());
    assert_eq!(editor.map().resolved_label(id), look);
    // The other Label follows the style, so it changes with it.
    assert_eq!(
        editor.map().resolved_label(other).map(|l| l.size),
        Some(40.0)
    );
    assert_eq!(editor.undo_label(), Some("Update Label style"));
    // With no overrides left, there is nothing to reset or update.
    assert!(harness.query_by_label("Reset Default").is_none());
    harness.get_by_label("Style actions").click();
    harness.run();
    assert!(
        harness
            .get_by_label("Update style")
            .accesskit_node()
            .is_disabled()
    );
    harness.key_press(egui::Key::Escape);
    harness.run();

    harness.state_mut().editor.undo();
    harness.run();
    let editor = &harness.state().editor;
    assert_eq!(editor.map().label_styles(), &styles);
    assert_eq!(editor.label(id).expect("a Label").size, Some(40.0));
}

#[test]
fn update_style_is_disabled_on_a_locked_label() {
    let (mut fixture, id, _) = label_overriding_its_style();
    fixture
        .editor
        .run(Command::SetLocked { id, locked: true })
        .expect("the Label locks");
    let styles = fixture.editor.map().label_styles().clone();
    let mut harness = harness(fixture);
    harness.get_by_label("Style actions").click();
    harness.run();
    let button = harness.get_by_label("Update style");
    assert!(button.accesskit_node().is_disabled());
    button.click();
    harness.run();
    assert_eq!(harness.state().editor.map().label_styles(), &styles);
}

/// A Label following the default style, selected.
fn plain_label() -> (Fixture, Id) {
    let (mut fixture, group, _) = fixture();
    let id = Id::new();
    fixture
        .editor
        .run(Command::CreateLabel {
            id,
            parent: Some(group),
            index: None,
            label: Box::new(Label {
                text: "Hello".to_owned(),
                ..Label::default()
            }),
        })
        .expect("a Label is made");
    fixture.editor.select(vec![id]);
    (fixture, id)
}

#[test]
fn the_label_panel_is_the_layer_row_then_style_with_no_text_box() {
    let (fixture, id) = plain_label();
    let mut harness = closed_harness(fixture);
    // No ruled headings, no "Font" caption and no text box: the text is edited on the Canvas.
    for gone in [
        "Text",
        "Typography",
        "Appearance",
        "Change style",
        "Reset overrides",
    ] {
        assert!(harness.query_by_label(gone).is_none(), "{gone}");
    }
    assert!(
        harness
            .query_by(|node| node.role() == egui::accesskit::Role::MultilineTextInput)
            .is_none()
    );
    // The layer row, then Style: the thumbnails and the closed Customize row, then Layout.
    harness.get_by_label("Group 001 › Hello");
    harness.get_by_label("Style");
    harness.get_by_role_and_label(egui::accesskit::Role::RadioButton, "Default");
    assert!(!customize_open(&harness, "Customize Default"));
    for hidden in ["Font", "Weight", "Size", "Fill", "Halo"] {
        assert!(harness.query_by_label(hidden).is_none(), "{hidden}");
    }
    harness.get_by_label("Layout");
    for field in [
        "Rotation",
        "Arch",
        "Align left",
        "Align center",
        "Align right",
    ] {
        harness.get_by_label(field);
    }
    // The layer row's Opacity is the Label's Object opacity.
    assert!(
        harness.get_by_label("Opacity").rect().top() < harness.get_by_label("Style").rect().top()
    );

    // Alignment is three icon buttons, and choosing one is one Undo step.
    harness.get_by_label("Align right").click();
    harness.run();
    assert_eq!(
        harness.state().editor.label(id).expect("a Label").align,
        starscript_core::Align::Right
    );
    assert_eq!(harness.state().editor.undo_label(), Some("Edit Label"));

    // Customize holds Type and Color.
    harness.get_by_label("Customize Default").click();
    harness.run();
    for field in [
        "Font",
        "Weight",
        "Size",
        "Line height",
        "Letter spacing",
        "Italic",
        "All caps",
        "Fill",
        "Halo",
    ] {
        harness.get_by_label(field);
    }
    // Layout stays under Customize.
    assert!(
        harness.get_by_label("Layout").rect().top() > harness.get_by_label("Halo").rect().top()
    );
}

#[test]
fn the_type_and_color_resets_each_drop_only_their_group() {
    let (fixture, id) = fixture_with_overridden_label();
    let mut harness = harness(fixture);
    harness.get_by_label("Reset Type").click();
    harness.run();
    let label = harness.state().editor.label(id).expect("a Label").clone();
    assert_eq!(
        (label.size, label.line_height, label.letter_spacing),
        (None, None, None)
    );
    assert!(label.fill.is_some() && label.halo.is_some() && label.arch.is_some());
    assert!(harness.query_by_label("Reset Type").is_none());

    harness.get_by_label("Reset Color").click();
    harness.run();
    let label = harness.state().editor.label(id).expect("a Label").clone();
    assert!(label.fill.is_none() && label.halo.is_none());
    // Arch is a Layout field: the groups leave it, the whole reset takes it.
    assert_eq!(label.arch, Some(0.25));
    harness.get_by_label("Reset Default").click();
    harness.run();
    assert!(
        !harness
            .state()
            .editor
            .label(id)
            .expect("a Label")
            .has_overrides()
    );
}

#[test]
fn new_style_from_this_label_makes_a_style_that_looks_like_it_in_one_undo_step() {
    let (fixture, id, _) = label_overriding_its_style();
    let look = fixture.editor.map().resolved_label(id);
    let before = fixture.editor.map().label_styles().clone();
    let mut harness = harness(fixture);
    style_menu(&mut harness, "New style from this Label");
    let editor = &harness.state().editor;
    let label = editor.label(id).expect("a Label").clone();
    let style = editor
        .map()
        .label_styles()
        .get(label.style)
        .expect("its style")
        .clone();
    assert_eq!(style.name, "Default copy");
    assert_eq!(
        (style.size, style.fill),
        (40.0, starscript_core::Color::rgb(200, 0, 0))
    );
    assert!(!label.has_overrides());
    assert_eq!(editor.map().resolved_label(id), look);
    // The default style is untouched, and the new one is ringed.
    assert_eq!(
        editor.map().label_styles().default_style(),
        before.default_style()
    );
    assert_eq!(editor.undo_label(), Some("New Label Style"));
    harness.get_by_role_and_label(egui::accesskit::Role::RadioButton, "Default copy");

    harness.state_mut().editor.undo();
    harness.run();
    let editor = &harness.state().editor;
    assert_eq!(editor.map().label_styles(), &before);
    assert_eq!(editor.label(id).expect("a Label").size, Some(40.0));
}

/// A Map with a second Label style, "Town", and a Label following the default style; the
/// Label is selected.
fn label_with_two_styles() -> (Fixture, Id, Id) {
    let (mut fixture, group, _) = fixture();
    let town = Id::new();
    let mut style = starscript_core::LabelStyle::new(town, "Town");
    style.size = 20.0;
    fixture
        .editor
        .run(Command::CreateLabelStyle { style })
        .expect("the style is added");
    let id = Id::new();
    fixture
        .editor
        .run(Command::CreateLabel {
            id,
            parent: Some(group),
            index: None,
            label: Box::new(Label {
                text: "Hello".to_owned(),
                ..Label::default()
            }),
        })
        .expect("a Label is made");
    fixture.editor.select(vec![id]);
    (fixture, id, town)
}

#[test]
fn the_style_thumbnails_restyle_the_label_and_the_ringed_one_opens_customize() {
    let (fixture, id, town) = label_with_two_styles();
    let mut harness = closed_harness(fixture);
    let selected = |harness: &Harness<'static, Fixture>, name: &str| {
        harness
            .get_by_role_and_label(egui::accesskit::Role::RadioButton, name)
            .accesskit_node()
            .toggled()
            == Some(egui::accesskit::Toggled::True)
    };
    // Every style is a thumbnail; the Label's own is ringed.
    assert!(selected(&harness, "Default") && !selected(&harness, "Town"));
    harness.get_by_label("Town").click();
    harness.run();
    assert_eq!(
        harness.state().editor.label(id).expect("a Label").style,
        town
    );
    assert_eq!(harness.state().editor.undo_label(), Some("Edit Label"));
    assert!(selected(&harness, "Town") && !selected(&harness, "Default"));
    assert!(!customize_open(&harness, "Customize Town"));

    // Clicking the ringed one opens and closes Customize, and changes nothing.
    harness.get_by_label("Town").click();
    harness.run();
    assert!(customize_open(&harness, "Customize Town"));
    harness.get_by_label("Weight");
    harness.get_by_label("Town").click();
    harness.run();
    assert!(!customize_open(&harness, "Customize Town"));
    assert_eq!(
        harness.state().editor.label(id).expect("a Label").style,
        town
    );
}

#[test]
fn the_font_card_opens_the_font_picker_and_picking_sets_the_font() {
    let (fixture, id, _) = label_with_two_styles();
    let mut harness = harness(fixture);
    let card = harness.get_by_role_and_label(egui::accesskit::Role::Button, "Font");
    let family = card.accesskit_node().value().expect("the family");
    let other = starscript_fonts::LABEL_FAMILIES
        .iter()
        .find(|&&f| f != family)
        .expect("another family");
    harness.get_by_label("Replace font").click();
    harness.run();
    for name in starscript_fonts::LABEL_FAMILIES {
        harness.get_by_role_and_label(egui::accesskit::Role::Button, name);
    }
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, other)
        .click();
    harness.run();
    harness.run();
    let label = harness.state().editor.label(id).expect("a Label").clone();
    assert_eq!(label.font.map(|f| f.family).as_deref(), Some(*other));
    // An override: the card offers to reset it.
    harness.get_by_label("Reset Font").click();
    harness.run();
    assert_eq!(
        harness.state().editor.label(id).expect("a Label").font,
        None
    );
}

#[test]
fn the_style_thumbnail_shows_the_pencil_once_a_field_is_overridden() {
    let (fixture, id, _) = label_with_two_styles();
    let mut harness = harness(fixture);
    assert!(harness.query_by_label("Customized").is_none());
    let label = harness.state().editor.label(id).expect("a Label").clone();
    harness
        .state_mut()
        .editor
        .run(Command::SetLabel {
            id,
            label: Box::new(Label {
                size: Some(99.0),
                opacity: Some(0.5),
                ..label
            }),
        })
        .expect("the Label is edited");
    harness.run();
    harness.get_by_label("Customized");
    harness.get_by_label("Reset Default").click();
    harness.run();
    assert!(harness.query_by_label("Customized").is_none());
}

#[test]
fn the_halo_switch_turns_the_halo_on_and_off_as_one_undo_step_each() {
    let (fixture, id, _) = label_with_two_styles();
    let mut harness = harness(fixture);
    let width = |harness: &Harness<'_, Fixture>| {
        harness
            .state()
            .editor
            .map()
            .resolved_label(id)
            .expect("a Label")
            .halo
            .width
    };
    assert_eq!(width(&harness), 0.0);
    let checkbox = |harness: &Harness<'static, Fixture>| {
        harness
            .get_by_role_and_label(egui::accesskit::Role::Switch, "Halo")
            .click();
    };
    checkbox(&harness);
    harness.run();
    // The default style has no halo, so it gets 2 u.
    assert_eq!(width(&harness), 2.0);
    assert_eq!(
        harness.state().editor.undo_label(),
        Some("Change Label Halo")
    );
    harness.get_by_label("Halo color");
    checkbox(&harness);
    harness.run();
    assert_eq!(width(&harness), 0.0);
    assert!(harness.query_by_label("Halo color").is_none());
    harness.state_mut().editor.undo();
    harness.run();
    assert_eq!(width(&harness), 2.0);
    harness.state_mut().editor.undo();
    harness.run();
    assert_eq!(width(&harness), 0.0);
}
