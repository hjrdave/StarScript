use super::*;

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
