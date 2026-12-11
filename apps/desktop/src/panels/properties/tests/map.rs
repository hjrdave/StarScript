use super::*;

#[test]
fn the_map_panel_has_fills_and_shores_tabs_and_no_canvas_tab() {
    let mut harness = map_harness(parchment_fixture());
    for tab in ["Fills", "Shores"] {
        harness.get_by_role_and_label(egui::accesskit::Role::Button, tab);
    }
    assert!(
        harness
            .query_by_role_and_label(egui::accesskit::Role::Button, "Canvas")
            .is_none()
    );
    // It starts on Fills; the Canvas is in the Artboards section.
    harness.get_by_label("Parchment look");
    assert!(harness.query_by_label("Canvas width").is_none());
    assert!(harness.query_by_label("Outline width").is_none());

    click(&mut harness, "Shores");
    open_customize(&mut harness);
    // The Landmass shore and the Lake shore each have one.
    assert_eq!(harness.get_all_by_label("Outline width").count(), 2);
    assert!(harness.query_by_label("Parchment look").is_none());
}

/// The gaps, top to bottom, between the widgets named `labels` on the Map panel.
fn gaps(harness: &Harness<'static, Fixture>, labels: &[&str]) -> Vec<f32> {
    let rects: Vec<egui::Rect> = labels
        .iter()
        .map(|label| harness.get_by_label(label).rect())
        .collect();
    rects
        .windows(2)
        .map(|w| w[1].top() - w[0].bottom())
        .collect()
}

/// Each group's heading, thumbnails and Customize row are 8 pt apart, and the groups 12 pt
/// apart, with no caption between a heading and its thumbnails (issue 1004).
#[test]
fn the_map_panel_s_groups_are_evenly_spaced() {
    let mut harness = new_map_harness();
    click(&mut harness, "Fills");
    let [background, fill] = customize_rows(&harness);
    let fills = gaps(&harness, &["Background", "Parchment look"]);
    assert_eq!(fills, [8.0]);
    let fills = gaps(&harness, &[&background, "Landmass", "Flat", &fill]);
    assert_eq!(fills, [12.0, 8.0, 8.0]);
    // The Landmass fill row has no "Finish" caption: the heading names it.
    assert!(harness.query_by_label("Finish").is_none());
    click(&mut harness, "Shores");
    let [roughness, landmass, lake] = customize_rows(&harness);
    let shores = gaps(
        &harness,
        &[
            "Roughness",
            "Smooth",
            &roughness,
            "Landmass",
            "Inked",
            &landmass,
            "Lake",
            "Classic",
            &lake,
        ],
    );
    assert_eq!(shores, [8.0, 8.0, 12.0, 8.0, 8.0, 12.0, 8.0, 8.0]);
}

/// The labels of the `N` "Customize <preset>" rows shown, top to bottom.
fn customize_rows<const N: usize>(harness: &Harness<'static, Fixture>) -> [String; N] {
    let mut rows: Vec<(f32, String)> = harness
        .get_all_by_label_contains("Customize ")
        .filter_map(|node| Some((node.rect().top(), node.accesskit_node().label()?)))
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    let labels: Vec<String> = rows.into_iter().map(|(_, label)| label).collect();
    labels
        .clone()
        .try_into()
        .unwrap_or_else(|_| panic!("{labels:?}"))
}

/// A Lake shore that matches no preset, as the Flat Color template gives, still has its
/// Customize row name a preset, not "Customize shore" (issue 1004).
#[test]
fn the_lake_customize_row_names_a_preset() {
    let templates = MapTemplate::load_all().0;
    let template = templates.iter().find(|t| t.id() == "flat-color").unwrap();
    let map = template.new_map(Canvas::new(100, 100, Scale::new(1.0, DistanceUnit::Miles)));
    assert_eq!(
        map.defaults()
            .lake_shore
            .preset_name(starscript_core::ShoreKind::Lake),
        None
    );
    let mut harness = map_harness(Fixture {
        editor: Editor::new(map),
        panel: PropertiesPanel::default(),
        show_bounds: false,
    });
    click(&mut harness, "Shores");
    harness.get_by_role_and_label(egui::accesskit::Role::Button, "Customize Classic");
    assert!(harness.query_by_label("Customize shore").is_none());
}

#[test]
fn a_new_map_s_fills_tab_shows_the_thumbnails_and_hides_the_controls() {
    let harness = new_map_harness();
    harness.get_by_label("Parchment look");
    for preset in ["Flat", "Aged"] {
        harness.get_by_role_and_label(egui::accesskit::Role::RadioButton, preset);
    }
    assert!(preset_picked(&harness, "Aged"));
    assert!(!customize_open(&harness, "Customize Aged"));
    for label in ["Mottle color", "Texture strength", "Customized"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
    // Roughness is on the Shores tab.
    for label in ["Roughness", "Smooth", "Customize Smooth", "Amount"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
}

#[test]
fn a_new_map_s_shores_tab_starts_with_roughness_above_the_shores() {
    let mut harness = new_map_harness();
    click(&mut harness, "Shores");
    for preset in ["Smooth", "Gentle", "Rugged"] {
        harness.get_by_role_and_label(egui::accesskit::Role::RadioButton, preset);
    }
    assert!(preset_picked(&harness, "Smooth"));
    assert!(!customize_open(&harness, "Customize Smooth"));
    assert!(harness.query_by_label("Amount").is_none());
    let top = |label: &str| harness.get_by_label(label).rect().top();
    assert!(top("Roughness") < top("Landmass"));
    assert!(top("Smooth") < top("Landmass"));
}

#[test]
fn the_customize_row_shows_and_hides_its_section_s_controls_only() {
    let mut harness = new_map_harness();
    click(&mut harness, "Customize Aged");
    harness.get_by_label("Mottle color");
    // Each section opens on its own.
    assert!(harness.query_by_label("Amount").is_none());
    assert!(harness.query_by_label("Texture strength").is_none());
    click(&mut harness, "Customize Aged");
    assert!(harness.query_by_label("Mottle color").is_none());
}

#[test]
fn clicking_the_chosen_thumbnail_opens_and_closes_the_controls() {
    let mut harness = new_map_harness();
    let fill = harness.state().editor.map().defaults().fill_style.clone();
    pick_preset(&mut harness, "Aged");
    harness.get_by_label("Mottle color");
    assert!(customize_open(&harness, "Customize Aged"));
    // It changed nothing.
    assert_eq!(harness.state().editor.map().defaults().fill_style, fill);
    pick_preset(&mut harness, "Aged");
    assert!(harness.query_by_label("Mottle color").is_none());
    // The same for Roughness, on the Shores tab.
    click(&mut harness, "Shores");
    pick_preset(&mut harness, "Smooth");
    harness.get_by_label("Amount");
}

#[test]
fn a_changed_roughness_shows_the_pencil_and_reset_which_undo_reverts() {
    let mut harness = new_map_harness();
    let seed = harness.state().editor.map().defaults().roughness.seed;
    click(&mut harness, "Shores");
    click(&mut harness, "Customize Smooth");
    type_into(&mut harness, "0.0 u", "5");
    assert_eq!(
        harness.state().editor.map().defaults().roughness.amount,
        5.0
    );
    // Still named for the preset it came from, with the pencil and the reset, open or closed.
    harness.get_by_label("Customized");
    click(&mut harness, "Customize Smooth");
    harness.get_by_label("Customized");
    assert!(preset_picked(&harness, "Smooth"));
    click(&mut harness, "Reset Smooth");
    let roughness = harness.state().editor.map().defaults().roughness.clone();
    assert_eq!(
        (roughness.amount, roughness.scale, roughness.seed),
        (0.0, 32.0, seed)
    );
    assert!(harness.query_by_label("Customized").is_none());
    assert!(harness.query_by_label("Reset Smooth").is_none());
    harness.state_mut().editor.undo();
    harness.run();
    assert_eq!(
        harness.state().editor.map().defaults().roughness.amount,
        5.0
    );
    harness.get_by_label("Customized");
}

#[test]
fn a_changed_fill_and_background_show_the_pencil_and_reset() {
    let mut harness = new_map_harness();
    let mut style = starscript_core::FillStyle::AGED;
    if let Some(mottle) = style.mottle.as_mut() {
        mottle.contrast = 0.9;
    }
    let state = harness.state_mut();
    assert!(
        state
            .editor
            .run(Command::SetDefaultFillStyle {
                style: style.clone()
            })
            .is_ok()
    );
    let mut background = state.editor.map().canvas().background.clone();
    background.water = Color::rgb(1, 2, 3);
    assert!(
        state
            .editor
            .run(Command::SetBackground { background })
            .is_ok()
    );
    harness.run();
    assert_eq!(harness.get_all_by_label("Customized").count(), 2);
    // The background no longer matches any template, so it is named for the one the Map
    // was made from.
    assert!(harness.query_by_label("Customize Parchment").is_some());
    click(&mut harness, "Reset Aged");
    assert_eq!(
        harness.state().editor.map().defaults().fill_style,
        starscript_core::FillStyle::AGED
    );
    harness.state_mut().editor.undo();
    assert_eq!(harness.state().editor.map().defaults().fill_style, style);
    harness.run();
    click(&mut harness, "Reset Parchment");
    assert_eq!(harness.state().editor.map().canvas().background, {
        let mut look = look_of("Parchment");
        look.texture.seed = harness
            .state()
            .editor
            .map()
            .canvas()
            .background
            .texture
            .seed;
        look
    });
}

#[test]
fn a_roughness_preset_sets_amount_and_scale_and_keeps_the_seed() {
    let mut harness = new_map_harness();
    let roughness = Roughness::new(1.0, 20.0, 77);
    assert!(
        harness
            .state_mut()
            .editor
            .run(Command::SetDefaultRoughness { roughness })
            .is_ok()
    );
    harness.run();
    click(&mut harness, "Shores");
    pick_preset(&mut harness, "Rugged");
    let roughness = harness.state().editor.map().defaults().roughness.clone();
    assert_eq!(
        (roughness.amount, roughness.scale, roughness.seed),
        (12.0, 18.0, 77)
    );
    assert!(preset_picked(&harness, "Rugged"));
    assert!(harness.query_by_label("Customized").is_none());
    assert_eq!(
        harness.state().editor.undo_label(),
        Some("Change Default Roughness")
    );
}

#[test]
fn a_new_map_s_shores_tab_has_both_shores_thumbnails_and_hides_the_groups() {
    let mut harness = new_map_harness();
    click(&mut harness, "Shores");
    for preset in ["Waves", "Inked", "Classic"] {
        harness.get_by_role_and_label(egui::accesskit::Role::RadioButton, preset);
    }
    // The Lake shore has a single preset (issue 970).
    for gone in ["Default", "Deep"] {
        assert!(
            harness
                .query_by_role_and_label(egui::accesskit::Role::RadioButton, gone)
                .is_none(),
            "{gone}"
        );
    }
    assert!(preset_picked(&harness, "Inked"));
    assert!(preset_picked(&harness, "Classic"));
    for label in ["Customize Inked", "Customize Classic"] {
        assert!(!customize_open(&harness, label), "{label}");
    }
    for label in ["Outline", "Outline width", "Details", "Customized"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
}

#[test]
fn the_shore_customize_row_and_the_chosen_thumbnail_show_the_groups() {
    let mut harness = new_map_harness();
    click(&mut harness, "Shores");
    click(&mut harness, "Customize Inked");
    for label in ["Outline", "Ripples", "Inner shade", "Wave marks"] {
        harness.get_by_label(label);
    }
    click(&mut harness, "Customize Inked");
    assert!(harness.query_by_label("Outline").is_none());
    pick_preset(&mut harness, "Inked");
    harness.get_by_label("Outline");
    assert_eq!(
        harness.state().editor.map().defaults().shore,
        starscript_core::ShoreStyle::landmass_default()
    );
}

#[test]
fn the_landmass_and_lake_customize_rows_open_independently() {
    let mut harness = new_map_harness();
    click(&mut harness, "Shores");
    click(&mut harness, "Customize Inked");
    assert!(customize_open(&harness, "Customize Inked"));
    assert!(!customize_open(&harness, "Customize Classic"));
    assert_eq!(harness.get_all_by_label("Outline").count(), 1);
    click(&mut harness, "Customize Classic");
    assert!(customize_open(&harness, "Customize Inked"));
    assert!(customize_open(&harness, "Customize Classic"));
    assert_eq!(harness.get_all_by_label("Outline").count(), 2);
    // Closing one leaves the other open.
    click(&mut harness, "Customize Inked");
    assert!(!customize_open(&harness, "Customize Inked"));
    assert!(customize_open(&harness, "Customize Classic"));
    assert_eq!(harness.get_all_by_label("Outline").count(), 1);
}

#[test]
fn a_changed_shore_shows_the_pencil_and_reset_which_undo_reverts() {
    use starscript_core::{ShoreKind, ShoreStyle};
    let mut harness = new_map_harness();
    click(&mut harness, "Shores");
    let mut edited = ShoreStyle::landmass_default();
    edited.outline.width = 7.0;
    assert!(
        harness
            .state_mut()
            .editor
            .run(Command::SetDefaultShore {
                kind: ShoreKind::Landmass,
                shore: edited.clone(),
            })
            .is_ok()
    );
    harness.run();
    harness.get_by_label("Customized");
    harness.get_by_label("Customize Inked");
    assert!(preset_picked(&harness, "Inked"));
    click(&mut harness, "Reset Inked");
    assert_eq!(
        Some(&harness.state().editor.map().defaults().shore),
        ShoreStyle::picked(ShoreKind::Landmass, "Inked").as_ref()
    );
    assert!(harness.query_by_label("Customized").is_none());
    assert!(harness.query_by_label("Reset Inked").is_none());
    harness.state_mut().editor.undo();
    assert_eq!(harness.state().editor.map().defaults().shore, edited);
}

#[test]
fn editing_a_map_shore_field_keeps_the_preset_name() {
    let mut harness = new_map_harness();
    click(&mut harness, "Shores");
    click(&mut harness, "Customize Inked");
    let width = format!(
        "{:.1} u",
        starscript_core::ShoreStyle::landmass_default()
            .outline
            .width
    );
    type_into_nth(&mut harness, &width, 0, "6");
    let shore = harness.state().editor.map().defaults().shore.clone();
    assert_eq!(shore.outline.width, 6.0);
    assert_eq!(shore.preset.as_deref(), Some("Inked"));
    click(&mut harness, "Customize Inked");
    harness.get_by_label("Customized");
    harness.get_by_label("Reset Inked");
}
