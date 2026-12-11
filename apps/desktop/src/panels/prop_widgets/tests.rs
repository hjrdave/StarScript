use super::*;

#[test]
fn scrub_applies_the_modifiers() {
    let any = Range::ANY;
    assert_eq!(scrub_value(10.0, 5.0, 1.0, Speed::Normal, any), 15.0);
    assert_eq!(scrub_value(10.0, 5.0, 1.0, Speed::Coarse, any), 60.0);
    assert!((scrub_value(10.0, 5.0, 1.0, Speed::Fine, any) - 10.5).abs() < 1e-9);
    assert_eq!(scrub_value(10.0, -5.0, 2.0, Speed::Normal, any), 0.0);
}

#[test]
fn scrub_clamps_to_the_range() {
    let range = Range::new(0.0, 100.0);
    assert_eq!(scrub_value(90.0, 50.0, 1.0, Speed::Normal, range), 100.0);
    assert_eq!(scrub_value(10.0, -50.0, 1.0, Speed::Coarse, range), 0.0);
    assert_eq!(range.clamp(-1.0), 0.0);
    assert_eq!(range.clamp(101.0), 100.0);
}

#[test]
fn modifiers_choose_the_speed() {
    let shift = egui::Modifiers {
        shift: true,
        ..Default::default()
    };
    let alt = egui::Modifiers {
        alt: true,
        ..Default::default()
    };
    assert_eq!(Speed::from_modifiers(shift), Speed::Coarse);
    assert_eq!(Speed::from_modifiers(alt), Speed::Fine);
    assert_eq!(Speed::from_modifiers(egui::Modifiers::NONE), Speed::Normal);
}

#[test]
fn icon_toggles_and_chips_read_as_checked_and_a_compact_field_keeps_its_name() {
    use egui::accesskit::Toggled;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT as _, Queryable, by};

    let mut harness = Harness::new_ui(|ui| {
        icon_toggle(ui, Icon::FlipHorizontal, "Flip horizontal", true);
        icon_action(ui, Icon::FlipVertical, "Flip vertical");
        chip_toggle(ui, "Variant", &mut false);
        let mut scale = 150.0;
        let spec = ScrubSpec::new("Scale").unit("%").handle(Handle::Text("S"));
        scrub_field(ui, &mut scale, &spec);
    });
    harness.run();
    let toggled = |label| harness.get_by_label(label).accesskit_node().toggled();
    assert_eq!(toggled("Flip horizontal"), Some(Toggled::True));
    assert_eq!(toggled("Flip vertical"), None);
    assert_eq!(toggled("Variant"), Some(Toggled::False));
    // The handle inside the box keeps the field's name; the value carries the unit.
    harness.get_by_label("Scale");
    harness.get(by().value("150%"));
}

#[test]
fn a_prefixed_field_paints_its_word_but_keeps_the_whole_name_and_the_unit() {
    use egui_kittest::Harness;
    use egui_kittest::kittest::{Queryable, by};

    let mut harness = Harness::builder()
        .with_size(Vec2::new(120.0, 60.0))
        .build_ui(|ui| {
            let mut strength = 0.35;
            let spec = ScrubSpec::new("Texture strength")
                .prefix("Strength")
                .range(0.0, 1.0)
                .decimals(2);
            scrub_field(ui, &mut strength, &spec);
        });
    harness.run();
    // The word is painted, not a widget: the field is found by its name, and its value
    // still reads as a number.
    harness.get_by_label("Texture strength");
    assert!(harness.query_by_label("Strength").is_none());
    harness.get(by().value("0.35"));
    // The drag handle is the word's width, not the whole box.
    let handle = harness.get_by_label("Texture strength").rect();
    assert!(handle.width() > 22.0 && handle.width() < 70.0, "{handle:?}");
}

#[test]
fn a_live_edit_makes_one_undo_step() {
    use starscript_core::{Canvas, DistanceUnit, Map, Scale};

    let mut editor = Editor::new(Map::new(Canvas::new(
        100,
        100,
        Scale::new(1.0, DistanceUnit::Miles),
    )));
    let group = editor.new_empty_group().expect("a Layer is made");
    let mut live = LiveEdit::default();
    let scrub = |began, changed, finished| Edit {
        began,
        changed,
        finished,
        reset: false,
    };
    for (i, opacity) in [0.8, 0.5, 0.2].into_iter().enumerate() {
        live.apply(
            &mut editor,
            scrub(i == 0, true, false),
            "Change Opacity",
            || Command::SetOpacity { id: group, opacity },
        );
        assert!(editor.gesture_open());
    }
    live.apply(
        &mut editor,
        scrub(false, false, true),
        "Change Opacity",
        || unreachable!("nothing changed"),
    );
    assert!(!editor.gesture_open());
    assert_eq!(editor.undo_label(), Some("Change Opacity"));
    editor.undo();
    assert_ne!(editor.undo_label(), Some("Change Opacity"));
}

#[test]
fn a_live_edit_of_the_new_landmass_settings_makes_no_undo_step() {
    use starscript_core::{Canvas, DistanceUnit, Id, Map, MultiPolygon, Polygon, Roughness, Scale};

    let mut editor = Editor::new(Map::new(Canvas::new(
        100,
        100,
        Scale::new(1.0, DistanceUnit::Miles),
    )));
    let island = Id::new();
    let square = MultiPolygon(vec![Polygon {
        exterior: vec![[0.0, 0.0], [40.0, 0.0], [40.0, 40.0], [0.0, 40.0]],
        holes: Vec::new(),
    }]);
    assert!(
        editor
            .run(Command::CreateLandmass {
                id: island,
                parent: None,
                index: None,
                geometry: square,
                fill: None,
            })
            .is_ok()
    );
    let steps_before = editor.undo_label().map(str::to_owned);
    let revision = editor.map().revision();
    let draft = editor.new_landmass().id();
    let rough = Roughness::new(7.0, 30.0, 3);
    let set = |id| Command::SetRoughness {
        ids: vec![id],
        roughness: Some(rough.clone()),
    };
    let scrub = |began, changed, finished| Edit {
        began,
        changed,
        finished,
        reset: false,
    };

    // A scrub of the draft: its first frame only begins, as a drag does.
    let mut live = LiveEdit::default();
    live.apply(
        &mut editor,
        scrub(true, false, false),
        "Change Roughness",
        || unreachable!("nothing changed"),
    );
    live.apply(
        &mut editor,
        scrub(false, true, false),
        "Change Roughness",
        || set(draft),
    );
    live.apply(
        &mut editor,
        scrub(false, false, true),
        "Change Roughness",
        || unreachable!("nothing changed"),
    );
    assert!(!editor.gesture_open());
    assert_eq!(editor.undo_label().map(str::to_owned), steps_before);
    assert_eq!(editor.map().revision(), revision);
    assert_eq!(editor.new_landmass().roughness.as_ref(), Some(&rough));

    // A reset of the draft goes back to the Map default, again with no Undo step.
    run_or_draft(
        &mut editor,
        Command::SetRoughness {
            ids: vec![draft],
            roughness: None,
        },
    );
    assert_eq!(editor.undo_label().map(str::to_owned), steps_before);
    assert_eq!(editor.map().revision(), revision);
    assert_eq!(editor.new_landmass().roughness, None);

    // The same edit of a real Landmass is one Undo step.
    let mut live = LiveEdit::default();
    live.apply(&mut editor, Edit::instant(), "Change Roughness", || {
        set(island)
    });
    assert_eq!(editor.undo_label(), Some("Change Roughness"));
    assert_ne!(editor.map().revision(), revision);
    assert_eq!(editor.new_landmass().roughness, None);
}

#[test]
fn segmented_tabs_fill_the_padded_row_and_select_the_clicked_half() {
    use egui::accesskit::Toggled;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT as _, Queryable};

    // The selected tab, and the panel's left edge, width and top.
    type State = (usize, egui::Rect);
    let mut harness = Harness::builder()
        .with_size(Vec2::new(288.0, 120.0))
        .build_ui_state(
            |ui, (selected, panel): &mut State| {
                *panel = ui.max_rect();
                theme::panel_scope(ui, panel.x_range(), |ui| {
                    let tabs = [(Icon::PaintBucket, "Fills"), (Icon::Waves, "Shores")];
                    segmented_tabs(ui, &tabs, selected, true);
                });
            },
            (0, egui::Rect::NOTHING),
        );
    harness.run();
    let toggled = |harness: &Harness<'_, State>, label| {
        harness.get_by_label(label).accesskit_node().toggled()
    };
    assert_eq!(toggled(&harness, "Fills"), Some(Toggled::True));
    assert_eq!(toggled(&harness, "Shores"), Some(Toggled::False));

    // The track spans the content width, 12 pt down and 36 pt tall; each tab is half of it
    // inside the 3 pt inset.
    let panel = harness.state().1;
    let fills = harness.get_by_label("Fills").rect();
    let shores = harness.get_by_label("Shores").rect();
    let near = |a: f32, b: f32| (a - b).abs() < 0.5;
    assert!(
        near(fills.left(), panel.left() + 3.0),
        "{fills:?} {panel:?}"
    );
    assert!(
        near(shores.right(), panel.right() - 3.0),
        "{shores:?} {panel:?}"
    );
    assert!(near(fills.top(), panel.top() + 15.0), "{fills:?} {panel:?}");
    assert!(near(fills.height(), 30.0), "{fills:?}");
    assert!(
        near(fills.width(), (panel.width() - 6.0) / 2.0),
        "{fills:?}"
    );
    assert!(near(shores.left(), fills.right()), "{fills:?} {shores:?}");

    harness.get_by_label("Shores").click();
    harness.run();
    assert_eq!(harness.state().0, 1);
    assert_eq!(toggled(&harness, "Shores"), Some(Toggled::True));
    assert_eq!(toggled(&harness, "Fills"), Some(Toggled::False));
}

/// The fill, ring and icon color painted for the button named `label`: the rounded rect
/// that covers it and the icon (a textured mesh) at its center.
fn painted_toggle(harness: &egui_kittest::Harness<'_>, label: &str) -> (Color32, Color32, Color32) {
    use egui::accesskit::Role;
    use egui::epaint::Shape;
    use egui_kittest::kittest::{NodeT as _, Queryable};

    // The tooltip has the same name once it's hovered; the button is the one with a role.
    let rect = harness
        .get_all_by_label(label)
        .find(|node| {
            matches!(
                node.accesskit_node().role(),
                Role::RadioButton | Role::CheckBox | Role::Button
            )
        })
        .expect("the button")
        .rect();
    let shapes = &harness.output().shapes;
    let (fill, ring) = shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Shape::Rect(shape) if shape.rect.contains_rect(rect.shrink(0.5)) => {
                Some((shape.rect.area(), shape.fill, shape.stroke.color))
            }
            _ => None,
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, fill, ring)| (fill, ring))
        .unwrap_or((Color32::TRANSPARENT, Color32::TRANSPARENT));
    let icon = shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            Shape::Mesh(mesh)
                if mesh.texture_id != egui::TextureId::default()
                    && !mesh.vertices.is_empty()
                    && rect.contains(mesh.calc_bounds().center()) =>
            {
                Some(mesh.vertices[0].color)
            }
            _ => None,
        })
        .expect("the button's icon");
    (fill, ring, icon)
}

/// Paints `ui` with "Off" and "On" buttons, hovers "Off", and checks each against the
/// toggle button colors: off as a subtle square, on in gold, hover with a strong ring.
fn assert_toggle_states(off_draws_a_button: bool, ui: impl FnMut(&mut egui::Ui) + 'static) {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    let mut harness = Harness::new_ui(ui);
    harness.run();
    let palette = *theme::palette(&harness.ctx);
    let gold = palette.gold;
    assert_eq!(
        painted_toggle(&harness, "On"),
        (gold.gamma_multiply(0.18), gold, gold),
        "on: gold ring, gold tint on the fill, gold icon"
    );
    let off = painted_toggle(&harness, "Off");
    if off_draws_a_button {
        assert_eq!(
            off,
            (
                palette.bg_raised,
                palette.border_subtle,
                palette.text_secondary
            ),
            "off: a raised square with a subtle ring"
        );
    } else {
        assert_eq!(off.2, palette.text_secondary, "off: a secondary icon");
    }
    harness.get_by_label("Off").hover();
    harness.run();
    assert_eq!(
        painted_toggle(&harness, "Off"),
        (
            palette.hover_fill,
            palette.border_strong,
            palette.text_primary
        ),
        "hover: hover fill, strong ring, primary icon"
    );
}

#[test]
fn mode_buttons_are_off_on_and_hovered_in_the_toggle_colors() {
    assert_toggle_states(true, |ui| {
        let options = [(Icon::LandBrush, "On", false), (Icon::Lasso, "Off", false)];
        mode_buttons(ui, &options, 0);
    });
}

#[test]
fn icon_toggles_are_off_on_and_hovered_like_the_mode_buttons() {
    assert_toggle_states(true, |ui| {
        ui.horizontal(|ui| {
            icon_toggle(ui, Icon::FlipHorizontal, "On", true);
            icon_toggle(ui, Icon::FlipVertical, "Off", false);
        });
    });
}

#[test]
fn a_mixed_icon_tristate_has_the_on_colors() {
    use egui_kittest::Harness;

    let mut harness = Harness::new_ui(|ui| {
        icon_tristate(ui, Icon::Lock, "Lock", ToggleState::Mixed);
    });
    harness.run();
    let gold = theme::palette(&harness.ctx).gold;
    let (_, _, icon) = painted_toggle(&harness, "Lock (Mixed)");
    assert_eq!(icon, gold);
}

#[test]
fn an_icon_group_selects_and_hovers_like_the_mode_buttons() {
    assert_toggle_states(false, |ui| {
        let options = [
            (Icon::AlignLeft, "On", true),
            (Icon::AlignCenter, "Off", false),
        ];
        icon_group(ui, &options, egui::Role::RadioButton);
    });
}
