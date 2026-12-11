use super::*;

#[test]
fn the_fills_tab_shows_the_template_cards_and_no_template_row() {
    let mut harness = map_harness(parchment_fixture());
    click(&mut harness, "Fills");
    // The card of the current look is the one sign of which template it is.
    let parchment = harness.get_by_label("Parchment look");
    assert_eq!(
        parchment.accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::True)
    );
    assert!(harness.query_by_label("Template").is_none());
    assert!(harness.query_by_label("Parchment").is_none());
}

/// The template row still has a button for each look (issue 929), and clicking one applies
/// that template's Background on the Map's own sheet.
#[test]
fn clicking_a_template_look_applies_its_background() {
    let mut harness = map_harness(parchment_fixture());
    click(&mut harness, "Fills");
    let seed = harness
        .state()
        .editor
        .map()
        .canvas()
        .background
        .texture
        .seed;
    click(&mut harness, "Flat Color look");
    click(&mut harness, "Parchment look");
    let mut parchment = look_of("Parchment");
    parchment.texture.seed = seed;
    assert_eq!(harness.state().editor.map().canvas().background, parchment);
    assert_eq!(
        harness
            .get_by_label("Parchment look")
            .accesskit_node()
            .toggled(),
        Some(egui::accesskit::Toggled::True)
    );
}

#[test]
fn the_fills_tab_keeps_every_field_findable_by_its_whole_name() {
    let mut harness = map_harness(parchment_fixture());
    click(&mut harness, "Fills");
    open_customize(&mut harness);
    // The rows show "Color", "Light", "Dark" and the numbers carry "Strength" and "Scale" in
    // the box, but assistive tools and tests still find them by the whole name.
    for name in [
        "Water color",
        "Texture strength",
        "Texture scale",
        "Texture light",
        "Texture dark",
        "Paper grain",
        "Paper grain size",
        "Stains",
        "Vignette strength",
        "Vignette reach",
        "Vignette color",
    ] {
        assert!(harness.query_by_label(name).is_some(), "{name}");
    }
    // The Roughness fields are on the Shores tab.
    click(&mut harness, "Shores");
    open_customize(&mut harness);
    for name in ["Amount", "Scale", "Seed", "Re-roll"] {
        assert!(harness.query_by_label(name).is_some(), "{name}");
    }
}

/// The Paper and Vignette fields show their 0 to 1 settings as percentages, and each edit
/// changes only its own setting, as one undo step.
#[test]
fn paper_and_vignette_fields_edit_the_background_as_percentages() {
    let fixture = parchment_fixture();
    let mut canvas = fixture.editor.map().canvas().clone();
    let texture = &mut canvas.background.texture;
    texture.grain = 0.11;
    texture.stains = 0.22;
    texture.vignette = 0.33;
    texture.vignette_width = 0.44;
    let mut fixture = fixture;
    fixture.editor.map_mut().set_canvas(canvas);
    let original = fixture.editor.map().canvas().background.clone();
    let mut harness = map_harness(fixture);
    click(&mut harness, "Fills");
    open_customize(&mut harness);

    for (shown, typed) in [("11%", "25"), ("22%", "70"), ("33%", "60"), ("44%", "30")] {
        type_into(&mut harness, shown, typed);
    }
    let texture = &harness.state().editor.map().canvas().background.texture;
    let near = |a: f32, b: f32| (a - b).abs() < 1e-6;
    assert!(near(texture.grain, 0.25), "{}", texture.grain);
    assert!(near(texture.stains, 0.7), "{}", texture.stains);
    assert!(near(texture.vignette, 0.6), "{}", texture.vignette);
    assert!(
        near(texture.vignette_width, 0.3),
        "{}",
        texture.vignette_width
    );
    assert_eq!(texture.strength, original.texture.strength);
    assert_eq!(texture.grain_size, original.texture.grain_size);
    assert_eq!(texture.vignette_color, original.texture.vignette_color);

    // Each field was its own step; undoing all four puts the background back.
    for _ in 0..4 {
        harness.state_mut().editor.undo();
    }
    assert_eq!(harness.state().editor.map().canvas().background, original);
}

/// The Texture's Mottled / Paper switch sets the background's style, as one undo step.
#[test]
fn the_paper_switch_sets_the_background_style() {
    let fixture = parchment_fixture();
    let original = fixture.editor.map().canvas().background.clone();
    assert_eq!(
        original.texture.style,
        starscript_core::BackgroundStyle::Mottled
    );
    let mut harness = map_harness(fixture);
    click(&mut harness, "Fills");
    open_customize(&mut harness);
    click(&mut harness, "Paper");
    let background = &harness.state().editor.map().canvas().background;
    assert_eq!(
        background.texture.style,
        starscript_core::BackgroundStyle::Paper
    );
    assert_eq!(background.water, original.water);
    assert_eq!(
        harness.state().editor.undo_label(),
        Some("Change Background")
    );
    harness.state_mut().editor.undo();
    assert_eq!(harness.state().editor.map().canvas().background, original);
}

/// The Still Waters card sets the clouds style and wave marks; the Clouds style shows its cloud
/// and vignette fields, and the Wave marks checkbox takes the marks away as one undo step.
#[test]
fn the_still_waters_card_brings_clouds_and_wave_marks_that_the_panel_edits() {
    let mut harness = map_harness(parchment_fixture());
    click(&mut harness, "Fills");
    click(&mut harness, "Still Waters look");
    open_customize(&mut harness);
    let background = harness.state().editor.map().canvas().background.clone();
    assert_eq!(
        background.texture.style,
        starscript_core::BackgroundStyle::Clouds
    );
    assert!(background.waves.is_some());
    for name in [
        "Cloud detail",
        "Cloud coverage",
        "Vignette corners",
        "Vignette mottle",
        "Wave color",
        "Wave opacity",
        "Wave spacing",
        "Wave row spacing",
        "Wave length",
        "Wave height",
        "Wave humps",
        "Wave line width",
        "Wave jitter",
        "Wave stagger",
        "Wave pairs",
    ] {
        assert!(harness.query_by_label(name).is_some(), "{name}");
    }

    click(&mut harness, "Wave marks");
    assert_eq!(harness.state().editor.map().canvas().background.waves, None);
    assert!(harness.query_by_label("Wave color").is_none());
    harness.state_mut().editor.undo();
    assert_eq!(harness.state().editor.map().canvas().background, background);
}

#[test]
fn the_fills_tab_swatches_start_at_one_x_at_every_width() {
    for width in [480.0, 320.0, 240.0, 200.0] {
        let (fixture, _, _) = fixture();
        let mut harness = narrow_harness(fixture, width, |ui, f| {
            let id = egui::Id::unique("map panel tab");
            ui.ctx().data_mut(|d| d.insert_temp(id, 0_usize));
            f.panel.map_panel(ui, &mut f.editor);
        });
        harness.run();
        open_customize(&mut harness);
        let lefts: Vec<f32> = ["Water color", "Texture light", "Texture dark"]
            .into_iter()
            .map(|name| harness.get_by_label(name).rect().left())
            .collect();
        assert!(
            lefts.windows(2).all(|w| (w[0] - w[1]).abs() < 0.5),
            "swatches at {width}: {lefts:?}"
        );
        // The pair sits side by side, each in its own half, inside the panel.
        let strength = harness.get_by_label("Texture strength").rect();
        let scale = harness.get_by_label("Texture scale").rect();
        assert!(strength.right() <= scale.left(), "pair at {width}");
        assert!(scale.right() <= width, "pair at {width}");
    }
}

#[test]
fn a_long_label_does_not_move_its_field() {
    let (fixture, _, _) = fixture();
    let mut harness = narrow_harness(fixture, 320.0, |ui, _| {
        let mut short = 1.0;
        let mut long = 2.0;
        prop_widgets::scrub_field(ui, &mut short, &prop_widgets::ScrubSpec::new("Size"));
        prop_widgets::scrub_field(
            ui,
            &mut long,
            &prop_widgets::ScrubSpec::new("Texture strength jitter"),
        );
    });
    harness.run();
    // The label is the scrub handle: both columns are the same width, so the boxes line up.
    let short = harness.get_by_label("Size").rect();
    let long = harness.get_by_label("Texture strength jitter").rect();
    assert_eq!(short.width(), long.width());
    assert_eq!(short.right(), long.right());
}

#[test]
fn taking_another_templates_look_is_one_undo_step_and_keeps_the_template() {
    let fixture = parchment_fixture();
    let original = fixture.editor.map().canvas().background.clone();
    let mut harness = map_harness(fixture);
    click(&mut harness, "Fills");
    click(&mut harness, "Flat Color look");
    let state = harness.state();
    assert_eq!(
        state.editor.map().canvas().background,
        look_of("Flat Color")
    );
    assert_eq!(
        state.editor.map().canvas().template.as_deref(),
        Some("Parchment")
    );
    assert_eq!(state.editor.undo_label(), Some("Change Background"));

    // One undo step puts the whole look back.
    harness.state_mut().editor.undo();
    let canvas = &harness.state().editor.map().canvas();
    assert_eq!(canvas.background, original);
    assert_eq!(canvas.template.as_deref(), Some("Parchment"));
}

#[test]
fn changing_one_background_field_leaves_the_rest_and_is_one_undo_step() {
    let fixture = parchment_fixture();
    let original = fixture.editor.map().canvas().background.clone();
    let mut harness = map_harness(fixture);
    click(&mut harness, "Fills");
    open_customize(&mut harness);
    type_into(&mut harness, "1.2", "2.5");
    let state = harness.state();
    let background = &state.editor.map().canvas().background;
    assert_eq!(background.texture.scale, 2.5);
    assert_eq!(background.water, original.water);
    assert_eq!(background.texture.strength, original.texture.strength);
    assert_eq!(
        state.editor.map().canvas().template.as_deref(),
        Some("Parchment")
    );

    // One undo step puts the whole background back.
    harness.state_mut().editor.undo();
    assert_eq!(harness.state().editor.map().canvas().background, original);
    harness.state_mut().editor.redo();
    let scale = harness
        .state()
        .editor
        .map()
        .canvas()
        .background
        .texture
        .scale;
    assert_eq!(scale, 2.5);
}

#[test]
fn a_changed_background_and_the_template_name_survive_save_and_reopen() {
    let mut harness = map_harness(parchment_fixture());
    click(&mut harness, "Fills");
    click(&mut harness, "Flat Color look");
    open_customize(&mut harness);
    let shown = format!("{:.1}", look_of("Flat Color").texture.scale);
    type_into(&mut harness, &shown, "2.5");
    let map = &harness.state().editor.map();

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("changed.ssmap");
    starscript_core::file::MapFile::create(&path, map, None).unwrap();
    let (_, reopened) = starscript_core::file::MapFile::open(&path).unwrap();
    assert_eq!(reopened.canvas().background, map.canvas().background);
    assert_ne!(reopened.canvas().background, look_of("Flat Color"));
    assert_eq!(reopened.canvas().template.as_deref(), Some("Parchment"));
}

/// The dice beside the Background seed roll a new sheet, as one undo step, and change
/// nothing else about the background.
#[test]
fn re_rolling_the_background_draws_a_new_sheet_in_one_step() {
    let fixture = parchment_fixture();
    let original = fixture.editor.map().canvas().background.clone();
    let mut harness = map_harness(fixture);
    click(&mut harness, "Fills");
    open_customize(&mut harness);
    click(&mut harness, "Re-roll background");

    let background = harness.state().editor.map().canvas().background.clone();
    assert_ne!(background.texture.seed, original.texture.seed);
    let mut look = original.clone();
    look.texture.seed = background.texture.seed;
    assert_eq!(background, look);

    harness.state_mut().editor.undo();
    assert_eq!(harness.state().editor.map().canvas().background, original);
}
