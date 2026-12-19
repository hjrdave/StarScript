use super::map::anchor_name;
use super::*;
use crate::asset_browser::install_test_pack;
use crate::tools::ToolId;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable};
use starscript_core::{
    Align, Canvas, DistanceUnit, Label, MultiPolygon, Polygon, Roughness, Scale,
};

mod background;
mod board;
mod cartography;
mod header;
mod label;
mod land_brush;
mod layout;
mod map;
mod map_frame;
mod map_grid;
mod map_shores;
mod object_style;
mod path;
mod path_tool;
mod presets;
mod scale_bar;
mod selection;
mod shore;
mod stamp;
mod tabs;
mod tools;
mod windrose;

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

fn fill_style_of(editor: &Editor, id: Id) -> starscript_core::FillStyle {
    editor.map().fill_style(id)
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

/// The Shore groups only Landmasses draw (ADR 0016).
const LANDMASS_ONLY_GROUPS: [&str; 2] = ["Water lines", "Wave marks"];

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

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.75
}
