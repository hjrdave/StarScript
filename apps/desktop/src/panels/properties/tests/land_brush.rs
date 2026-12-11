use super::*;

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
