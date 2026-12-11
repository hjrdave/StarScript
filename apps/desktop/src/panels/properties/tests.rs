use super::map::anchor_name;
use super::*;
use crate::asset_browser::install_test_pack;
use crate::tools::ToolId;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable};
use starscript_core::{
    Align, Canvas, DistanceUnit, Label, MultiPolygon, Polygon, Roughness, Scale,
};

struct Fixture {
    editor: Editor,
    panel: PropertiesPanel,
    /// The Layers panel's Show Bounds, which the Land Brush's Selected Layer section shares.
    show_bounds: bool,
}

/// A Map with one Group holding one Landmass, in the Waves Shore look with a flat fill
/// that these tests were written for; nothing is selected.
fn fixture() -> (Fixture, Id, Id) {
    let mut editor = Editor::new(Map::new(Canvas::new(
        100,
        100,
        Scale::new(1.0, DistanceUnit::Miles),
    )));
    for command in [
        Command::SetDefaultShore {
            kind: starscript_core::ShoreKind::Landmass,
            shore: starscript_core::ShoreStyle::landmass_waves(),
        },
        Command::SetDefaultFillStyle {
            style: starscript_core::FillStyle::FLAT,
        },
    ] {
        assert!(editor.run(command).is_ok());
    }
    let group = editor.new_empty_group().expect("a Layer");
    let island = Id::new();
    assert!(
        editor
            .run(Command::CreateLandmass {
                id: island,
                parent: Some(group),
                index: None,
                geometry: square(0.0, 40.0),
                fill: None,
            })
            .is_ok()
    );
    editor.select(Vec::new());
    let panel = PropertiesPanel::default();
    (
        Fixture {
            editor,
            panel,
            show_bounds: false,
        },
        group,
        island,
    )
}

fn square(min: f64, size: f64) -> MultiPolygon {
    MultiPolygon(vec![Polygon {
        exterior: vec![
            [min, min],
            [min + size, min],
            [min + size, min + size],
            [min, min + size],
        ],
        holes: Vec::new(),
    }])
}

/// The Map section of the left sidebar, which holds the Map's own settings.
fn map_harness(fixture: Fixture) -> Harness<'static, Fixture> {
    // Tall enough to show both shores on the Shores tab with their fields open: a click
    // outside the scroll area's view does nothing.
    let mut harness = Harness::builder()
        .with_size(egui::vec2(320.0, 2400.0))
        .build_ui_state(
            |ui, fixture: &mut Fixture| {
                theme::install(&ui.ctx().clone());
                fixture.panel.map_panel(ui, &mut fixture.editor);
            },
            fixture,
        );
    harness.run();
    harness
}

/// The Artboards section, which holds the Canvas and the Artboards.
fn boards_harness(fixture: Fixture) -> Harness<'static, Fixture> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(320.0, 900.0))
        .build_ui_state(
            |ui, fixture: &mut Fixture| {
                theme::install(&ui.ctx().clone());
                let mut list = crate::board_list::BoardList::default();
                fixture
                    .panel
                    .boards_panel(ui, &mut fixture.editor, &mut list);
            },
            fixture,
        );
    harness.run();
    harness
}

/// The Properties panel, with the Landmass and Lake panels' Customize rows open, as most tests
/// look at the fields behind them.
fn harness(fixture: Fixture) -> Harness<'static, Fixture> {
    let harness = closed_harness(fixture);
    for id in [
        super::object_style::object_fill_customize(),
        super::shore::object_shore_customize(),
        super::object_style::object_roughness_customize(),
        super::label::label_customize(),
    ] {
        harness.ctx.data_mut(|d| d.insert_temp(id, true));
    }
    let mut harness = harness;
    harness.run();
    harness
}

/// The Properties panel as it opens, with every Customize row closed.
fn closed_harness(fixture: Fixture) -> Harness<'static, Fixture> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(320.0, 1500.0))
        .build_ui_state(
            |ui, fixture: &mut Fixture| {
                theme::install(&ui.ctx().clone());
                fixture
                    .panel
                    .show(ui, &mut fixture.editor, &mut fixture.show_bounds);
            },
            fixture,
        );
    harness.run();
    harness
}

#[test]
fn layer_name_visibility_and_lock_are_managed_in_the_layers_panel() {
    let (fixture, _, _) = fixture();
    let harness = harness(fixture);
    for label in ["Name", "Visible", "Locked"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
}

#[test]
fn nothing_selected_shows_no_map_settings() {
    let (fixture, _, _) = fixture();
    let harness = harness(fixture);
    // The Group's fields are in the Layers panel.
    for label in ["Depth sort", "Opacity", "Clip to"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
    // The Map's fields are in the Map section of the left sidebar, not here.
    for label in ["Map", "Canvas width", "Amount"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
}

#[test]
fn choosing_select_after_the_land_brush_shows_nothing_selected() {
    let (fixture, _, island) = fixture();
    let mut harness = harness(fixture);
    harness.state_mut().editor.pick_selection(vec![island]);
    harness.run();
    assert_eq!(harness.state().editor.active_tool, ToolId::LandBrush);
    assert!(
        harness
            .query_by_label_contains("Nothing selected")
            .is_none()
    );
    harness.state_mut().editor.choose_tool(ToolId::Select);
    harness.run();
    assert!(
        harness
            .query_by_label_contains("Nothing selected")
            .is_some()
    );
    assert!(harness.query_by_label("Fill").is_none());
}

#[test]
fn a_selected_group_shows_no_map_section_and_no_group_section() {
    let (mut fixture, group, _) = fixture();
    fixture.editor.select(vec![group]);
    let harness = harness(fixture);
    for label in ["Depth sort", "Opacity", "Clip to", "Group"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
    assert!(harness.query_by_label("Map").is_none());
}

#[test]
fn an_overridden_roughness_resets_to_the_map_default() {
    let (mut fixture, _, island) = fixture();
    let default = fixture.editor.map().defaults().roughness.clone();
    let own = Roughness::new(default.amount + 5.0, default.scale, default.seed);
    assert!(
        fixture
            .editor
            .run(Command::SetRoughness {
                ids: vec![island],
                roughness: Some(own),
            })
            .is_ok()
    );
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Shore");

    harness.get_by_label("Reset Amount").click();
    harness.run();
    let editor = &harness.state().editor;
    let Some(Node::Object(object)) = editor.map().node(island) else {
        panic!("an Object")
    };
    assert_eq!(object.kind.roughness(), None);
    // Inherited again: no reset arrow.
    assert!(harness.query_by_label("Reset Amount").is_none());
}

#[test]
fn re_rolling_overrides_the_roughness_with_another_seed() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Shore");

    harness.get_by_label("Re-roll").click();
    harness.run();
    let editor = &harness.state().editor;
    let default = editor.map().defaults().roughness.clone();
    let Some(Node::Object(object)) = editor.map().node(island) else {
        panic!("an Object")
    };
    let own = object.kind.roughness().expect("an override");
    assert_eq!((own.amount, own.scale), (default.amount, default.scale));
    assert_ne!(own.seed, default.seed);
    assert_eq!(editor.undo_label(), Some("Change Roughness"));
}

#[test]
fn a_landmass_s_shore_tab_has_the_roughness_presets_and_a_pick_is_its_own() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    let mut harness = closed_harness(fixture);
    open_tab(&mut harness, "Shore");
    for preset in ["Smooth", "Gentle", "Rugged"] {
        harness.get_by_role_and_label(egui::accesskit::Role::RadioButton, preset);
    }
    assert!(!customize_open(&harness, "Customize Smooth"));
    assert!(harness.query_by_label("Amount").is_none());
    click(&mut harness, "Customize Smooth");
    harness.get_by_label("Amount");

    let default = harness.state().editor.map().defaults().roughness.clone();
    pick_preset(&mut harness, "Rugged");
    let editor = &harness.state().editor;
    let Some(Node::Object(object)) = editor.map().node(island) else {
        panic!("an Object")
    };
    let own = object.kind.roughness().expect("an override");
    assert_eq!(
        (own.amount, own.scale, own.seed),
        (12.0, 18.0, default.seed)
    );
    // The Map default is untouched.
    assert_eq!(editor.map().defaults().roughness, default);
    assert_eq!(editor.undo_label(), Some("Change Roughness"));
    assert!(preset_picked(&harness, "Rugged"));
    harness.state_mut().editor.undo();
    let Some(Node::Object(object)) = harness.state().editor.map().node(island) else {
        panic!("an Object")
    };
    assert_eq!(object.kind.roughness(), None);
}

#[test]
fn each_landmass_remembers_the_roughness_preset_its_own_values_came_from() {
    let (mut fixture, group, island) = fixture();
    let other = Id::new();
    for command in [
        Command::CreateLandmass {
            id: other,
            parent: Some(group),
            index: None,
            geometry: square(50.0, 20.0),
            fill: None,
        },
        // Near Smooth, but no preset matches it.
        Command::SetRoughness {
            ids: vec![other],
            roughness: Some(Roughness::new(1.0, 32.0, 1)),
        },
    ] {
        assert!(fixture.editor.run(command).is_ok());
    }
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Shore");
    pick_preset(&mut harness, "Rugged");
    // Then its Amount is tweaked, so no preset matches it either.
    let tweaked = Command::SetRoughness {
        ids: vec![island],
        roughness: Some(Roughness::new(13.0, 18.0, 1)),
    };
    assert!(harness.state_mut().editor.run(tweaked).is_ok());
    harness.run();
    harness.get_by_label("Customize Rugged");

    harness.state_mut().editor.select(vec![other]);
    harness.run();
    // The other Landmass's values came from Smooth, not the preset picked on the first.
    assert!(preset_picked(&harness, "Smooth"));
    assert!(!preset_picked(&harness, "Rugged"));
    harness.get_by_label("Customize Smooth");
    assert!(harness.query_by_label("Customize Rugged").is_none());
    click(&mut harness, "Reset Smooth");
    let Some(Node::Object(object)) = harness.state().editor.map().node(other) else {
        panic!("an Object")
    };
    let own = object.kind.roughness().expect("an override");
    assert_eq!((own.amount, own.scale), (0.0, 32.0));

    // The first still came from Rugged.
    harness.state_mut().editor.select(vec![island]);
    harness.run();
    harness.get_by_label("Customize Rugged");
}

fn fill_style_of(editor: &Editor, id: Id) -> starscript_core::FillStyle {
    editor.map().fill_style(id)
}

#[test]
fn a_landmass_override_can_be_cleared_back_to_the_map_default() {
    let (mut fixture, _, island) = fixture();
    let mottled = starscript_core::FillStyle {
        mottle: Some(starscript_core::Mottle::DEFAULT),
        ..starscript_core::FillStyle::FLAT
    };
    assert!(
        fixture
            .editor
            .run(Command::SetDefaultFillStyle {
                style: mottled.clone()
            })
            .is_ok()
    );
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Fill");
    // Following the default: the default's mottle shows, and there is nothing to clear.
    harness.get_by_label("Mottle scale");
    assert!(harness.query_by_label("Use Map default").is_none());

    // Switching to Flat is an override, not a change to the default.
    harness.get_by_label("Flat").click();
    harness.run();
    let editor = &harness.state().editor;
    assert!(fill_style_of(editor, island).is_flat());
    assert_eq!(editor.map().defaults().fill_style, mottled);

    harness.get_by_label("Use Map default").click();
    harness.run();
    let editor = &harness.state().editor;
    assert_eq!(fill_style_of(editor, island), mottled);
    assert_eq!(editor.undo_label(), Some("Change Fill Style"));
    assert!(harness.query_by_label("Use Map default").is_none());
}

/// Whether the finish button `name` is ringed as the one picked.
fn finish_picked(harness: &Harness<'static, Fixture>, name: &str) -> bool {
    harness
        .get_by_role_and_label(egui::accesskit::Role::RadioButton, name)
        .accesskit_node()
        .toggled()
        == Some(egui::accesskit::Toggled::True)
}

/// Issue 915: the Finish row is Flat and Aged, with no Grain and no texture row.
#[test]
fn a_landmass_fill_finish_is_one_switch_of_flat_and_aged() {
    let (mut fixture, _, island) = fixture();
    install_test_pack(&mut fixture.editor, false);
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Fill");
    // Flat to begin with, and no fields.
    assert!(finish_picked(&harness, "Flat"));
    assert!(!finish_picked(&harness, "Aged"));
    assert!(harness.query_by_label("Mottle scale").is_none());
    // Grain and the installed pack's textures are not offered.
    for label in [
        "Grain",
        "Grain amount",
        "None",
        "Parchment",
        "Texture amount",
    ] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }

    harness.get_by_label("Aged").click();
    harness.run();
    let editor = &harness.state().editor;
    assert_eq!(
        fill_style_of(editor, island),
        starscript_core::FillStyle::AGED
    );
    assert_eq!(editor.undo_label(), Some("Change Fill Style"));
    assert!(finish_picked(&harness, "Aged"));
    harness.get_by_label("Mottle color");
    harness.get_by_label("Mottle scale");
    harness.get_by_label("Mottle contrast");
    harness.get_by_label("Mottle seed");
    harness.get_by_label("Re-roll mottle");

    harness.get_by_label("Flat").click();
    harness.run();
    assert!(fill_style_of(&harness.state().editor, island).is_flat());
    assert!(finish_picked(&harness, "Flat"));
    assert!(harness.query_by_label("Mottle scale").is_none());
}

#[test]
fn a_fill_with_both_grain_and_mottle_shows_aged_and_flat_clears_both() {
    let (mut fixture, _, island) = fixture();
    let mut grain = starscript_core::Grain::DEFAULT;
    grain.amount = 0.3;
    let both = starscript_core::FillStyle {
        grain: Some(grain),
        mottle: Some(starscript_core::Mottle::DEFAULT),
        texture: None,
    };
    assert!(
        fixture
            .editor
            .run(Command::SetFillStyle {
                ids: vec![island],
                style: Some(both),
            })
            .is_ok()
    );
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Fill");
    assert!(finish_picked(&harness, "Aged"));
    harness.get_by_label("Mottle scale");
    assert!(harness.query_by_label("Grain amount").is_none());

    harness.get_by_label("Flat").click();
    harness.run();
    assert!(fill_style_of(&harness.state().editor, island).is_flat());
}

/// A style saved with grain or a texture but no mottle (before issue 915) shows Flat, and
/// picking Aged replaces it with the Aged finish, clearing the texture.
#[test]
fn a_grain_or_texture_without_a_mottle_shows_flat_and_aged_replaces_it() {
    let asset: starscript_core::AssetRef = "test-pack/parchment".parse().unwrap();
    let old_styles = [
        starscript_core::FillStyle {
            grain: Some(starscript_core::Grain::DEFAULT),
            ..starscript_core::FillStyle::FLAT
        },
        starscript_core::FillStyle {
            texture: Some(starscript_core::FillTexture::new(asset)),
            ..starscript_core::FillStyle::FLAT
        },
    ];
    for old in old_styles {
        let (mut fixture, _, island) = fixture();
        install_test_pack(&mut fixture.editor, false);
        assert!(
            fixture
                .editor
                .run(Command::SetFillStyle {
                    ids: vec![island],
                    style: Some(old.clone()),
                })
                .is_ok()
        );
        fixture.editor.select(vec![island]);
        let mut harness = harness(fixture);
        open_tab(&mut harness, "Fill");
        assert!(finish_picked(&harness, "Flat"), "{old:?}");
        for label in ["Grain amount", "Texture amount", "Mottle scale"] {
            assert!(harness.query_by_label(label).is_none(), "{label}");
        }
        // Flat is already picked: clicking it leaves the old style as it was.
        harness.get_by_label("Flat").click();
        harness.run();
        assert_eq!(fill_style_of(&harness.state().editor, island), old);

        harness.get_by_label("Aged").click();
        harness.run();
        assert_eq!(
            fill_style_of(&harness.state().editor, island),
            starscript_core::FillStyle::AGED
        );
    }
}

#[test]
fn re_rolling_the_mottle_changes_only_its_seed() {
    let (mut fixture, _, island) = fixture();
    let before = starscript_core::FillStyle {
        grain: Some(starscript_core::Grain::DEFAULT),
        mottle: Some(starscript_core::Mottle::DEFAULT),
        texture: None,
    };
    assert!(
        fixture
            .editor
            .run(Command::SetFillStyle {
                ids: vec![island],
                style: Some(before.clone()),
            })
            .is_ok()
    );
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Fill");
    harness.get_by_label("Re-roll mottle").click();
    harness.run();
    let editor = &harness.state().editor;
    let after = fill_style_of(editor, island);
    assert_eq!(after.grain, before.grain);
    let (old, new) = (before.mottle.unwrap(), after.mottle.unwrap());
    assert_ne!(new.seed, old.seed);
    assert_eq!(
        (new.color, new.scale, new.contrast),
        (old.color, old.scale, old.contrast)
    );
    assert_eq!(editor.undo_label(), Some("Change Mottle"));
}

#[test]
fn the_shore_style_has_glow_and_water_lines_and_an_inked_preset() {
    use starscript_core::{ShoreKind, ShoreStyle};
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    // The default style has neither: their groups are one line each, with a box to turn
    // them on.
    let default = ShoreStyle::landmass_waves();
    assert_eq!(harness.state().editor.map().shore(island), Some(&default));
    for group in ["Outer glow", "Water lines", "Wave marks"] {
        assert!(!is_on(&harness, group), "{group} is off");
    }
    for label in ["Glow width", "Water line length", "Wave mark density"] {
        assert!(
            harness.query_by_label(label).is_none(),
            "{label} is folded away"
        );
    }

    pick_preset(&mut harness, "Inked");
    let editor = &harness.state().editor;
    assert_eq!(
        editor.map().shore(island),
        ShoreStyle::picked(ShoreKind::Landmass, "Inked").as_ref()
    );
    assert_eq!(editor.undo_label(), Some("Change Shore Style"));
    for label in [
        "Glow width",
        "Glow color",
        "Glow opacity",
        "Water line length",
        "Water line spacing",
        "Water line width",
        "Water line taper",
        "Water line variation",
        "Water line seed",
        "Water line color",
        "Water line opacity",
    ] {
        harness.get_by_label(label);
    }

    pick_preset(&mut harness, "Waves");
    assert_eq!(
        harness.state().editor.map().shore(island),
        ShoreStyle::picked(ShoreKind::Landmass, "Waves").as_ref()
    );
}

/// Runs `SetShore` for `id` with `shore`.
fn set_shore(fixture: &mut Fixture, id: Id, shore: Option<starscript_core::ShoreStyle>) {
    assert!(
        fixture
            .editor
            .run(Command::SetShore {
                ids: vec![id],
                shore,
            })
            .is_ok()
    );
}

#[test]
fn only_the_shore_fields_that_override_the_map_default_show_a_reset_arrow() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    // Following the default: no field shows a reset arrow.
    harness.get_by_label("Outline width");
    for label in [
        "Reset Outline width",
        "Reset Ripple count",
        "Reset Shade color",
    ] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }

    let mut own = starscript_core::ShoreStyle::landmass_waves();
    own.outline.width += 2.0;
    set_shore(harness.state_mut(), island, Some(own));
    harness.run();
    // Only the changed field shows one.
    harness.get_by_label("Reset Outline width");
    for label in [
        "Reset Ripple count",
        "Reset Shade color",
        "Reset Outline color",
    ] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }

    // Resetting it leaves the style the same as the default, so it follows the default again.
    click(&mut harness, "Reset Outline width");
    let editor = &harness.state().editor;
    let Some(Node::Object(object)) = editor.map().node(island) else {
        panic!("an Object")
    };
    assert_eq!(object.kind.shore(), None);
    assert_eq!(editor.undo_label(), Some("Change Shore Style"));
    assert!(harness.query_by_label("Reset Outline width").is_none());
}

#[test]
fn a_shore_group_turns_on_with_a_width_and_folds_to_one_line_when_off() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    let shore = |harness: &Harness<'static, Fixture>| {
        harness
            .state()
            .editor
            .map()
            .shore(island)
            .cloned()
            .expect("a Shore style")
    };
    assert!(!is_on(&harness, "Outer glow"));

    click(&mut harness, "Outer glow");
    assert!(is_on(&harness, "Outer glow"));
    assert!(shore(&harness).glow.width > 0.0);
    for label in ["Glow width", "Glow falloff", "Glow color", "Glow opacity"] {
        harness.get_by_label(label);
    }
    assert_eq!(
        harness.state().editor.undo_label(),
        Some("Change Shore Style")
    );
    // The Falloff starts at the fade the glow had before it existed, shown as a percentage.
    assert_eq!(shore(&harness).glow.falloff, 0.25);
    type_into(&mut harness, "25%", "80");
    assert!((shore(&harness).glow.falloff - 0.8).abs() < 1e-9);

    click(&mut harness, "Outer glow");
    assert!(!is_on(&harness, "Outer glow"));
    assert_eq!(shore(&harness).glow.width, 0.0);
    assert!(harness.query_by_label("Glow width").is_none());
    // Every other group kept its settings.
    let mut expected = starscript_core::ShoreStyle::landmass_waves();
    expected.glow.width = 0.0;
    expected.glow.falloff = 0.8;
    assert!(shore(&harness).same_look(&expected));
}

#[test]
fn an_edited_landmass_shore_shows_the_pencil_and_its_reset_goes_back_to_the_preset_last_picked() {
    use starscript_core::{ShoreKind, ShoreStyle};
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    pick_preset(&mut harness, "Inked");
    // Just picked: nothing to go back to.
    assert!(harness.query_by_label("Customized").is_none());
    assert!(harness.query_by_label("Reset Inked").is_none());

    let mut edited = ShoreStyle::picked(ShoreKind::Landmass, "Inked").expect("a preset");
    edited.outline.width += 3.0;
    set_shore(harness.state_mut(), island, Some(edited));
    harness.run();
    // Still ringed, as the preset it came from, with the pencil on it.
    assert!(preset_picked(&harness, "Inked"));
    harness.get_by_label("Customized");

    click(&mut harness, "Reset Inked");
    let editor = &harness.state().editor;
    assert_eq!(
        editor.map().shore(island),
        ShoreStyle::picked(ShoreKind::Landmass, "Inked").as_ref()
    );
    assert_eq!(editor.undo_label(), Some("Change Shore Style"));
    assert!(harness.query_by_label("Customized").is_none());
    assert!(harness.query_by_label("Reset Inked").is_none());
}

#[test]
fn an_edited_landmass_style_saved_as_classic_is_marked_as_changed_from_waves() {
    use starscript_core::{ShoreKind, ShoreStyle};
    let (mut fixture, _, island) = fixture();
    // As a Map saved before issue 916 has it: picked as "Classic", then edited.
    let mut saved = ShoreStyle::landmass_waves();
    saved.preset = Some("Classic".into());
    saved.outline.width += 3.0;
    set_shore(&mut fixture, island, Some(saved));
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    assert!(preset_picked(&harness, "Waves"));
    harness.get_by_label("Customized");
    click(&mut harness, "Reset Waves");
    assert_eq!(
        harness.state().editor.map().shore(island),
        ShoreStyle::picked(ShoreKind::Landmass, "Waves").as_ref()
    );
    assert!(preset_picked(&harness, "Waves"));
}

#[test]
fn a_new_maps_landmasses_are_inked_with_its_thumbnail_ringed() {
    use starscript_core::ShoreStyle;
    let mut editor = Editor::new(Map::new(Canvas::new(
        100,
        100,
        Scale::new(1.0, DistanceUnit::Miles),
    )));
    let group = editor.new_empty_group().expect("a Layer");
    let island = Id::new();
    assert!(
        editor
            .run(Command::CreateLandmass {
                id: island,
                parent: Some(group),
                index: None,
                geometry: square(0.0, 40.0),
                fill: None,
            })
            .is_ok()
    );
    assert_eq!(
        editor.map().shore(island),
        Some(&ShoreStyle::landmass_default())
    );
    editor.select(vec![island]);
    let panel = PropertiesPanel::default();
    let harness = harness(Fixture {
        editor,
        panel,
        show_bounds: false,
    });
    assert!(preset_picked(&harness, "Inked"));
    assert!(!preset_picked(&harness, "Waves"));
    assert!(harness.query_by_label("Custom").is_none());
}

/// Whether the group box named `group` is ticked.
fn is_on(harness: &Harness<'static, Fixture>, group: &str) -> bool {
    harness.get_by_label(group).accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
}

#[test]
fn the_shore_preset_picker_rings_no_preset_when_none_matches() {
    let (mut fixture, _, island) = fixture();
    let mut custom = starscript_core::ShoreStyle::landmass_waves();
    custom.outline.width = 7.0;
    assert!(
        fixture
            .editor
            .run(Command::SetShore {
                ids: vec![island],
                shore: Some(custom),
            })
            .is_ok()
    );
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    // No preset is ringed. The Shore tab has no "Preset" caption to say "Custom".
    for name in ["Waves", "Inked"] {
        assert!(!preset_picked(&harness, name), "{name}");
    }
    pick_preset(&mut harness, "Inked");
    assert_eq!(
        harness.state().editor.map().shore(island),
        starscript_core::ShoreStyle::picked(starscript_core::ShoreKind::Landmass, "Inked").as_ref()
    );
    // The row now rings the preset.
    assert!(preset_picked(&harness, "Inked"));
    assert!(!preset_picked(&harness, "Waves"));
    assert!(harness.query_by_label("Custom").is_none());
}

/// The Shore groups only Landmasses draw (ADR 0016).
const LANDMASS_ONLY_GROUPS: [&str; 2] = ["Water lines", "Wave marks"];

#[test]
fn a_lake_s_shore_tab_offers_only_what_lakes_draw() {
    let (mut fixture, group, island) = fixture();
    let lake = add_lake(&mut fixture, group);
    fixture.editor.select(vec![lake]);
    let mut harness = harness(fixture);
    // A Lake draws an outer glow, the shadow on the land around it (#947).
    for group in ["Outline", "Ripples", "Inner shade", "Outer glow"] {
        harness.get_by_label(group);
    }
    for group in LANDMASS_ONLY_GROUPS {
        assert!(harness.query_by_label(group).is_none(), "{group}");
    }
    // A Landmass still has them.
    harness.state_mut().editor.select(vec![island]);
    harness.run();
    for group in LANDMASS_ONLY_GROUPS {
        harness.get_by_label(group);
    }
}

#[test]
fn a_river_s_shore_offers_no_outer_glow() {
    let (mut fixture, group, _) = fixture();
    let river = Id::new();
    let points = vec![
        starscript_core::RiverPoint::new([0.0, 0.0], 6.0),
        starscript_core::RiverPoint::new([100.0, 0.0], 6.0),
    ];
    assert!(
        fixture
            .editor
            .run(Command::CreateRiver {
                id: river,
                parent: Some(group),
                index: None,
                river: Box::new(starscript_core::River::new(points)),
            })
            .is_ok()
    );
    fixture.editor.select(vec![river]);
    let harness = harness(fixture);
    harness.get_by_label("Ripples");
    // Rivers draw no glow, though they share the Lakes' Shore kind.
    for group in ["Outer glow", "Water lines", "Wave marks"] {
        assert!(harness.query_by_label(group).is_none(), "{group}");
    }
}

#[test]
fn the_default_lake_shore_offers_only_what_lakes_draw() {
    let mut harness = map_harness(parchment_fixture());
    click(&mut harness, "Shores");
    open_customize(&mut harness);
    // Both shores are open: the groups they share show twice, the Landmass-only ones once. A
    // Lake draws an outer glow, so it is shared too (#947).
    for group in ["Outline", "Ripples", "Inner shade", "Outer glow"] {
        assert_eq!(harness.get_all_by_label(group).count(), 2, "{group}");
    }
    for group in LANDMASS_ONLY_GROUPS {
        assert_eq!(harness.get_all_by_label(group).count(), 1, "{group}");
    }
}

#[test]
fn a_lake_has_no_fill_style() {
    let (mut fixture, group, _) = fixture();
    let lake = Id::new();
    assert!(
        fixture
            .editor
            .run(Command::CreateLake {
                id: lake,
                parent: Some(group),
                index: None,
                geometry: square(50.0, 20.0),
                fill: None,
            })
            .is_ok()
    );
    fixture.editor.select(vec![lake]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Fill");
    harness.get_by_label("Fill color");
    for label in ["Flat", "Aged"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
}

#[test]
fn combine_is_disabled_with_one_landmass() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Shore");
    assert!(harness.get_by_label("Union").accesskit_node().is_disabled());
    assert!(
        harness
            .get_by_label("Subtract")
            .accesskit_node()
            .is_disabled()
    );
    assert!(
        harness
            .query_by_label("Subtract removes the top Landmass from the one below it.")
            .is_some()
    );
}

#[test]
fn a_multi_selection_is_summarised_and_can_be_combined() {
    let (mut fixture, group, island) = fixture();
    let other = Id::new();
    assert!(
        fixture
            .editor
            .run(Command::CreateLandmass {
                id: other,
                parent: Some(group),
                index: None,
                geometry: square(10.0, 50.0),
                fill: None,
            })
            .is_ok()
    );
    fixture.editor.select(vec![island, other]);
    let mut harness = harness(fixture);
    // In the title and in the breadcrumb row.
    assert!(harness.query_all_by_label("2 Landmasses").next().is_some());
    assert!(!harness.get_by_label("Union").accesskit_node().is_disabled());

    harness.get_by_label("Union").click();
    harness.run();
    assert_eq!(harness.state().editor.undo_label(), Some("Union"));
}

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
fn a_landmass_keeps_the_properties_title() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    let harness = harness(fixture);
    assert!(harness.query_all_by_label("Label").next().is_none());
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
fn the_land_brush_s_select_mode_fits_the_panel() {
    use crate::editor::LandMode;
    const WIDTH: f32 = theme::metrics::PROPERTIES_PANEL_WIDTH;
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    fixture.editor.active_tool = ToolId::LandBrush;
    fixture.editor.set_land_mode(LandMode::Select);
    let mut harness = Harness::builder()
        .with_size(egui::vec2(WIDTH, 1600.0))
        .build_ui_state(
            |ui, fixture: &mut Fixture| {
                theme::install(&ui.ctx().clone());
                fixture
                    .panel
                    .show(ui, &mut fixture.editor, &mut fixture.show_bounds);
            },
            fixture,
        );
    harness.run();
    // The hint is the widest line here: it wraps rather than pushing the panel wider.
    harness.get_by_label_contains("Drag the box to move this Landmass");
    let clipped: Vec<_> = harness
        .root()
        .children_recursive()
        .filter(|node| node.accesskit_node().bounding_box().is_some())
        .map(|node| node.rect())
        .filter(|rect| rect.right() > WIDTH + 0.5 || rect.left() < -0.5)
        .collect();
    assert!(clipped.is_empty(), "outside the panel: {clipped:?}");
}

#[test]
fn shuffle_variant_in_properties_stays_within_the_variant_group() {
    use starscript_core::asset::{AssetRef, PackLibrary, PackRoots};
    use starscript_render::SpriteStore;
    let roots = PackRoots {
        built_in: std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/core/tests/it/packs"),
        user: None,
    };
    let (library, problems) = PackLibrary::load(&roots);
    assert!(problems.is_empty(), "{problems:?}");
    let (mut fixture, _, _) = fixture();
    fixture
        .editor
        .set_sprites(SpriteStore::new(std::sync::Arc::new(library)));
    fixture.editor.selected_asset = Some("test-pack/mountain-1".parse().unwrap());
    let stamp = fixture
        .editor
        .place_stamp([10.0, 10.0])
        .expect("a Stamp is placed");
    fixture.editor.select(vec![stamp]);
    // Placing picks any Asset of the Variant group.
    let before = fixture.editor.stamp(stamp).expect("a Stamp").asset.clone();
    let (name, variant) = fixture.editor.asset_card(&before);
    assert_eq!(name, "Mountain");
    assert!(variant == "Variant 1 of 2" || variant == "Variant 2 of 2");
    let mut harness = harness(fixture);
    assert!(harness.query_by_label(&variant).is_some());

    // The pick is random and may repeat the same Variant, so click until it changes.
    let group: Vec<AssetRef> = ["test-pack/mountain-1", "test-pack/mountain-2"]
        .iter()
        .map(|s| s.parse().unwrap())
        .collect();
    let mut asset = before.clone();
    for _ in 0..64 {
        harness.get_by_label("Shuffle variant").click();
        harness.run();
        asset = harness
            .state()
            .editor
            .stamp(stamp)
            .expect("a Stamp")
            .asset
            .clone();
        assert!(group.contains(&asset));
        if asset != before {
            break;
        }
    }
    assert_ne!(asset, before);
    assert_eq!(harness.state().editor.undo_label(), Some("Shuffle Variant"));
}

/// The test pack installed in the Editor, optionally flagged `attribution_required`.
#[test]
fn stamp_shows_its_asset_and_scatter_settings_and_select_shows_no_tool_section() {
    let (mut fixture, group, _) = fixture();
    install_test_pack(&mut fixture.editor, false);
    fixture.editor.active_tool = ToolId::Stamp;
    let group_name = crate::layer_tree::node_name(fixture.editor.map(), group);
    let mut harness = harness(fixture);
    // The layer row names the Group new Stamps go into.
    assert!(
        harness
            .query_all_by_label_contains(&group_name)
            .next()
            .is_some()
    );
    for label in [
        "Stamp",
        "Scatter",
        "Randomize",
        "None chosen",
        "Choose Asset",
        "Scale",
        "Size",
        "Tilt jitter",
        "Place on",
        "Direction",
        "Variant",
        "Cycle",
        "Fixed",
        "Density",
        "Spacing",
        "Size jitter",
    ] {
        assert!(
            harness.query_all_by_label(label).next().is_some(),
            "{label}"
        );
    }
    // US spelling, and Direction replaces the random Flip (#1007).
    for label in ["Randomise", "Scatter size", "Flip", "Any"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
    // "Random" is only a Variant mode now.
    assert_eq!(harness.query_all_by_label("Random").count(), 1);
    // Top to bottom: the modes, the Asset card, then the Stamp, Scatter and Randomize groups.
    let top = |label: &str| harness.get_by_label(label).rect().top();
    let erase = harness
        .get_by_role_and_label(egui::accesskit::Role::RadioButton, "Erase")
        .rect()
        .top();
    assert!(erase < top("Choose Asset"));
    assert!(top("Choose Asset") < top("Place on"));
    assert!(top("Place on") < top("Direction"));
    assert!(top("Direction") < top("Density"));
    assert!(top("Density") < top("Tilt jitter"));
    // The picker itself is the Assets section of the sidebar.
    assert!(harness.query_by_label("Tree (test-pack/tree)").is_none());

    // With none chosen the card has an empty thumbnail; choosing one loads its art once.
    assert!(harness.state().panel.stamp_thumb.is_none());
    let tree: starscript_core::AssetRef = "test-pack/tree".parse().unwrap();
    harness.state_mut().editor.selected_asset = Some(tree.clone());
    harness.run();
    let shown = harness.state().panel.stamp_thumb.as_ref();
    assert_eq!(shown.map(|(asset, _)| asset), Some(&tree));

    harness.state_mut().editor.active_tool = ToolId::Select;
    harness.run();
    for label in ["Density", "Choose Asset"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
}

#[test]
fn a_tool_with_settings_hides_the_selection_s_properties() {
    // With the Stamp tool erasing, a selected Landmass's properties stay out of the way.
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    fixture.editor.active_tool = ToolId::Stamp;
    fixture
        .editor
        .set_stamp_mode(crate::editor::StampMode::Erase);
    let mut harness = harness(fixture);
    harness.get_by_label("Size");
    for label in ["Fill", "Shore", "Outline width"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
    // The Water Brush shows its own settings, with no "Brush" heading, and its tabs are for
    // the next Lake: the Landmass has no Fill style, so no "Finish".
    harness.state_mut().editor.active_tool = ToolId::WaterBrush;
    harness.run();
    for label in ["Size", "Lake", "Erase", "River"] {
        assert!(
            harness.query_all_by_label(label).next().is_some(),
            "{label}"
        );
    }
    assert!(harness.query_by_label("Brush").is_none());
    assert!(harness.query_by_label("Finish").is_none());
    // The Select tool shows the selection's, and not the brush's.
    harness.state_mut().editor.active_tool = ToolId::Select;
    harness.run();
    for label in ["Fill", "Shore", "Outline width"] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    assert!(harness.query_by_label("Irregularity").is_none());
}

#[test]
fn the_land_brush_edits_the_landmass_it_paints_into() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    fixture.editor.active_tool = ToolId::LandBrush;
    let mut harness = harness(fixture);
    // The Landmass's name row, then the brush's settings, then the land's tabs, with no
    // preview.
    let name = node_name(harness.state().editor.map(), island);
    let header = harness.get_by_label_contains(&name).rect();
    let size = harness.get_by_label("Irregularity").rect();
    let tabs = harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Fill")
        .rect();
    assert!(header.bottom() <= size.top(), "{header:?} above {size:?}");
    assert!(size.bottom() <= tabs.top(), "{size:?} above {tabs:?}");
    assert!(harness.query_by_label("Land preview").is_none());
    open_tab(&mut harness, "Fill");
    harness.get_by_label("Aged").click();
    harness.run();
    let editor = &harness.state().editor;
    assert!(fill_style_of(editor, island).mottle.is_some());
    assert_eq!(editor.undo_label(), Some("Change Fill Style"));
    // Still painting, with the Landmass still the one a stroke adds to.
    assert_eq!(editor.active_tool, ToolId::LandBrush);
    assert_eq!(editor.land_brush_target(), Some(island));

    open_tab(&mut harness, "Shore");
    harness.get_by_label("Inked").click();
    harness.run();
    let editor = &harness.state().editor;
    assert_eq!(editor.undo_label(), Some("Change Shore Style"));
    assert_eq!(
        editor.map().shore(island).and_then(|s| s.preset.as_deref()),
        Some("Inked")
    );
    // One Undo step each.
    harness.state_mut().editor.undo();
    assert_eq!(
        harness.state().editor.undo_label(),
        Some("Change Fill Style")
    );
}

#[test]
fn the_land_brush_shore_tab_has_roughness_but_not_the_selection_s_actions() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    fixture.editor.active_tool = ToolId::LandBrush;
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Shore");
    harness.get_by_label("Amount");
    for label in ["Union", "Subtract", "Split Apart"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
}

#[test]
fn the_land_brush_with_no_landmass_selected_shows_the_new_landmass_tabs() {
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::LandBrush;
    let harness = harness(fixture);
    harness.get_by_label("Irregularity");
    assert!(harness.query_by_label("Land preview").is_none());
    assert!(
        harness
            .query_by_label_contains("The Landmass you paint into shows here")
            .is_none()
    );
    for label in ["Fill", "Shore"] {
        harness.get_by_role_and_label(egui::accesskit::Role::Button, label);
    }
}

#[test]
fn the_stamp_tool_shows_its_settings_and_asset_whatever_is_selected() {
    let (mut fixture, group, _) = fixture();
    install_test_pack(&mut fixture.editor, false);
    fixture.editor.active_tool = ToolId::Stamp;
    let stamp = add_stamp(&mut fixture, group, 10.0);
    fixture.editor.select(vec![stamp]);
    let harness = harness(fixture);
    for label in ["Choose Asset", "Density", "Tilt jitter"] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    // The selected Stamp's own sections wait for the Select tool.
    for label in ["Transform", "Appearance"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
}

#[test]
fn the_stamp_section_names_the_chosen_asset_and_asks_for_the_assets_section() {
    let (mut fixture, _, _) = fixture();
    install_test_pack(&mut fixture.editor, false);
    fixture.editor.active_tool = ToolId::Stamp;
    fixture.editor.selected_asset = Some("test-pack/tree".parse().unwrap());
    let mut harness = harness(fixture);
    harness.get_by_label("Tree");
    assert!(!harness.state_mut().panel.take_open_assets());
    harness.get_by_label("Choose Asset: Tree").click();
    harness.run();
    assert!(harness.state_mut().panel.take_open_assets());
    assert!(!harness.state_mut().panel.take_open_assets());
}

/// Moves `ids` off the boards.
fn move_off_the_boards(fixture: &mut Fixture, ids: Vec<Id>) {
    fixture
        .editor
        .run(Command::SetMembership {
            ids,
            membership: starscript_core::Membership::OffCanvas,
        })
        .expect("the Objects move off the boards");
}

#[test]
fn an_object_off_the_boards_shows_the_warning_and_no_board_row() {
    let (mut fixture, group, island) = fixture();
    install_test_pack(&mut fixture.editor, false);
    let stamp = add_stamp(&mut fixture, group, 10.0);
    let label = Id::new();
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
        .expect("a Label is made");
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    // On the Canvas: no warning.
    for id in [island, stamp, label] {
        harness.state_mut().editor.select(vec![id]);
        harness.run();
        assert_no_board_row(&harness);
    }
    move_off_the_boards(harness.state_mut(), vec![island, stamp, label]);
    for id in [island, stamp, label] {
        harness.state_mut().editor.select(vec![id]);
        harness.run();
        let warning = harness.get_by_label("Off the boards · Not exported");
        assert_eq!(
            warning.accesskit_node().role(),
            egui::accesskit::Role::Label
        );
        assert!(harness.query_by_label("Board").is_none());
    }
    harness.state_mut().editor.select(vec![island]);
    harness.run();
    open_tab(&mut harness, "Shore");
    harness.get_by_label_contains("Not exported");
    assert!(harness.query_by_label("Board").is_none());
}

#[test]
fn the_warning_counts_the_objects_off_the_boards_in_a_selection() {
    let (mut fixture, group, island) = fixture();
    let lake = add_lake(&mut fixture, group);
    move_off_the_boards(&mut fixture, vec![lake]);
    fixture.editor.select(vec![island, lake]);
    let harness = harness(fixture);
    harness.get_by_label("1 of 2 off the boards · Not exported");
}

#[test]
fn the_land_brush_mode_is_three_icon_buttons_that_set_the_mode() {
    use crate::editor::LandMode;
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::LandBrush;
    let mut harness = harness(fixture);
    assert!(harness.query_by_label("Size").is_some());
    // The old Draw and Behavior sections are gone.
    for label in ["Draw", "Behavior", "Draw mode", "Mode"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }

    harness.get_by_label("Erase").click();
    harness.run();
    assert_eq!(harness.state().editor.land_mode(), LandMode::Erase);
    assert!(harness.state().editor.erase_default);
    harness.get_by_label("Paint Lasso").click();
    harness.run();
    assert_eq!(harness.state().editor.land_mode(), LandMode::PaintLasso);
    assert!(!harness.state().editor.erase_default);
    // The lasso hides the Brush section, as before.
    assert!(harness.query_by_label("Irregularity").is_none());
    harness.get_by_label("Paint").click();
    harness.run();
    assert_eq!(harness.state().editor.land_mode(), LandMode::Paint);
    assert!(harness.query_by_label("Irregularity").is_some());
}

#[test]
fn the_land_brush_has_raise_and_lower_modes_with_their_own_settings() {
    use crate::editor::LandMode;
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::LandBrush;
    let mut harness = harness(fixture);
    assert!(harness.query_by_label("Strength").is_none());
    harness.get_by_label("Raise").click();
    harness.run();
    assert_eq!(harness.state().editor.land_mode(), LandMode::Raise);
    for label in ["Size", "Strength", "Irregularity"] {
        harness.get_by_label(label);
    }
    harness.get_by_label("Lower").click();
    harness.run();
    assert_eq!(harness.state().editor.land_mode(), LandMode::Lower);
    assert!(harness.state().editor.erase_default);
    // Holding the erase modifier gives the other of the two, as the header chip says.
    let editor = &harness.state().editor;
    let chip = |alt| crate::tool_section::tool_header(editor, alt).chip;
    assert_eq!(chip(false), Some(("Lower", true)));
    assert_eq!(chip(true), Some(("Raise", false)));
    harness.get_by_label("Paint").click();
    harness.run();
    assert_eq!(harness.state().editor.land_mode(), LandMode::Paint);
    assert!(harness.query_by_label("Strength").is_none());
}

#[test]
fn the_land_brush_s_select_mode_comes_first_with_its_own_badge_and_hint() {
    use crate::editor::LandMode;
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    fixture.editor.active_tool = ToolId::LandBrush;
    let mut harness = harness(fixture);
    // Select is the first mode button, left of Paint and the other painting modes.
    let left = |label: &str| harness.get_by_label(label).rect().left();
    let order = ["Select", "Paint", "Paint Lasso", "Erase", "Raise", "Lower"].map(left);
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
    // Picking the Land Brush still starts in Paint.
    harness.get_by_label("Mode: Paint");

    harness.get_by_label("Select").click();
    harness.run();
    assert_eq!(harness.state().editor.land_mode(), LandMode::Select);
    harness.get_by_label("Mode: Select");
    harness.get_by_label_contains("Drag the box to move this Landmass");
    assert!(
        harness
            .query_by_label_contains("to get the other mode")
            .is_none()
    );
    // Nothing to paint, so no brush settings.
    assert!(harness.query_by_label("Size").is_none());

    harness.get_by_label("Paint").click();
    harness.run();
    assert_eq!(harness.state().editor.land_mode(), LandMode::Paint);
    harness.get_by_label("Mode: Paint");
    harness.get_by_label("Size");
}

#[test]
fn the_water_brush_has_lake_erase_and_river_and_the_stamp_shows_its_asset_first() {
    use crate::editor::WaterMode;
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::WaterBrush;
    let mut harness = harness(fixture);
    harness.get_by_label("Lake");
    harness.get_by_label("Erase");
    harness.get_by_label("River");
    assert!(harness.query_by_label("Paint Lasso").is_none());
    harness.get_by_label("Erase").click();
    harness.run();
    assert_eq!(harness.state().editor.water_mode(), WaterMode::Erase);
    assert!(harness.state().editor.erase_default);
    // River mode has the River's Width and Bends, and no Lake shape.
    harness.get_by_label("River").click();
    harness.run();
    assert_eq!(harness.state().editor.water_mode(), WaterMode::River);
    assert!(harness.state().editor.drawing_river());
    harness.get_by_label("Width");
    harness.get_by_label("Bends");
    for label in ["Size", "Irregularity", "Detail"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
    // The River tool's old "Shape" section is gone.
    assert!(harness.query_by_label("Shape").is_none());
    harness.get_by_label("Lake").click();
    harness.run();
    assert_eq!(harness.state().editor.water_mode(), WaterMode::Lake);

    // The Stamp tool's Asset card comes first, then Place on in the Stamp group (#1007).
    harness.state_mut().editor.active_tool = ToolId::Stamp;
    harness.run();
    let place = harness.get_by_label("Place on").rect().top();
    let asset = harness.get_by_label("Choose Asset").rect().top();
    assert!(asset < place);
}

#[test]
fn the_land_brush_and_the_lake_brush_s_paint_mode_have_irregularity() {
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::LandBrush;
    let mut harness = harness(fixture);
    assert!(harness.query_by_label("Irregularity").is_some());
    // Only the Water Brush has Detail.
    assert!(harness.query_by_label("Detail").is_none());
    harness.state_mut().editor.active_tool = ToolId::WaterBrush;
    harness.run();
    for label in ["Size", "Irregularity", "Detail"] {
        harness.get_by_label(label);
    }
    // Erasing is round: only Size.
    harness.get_by_label("Erase").click();
    harness.run();
    harness.get_by_label("Size");
    for label in ["Irregularity", "Detail"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
}

#[test]
fn the_lake_brush_s_erase_modifier_shows_only_size() {
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::WaterBrush;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(320.0, 1500.0))
        .build_ui_state(
            |ui, fixture: &mut Fixture| {
                theme::install(&ui.ctx().clone());
                crate::tool_section::tool_sections(ui, &mut fixture.editor, true);
            },
            fixture,
        );
    harness.run();
    harness.get_by_label("Size");
    for label in ["Irregularity", "Detail"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
}

#[test]
fn the_lake_brush_s_irregularity_and_detail_write_its_brush_settings() {
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::WaterBrush;
    {
        let settings = fixture.editor.brush_settings_mut();
        settings.water_irregularity = 0.0;
        settings.water_detail = 1;
    }
    let mut harness = harness(fixture);
    let undo = harness.state().editor.undo_label().map(str::to_owned);
    // A click on the middle of a track sets the value halfway along it.
    harness.get_by_label("Irregularity").click();
    harness.run();
    harness.get_by_label("Detail").click();
    harness.run();
    let settings = &harness.state().editor.map().brush_settings;
    assert!(
        (settings.water_irregularity - 0.5).abs() < 0.02,
        "{}",
        settings.water_irregularity
    );
    assert_eq!(settings.water_detail, 2);
    // Neither is an Undo step (ADR 0020).
    assert_eq!(harness.state().editor.undo_label(), undo.as_deref());
}

#[test]
fn tools_without_settings_have_no_section_and_stamp_erase_has_only_size() {
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::Stamp;
    fixture
        .editor
        .set_stamp_mode(crate::editor::StampMode::Erase);
    let mut harness = harness(fixture);
    assert!(harness.query_by_label("Size").is_some());
    // Erase hides the Asset card and the Stamp, Scatter and Randomize groups.
    for label in [
        "Density",
        "Choose Asset",
        "Scatter",
        "Randomize",
        "Direction",
    ] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
    for tool in [
        ToolId::Select,
        ToolId::Pan,
        ToolId::Label,
        ToolId::ExportRegion,
    ] {
        harness.state_mut().editor.active_tool = tool;
        harness.run();
        // The header names the tool; the body has no section.
        assert!(harness.query_by_label(tool.label()).is_some(), "{tool:?}");
        for section in ["Size", "Density", "Eraser", "Brush"] {
            assert!(
                harness.query_by_label(section).is_none(),
                "{tool:?} {section}"
            );
        }
    }
}

#[test]
fn the_header_names_the_tool_and_a_chip_names_its_mode() {
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::LandBrush;
    let mut harness = harness(fixture);
    harness.get_by_label("Land Brush");
    harness.get_by_label("Mode: Paint");

    // The lasso and the erase default change the chip, as the stroke would change.
    harness.state_mut().editor.draw_mode = crate::editor::DrawMode::Lasso;
    harness.run();
    harness.get_by_label("Mode: Paint Lasso");
    harness.state_mut().editor.erase_default = true;
    harness.run();
    harness.get_by_label("Mode: Erase Lasso");

    // The Water Brush has no lasso: its chip is Lake, Erase or River. The Stamp's chip is
    // where it places.
    harness.state_mut().editor.active_tool = ToolId::WaterBrush;
    harness.run();
    harness.get_by_label("Water Brush");
    harness.get_by_label("Mode: Erase");
    harness.state_mut().editor.erase_default = false;
    harness.run();
    harness.get_by_label("Mode: Lake");
    harness
        .state_mut()
        .editor
        .set_water_mode(crate::editor::WaterMode::River);
    harness.run();
    harness.get_by_label("Mode: River");
    // The Stamp tool's chip is its mode, Stamp or Erase (#1007).
    harness.state_mut().editor.active_tool = ToolId::Stamp;
    harness.run();
    harness.get_by_label("Mode: Stamp");
    harness
        .state_mut()
        .editor
        .set_stamp_mode(crate::editor::StampMode::Erase);
    harness.run();
    harness.get_by_label("Mode: Erase");

    // Pan has no modes, so no chip.
    harness.state_mut().editor.active_tool = ToolId::Pan;
    harness.run();
    harness.get_by_label("Pan");
    assert!(harness.query_by_label_contains("Mode: ").is_none());
}

#[test]
fn sections_do_not_collapse() {
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::Stamp;
    let mut harness = harness(fixture);
    // Clicking a heading changes nothing: the group's rows stay.
    harness.get_by_label("Scatter").click();
    harness.run();
    assert!(harness.query_by_label("Density").is_some());
}

#[test]
fn the_summary_counts_each_kind() {
    let (fixture, group, island) = fixture();
    let map = &fixture.editor.map();
    assert_eq!(selection_summary(map, &[island]), "1 Landmass");
    assert_eq!(
        selection_summary(map, &[island, group]),
        "1 Group + 1 Landmass"
    );
    assert_eq!(selection_summary(map, &[]), "");
}

/// No Object panel has a Board row, and nothing on the Canvas is warned about.
fn assert_no_board_row(harness: &Harness<'static, Fixture>) {
    assert!(harness.query_by_label("Board").is_none());
    assert!(harness.query_by_label_contains("Not exported").is_none());
}

/// Clicks the Shore preset `name` in the preset row.
fn pick_preset(harness: &mut Harness<'static, Fixture>, name: &str) {
    harness
        .get_by_role_and_label(egui::accesskit::Role::RadioButton, name)
        .click();
    harness.run();
}

/// Whether the preset row rings `name` as the preset every selected style matches.
fn preset_picked(harness: &Harness<'static, Fixture>, name: &str) -> bool {
    harness
        .get_by_role_and_label(egui::accesskit::Role::RadioButton, name)
        .accesskit_node()
        .toggled()
        == Some(egui::accesskit::Toggled::True)
}

/// Opens the tab of a Landmass or Lake named `name`.
fn open_tab(harness: &mut Harness<'static, Fixture>, name: &str) {
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, name)
        .click();
    harness.run();
}

fn add_lake(fixture: &mut Fixture, group: Id) -> Id {
    let lake = Id::new();
    assert!(
        fixture
            .editor
            .run(Command::CreateLake {
                id: lake,
                parent: Some(group),
                index: None,
                geometry: square(50.0, 20.0),
                fill: None,
            })
            .is_ok()
    );
    lake
}

#[test]
fn a_landmass_opens_on_the_shore_tab_and_each_tab_holds_its_settings() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    for tab in ["Fill", "Shore"] {
        harness.get_by_role_and_label(egui::accesskit::Role::Button, tab);
    }
    // Shore: Roughness, the Shore style fields and Combine, and nothing from the Fill tab.
    for label in ["Roughness", "Outline width", "Union"] {
        harness.get_by_label(label);
    }
    for label in ["Fill color", "Flat", "Board"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }

    open_tab(&mut harness, "Fill");
    for label in ["Fill color", "Flat", "Aged"] {
        harness.get_by_label(label);
    }
    assert!(harness.query_by_label("Grain").is_none());
    assert!(harness.query_by_label("Outline width").is_none());

    open_tab(&mut harness, "Shore");
    for label in ["Roughness", "Amount", "Combine", "Union"] {
        harness.get_by_label(label);
    }
    assert_no_board_row(&harness);
    assert!(harness.query_by_label("Fill color").is_none());
}

#[test]
fn the_chosen_tab_is_kept_when_another_landmass_or_lake_is_selected() {
    let (mut fixture, group, island) = fixture();
    let lake = add_lake(&mut fixture, group);
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Shore");
    harness.state_mut().editor.select(vec![lake]);
    harness.run();
    harness.get_by_label("Roughness");
    harness.state_mut().editor.select(Vec::new());
    harness.run();
    harness.state_mut().editor.select(vec![island]);
    harness.run();
    harness.get_by_label("Roughness");
    assert!(harness.query_by_label("Fill color").is_none());
}

#[test]
fn a_multi_selection_and_a_river_have_no_tabs() {
    let (mut fixture, group, island) = fixture();
    let lake = add_lake(&mut fixture, group);
    fixture.editor.select(vec![island, lake]);
    let mut harness = harness(fixture);
    for label in ["Roughness", "Shore style", "Combine"] {
        harness.get_by_label(label);
    }
    assert_no_board_row(&harness);
    assert!(harness.query_by_label("Shape").is_none());

    let river = Id::new();
    let points = vec![
        starscript_core::RiverPoint::new([0.0, 0.0], 6.0),
        starscript_core::RiverPoint::new([100.0, 0.0], 6.0),
    ];
    let state = harness.state_mut();
    assert!(
        state
            .editor
            .run(Command::CreateRiver {
                id: river,
                parent: Some(group),
                index: None,
                river: Box::new(starscript_core::River::new(points)),
            })
            .is_ok()
    );
    state.editor.select(vec![river]);
    harness.run();
    for label in ["Appearance", "Shore style"] {
        harness.get_by_label(label);
    }
    assert!(harness.query_by_label("Shape").is_none());
}

/// Whether a button named `name` shows.
fn has_button(harness: &Harness<'static, Fixture>, name: &str) -> bool {
    harness
        .query_by_role_and_label(egui::accesskit::Role::Button, name)
        .is_some()
}

#[test]
fn select_and_the_land_brush_show_the_same_tabs_and_shore_sections_for_one_landmass() {
    let mut shown = Vec::new();
    for tool in [ToolId::Select, ToolId::LandBrush] {
        let (mut fixture, _, island) = fixture();
        fixture.editor.select(vec![island]);
        fixture.editor.active_tool = tool;
        let mut harness = harness(fixture);
        for tab in ["Fill", "Shore"] {
            assert!(has_button(&harness, tab), "{tool:?} {tab}");
        }
        open_tab(&mut harness, "Shore");
        for label in ["Roughness", "Style"] {
            harness.get_by_label(label);
        }
        shown.push(harness.query_by_label("Union").is_some());
    }
    // Combine is the selection's action alone.
    assert_eq!(shown, [true, false]);
}

#[test]
fn the_shore_tab_has_roughness_above_style_and_combine_below_it() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Shore");
    let roughness = harness.get_by_label("Roughness").rect();
    let shore = harness.get_by_label("Style").rect();
    let combine = harness.get_by_label("Combine").rect();
    assert!(roughness.bottom() <= shore.top(), "{roughness:?} {shore:?}");
    assert!(shore.bottom() <= combine.top(), "{shore:?} {combine:?}");
}

#[test]
fn a_lake_s_shore_tab_has_roughness_and_no_combine() {
    let (mut fixture, group, _) = fixture();
    let lake = add_lake(&mut fixture, group);
    fixture.editor.select(vec![lake]);
    let mut harness = harness(fixture);
    assert!(harness.query_by_label("Lock Lake").is_some());
    for tab in ["Fill", "Shore"] {
        assert!(has_button(&harness, tab), "{tab}");
    }
    harness.get_by_label("Outline width");
    open_tab(&mut harness, "Shore");
    for label in ["Roughness", "Amount", "Style"] {
        harness.get_by_label(label);
    }
    assert_no_board_row(&harness);
    for label in ["Combine", "Union", "Subtract", "Split Apart"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
}

#[test]
fn a_multi_selection_and_a_river_have_no_fill_or_shore_tab_buttons() {
    let (mut fixture, group, island) = fixture();
    let lake = add_lake(&mut fixture, group);
    fixture.editor.select(vec![island, lake]);
    let mut harness = harness(fixture);
    for tab in ["Fill", "Shore"] {
        assert!(!has_button(&harness, tab), "multi {tab}");
    }
    let river = Id::new();
    let points = vec![
        starscript_core::RiverPoint::new([0.0, 0.0], 6.0),
        starscript_core::RiverPoint::new([100.0, 0.0], 6.0),
    ];
    let state = harness.state_mut();
    assert!(
        state
            .editor
            .run(Command::CreateRiver {
                id: river,
                parent: Some(group),
                index: None,
                river: Box::new(starscript_core::River::new(points)),
            })
            .is_ok()
    );
    state.editor.select(vec![river]);
    harness.run();
    for tab in ["Fill", "Shore"] {
        assert!(!has_button(&harness, tab), "river {tab}");
    }
}

#[test]
fn the_land_brush_names_its_landmass_above_the_brush_settings() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    fixture.editor.active_tool = ToolId::LandBrush;
    let harness = harness(fixture);
    let name = node_name(harness.state().editor.map(), island);
    let header = harness.get_by_label_contains(&name).rect();
    let irregularity = harness.get_by_label("Irregularity").rect();
    assert!(header.bottom() <= irregularity.top());
    let mode = harness
        .get_by_role_and_label(egui::accesskit::Role::RadioButton, "Raise")
        .rect();
    assert!(header.bottom() <= mode.top(), "{header:?} {mode:?}");
}

#[test]
fn with_nothing_selected_the_land_brush_s_tabs_edit_the_new_landmass_without_history() {
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::LandBrush;
    let mut harness = harness(fixture);
    for tab in ["Fill", "Shore"] {
        assert!(has_button(&harness, tab), "{tab}");
    }
    // No Landmass name row for the draft.
    assert!(
        harness
            .query_by_label_contains("The Landmass you paint into shows here")
            .is_none()
    );
    let revision = harness.state().editor.map().revision();
    let undo_before = harness.state().editor.undo_label().map(str::to_owned);
    assert_eq!(harness.state().editor.new_landmass().roughness, None);

    open_tab(&mut harness, "Shore");
    pick_preset(&mut harness, "Rugged");
    let rough = harness.state().editor.new_landmass().roughness.clone();
    assert_eq!(rough.map(|r| (r.amount, r.scale)), Some((12.0, 18.0)));

    pick_preset(&mut harness, "Inked");
    let editor = &harness.state().editor;
    assert_eq!(
        editor
            .new_landmass()
            .shore
            .as_ref()
            .and_then(|s| s.preset.as_deref()),
        Some("Inked")
    );
    assert_eq!(editor.map().revision(), revision);
    assert_eq!(editor.undo_label().map(str::to_owned), undo_before);
}

/// Opens every closed "Customize <preset>" row on the Map panel, so the fields behind them
/// show (issues 926, 927).
fn open_customize(harness: &mut Harness<'static, Fixture>) {
    for _ in 0..8 {
        let closed = harness
            .query_all(egui_kittest::kittest::by().predicate(|node| {
                node.role() == egui::accesskit::Role::Button
                    && node
                        .label()
                        .is_some_and(|label| label.starts_with("Customize "))
                    && node.toggled() != Some(egui::accesskit::Toggled::True)
            }))
            .next();
        let Some(row) = closed else {
            return;
        };
        row.click();
        harness.run();
    }
}

fn click(harness: &mut Harness<'static, Fixture>, label: &str) {
    harness.get_by_label(label).click();
    harness.run();
}

fn geometry_of(fixture: &Fixture, id: Id) -> String {
    format!("{:?}", fixture.editor.map().node(id))
}

/// Types `text` into the `n`th number box (from the top) that shows `shown`.
fn type_into_nth(harness: &mut Harness<'static, Fixture>, shown: &str, n: usize, text: &str) {
    harness
        .get_all_by_value(shown)
        .nth(n)
        .expect("a box showing that value")
        .click();
    harness.run();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.run();
    harness
        .get_by(|n| n.role() == egui::accesskit::Role::TextInput && n.is_focused())
        .type_text(text);
    harness.key_press(egui::Key::Enter);
    harness.run();
}

#[test]
fn resizing_from_each_anchor_keeps_that_point_fixed_and_moves_no_object() {
    for y in 0..3u8 {
        for x in 0..3u8 {
            let (fixture, _, island) = fixture();
            let before = geometry_of(&fixture, island);
            let mut harness = boards_harness(fixture);
            click(&mut harness, &anchor_name(x, y));
            // The width box is the first showing 100, the height box the second.
            type_into_nth(&mut harness, "100", 0, "90");
            type_into_nth(&mut harness, "100", 0, "110");
            let state = harness.state();
            let canvas = &state.editor.map().canvas();
            assert_eq!((canvas.width, canvas.height), (90, 110));
            let expected = [f64::from(x) * 10.0 / 2.0, f64::from(y) * -10.0 / 2.0];
            assert_eq!(canvas.origin, expected, "anchor {x},{y}");
            assert_eq!(geometry_of(state, island), before);
        }
    }
}

#[test]
fn shrinking_past_objects_and_growing_back_then_undo_and_redo_touch_no_object() {
    let (fixture, _, island) = fixture();
    let before = geometry_of(&fixture, island);
    let mut harness = boards_harness(fixture);
    // Anchor bottom-right: shrinking pulls the left edge past the Landmass at 0..40.
    click(&mut harness, &anchor_name(2, 2));
    type_into_nth(&mut harness, "100", 0, "30");
    let state = harness.state();
    assert_eq!(state.editor.map().canvas().width, 30);
    assert_eq!(state.editor.map().canvas().origin[0], 70.0);
    assert_eq!(geometry_of(state, island), before);
    type_into_nth(&mut harness, "30", 0, "100");
    let state = harness.state();
    assert_eq!(state.editor.map().canvas().width, 100);
    assert_eq!(state.editor.map().canvas().origin[0], 0.0);
    assert_eq!(geometry_of(state, island), before);

    // Each typed size was one undo step, and undo only moves the Canvas.
    harness.state_mut().editor.undo();
    assert_eq!(harness.state().editor.map().canvas().width, 30);
    assert_eq!(geometry_of(harness.state(), island), before);
    harness.state_mut().editor.undo();
    assert_eq!(harness.state().editor.map().canvas().width, 100);
    assert_eq!(geometry_of(harness.state(), island), before);
    for _ in 0..2 {
        harness.state_mut().editor.redo();
        assert_eq!(geometry_of(harness.state(), island), before);
    }
    assert_eq!(harness.state().editor.map().canvas().width, 100);
}

#[test]
fn scrubbing_the_canvas_width_is_one_undo_step_that_holds_the_anchor() {
    let (fixture, _, island) = fixture();
    let before = geometry_of(&fixture, island);
    let mut harness = boards_harness(fixture);
    click(&mut harness, &anchor_name(2, 1));
    let steps = harness.state().editor.history_steps().0.len();
    let start = harness
        .get_by_role_and_label(egui::accesskit::Role::SpinButton, "Canvas width")
        .rect()
        .center();
    harness.event(egui::Event::PointerMoved(start));
    harness.run();
    let button = |pressed| egui::Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    harness.event(button(true));
    harness.run();
    for step in 1..=4 {
        harness.event(egui::Event::PointerMoved(
            start - egui::vec2(step as f32, 0.0),
        ));
        harness.run();
    }
    harness.event(egui::Event::PointerButton {
        pos: start - egui::vec2(4.0, 0.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run();
    // Four points left at ten per point is 40 narrower, with the right edge held still.
    let canvas = harness.state().editor.map().canvas();
    assert_eq!(canvas.width, 60);
    assert_eq!(canvas.origin[0], 40.0);
    assert_eq!(geometry_of(harness.state(), island), before);
    assert_eq!(harness.state().editor.history_steps().0.len(), steps + 1);
    harness.state_mut().editor.undo();
    assert_eq!(harness.state().editor.map().canvas().width, 100);
}

/// Types `text` into the number box that shows `shown`.
fn type_into(harness: &mut Harness<'static, Fixture>, shown: &str, text: &str) {
    harness.get_by_value(shown).click();
    harness.run();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.run();
    harness
        .get_by(|n| n.role() == egui::accesskit::Role::TextInput && n.is_focused())
        .type_text(text);
    harness.key_press(egui::Key::Enter);
    harness.run();
}

fn parchment_fixture() -> Fixture {
    let (mut fixture, _, _) = fixture();
    let mut canvas = fixture.editor.map().canvas().clone();
    canvas.background = look_of("Parchment");
    canvas.template = Some("Parchment".to_owned());
    fixture.editor.map_mut().set_canvas(canvas);
    fixture
}

fn look_of(name: &str) -> starscript_core::Background {
    let templates = MapTemplate::load_all().0;
    let template = templates.iter().find(|t| t.name() == name).unwrap();
    template.background().clone()
}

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

/// A Stamp of the test pack's tree on the fixture's Group, at `x`.
fn add_stamp(fixture: &mut Fixture, group: Id, x: f64) -> Id {
    let id = Id::new();
    let stamp =
        starscript_core::Stamp::new("test-pack/tree".parse().expect("an Asset ref"), [x, 10.0]);
    fixture
        .editor
        .run(Command::CreateStamp {
            id,
            parent: Some(group),
            index: None,
            stamp: Box::new(stamp),
        })
        .expect("a Stamp is made");
    id
}

fn stamp_of(harness: &Harness<'_, Fixture>, id: Id) -> starscript_core::Stamp {
    harness.state().editor.stamp(id).expect("a Stamp").clone()
}

#[test]
fn a_selected_stamp_shows_the_header_transform_and_appearance_only() {
    let (mut fixture, group, _) = fixture();
    install_test_pack(&mut fixture.editor, false);
    let stamp = add_stamp(&mut fixture, group, 10.0);
    fixture.editor.select(vec![stamp]);
    let mut harness = harness(fixture);
    for label in [
        "Tree",
        "Lock Stamp",
        "Shuffle variant",
        "Replace Asset",
        "Transform",
        "X",
        "Y",
        "Scale",
        "Rotation",
        "Flip horizontal",
        "Flip vertical",
        "Appearance",
        "Original",
        "Tint",
        "Fill",
        "Opacity",
    ] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    assert_no_board_row(&harness);
    // The old fields are gone: the lock is an icon and the colors hide until chosen.
    for label in [
        "Locked",
        "Position X",
        "Tint color",
        "Fill color",
        "Own color",
    ] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }

    harness.get_by_label("Lock Stamp").click();
    harness.run();
    assert!(harness.query_by_label("Unlock Stamp").is_some());
    assert_eq!(harness.state().editor.undo_label(), Some("Lock"));

    assert!(!harness.state_mut().panel.take_open_assets());
    harness.get_by_label("Replace Asset").click();
    harness.run();
    assert!(harness.state_mut().panel.take_open_assets());
}

#[test]
fn the_color_control_reveals_the_color_of_the_option_chosen() {
    let (mut fixture, group, _) = fixture();
    let stamp = add_stamp(&mut fixture, group, 10.0);
    fixture.editor.select(vec![stamp]);
    let mut harness = harness(fixture);

    harness.get_by_label("Tint").click();
    harness.run();
    let placed = stamp_of(&harness, stamp);
    assert!(placed.tint.is_some() && placed.fill.is_none());
    assert!(harness.query_by_label("Tint color").is_some());
    assert!(harness.query_by_label("Fill color").is_none());

    harness.get_by_label("Fill").click();
    harness.run();
    let placed = stamp_of(&harness, stamp);
    assert!(placed.tint.is_none() && placed.fill.is_some());
    assert!(harness.query_by_label("Fill color").is_some());
    assert!(harness.query_by_label("Tint color").is_none());

    harness.get_by_label("Original").click();
    harness.run();
    let placed = stamp_of(&harness, stamp);
    assert!(placed.tint.is_none() && placed.fill.is_none());
    assert_eq!(harness.state().editor.undo_label(), Some("Edit Stamp"));
}

#[test]
fn the_flip_buttons_mirror_the_stamp_each_in_one_undo_step() {
    let (mut fixture, group, _) = fixture();
    let stamp = add_stamp(&mut fixture, group, 10.0);
    fixture.editor.select(vec![stamp]);
    let mut harness = harness(fixture);

    harness.get_by_label("Flip horizontal").click();
    harness.run();
    assert!(stamp_of(&harness, stamp).flip);
    harness.get_by_label("Flip horizontal").click();
    harness.run();
    assert!(!stamp_of(&harness, stamp).flip);

    harness.get_by_label("Flip vertical").click();
    harness.run();
    let placed = stamp_of(&harness, stamp);
    assert!(placed.flip);
    assert_eq!(placed.rotation, 180.0);
    harness.state_mut().editor.undo();
    let placed = stamp_of(&harness, stamp);
    assert!(!placed.flip);
    assert_eq!(placed.rotation, 0.0);
}

#[test]
fn several_stamps_share_one_section_with_mixed_fields_and_one_undo_step() {
    let (mut fixture, group, _) = fixture();
    let a = add_stamp(&mut fixture, group, 10.0);
    let b = add_stamp(&mut fixture, group, 30.0);
    fixture.editor.select(vec![a, b]);
    let mut harness = harness(fixture);
    assert!(harness.query_all_by_label("2 Stamps").next().is_some());
    assert!(harness.query_by_label("Lock Stamps").is_some());
    // No Asset card for several Stamps.
    assert!(harness.query_by_label("Replace Asset").is_none());
    // X differs, Y does not.
    let mixed = harness
        .query_all(egui_kittest::kittest::by().value(prop_widgets::MIXED))
        .count();
    assert_eq!(mixed, 1);

    harness.get_by_label("Flip horizontal").click();
    harness.run();
    assert!(stamp_of(&harness, a).flip && stamp_of(&harness, b).flip);
    harness.state_mut().editor.undo();
    assert!(!stamp_of(&harness, a).flip && !stamp_of(&harness, b).flip);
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

fn board_size(harness: &Harness<'static, Fixture>) -> (u32, u32) {
    let canvas = harness.state().editor.map().canvas();
    (canvas.width, canvas.height)
}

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

#[test]
fn the_boards_settings_cover_the_canvas_and_an_art_board() {
    let (fixture, _, _) = fixture();
    let canvas = fixture.editor.map().primary_board();
    let harness = boards_harness(fixture);
    for label in [
        "Name",
        "Size",
        "Scale",
        "Resize from",
        "Position",
        "Background",
    ] {
        assert!(
            harness.query_all_by_label(label).next().is_some(),
            "{label}"
        );
    }
    // The Canvas has no Set as Canvas or Delete, and its name is read-only.
    assert!(harness.query_by_label("Set as Canvas").is_none());
    assert!(harness.query_by_label("Delete").is_none());
    harness.get_by_label("Duplicate");

    let mut fixture = harness.into_state();
    let board = fixture.editor.new_art_board().unwrap();
    fixture.editor.select_board(Some(board));
    let mut harness = boards_harness(fixture);
    assert!(harness.query_by_label("Scale").is_none());
    harness.get_by_label("Set as Canvas");
    harness.get_by_label("Delete").click();
    harness.run();
    harness.get_by_label("Duplicate").click();
    harness.run();
    let requests = harness.state_mut().panel.take_board_requests();
    assert_eq!(
        requests,
        [BoardRequest::Delete(board), BoardRequest::Duplicate(board)]
    );
    assert_ne!(board, canvas);
}

#[test]
fn the_background_color_row_is_in_the_boards_panel_and_a_board_has_no_properties_section() {
    let (mut fixture, _, _) = fixture();
    let board = fixture.editor.new_art_board().unwrap();
    fixture.editor.select_board(Some(board));
    let harness = harness(fixture);
    // Properties no longer shows the selected board's settings.
    for label in ["Size", "Position", "Background", "Set as Canvas"] {
        assert!(harness.query_by_label(label).is_none(), "{label}");
    }
}

const SHORE_FIELDS: [&str; 10] = [
    "Outline width",
    "Outline color",
    "Ripple count",
    "Ripple spacing",
    "Ripple line width",
    "Ripple fade",
    "Ripple line color",
    "Shade width",
    "Shade falloff",
    "Shade color",
];

#[test]
fn the_shores_tab_has_the_preset_row_and_a_pick_sets_the_default_with_its_name() {
    use starscript_core::{ShoreKind, ShoreStyle};
    let mut harness = map_harness(parchment_fixture());
    click(&mut harness, "Shores");
    // The fixture's Landmass default is the look from before issue 860, now called Waves.
    assert!(preset_picked(&harness, "Waves"));
    pick_preset(&mut harness, "Inked");
    let defaults = harness.state().editor.map().defaults().clone();
    // The Map default remembers the pick, so it can say when it was changed since (#927).
    assert_eq!(
        Some(&defaults.shore),
        ShoreStyle::picked(ShoreKind::Landmass, "Inked").as_ref()
    );
    assert!(preset_picked(&harness, "Inked"));
    assert!(harness.query_by_label("Reset to preset").is_none());
    assert!(harness.query_by_label("Reset Inked").is_none());

    // The Lake shore, under it, has its own presets.
    assert!(preset_picked(&harness, "Classic"));
    assert_eq!(
        harness
            .get_all_by_role_and_label(egui::accesskit::Role::RadioButton, "Inked")
            .count(),
        1
    );
    assert_eq!(
        harness
            .state()
            .editor
            .map()
            .defaults()
            .shore_for(ShoreKind::Lake),
        &ShoreStyle::lake_default()
    );
}

#[test]
fn the_shores_tab_shows_roughness_then_both_shores_with_no_switch() {
    let mut harness = map_harness(parchment_fixture());
    click(&mut harness, "Shores");
    // No Landmass | Lake switch: each shore is a section with its own heading.
    for name in ["Landmass", "Lake"] {
        assert!(
            harness
                .query_by_role_and_label(egui::accesskit::Role::Button, name)
                .is_none(),
            "{name}"
        );
    }
    let top = |label: &str| harness.get_by_label(label).rect().top();
    assert!(top("Roughness") < top("Landmass"));
    assert!(top("Landmass") < top("Lake"));
    // No "Preset" caption: the section heading names the row.
    assert!(harness.query_by_label("Preset").is_none());
    // Each section has its own presets and its own Customize row.
    for preset in ["Waves", "Inked", "Classic"] {
        harness.get_by_role_and_label(egui::accesskit::Role::RadioButton, preset);
    }
    assert!(top("Inked") < top("Lake") && top("Lake") < top("Classic"));
    open_customize(&mut harness);
    for label in SHORE_FIELDS {
        assert!(harness.get_all_by_label(label).count() >= 1, "{label}");
    }
}

#[test]
fn the_map_panel_s_lake_shore_offers_an_outer_glow_but_no_landmass_only_groups() {
    let mut harness = map_harness(parchment_fixture());
    click(&mut harness, "Shores");
    open_customize(&mut harness);
    // The Landmass shore and the Lake shore each have an Outer glow (#947).
    assert_eq!(harness.get_all_by_label("Outer glow").count(), 2);
    // Only the Landmass shore has Water lines and Wave marks.
    for group in LANDMASS_ONLY_GROUPS {
        assert_eq!(harness.get_all_by_label(group).count(), 1, "{group}");
    }
}

#[test]
fn each_shore_section_s_presets_change_only_its_own_default() {
    use starscript_core::{ShoreKind, ShoreStyle};
    let mut harness = map_harness(parchment_fixture());
    // A Lake shore of its own, so picking the one Lake preset changes it.
    let own = Command::SetDefaultShore {
        kind: ShoreKind::Lake,
        shore: ShoreStyle::plain(),
    };
    assert!(harness.state_mut().editor.run(own).is_ok());
    harness.run();
    click(&mut harness, "Shores");
    let shore = |harness: &Harness<'_, Fixture>, kind| {
        harness
            .state()
            .editor
            .map()
            .defaults()
            .shore_for(kind)
            .clone()
    };
    let lake = shore(&harness, ShoreKind::Lake);
    pick_preset(&mut harness, "Inked");
    assert_eq!(
        Some(&shore(&harness, ShoreKind::Landmass)),
        ShoreStyle::picked(ShoreKind::Landmass, "Inked").as_ref()
    );
    assert_eq!(shore(&harness, ShoreKind::Lake), lake);
    assert_eq!(
        harness.state().editor.undo_label(),
        Some("Change Default Shore Style")
    );

    let landmass = shore(&harness, ShoreKind::Landmass);
    pick_preset(&mut harness, "Classic");
    assert_eq!(
        Some(&shore(&harness, ShoreKind::Lake)),
        ShoreStyle::picked(ShoreKind::Lake, "Classic").as_ref()
    );
    assert_eq!(shore(&harness, ShoreKind::Landmass), landmass);
    assert_eq!(
        harness.state().editor.undo_label(),
        Some("Change Default Lake Shore Style")
    );
}

#[test]
fn editing_the_lake_shore_leaves_the_landmass_shore_alone() {
    use starscript_core::ShoreKind;
    let mut harness = map_harness(parchment_fixture());
    click(&mut harness, "Shores");
    // Only the Lake shore's fields: its Customize row is named for its preset.
    click(&mut harness, "Customize Classic");
    let before = |harness: &Harness<'_, Fixture>, kind| {
        harness
            .state()
            .editor
            .map()
            .defaults()
            .shore_for(kind)
            .clone()
    };
    let (landmass, lake) = (
        before(&harness, ShoreKind::Landmass),
        before(&harness, ShoreKind::Lake),
    );
    // The Lake shore has no ripples: turn them on, then type a new count.
    assert_eq!(lake.ripples.count, 0);
    click(&mut harness, "Ripples");
    let on = before(&harness, ShoreKind::Lake).ripples.count;
    assert!(on > 0, "turning Ripples on gives them a count");
    type_into_nth(&mut harness, &on.to_string(), 0, "7");
    assert_eq!(before(&harness, ShoreKind::Landmass), landmass);
    assert_eq!(before(&harness, ShoreKind::Lake).ripples.count, 7);
    assert_ne!(before(&harness, ShoreKind::Lake), lake);
    assert_eq!(
        harness.state().editor.undo_label(),
        Some("Change Default Lake Shore Style")
    );
}

#[test]
fn the_shores_tab_lines_up_its_colors_and_pairs_its_numbers_at_every_width() {
    for width in [480.0, 320.0, 240.0, 200.0] {
        let (fixture, _, _) = fixture();
        let mut harness = narrow_harness(fixture, width, |ui, f| {
            let id = egui::Id::unique("map panel tab");
            ui.ctx().data_mut(|d| d.insert_temp(id, 1_usize));
            f.panel.map_panel(ui, &mut f.editor);
        });
        open_customize(&mut harness);
        // Both shores are open; the Landmass shore's fields come first.
        let first = |name: &str| {
            harness
                .get_all_by_label(name)
                .next()
                .expect("a field")
                .rect()
        };
        let lefts: Vec<f32> = ["Outline color", "Ripple line color", "Shade color"]
            .into_iter()
            .map(|name| first(name).left())
            .collect();
        assert!(
            lefts.windows(2).all(|w| (w[0] - w[1]).abs() < 0.5),
            "colors at {width}: {lefts:?}"
        );
        // Count | Spacing and Width | Fade sit side by side, inside the panel.
        for (a, b) in [
            ("Ripple count", "Ripple spacing"),
            ("Ripple line width", "Ripple fade"),
        ] {
            let (a, b) = (first(a), first(b));
            assert!(
                a.right() <= b.left() && (a.top() - b.top()).abs() < 0.5,
                "{a:?} {b:?} at {width}"
            );
            assert!(b.right() <= width, "{b:?} at {width}");
        }
        // The Lake shore section follows the Landmass shore's fields.
        assert!(
            first("Lake").top() > first("Shade color").top(),
            "at {width}"
        );
    }
}

#[test]
fn a_translucent_shore_color_shows_its_opacity_after_the_hex() {
    let mut harness = map_harness(parchment_fixture());
    click(&mut harness, "Shores");
    open_customize(&mut harness);
    // The hex and opacity are painted inside the color field, which reads them as its value.
    let shown: Vec<String> = harness
        .query_all(
            egui_kittest::kittest::by()
                .predicate(|node| node.value().is_some_and(|value| value.starts_with('#'))),
        )
        .filter_map(|node| node.accesskit_node().value())
        .collect();
    // An opaque color is the hex alone; a translucent one adds its percentage.
    assert!(shown.iter().any(|text| text.contains('%')), "{shown:?}");
    assert!(shown.iter().any(|text| !text.contains('%')), "{shown:?}");
}

#[test]
fn the_chain_is_off_at_first_and_keeps_the_aspect_ratio_once_on() {
    let (mut fixture, _, _) = fixture();
    fixture
        .editor
        .run(Command::ResizeCanvas {
            origin: [0.0, 0.0],
            width: 200,
            height: 100,
        })
        .unwrap();
    let mut harness = boards_harness(fixture);
    assert!(harness.query_by_label("Unlink width and height").is_none());

    // Off: the two fields are independent.
    type_into(&mut harness, "200", "300");
    assert_eq!(board_size(&harness), (300, 100));

    // On: the ratio is the one at this moment (3 : 1), so a new width sets the height.
    click(&mut harness, "Keep aspect ratio");
    harness.get_by_label("Unlink width and height");
    type_into(&mut harness, "300", "600");
    assert_eq!(board_size(&harness), (600, 200));
    assert_eq!(harness.state().editor.undo_label(), Some("Resize Canvas"));

    // The height changes the width the same way, and one Undo step puts both back.
    type_into(&mut harness, "200", "100");
    assert_eq!(board_size(&harness), (300, 100));
    harness.state_mut().editor.undo();
    assert_eq!(board_size(&harness), (600, 200));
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

#[test]
fn properties_follow_the_select_tool_and_its_selection() {
    let (mut fixture, group, island) = fixture();
    fixture.editor.active_tool = ToolId::Select;
    fixture.editor.select(vec![island]);
    let name = crate::layer_tree::node_name(fixture.editor.map(), island);
    let group_name = crate::layer_tree::node_name(fixture.editor.map(), group);
    let mut harness = harness(fixture);
    assert!(harness.query_all_by_label(&name).next().is_some());
    harness.get_by_label("Outline width");

    // Picking the Group in the Layers panel changes the title.
    harness.state_mut().editor.select(vec![group]);
    harness.run();
    assert!(harness.query_all_by_label(&group_name).next().is_some());
    harness.state_mut().editor.select(vec![island]);
    harness.run();

    // Other tools hide the selection's properties and title, and keep the selection.
    // The Land Brush shows the Landmass it paints into (issue 756), and the Water Brush the
    // Fill and Shore tabs of the next Lake (#1005), so they are not here.
    for tool in [ToolId::Stamp, ToolId::Pan, ToolId::Label] {
        harness.state_mut().editor.active_tool = tool;
        harness.run();
        assert!(harness.query_by_label(&name).is_none(), "{tool:?}");
        assert!(
            harness.query_by_label("Outline width").is_none(),
            "{tool:?}"
        );
        assert_eq!(harness.state().editor.selection(), [island], "{tool:?}");
    }

    // Back to Select: the same selection and properties.
    harness.state_mut().editor.active_tool = ToolId::Select;
    harness.run();
    assert!(harness.query_all_by_label(&name).next().is_some());
    harness.get_by_label("Outline width");
}

/// Widgets of `harness` that reach outside a panel `width` wide.
fn outside(harness: &Harness<'_, Fixture>, width: f32) -> Vec<egui::Rect> {
    harness
        .root()
        .children_recursive()
        .filter(|node| node.accesskit_node().bounding_box().is_some())
        .map(|node| node.rect())
        .filter(|rect| rect.right() > width + 0.5 || rect.left() < -0.5)
        .collect()
}

/// Every state of the Properties panel, as a name and the way to set it up.
#[allow(clippy::type_complexity, reason = "a list of named set-ups")]
fn properties_states() -> Vec<(&'static str, fn(&mut Fixture, Id, Id, Id))> {
    vec![
        ("nothing selected", |_, _, _, _| {}),
        ("a Landmass", |f, _, island, _| {
            f.editor.select(vec![island])
        }),
        ("a Lake", |f, _, _, lake| f.editor.select(vec![lake])),
        ("a Landmass and a Lake", |f, _, island, lake| {
            f.editor.select(vec![island, lake]);
        }),
        ("the Land brush", |f, _, _, _| {
            f.editor.active_tool = ToolId::LandBrush;
        }),
        ("the Land brush on a Landmass", |f, _, island, _| {
            f.editor.select(vec![island]);
            f.editor.active_tool = ToolId::LandBrush;
        }),
        ("the Water brush", |f, _, _, _| {
            f.editor.active_tool = ToolId::WaterBrush;
        }),
        ("the Water brush on a Lake", |f, _, _, lake| {
            f.editor.select(vec![lake]);
            f.editor.active_tool = ToolId::WaterBrush;
        }),
        ("the Water brush erasing", |f, _, _, _| {
            f.editor.active_tool = ToolId::WaterBrush;
            f.editor.set_water_mode(crate::editor::WaterMode::Erase);
        }),
        ("the Water brush drawing Rivers", |f, _, _, _| {
            f.editor.active_tool = ToolId::WaterBrush;
            f.editor.set_water_mode(crate::editor::WaterMode::River);
        }),
        ("the Stamp tool", |f, _, _, _| {
            install_test_pack(&mut f.editor, false);
            f.editor.active_tool = ToolId::Stamp;
        }),
        ("the Stamp tool erasing", |f, _, _, _| {
            f.editor.active_tool = ToolId::Stamp;
            f.editor.set_stamp_mode(crate::editor::StampMode::Erase);
        }),
        ("a River", |f, group, _, _| {
            let id = Id::new();
            let river = starscript_core::River::new(vec![
                starscript_core::RiverPoint::new([0.0, 0.0], 6.0),
                starscript_core::RiverPoint::new([100.0, 0.0], 6.0),
                starscript_core::RiverPoint::new([100.0, 100.0], 12.0),
            ]);
            f.editor
                .run(Command::CreateRiver {
                    id,
                    parent: Some(group),
                    index: None,
                    river: Box::new(river),
                })
                .unwrap();
            f.editor.select(vec![id]);
        }),
        ("a Stamp", |f, group, _, _| {
            install_test_pack(&mut f.editor, false);
            let id = Id::new();
            f.editor
                .run(Command::CreateStamp {
                    id,
                    parent: Some(group),
                    index: None,
                    stamp: Box::new(starscript_core::Stamp::default()),
                })
                .unwrap();
            f.editor.select(vec![id]);
        }),
        ("two Stamps", |f, group, _, _| {
            install_test_pack(&mut f.editor, false);
            let ids = [Id::new(), Id::new()];
            for id in ids {
                f.editor
                    .run(Command::CreateStamp {
                        id,
                        parent: Some(group),
                        index: None,
                        stamp: Box::new(starscript_core::Stamp::default()),
                    })
                    .unwrap();
            }
            f.editor.select(ids.to_vec());
        }),
    ]
}

/// A harness `width` wide and tall enough not to scroll, that draws with `show`.
fn narrow_harness(
    fixture: Fixture,
    width: f32,
    mut show: impl FnMut(&mut egui::Ui, &mut Fixture) + 'static,
) -> Harness<'static, Fixture> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(width, 1600.0))
        .build_ui_state(
            move |ui, fixture: &mut Fixture| {
                theme::install(&ui.ctx().clone());
                show(ui, fixture);
            },
            fixture,
        );
    harness.run();
    harness
}

/// The Properties panel is a fixed 288 pt (`PROPERTIES_PANEL_WIDTH`, issue 941).
#[test]
fn no_properties_state_reaches_outside_the_panel() {
    let sizes = [crate::theme::metrics::PROPERTIES_PANEL_WIDTH]
        .into_iter()
        .flat_map(|width| (0..3_usize).map(move |tab| (width, tab)));
    for (width, tab) in sizes {
        for (name, setup) in properties_states() {
            let (mut fixture, group, island) = fixture();
            let lake = Id::new();
            fixture
                .editor
                .run(Command::CreateLake {
                    id: lake,
                    parent: Some(group),
                    index: None,
                    geometry: square(50.0, 10.0),
                    fill: None,
                })
                .unwrap();
            setup(&mut fixture, group, island, lake);
            // A Landmass or Lake on each of its tabs.
            let harness = narrow_harness(fixture, width, move |ui, f| {
                ui.ctx().data_mut(|d| d.insert_temp(object_tab_id(), tab));
                f.panel.show(ui, &mut f.editor, &mut f.show_bounds);
            });
            let out = outside(&harness, width);
            assert!(out.is_empty(), "{name} on tab {tab} at {width}: {out:?}");
        }
    }
}

/// The Map section shares the sidebar column, a fixed 288 pt (`SIDEBAR_WIDTH`, issue 941).
#[test]
fn the_map_panel_tabs_fit_the_sidebar() {
    for width in [crate::theme::metrics::SIDEBAR_WIDTH] {
        for tab in 0..2_usize {
            let (fixture, _, _) = fixture();
            let harness = narrow_harness(fixture, width, move |ui, f| {
                let id = egui::Id::unique("map panel tab");
                ui.ctx().data_mut(|d| d.insert_temp(id, tab));
                f.panel.map_panel(ui, &mut f.editor);
            });
            let out = outside(&harness, width);
            assert!(out.is_empty(), "tab {tab} at {width}: {out:?}");
        }
    }
}

#[test]
fn clicking_the_finish_already_picked_changes_nothing() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Fill");
    let before = harness.state().editor.undo_label().map(str::to_owned);
    harness.get_by_label("Flat").click();
    harness.run();
    assert_eq!(
        harness.state().editor.undo_label().map(str::to_owned),
        before
    );
    assert!(fill_style_of(&harness.state().editor, island).is_flat());
}

/// A Map default from before issue 915 with a texture shows Flat; a Landmass's override drops
/// the texture, and going back to the Map default brings it back.
#[test]
fn a_landmass_override_drops_an_old_map_default_texture_until_reset() {
    let (mut fixture, _, island) = fixture();
    install_test_pack(&mut fixture.editor, false);
    let asset: starscript_core::AssetRef = "test-pack/parchment".parse().unwrap();
    let textured = starscript_core::FillStyle {
        texture: Some(starscript_core::FillTexture::new(asset)),
        ..starscript_core::FillStyle::FLAT
    };
    assert!(
        fixture
            .editor
            .run(Command::SetDefaultFillStyle {
                style: textured.clone()
            })
            .is_ok()
    );
    fixture.editor.select(vec![island]);
    let mut harness = harness(fixture);
    open_tab(&mut harness, "Fill");
    assert!(finish_picked(&harness, "Flat"));
    assert!(harness.query_by_label("Texture amount").is_none());
    assert!(harness.query_by_label("Use Map default").is_none());

    harness.get_by_label("Aged").click();
    harness.run();
    let own = fill_style_of(&harness.state().editor, island);
    assert!(own.mottle.is_some());
    assert_eq!(own.texture, None);
    assert_eq!(harness.state().editor.map().defaults().fill_style, textured);

    harness.get_by_label("Use Map default").click();
    harness.run();
    assert_eq!(fill_style_of(&harness.state().editor, island), textured);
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

/// A new Map made from the Parchment template, with its own defaults (Aged fill, Inked shore,
/// Smooth roughness), on the Map panel.
fn new_map_harness() -> Harness<'static, Fixture> {
    let mut editor = Editor::new(Map::new(Canvas::new(
        100,
        100,
        Scale::new(1.0, DistanceUnit::Miles),
    )));
    let mut canvas = editor.map().canvas().clone();
    let seed = canvas.background.texture.seed;
    canvas.background = look_of("Parchment");
    canvas.background.texture.seed = seed;
    canvas.template = Some("Parchment".to_owned());
    editor.map_mut().set_canvas(canvas);
    let panel = PropertiesPanel::default();
    map_harness(Fixture {
        editor,
        panel,
        show_bounds: false,
    })
}

/// Whether the "Customize <preset>" row named `label` is open.
fn customize_open(harness: &Harness<'static, Fixture>, label: &str) -> bool {
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, label)
        .accesskit_node()
        .toggled()
        == Some(egui::accesskit::Toggled::True)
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

/// The color the Properties header's icon was painted in last frame: the leftmost textured
/// mesh on the header's row, which the mode chip `chip` sits on.
fn header_icon_tint(harness: &Harness<'_, Fixture>, chip: &str) -> egui::Color32 {
    let row = harness.get_by_label(chip).rect();
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::Mesh(mesh)
                if mesh.texture_id != egui::TextureId::default() && !mesh.vertices.is_empty() =>
            {
                let bounds = mesh.calc_bounds();
                (bounds.center().y >= row.top() && bounds.center().y <= row.bottom())
                    .then_some((bounds.left(), mesh.vertices[0].color))
            }
            _ => None,
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, color)| color)
        .expect("the header icon")
}

#[test]
fn the_header_icon_is_not_tinted_by_the_mode() {
    // Erase is said by the red chip alone; the Land Brush icon keeps its plain color.
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::LandBrush;
    let mut harness = harness(fixture);
    let paint = header_icon_tint(&harness, "Mode: Paint");
    harness
        .state_mut()
        .editor
        .set_land_mode(crate::editor::LandMode::Erase);
    harness.run();
    let erase = header_icon_tint(&harness, "Mode: Erase");
    let palette = theme::palette(&harness.ctx);
    assert_eq!(paint, palette.text_primary);
    assert_eq!(erase, palette.text_primary);
}

/// The full-width rules painted last frame: horizontal `border_subtle` lines at least 200 pt
/// long, by their Y.
fn panel_rules(harness: &Harness<'_, Fixture>) -> Vec<f32> {
    let line = theme::palette(&harness.ctx).border_subtle;
    let mut ys: Vec<f32> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::LineSegment { points, stroke }
                if stroke.color == line
                    && points[0].y == points[1].y
                    && (points[1].x - points[0].x).abs() >= 200.0 =>
            {
                Some(points[0].y)
            }
            _ => None,
        })
        .collect();
    ys.sort_by(f32::total_cmp);
    ys.dedup();
    ys
}

/// Whether a text painted last frame reads exactly `text`.
fn painted_text(harness: &Harness<'_, Fixture>, text: &str) -> bool {
    harness.output().shapes.iter().any(|clipped| {
        matches!(&clipped.shape, egui::epaint::Shape::Text(shape) if shape.galley.text() == text)
    })
}

#[test]
fn the_land_brush_panel_has_three_rules_in_every_mode_and_on_both_tabs() {
    // Three sections: the Selected Layer, the modes and brush settings, then the Fill / Shore
    // tabs and their contents. The only rules are under the header and between the sections.
    use crate::editor::LandMode;
    let (mut fixture, _, island) = fixture();
    fixture.editor.active_tool = ToolId::LandBrush;
    let mut harness = harness(fixture);
    for target in [false, true] {
        let selection = if target { vec![island] } else { Vec::new() };
        harness.state_mut().editor.select(selection);
        for mode in [
            LandMode::Paint,
            LandMode::PaintLasso,
            LandMode::Erase,
            LandMode::Raise,
            LandMode::Lower,
        ] {
            harness.state_mut().editor.set_land_mode(mode);
            harness.run();
            for tab in ["Fill", "Shore"] {
                open_tab(&mut harness, tab);
                let rules = panel_rules(&harness);
                assert_eq!(
                    rules.len(),
                    3,
                    "{mode:?} on {tab} (target {target}): {rules:?}"
                );
                assert!(harness.query_by_label("Brush").is_none(), "{mode:?}");
            }
        }
    }
}

#[test]
fn the_land_brush_fill_color_is_inside_the_customize_row() {
    let (mut fixture, _, _) = fixture();
    fixture.editor.active_tool = ToolId::LandBrush;
    let mut harness = closed_harness(fixture);
    open_tab(&mut harness, "Fill");
    // Closed: the finishes and the Customize row, and no Color.
    harness.get_by_label("Flat");
    assert!(harness.query_by_label("Fill color").is_none());
    assert!(!painted_text(&harness, "Color"));

    harness.get_by_label("Customize Flat").click();
    harness.run();
    harness.get_by_label("Fill color");
    assert!(painted_text(&harness, "Color"));
    assert!(!painted_text(&harness, "Colour"));
    // A Flat fill's Customize holds only the Color.
    assert!(
        harness
            .query_by_label("A flat fill has no settings.")
            .is_none()
    );

    // An Aged fill's Customize starts with the Color, above the finish's own settings.
    harness.get_by_label("Aged").click();
    harness.run();
    if harness.query_by_label("Mottle scale").is_none() {
        harness.get_by_label("Customize Aged").click();
        harness.run();
    }
    let color = harness.get_by_label("Fill color").rect();
    let scale = harness.get_by_label("Mottle scale").rect();
    assert!(color.bottom() <= scale.top(), "{color:?} above {scale:?}");
}

/// The Properties panel as the window shows it: in a 288 pt right-hand panel with the sidebar
/// frame and its rules' edges. The state carries the panel's rect, drawn last frame.
fn docked_harness(fixture: Fixture) -> Harness<'static, (Fixture, egui::Rect)> {
    const WIDTH: f32 = theme::metrics::PROPERTIES_PANEL_WIDTH;
    let mut harness = Harness::builder()
        .with_size(egui::vec2(WIDTH + 200.0, 1500.0))
        .build_ui_state(
            |ui, (fixture, panel): &mut (Fixture, egui::Rect)| {
                theme::install(&ui.ctx().clone());
                let shown = egui::Panel::right("properties")
                    .frame(theme::side_panel_frame(ui.style()))
                    .resizable(false)
                    .exact_size(WIDTH)
                    .show(ui, |ui| {
                        let edges = ui.clip_rect().x_range();
                        theme::panel_scope(ui, edges, |ui| {
                            fixture
                                .panel
                                .show(ui, &mut fixture.editor, &mut fixture.show_bounds);
                        });
                    });
                *panel = shown.response.rect;
            },
            (fixture, egui::Rect::NOTHING),
        );
    harness.run();
    harness.run();
    harness
}

/// The horizontal rules painted last frame that span the whole of `panel`.
fn rules_across(harness: &Harness<'_, (Fixture, egui::Rect)>, panel: egui::Rect) -> Vec<f32> {
    let line = theme::palette(&harness.ctx).border_subtle;
    let mut ys: Vec<f32> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::LineSegment { points, stroke }
                if stroke.color == line
                    && points[0].y == points[1].y
                    && (points[0].x - panel.left()).abs() < 0.5
                    && (points[1].x - panel.right()).abs() < 0.5 =>
            {
                Some(points[0].y)
            }
            _ => None,
        })
        .collect();
    ys.sort_by(f32::total_cmp);
    ys.dedup();
    ys
}

/// The left edge of the text painted last frame that reads exactly `text`.
fn painted_left(harness: &Harness<'_, (Fixture, egui::Rect)>, text: &str) -> Option<f32> {
    harness
        .output()
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::Text(shape) if shape.galley.text() == text => Some(shape.pos.x),
            _ => None,
        })
}

/// The width of the divider egui keeps at a side panel's inner edge.
const DIVIDER: f32 = 1.0;

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.75
}

#[test]
fn every_land_brush_row_starts_and_ends_at_the_panel_inset() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    fixture.editor.active_tool = ToolId::LandBrush;
    let mut harness = docked_harness(fixture);
    for tab in ["Fill", "Shore"] {
        harness
            .get_by_role_and_label(egui::accesskit::Role::Button, tab)
            .click();
        harness.run();
        let panel = harness.state().1;
        // egui keeps the panel's 1 pt divider at its inner (left) edge; the inset starts after it.
        let (left, right) = (
            panel.left() + DIVIDER + theme::PANEL_INSET_X,
            panel.right() - theme::PANEL_INSET_X,
        );
        let rect = |label: &str| harness.get_by_label_contains(label).rect();
        // The header: the icon at the inset, then 6 pt to the title; the chip ends at the inset.
        let title = harness.get_by_label("Land Brush").rect();
        assert!(near(title.left(), left + 16.0 + 6.0), "title {title:?}");
        assert!(near(rect("Mode: ").right(), right), "chip");
        // Rows that start at the inset.
        let name = rect("Group 001 › ");
        assert!(near(name.left(), left), "name row {name:?}");
        let opacity = harness.get_by_label("Opacity").rect();
        assert!(near(opacity.left(), left), "Opacity {opacity:?}");
        // A slider's label is painted at its row's left edge.
        for label in ["Size", "Irregularity"] {
            let x = painted_left(&harness, label).expect(label);
            assert!(near(x, left), "{label}: {x}");
        }
        let select = harness
            .get_by_role_and_label(egui::accesskit::Role::RadioButton, "Select")
            .rect();
        assert!(near(select.left(), left), "mode buttons {select:?}");
        let hint = rect("Hold ");
        assert!(near(hint.left(), left), "hint {hint:?}");
        // Rows that fill the width end at the inset too.
        let fill = harness
            .get_by_role_and_label(egui::accesskit::Role::Button, "Fill")
            .rect();
        let shore = harness
            .get_by_role_and_label(egui::accesskit::Role::Button, "Shore")
            .rect();
        // Each tab sits 3 pt inside the track.
        assert!(near(fill.left(), left + 3.0), "tabs {fill:?}");
        assert!(near(shore.right(), right - 3.0), "tabs {shore:?}");
        let bounds = rect("Show bounds of the selected Layer");
        assert!(near(bounds.right(), right), "Layer actions {bounds:?}");
        let heading = if tab == "Fill" { "Finish" } else { "Roughness" };
        let heading_rect = harness
            .get_by_role_and_label(egui::accesskit::Role::Label, heading)
            .rect();
        assert!(
            near(heading_rect.left(), left),
            "{heading} {heading_rect:?}"
        );
        let customize: Vec<egui::Rect> = harness
            .query_all_by_label_contains("Customize ")
            .map(|node| node.rect())
            .collect();
        assert!(!customize.is_empty(), "a Customize row on {tab}");
        for row in customize {
            assert!(near(row.left(), left), "customize {row:?}");
            assert!(row.right() <= right + 0.5, "customize {row:?}");
        }
        if tab == "Fill" {
            // The first finish thumbnail.
            let flat = harness.get_by_label("Flat").rect();
            assert!(near(flat.left(), left), "thumbnail {flat:?}");
        }
        // Nothing runs past the panel's fixed width.
        assert!(near(harness.state().1.width(), 288.0));
    }
}

#[test]
fn each_land_brush_section_is_padded_12_pt_above_and_below() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    fixture.editor.active_tool = ToolId::LandBrush;
    let harness = docked_harness(fixture);
    let panel = harness.state().1;
    let rules = rules_across(&harness, panel);
    // Under the header, under the Selected Layer section, under the mode section.
    assert_eq!(rules.len(), 3, "{rules:?}");
    let pad = theme::SPACING[4];
    let name = harness.get_by_label_contains("Group 001 › ").rect();
    assert!(near(name.top(), rules[0] + pad), "{name:?} {rules:?}");
    let bounds = harness
        .get_by_label("Show bounds of the selected Layer")
        .rect();
    assert!(
        near(bounds.bottom(), rules[1] - pad),
        "{bounds:?} {rules:?}"
    );
    let select = harness
        .get_by_role_and_label(egui::accesskit::Role::RadioButton, "Select")
        .rect();
    assert!(near(select.top(), rules[1] + pad), "{select:?} {rules:?}");
    let last = harness.get_by_label("Irregularity").rect();
    assert!(near(last.bottom(), rules[2] - pad), "{last:?} {rules:?}");
    let fill = harness
        .get_by_role_and_label(egui::accesskit::Role::Button, "Fill")
        .rect();
    // The tab sits 3 pt inside its track, which starts 12 pt under the rule.
    assert!(near(fill.top(), rules[2] + pad + 3.0), "{fill:?} {rules:?}");
}

#[test]
fn a_long_group_and_object_name_truncate_inside_the_land_brush_panel() {
    let (mut fixture, group, island) = fixture();
    for command in [
        Command::RenameGroup {
            id: group,
            name: "The Northern Reaches of the Shattered Coast".into(),
        },
        Command::RenameObject {
            id: island,
            name: "The Very Long Isle of Fen and Its Many Marshes".into(),
        },
    ] {
        assert!(fixture.editor.run(command).is_ok());
    }
    fixture.editor.select(vec![island]);
    fixture.editor.active_tool = ToolId::LandBrush;
    let harness = docked_harness(fixture);
    let panel = harness.state().1;
    let right = panel.right() - theme::PANEL_INSET_X;
    let row = harness.get_by_label_contains("The Very Long Isle").rect();
    assert!(row.right() <= right + 0.5, "{row:?}");
    // Both names are cut short, and every painted piece of the row stays inside the inset.
    let pieces: Vec<egui::Rect> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::Text(text)
                if (text.pos.y - row.top()).abs() < NAME_ROW_SLACK && text.galley.elided =>
            {
                Some(text.visual_bounding_rect())
            }
            _ => None,
        })
        .collect();
    assert_eq!(pieces.len(), 2, "both names truncate: {pieces:?}");
    for piece in pieces {
        assert!(piece.right() <= right + 0.5, "{piece:?}");
    }
    for label in ["Lock", "Pin to Canvas", "Show bounds of the selected Layer"] {
        let button = harness.get_by_label(label).rect();
        assert!(button.right() <= right + 0.5, "{label} {button:?}");
    }
    assert!(near(panel.width(), 288.0));
}

/// How far a painted piece of the name row may sit from the row's top.
const NAME_ROW_SLACK: f32 = 12.0;

#[test]
fn a_nested_landmass_names_only_its_parent_group_after_an_ellipsis() {
    let (mut fixture, group, island) = fixture();
    let outer = Id::new();
    assert!(
        fixture
            .editor
            .run(Command::CreateGroup {
                id: outer,
                ids: vec![group],
                name: "World".into(),
            })
            .is_ok()
    );
    fixture.editor.select(vec![island]);
    fixture.editor.active_tool = ToolId::LandBrush;
    let harness = docked_harness(fixture);
    let name = node_name(harness.state().0.editor.map(), island);
    harness.get_by_label(&format!("… › Group 001 › {name}"));
    assert!(harness.query_by_label_contains("World").is_none());
}

#[test]
fn the_land_brush_layer_actions_act_on_its_landmass_like_the_layers_panel() {
    let (mut fixture, _, island) = fixture();
    fixture.editor.select(vec![island]);
    fixture.editor.active_tool = ToolId::LandBrush;
    let mut harness = docked_harness(fixture);
    let disabled = |harness: &Harness<'_, (Fixture, egui::Rect)>, label: &str| {
        harness
            .get_by_label_contains(label)
            .accesskit_node()
            .is_disabled()
    };
    // Opacity and Hide work on the Landmass too (#1003).
    assert!(!disabled(&harness, "Opacity"));
    assert!(!disabled(&harness, "Hide"));
    let object = |harness: &Harness<'_, (Fixture, egui::Rect)>| match harness
        .state()
        .0
        .editor
        .map()
        .node(island)
    {
        Some(Node::Object(object)) => (object.locked, object.move_locked),
        _ => panic!("the Landmass"),
    };

    let steps = harness.state().0.editor.history_steps().1;
    harness.get_by_label("Pin to Canvas").click();
    harness.run();
    assert_eq!(object(&harness), (false, true));
    // One Undo step, as in the Layers panel.
    assert_eq!(harness.state().0.editor.history_steps().1, steps + 1);
    harness.get_by_label("Unpin from Canvas").click();
    harness.run();
    assert_eq!(object(&harness), (false, false));

    harness.get_by_label("Lock").click();
    harness.run();
    assert_eq!(object(&harness), (true, false));
    // A lock disables Pin.
    assert!(disabled(&harness, "Pin to Canvas"));
    harness.get_by_label("Unlock").click();
    harness.run();
    assert_eq!(object(&harness), (false, false));

    assert!(!harness.state().0.show_bounds);
    harness
        .get_by_label("Show bounds of the selected Layer")
        .click();
    harness.run();
    assert!(harness.state().0.show_bounds);

    harness.get_by_label("Hide").click();
    harness.run();
    let hidden = |harness: &Harness<'_, (Fixture, egui::Rect)>| matches!(harness.state().0.editor.map().node(island), Some(Node::Object(o)) if !o.visible);
    assert!(hidden(&harness));
    harness.state_mut().0.editor.undo();
    harness.run();
    assert!(!hidden(&harness));

    let steps = harness.state().0.editor.history_steps().1;
    let from = harness.get_by_label("Opacity").rect().center();
    harness.drag_at(from);
    harness.run();
    for step in 1..=4 {
        harness.hover_at(from - egui::vec2(step as f32 * 8.0, 0.0));
        harness.run();
    }
    harness.drop_at(from - egui::vec2(32.0, 0.0));
    harness.run();
    let opacity = match harness.state().0.editor.map().node(island) {
        Some(Node::Object(object)) => object.opacity,
        _ => panic!("the Landmass"),
    };
    assert!(opacity < 1.0, "{opacity}");
    assert_eq!(harness.state().0.editor.history_steps().1, steps + 1);
}

#[test]
fn with_no_layer_the_land_brush_says_how_to_make_one_and_disables_the_actions() {
    let (mut fixture, _, _) = fixture();
    fixture.editor.select(Vec::new());
    fixture.editor.active_tool = ToolId::LandBrush;
    let harness = docked_harness(fixture);
    harness.get_by_label("Click the Canvas to create a Layer.");
    for label in [
        "Opacity",
        "Hide",
        "Lock",
        "Pin to Canvas",
        "Show bounds of the selected Layer",
    ] {
        assert!(
            harness
                .get_by_label_contains(label)
                .accesskit_node()
                .is_disabled(),
            "{label}"
        );
    }
}

/// The fixture with a Lake and a River in its Group, and their ids.
fn water_fixture() -> (Fixture, Id, Id) {
    let (mut fixture, group, _) = fixture();
    let lake = Id::new();
    let river = Id::new();
    for command in [
        Command::CreateLake {
            id: lake,
            parent: Some(group),
            index: None,
            geometry: square(50.0, 10.0),
            fill: None,
        },
        Command::CreateRiver {
            id: river,
            parent: Some(group),
            index: None,
            river: Box::new(starscript_core::River::new(vec![
                starscript_core::RiverPoint::new([0.0, 80.0], 4.0),
                starscript_core::RiverPoint::new([90.0, 80.0], 4.0),
            ])),
        },
    ] {
        fixture.editor.run(command).unwrap();
    }
    fixture.editor.select(Vec::new());
    fixture.editor.active_tool = ToolId::WaterBrush;
    (fixture, lake, river)
}

#[test]
fn the_water_brush_layer_row_follows_its_mode() {
    use crate::editor::WaterMode;
    let (fixture, lake, river) = water_fixture();
    let lake_name = crate::layer_tree::node_name(fixture.editor.map(), lake);
    let river_name = crate::layer_tree::node_name(fixture.editor.map(), river);
    let mut harness = docked_harness(fixture);
    let set = |harness: &mut Harness<'static, (Fixture, egui::Rect)>,
               mode: WaterMode,
               selection: Vec<Id>| {
        let editor = &mut harness.state_mut().0.editor;
        editor.set_water_mode(mode);
        editor.select(selection);
        harness.run();
    };
    let shows = |harness: &Harness<'static, (Fixture, egui::Rect)>, text: &str| {
        harness.query_all_by_label_contains(text).next().is_some()
    };

    // With nothing selected, each mode says what a click does, and the actions are off.
    for (mode, text) in [
        (WaterMode::Lake, "Click the Canvas to create a Lake."),
        (WaterMode::River, "Click the Canvas to create a River."),
        (
            WaterMode::Erase,
            "Erase cuts every Lake and River it touches.",
        ),
    ] {
        set(&mut harness, mode, Vec::new());
        harness.get_by_label(text);
        assert!(
            harness
                .get_by_label_contains("Hide")
                .accesskit_node()
                .is_disabled(),
            "{mode:?}"
        );
    }

    // Lake mode shows the selected Lake, not the River; River mode the other way round.
    set(&mut harness, WaterMode::Lake, vec![river, lake]);
    assert!(shows(&harness, &lake_name));
    assert!(!shows(&harness, &river_name));
    set(&mut harness, WaterMode::River, vec![lake, river]);
    assert!(shows(&harness, &river_name));
    assert!(!shows(&harness, &lake_name));
    // A River's tabs have Fill and Shore, and no Roughness.
    harness.get_by_label("Fill");
    harness.get_by_label("Shore");
    // Erase shows whichever was selected last.
    set(&mut harness, WaterMode::Erase, vec![river, lake]);
    assert!(shows(&harness, &lake_name));
    set(&mut harness, WaterMode::Erase, vec![lake, river]);
    assert!(shows(&harness, &river_name));
    // A Lake selected in River mode isn't the River's Layer.
    set(&mut harness, WaterMode::River, vec![lake]);
    harness.get_by_label("Click the Canvas to create a River.");
}

#[test]
fn with_nothing_selected_the_water_brush_tabs_set_the_next_lake_and_river() {
    use crate::editor::{DraftKind, WaterMode};
    let (mut fixture, _, _) = water_fixture();
    let blue = starscript_core::Color::rgb(10, 20, 200);
    for kind in [DraftKind::Lake, DraftKind::River] {
        let id = fixture.editor.new_object(kind).id();
        // What the Fill tab's swatch runs: a draft edit, not a Map edit.
        let revision = fixture.editor.map().revision();
        assert!(fixture.editor.edit_draft(&[Command::SetFill {
            ids: vec![id],
            fill: blue,
        }]));
        assert_eq!(fixture.editor.map().revision(), revision);
        assert_eq!(fixture.editor.new_object(kind).fill, Some(blue));
    }
    // The Landmass draft is untouched.
    assert_eq!(fixture.editor.new_landmass().fill, None);

    // A new River takes the "new River" fill.
    fixture.editor.set_water_mode(WaterMode::River);
    let path = [
        starscript_core::RiverPoint::new([0.0, 20.0], 4.0),
        starscript_core::RiverPoint::new([40.0, 20.0], 4.0),
    ];
    let river = fixture.editor.planned_river(&path, 0);
    assert_eq!(river.fill(), blue);

    // The panel shows the draft's tabs, Fill first when picked.
    let mut harness = docked_harness(fixture);
    harness.get_by_label("Fill").click();
    harness.run();
    harness.get_by_label("Fill color");
}

#[test]
fn the_stamp_layer_row_waits_for_the_first_stamp_then_names_where_they_went() {
    let mut editor = Editor::new(Map::new(Canvas::new(
        100,
        100,
        Scale::new(1.0, DistanceUnit::Miles),
    )));
    install_test_pack(&mut editor, false);
    editor.active_tool = ToolId::Stamp;
    let fixture = Fixture {
        editor,
        panel: PropertiesPanel::default(),
        show_bounds: false,
    };
    let mut harness = docked_harness(fixture);
    // No Group to place into and nothing placed yet.
    harness.get_by_label("Click the Canvas to place Stamps.");
    assert!(
        harness
            .get_by_label_contains("Hide")
            .accesskit_node()
            .is_disabled()
    );
    // A Stamp placed at the top level is the Layer the row shows.
    let editor = &mut harness.state_mut().0.editor;
    editor.selected_asset = Some("test-pack/tree".parse().unwrap());
    let id = editor.place_stamp([50.0, 50.0]).unwrap();
    let name = crate::layer_tree::node_name(editor.map(), id);
    harness.run();
    assert!(
        harness
            .query_by_label("Click the Canvas to place Stamps.")
            .is_none()
    );
    assert!(harness.query_all_by_label_contains(&name).next().is_some());
}
