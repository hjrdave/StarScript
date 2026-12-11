use super::*;

// ---------------------------------------------------------------------------------------------
// The presets design standard (docs/design/presets.md, issue 942)

/// A second Landmass beside the fixture's island.
fn add_landmass(fixture: &mut Fixture, group: Id) -> Id {
    let id = Id::new();
    assert!(
        fixture
            .editor
            .run(Command::CreateLandmass {
                id,
                parent: Some(group),
                index: None,
                geometry: square(50.0, 30.0),
                fill: None,
            })
            .is_ok()
    );
    id
}

/// The Inked preset with its outline widened and one more ripple.
fn edited_inked() -> starscript_core::ShoreStyle {
    use starscript_core::{ShoreKind, ShoreStyle};
    let mut edited = ShoreStyle::picked(ShoreKind::Landmass, "Inked").unwrap();
    edited.outline.width += 3.0;
    edited.ripples.count += 1;
    edited
}

#[test]
fn a_section_reset_puts_back_only_its_section_and_undo_brings_it_back() {
    use starscript_core::{ShoreKind, ShoreStyle};
    let mut harness = new_map_harness();
    click(&mut harness, "Shores");
    let edited = edited_inked();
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
    click(&mut harness, "Customize Inked");
    // Only the sections that differ from the preset have a reset.
    harness.get_by_label("Reset Outline");
    harness.get_by_label("Reset Ripples");
    for section in ["Inner shade", "Water lines", "Wave marks"] {
        assert!(
            harness
                .query_by_label(&format!("Reset {section}"))
                .is_none(),
            "{section}"
        );
    }
    let inked = ShoreStyle::picked(ShoreKind::Landmass, "Inked").unwrap();
    click(&mut harness, "Reset Outline");
    let shore = harness.state().editor.map().defaults().shore.clone();
    assert_eq!(shore.outline, inked.outline);
    assert_eq!(shore.ripples, edited.ripples);
    assert!(harness.query_by_label("Reset Outline").is_none());
    // Still changed in Ripples, so still marked.
    harness.get_by_label("Customized");
    harness.get_by_label("Reset Inked");
    harness.state_mut().editor.undo();
    harness.run();
    assert_eq!(harness.state().editor.map().defaults().shore, edited);

    // Resetting the last section that differs leaves nothing marked.
    click(&mut harness, "Reset Outline");
    click(&mut harness, "Reset Ripples");
    assert!(harness.query_by_label("Customized").is_none());
    assert!(harness.query_by_label("Reset Inked").is_none());
}

#[test]
fn a_background_section_reset_puts_back_only_that_group() {
    let mut harness = new_map_harness();
    let mut background = harness.state().editor.map().canvas().background.clone();
    let texture = background.texture.clone();
    background.water = Color::rgb(1, 2, 3);
    background.texture.vignette = (background.texture.vignette + 0.3).min(1.0);
    assert!(
        harness
            .state_mut()
            .editor
            .run(Command::SetBackground { background })
            .is_ok()
    );
    harness.run();
    click(&mut harness, "Customize Parchment");
    harness.get_by_label("Reset Water");
    harness.get_by_label("Reset Vignette");
    for section in ["Texture", "Paper", "Wave marks"] {
        assert!(
            harness
                .query_by_label(&format!("Reset {section}"))
                .is_none(),
            "{section}"
        );
    }
    click(&mut harness, "Reset Water");
    let after = harness.state().editor.map().canvas().background.clone();
    assert_eq!(after.water, look_of("Parchment").water);
    assert_ne!(after.texture.vignette, texture.vignette);
    assert_eq!(
        harness.state().editor.undo_label(),
        Some("Change Background")
    );
}

#[test]
fn a_landmass_fill_tab_hides_its_settings_behind_customize_with_a_reset() {
    let (mut fixture, _, island) = fixture();
    let mut style = starscript_core::FillStyle::AGED;
    if let Some(mottle) = style.mottle.as_mut() {
        mottle.contrast = 0.9;
    }
    assert!(
        fixture
            .editor
            .run(Command::SetFillStyle {
                ids: vec![island],
                style: Some(style.clone()),
            })
            .is_ok()
    );
    fixture.editor.select(vec![island]);
    let mut harness = closed_harness(fixture);
    open_tab(&mut harness, "Fill");
    assert!(preset_picked(&harness, "Aged"));
    harness.get_by_label("Customized");
    assert!(!customize_open(&harness, "Customize Aged"));
    assert!(harness.query_by_label("Mottle scale").is_none());
    harness.get_by_label("Use Map default");
    click(&mut harness, "Customize Aged");
    harness.get_by_label("Mottle scale");
    click(&mut harness, "Reset Aged");
    assert_eq!(
        fill_style_of(&harness.state().editor, island),
        starscript_core::FillStyle::AGED
    );
    assert!(harness.query_by_label("Customized").is_none());
    assert!(harness.query_by_label("Reset Aged").is_none());
    harness.state_mut().editor.undo();
    harness.run();
    assert_eq!(fill_style_of(&harness.state().editor, island), style);
}

#[test]
fn a_landmass_shore_tab_starts_with_customize_closed() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    let mut harness = closed_harness(fixture);
    harness.get_by_label("Customize Waves");
    assert!(!customize_open(&harness, "Customize Waves"));
    assert!(harness.query_by_label("Outline width").is_none());
    click(&mut harness, "Customize Waves");
    harness.get_by_label("Outline width");
}

#[test]
fn several_landmasses_from_one_preset_are_reset_together_in_one_step() {
    use starscript_core::{ShoreKind, ShoreStyle};
    let (mut fixture, group, island) = fixture();
    let other = add_landmass(&mut fixture, group);
    let inked = ShoreStyle::picked(ShoreKind::Landmass, "Inked").unwrap();
    set_shore(&mut fixture, island, Some(inked.clone()));
    set_shore(&mut fixture, other, Some(edited_inked()));
    fixture.editor.select(vec![island, other]);
    let mut harness = harness(fixture);
    // Both came from Inked: it is ringed, and the pencil shows as one of them differs.
    assert!(preset_picked(&harness, "Inked"));
    harness.get_by_label("Customized");
    click(&mut harness, "Reset Inked");
    let editor = &harness.state().editor;
    assert_eq!(editor.map().shore(island), Some(&inked));
    assert_eq!(editor.map().shore(other), Some(&inked));
    assert!(harness.query_by_label("Customized").is_none());
    // One Undo step brings the edited one back.
    harness.state_mut().editor.undo();
    harness.run();
    let editor = &harness.state().editor;
    assert_eq!(editor.map().shore(other), Some(&edited_inked()));
    assert_eq!(editor.map().shore(island), Some(&inked));
}

#[test]
fn several_landmasses_from_different_presets_say_mixed_and_reset_each_section_to_its_own() {
    use starscript_core::{ShoreKind, ShoreStyle};
    let (mut fixture, group, island) = fixture();
    let other = add_landmass(&mut fixture, group);
    let mut waves = ShoreStyle::picked(ShoreKind::Landmass, "Waves").unwrap();
    waves.outline.width += 2.0;
    set_shore(&mut fixture, island, Some(waves));
    set_shore(&mut fixture, other, Some(edited_inked()));
    fixture.editor.select(vec![island, other]);
    let mut harness = harness(fixture);
    harness.get_by_label("Mixed presets");
    for name in ["Waves", "Inked"] {
        assert!(!preset_picked(&harness, name), "{name}");
        assert!(
            harness.query_by_label(&format!("Reset {name}")).is_none(),
            "{name}"
        );
    }
    assert!(harness.query_by_label("Customized").is_none());
    click(&mut harness, "Reset Outline");
    let editor = &harness.state().editor;
    let outline = |name| {
        ShoreStyle::picked(ShoreKind::Landmass, name)
            .unwrap()
            .outline
    };
    assert_eq!(
        editor.map().shore(island).unwrap().outline,
        outline("Waves")
    );
    assert_eq!(editor.map().shore(other).unwrap().outline, outline("Inked"));
    // Only the Outline went back: the Inked one still has its extra ripple.
    assert_eq!(
        editor.map().shore(other).unwrap().ripples,
        edited_inked().ripples
    );
}
