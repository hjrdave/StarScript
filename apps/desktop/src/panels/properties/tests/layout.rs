use super::*;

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
