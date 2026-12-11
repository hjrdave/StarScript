//! The Canvas's or an Artboard's size, and the anchor it grows or shrinks from.

use eframe::egui;
use starscript_core::{Canvas, Id};

use super::super::{PropertiesPanel, caption};
use super::{merge_edits, resize};
use crate::editor::Editor;
use crate::prop_widgets::{self, Edit, Handle, Provenance, ScrubSpec};

impl PropertiesPanel {
    /// Width, height and the anchor they grow or shrink from, of the board `id` whose box is
    /// `canvas`: the Canvas, or an Artboard. Each change is one Command; Objects are never
    /// touched.
    pub(in super::super) fn canvas_fields(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        id: Id,
        canvas: &Canvas,
        scale: Option<&str>,
    ) {
        let primary = id == editor.map().primary_board();
        let (width_label, height_label) = if primary {
            ("Canvas width", "Canvas height")
        } else {
            ("Board width", "Board height")
        };
        // A drag is one gesture. Each frame's size is worked out from the Canvas as it was
        // when the drag began, so the anchor holds still while the gesture is replaced.
        let base = match &self.resize_base {
            Some((board, base)) if *board == id => base.clone(),
            _ => canvas.clone(),
        };
        let spec = |label, handle| {
            ScrubSpec::new(label)
                .handle(Handle::Text(handle))
                .range(1.0, 100_000.0)
                .step(10.0)
        };
        let mut width = f64::from(canvas.width);
        let mut height = f64::from(canvas.height);
        let chain_id = egui::Id::unique("canvas aspect chain");
        let mut linked = ui.ctx().data(|d| d.get_temp::<bool>(chain_id)) == Some(true);
        let field_height = crate::theme::metrics::FIELD[0];
        let mut edits = (Edit::default(), Edit::default());
        prop_widgets::field_row(ui, "Size", Provenance::Plain, |ui| {
            const CHAIN: f32 = 24.0;
            ui.spacing_mut().item_spacing.x = 2.0;
            let each = ((ui.available_width() - CHAIN - 4.0) / 2.0).max(40.0);
            let size = egui::vec2(each, field_height);
            edits = ui
                .horizontal(|ui| {
                    let w = ui
                        .allocate_ui(size, |ui| {
                            prop_widgets::scrub_field(ui, &mut width, &spec(width_label, "W"))
                        })
                        .inner;
                    if prop_widgets::chain_button(ui, &mut linked) {
                        ui.ctx().data_mut(|d| d.insert_temp(chain_id, linked));
                        // The ratio is the one at the moment the chain is turned on.
                        self.chain_ratio = linked.then(|| {
                            (
                                id,
                                f64::from(canvas.width) / f64::from(canvas.height.max(1)),
                            )
                        });
                    }
                    let h = ui
                        .allocate_ui(size, |ui| {
                            prop_widgets::scrub_field(ui, &mut height, &spec(height_label, "H"))
                        })
                        .inner;
                    (w, h)
                })
                .inner;
        });
        let (width_edit, height_edit) = edits;
        if linked && self.chain_ratio.is_none_or(|(board, _)| board != id) {
            self.chain_ratio = Some((
                id,
                f64::from(canvas.width) / f64::from(canvas.height.max(1)),
            ));
        }
        if let (true, Some((_, ratio))) = (linked, self.chain_ratio) {
            let (w, h) = (width.round(), height.round());
            let (changed_w, changed_h) =
                (w != f64::from(canvas.width), h != f64::from(canvas.height));
            let limit = |v: f64| v.round().clamp(1.0, 100_000.0);
            if changed_w && !changed_h {
                height = limit(w / ratio);
            } else if changed_h && !changed_w {
                width = limit(h * ratio);
            }
        }
        if let Some(scale) = scale {
            prop_widgets::field_row(ui, "Scale", Provenance::Plain, |ui| {
                ui.label(scale);
            });
        }
        self.anchor_grid(ui);
        let edit = merge_edits(width_edit, height_edit);
        if edit.began {
            self.resize_base = Some((id, canvas.clone()));
        }
        let (width, height) = (width.round() as u32, height.round() as u32);
        if width > 0 && height > 0 {
            let origin = anchored_origin(&base, width, height, self.canvas_anchor);
            let command = resize(editor, id, origin, width, height);
            let name = if primary {
                "Resize Canvas"
            } else {
                "Resize Board"
            };
            self.live.apply(editor, edit, name, || command);
        }
        if edit.finished {
            self.resize_base = None;
        }
    }

    /// The 3×3 grid of 22 × 22 buttons that says which point of the board stays put when it is
    /// resized, with a line naming that point.
    fn anchor_grid(&mut self, ui: &mut egui::Ui) {
        prop_widgets::field_row(ui, "Resize from", Provenance::Plain, |ui| {
            egui::Grid::new("canvas anchor")
                .spacing([2.0, 2.0])
                .show(ui, |ui| {
                    for y in 0..3u8 {
                        for x in 0..3u8 {
                            let name = anchor_name(x, y);
                            let selected = self.canvas_anchor == (x, y);
                            let button = ui
                                .add_sized(
                                    [22.0, 22.0],
                                    egui::Button::new(if selected { "●" } else { "" })
                                        .selected(selected),
                                )
                                .on_hover_text(&name);
                            button.widget_info(|| {
                                egui::WidgetInfo::labeled(egui::Role::RadioButton, true, &name)
                            });
                            if button.clicked() {
                                self.canvas_anchor = (x, y);
                            }
                        }
                        ui.end_row();
                    }
                });
        });
        let (x, y) = self.canvas_anchor;
        caption(ui, &format!("The {} stays put.", stays_put(x, y)));
    }
}

/// What the anchor at (`x`, `y`) of the grid is called in the line under it.
fn stays_put(x: u8, y: u8) -> &'static str {
    match (x, y) {
        (0, 0) => "top left corner",
        (1, 0) => "top edge",
        (2, 0) => "top right corner",
        (0, 1) => "left edge",
        (1, 1) => "center",
        (2, 1) => "right edge",
        (0, 2) => "bottom left corner",
        (1, 2) => "bottom edge",
        _ => "bottom right corner",
    }
}

/// Where the Canvas's top-left corner goes so that the `anchor` point of the grid stays fixed
/// in the workspace while the Canvas becomes `width` by `height`.
fn anchored_origin(canvas: &Canvas, width: u32, height: u32, anchor: (u8, u8)) -> [f64; 2] {
    let shift = |old: u32, new: u32, a: u8| (f64::from(old) - f64::from(new)) * f64::from(a) / 2.0;
    [
        canvas.origin[0] + shift(canvas.width, width, anchor.0),
        canvas.origin[1] + shift(canvas.height, height, anchor.1),
    ]
}

pub(in super::super) fn anchor_name(x: u8, y: u8) -> String {
    let v = ["top", "middle", "bottom"][usize::from(y)];
    let h = ["left", "center", "right"][usize::from(x)];
    match (x, y) {
        (1, 1) => "Anchor center".to_owned(),
        (1, _) => format!("Anchor {v}"),
        (_, 1) => format!("Anchor {h}"),
        _ => format!("Anchor {v} {h}"),
    }
}
