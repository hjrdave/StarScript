//! The Grid tab: the square or hex cells over the Map (ADR 0042). The Grid is a Map setting, so
//! it has no Layer row and nothing to select on the Canvas (issue 1184).

use eframe::egui;
use starscript_core::{
    Canvas, Command, Grid, GridDraws, GridShape, MAX_GRID_CELL_SIZE, MAX_GRID_THICKNESS,
    MIN_GRID_CELL_SIZE, Point,
};

use super::super::PropertiesPanel;
use super::merge_edits;
use crate::editor::Editor;
use crate::prop_widgets::{self, Edit, Handle, Provenance, ScrubSpec};

const SHAPES: [(GridShape, &str); 3] = [
    (GridShape::Square, "Square"),
    (GridShape::PointyHex, "Pointy hex"),
    (GridShape::FlatHex, "Flat hex"),
];

const DRAWS: [(GridDraws, &str); 3] = [
    (GridDraws::OverEverything, "Over everything"),
    (GridDraws::UnderLabels, "Under Labels"),
    (GridDraws::UnderStamps, "Under Stamps"),
];

impl PropertiesPanel {
    /// The Grid tab. Show Grid adds the Grid in its defaults, centered on the Canvas, the first
    /// time, then hides and shows it; a hidden Grid keeps its settings. Each change is one Undo
    /// step, and a slider drag is one.
    pub(super) fn grid_tab(&mut self, ui: &mut egui::Ui, editor: &mut Editor) {
        let canvas = editor.map().canvas().clone();
        let current = editor.map().grid().cloned();
        let mut shown = current.as_ref().is_some_and(|grid| grid.shown);
        if prop_widgets::checkbox_row(ui, "Show Grid", &mut shown) {
            let grid = match &current {
                Some(grid) => Grid {
                    shown,
                    ..grid.clone()
                },
                None => Grid::centered_on(&canvas),
            };
            let _ = editor.run(set_grid(grid));
            return;
        }
        let Some(grid) = current else {
            return;
        };
        let mut next = grid.clone();
        let mut edit = grid_fields(ui, &mut next, &canvas);
        // Center on a centered Grid, say, changes nothing and makes no Undo step.
        edit.changed &= next != grid;
        self.live
            .apply(editor, edit, "Change Grid", || set_grid(next));
    }
}

fn set_grid(grid: Grid) -> Command {
    Command::SetGrid {
        grid: Some(Box::new(grid)),
    }
}

/// Shape, Cell size, Rotation, Line width, Color, Opacity, Draws and Origin.
fn grid_fields(ui: &mut egui::Ui, grid: &mut Grid, canvas: &Canvas) -> Edit {
    let mut edit = Edit::default();
    edit = merge_edits(
        edit,
        choice_row(ui, "Shape", &SHAPES, &mut grid.shape, false),
    );

    let defaults = Grid::default();
    let mut opacity = f64::from(grid.opacity) * 100.0;
    let sliders = [
        prop_widgets::slider(
            ui,
            &mut grid.cell_size,
            &ScrubSpec::new("Cell size")
                .range(MIN_GRID_CELL_SIZE, MAX_GRID_CELL_SIZE)
                .slider_max(1000.0)
                .logarithmic()
                .unit("u")
                .default_value(defaults.cell_size),
        ),
        prop_widgets::slider(
            ui,
            &mut grid.rotation,
            &ScrubSpec::new("Rotation")
                .range(-180.0, 180.0)
                .unit("°")
                .default_value(0.0),
        ),
        prop_widgets::slider(
            ui,
            &mut grid.thickness,
            &ScrubSpec::new("Line width")
                .range(0.5, MAX_GRID_THICKNESS)
                .slider_max(40.0)
                .step(0.5)
                .decimals(1)
                .unit("u")
                .default_value(defaults.thickness),
        ),
    ];
    edit = sliders.into_iter().fold(edit, merge_edits);
    edit = merge_edits(edit, super::color_row(ui, "Color", &mut grid.color));
    let opacity_edit = prop_widgets::slider(
        ui,
        &mut opacity,
        &ScrubSpec::new("Opacity")
            .range(0.0, 100.0)
            .unit("%")
            .default_value(f64::from(defaults.opacity) * 100.0),
    );
    grid.opacity = (opacity / 100.0).clamp(0.0, 1.0) as f32;
    edit = merge_edits(edit, opacity_edit);

    edit = merge_edits(edit, choice_row(ui, "Draws", &DRAWS, &mut grid.draws, true));

    merge_edits(edit, origin_row(ui, grid, canvas))
}

/// A labelled segmented control over `options`, side by side or `stacked`. A value missing
/// from `options` shows none chosen.
fn choice_row<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    label: &str,
    options: &[(T, &str)],
    value: &mut T,
    stacked: bool,
) -> Edit {
    let mut chosen = options
        .iter()
        .position(|&(option, _)| option == *value)
        .unwrap_or(usize::MAX);
    let names: Vec<&str> = options.iter().map(|&(_, name)| name).collect();
    let mut edit = Edit::default();
    prop_widgets::field_row(ui, label, Provenance::Plain, |ui| {
        let changed = if stacked {
            prop_widgets::segmented_stack(ui, &names, &mut chosen)
        } else {
            prop_widgets::segmented(ui, &names, &mut chosen)
        };
        if changed && let Some(&(option, _)) = options.get(chosen) {
            *value = option;
            edit = Edit::instant();
        }
    });
    edit
}

/// The origin as an offset from the Canvas's center, so a centered Grid reads 0, 0, with the
/// Center button that puts it back there.
fn origin_row(ui: &mut egui::Ui, grid: &mut Grid, canvas: &Canvas) -> Edit {
    let center = canvas_center(canvas);
    let mut x = grid.origin[0] - center[0];
    let mut y = grid.origin[1] - center[1];
    let mut edit = Edit::default();
    prop_widgets::field_row(ui, "Origin", Provenance::Plain, |ui| {
        let label = egui::WidgetText::from("Center").into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Button,
        );
        let button = label.size().x + 2.0 * ui.spacing().button_padding.x;
        let room = (ui.available_width() - button - ui.spacing().item_spacing.x).max(80.0);
        ui.allocate_ui(egui::vec2(room, ui.spacing().interact_size.y), |ui| {
            let spec = |label, handle| {
                ScrubSpec::new(label)
                    .handle(Handle::Text(handle))
                    .decimals(0)
            };
            let (a, b) = prop_widgets::pair(
                ui,
                |ui| prop_widgets::scrub_field(ui, &mut x, &spec("Origin X", "X")),
                |ui| prop_widgets::scrub_field(ui, &mut y, &spec("Origin Y", "Y")),
            );
            edit = merge_edits(a, b);
        });
        if ui.button("Center").clicked() {
            x = 0.0;
            y = 0.0;
            edit = Edit::instant();
        }
    });
    grid.origin = [center[0] + x, center[1] + y];
    edit
}

fn canvas_center(canvas: &Canvas) -> Point {
    let rect = canvas.rect();
    [
        (rect.min[0] + rect.max[0]) / 2.0,
        (rect.min[1] + rect.max[1]) / 2.0,
    ]
}
