//! The Map section: the Canvas, its background and the Map-wide defaults.

mod background;
mod background_fields;
mod canvas;
mod frame;
mod grid;

use eframe::egui;
use starscript_core::{Command, Id, ShoreKind};

use crate::icons::Icon;

use super::object_style::FillTarget;
use super::{Inherit, PropertiesPanel, roughness_presets};
use crate::editor::Editor;
use crate::prop_widgets::{self, Edit, Provenance};

#[cfg(test)]
pub(super) use canvas::anchor_name;

impl PropertiesPanel {
    /// The Map section of the sidebar: Canvas, Scale, background and the Map-wide defaults.
    pub(crate) fn map_panel(&mut self, ui: &mut egui::Ui, editor: &mut Editor) {
        // A change ends when the pointer is released, or when Escape canceled it.
        self.live.apply(editor, Edit::default(), "", || {
            unreachable!("nothing changed")
        });
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // One section, the tabs and their page, as the Land Brush's (issue 1004): it pads
                // itself and puts its rows 8 pt apart.
                ui.spacing_mut().item_spacing.y = 0.0;
                prop_widgets::panel_section(ui, false, |ui| self.map_fields(ui, editor));
            });
    }

    /// Four tabs: Fills (the Background and the Landmass fill), Shores (the Roughness and the
    /// shore styles that Landmasses and Lakes inherit), Frame (the border around the Canvas)
    /// and Grid (the cells over the Map). The Canvas is in the Artboards section. The tab is
    /// remembered for the session.
    fn map_fields(&mut self, ui: &mut egui::Ui, editor: &mut Editor) {
        let canvas = editor.map().canvas().clone();
        let primary = editor.map().primary_board();
        let tab_id = egui::Id::unique("map panel tab");
        let mut tab = ui.ctx().data(|d| d.get_temp::<usize>(tab_id)).unwrap_or(0);
        let tabs = [
            (Icon::PaintBucket, "Fills"),
            (Icon::Waves, "Shores"),
            (Icon::SquareDashed, "Frame"),
            (Icon::GridLines, "Grid"),
        ];
        if prop_widgets::segmented_tabs(ui, &tabs, &mut tab, false) {
            ui.ctx().data_mut(|d| d.insert_temp(tab_id, tab));
        }
        match tab {
            0 => {
                self.background_section(ui, editor, primary, &canvas);
                self.default_fill(ui, editor);
            }
            1 => self.shores_tab(ui, editor),
            2 => self.frame_tab(ui, editor),
            _ => self.grid_tab(ui, editor),
        }
    }

    /// The Roughness that Landmasses and Lakes take unless they set their own, as a preset row
    /// (`roughness_presets`).
    fn default_roughness(&mut self, ui: &mut egui::Ui, editor: &mut Editor) {
        let current = [editor.map().defaults().roughness.clone()];
        let set = |_, roughness| Command::SetDefaultRoughness { roughness };
        let apply = |roughness| Command::SetDefaultRoughness { roughness };
        let row = roughness_presets::RoughnessRow {
            group: Inherit {
                members: &current,
                provenance: Provenance::Plain,
                label: "Change Default Roughness",
                set: &set,
                reset: None,
                defaults: None,
            },
            base_id: egui::Id::unique("map panel roughness base"),
            customize: egui::Id::unique("map panel customize roughness"),
            apply: &apply,
        };
        self.roughness_row(ui, editor, &row, "default roughness");
    }

    /// The Fill style that Landmasses take unless they set their own: the Flat and Aged
    /// thumbnails, then the "Customize <finish>" row and, while it is open, the settings. Once
    /// they no longer match the finish, the thumbnail has the pencil and the Customize row a
    /// reset (docs/design/presets.md).
    fn default_fill(&mut self, ui: &mut egui::Ui, editor: &mut Editor) {
        let style = editor.map().defaults().fill_style.clone();
        prop_widgets::plain_section(ui, "Landmass", |ui| {
            ui.push_id("default fill style", |ui| {
                let customize = egui::Id::unique("map panel customize fill");
                let target = FillTarget::MapDefault;
                self.fill_style(ui, editor, target, style, (customize, None));
            });
        });
    }

    /// The Map's default Roughness, which applies to Landmasses and Lakes alike, then the
    /// Landmass shore and the Lake shore as sections of their own, both shown at once. Each
    /// keeps its own values and remembers for the session whether its "Customize <preset>" row
    /// is open (issues 927, 940).
    fn shores_tab(&mut self, ui: &mut egui::Ui, editor: &mut Editor) {
        self.default_roughness(ui, editor);
        for (kind, title, label) in [
            (
                ShoreKind::Landmass,
                "Landmass",
                "Change Default Shore Style",
            ),
            (ShoreKind::Lake, "Lake", "Change Default Lake Shore Style"),
        ] {
            let current = [editor.map().defaults().shore_for(kind).clone()];
            let set = move |_, shore| Command::SetDefaultShore { kind, shore };
            let group = Inherit {
                members: &current,
                provenance: Provenance::Plain,
                label,
                set: &set,
                reset: None,
                defaults: None,
            };
            let customize = egui::Id::unique(("map panel customize shore", title));
            // The Lake default is also the Rivers', but Lakes draw its glow.
            ui.push_id(title, |ui| {
                self.shore_fields(ui, editor, kind, true, &group, (customize, Some(title)));
            });
        }
    }
}

/// A row with a color swatch that can't be None, for the Frame and the Grid.
pub(super) fn color_row(
    ui: &mut egui::Ui,
    label: &str,
    color: &mut starscript_core::Color,
) -> Edit {
    let mut value = Some(*color);
    let edit = prop_widgets::swatch(ui, label, &mut value, false, Provenance::Plain).edit;
    *color = value.unwrap_or(*color);
    edit
}

/// Two edits made in one frame as one: began or changed or finished if either did.
pub(super) fn merge_edits(a: Edit, b: Edit) -> Edit {
    Edit {
        began: a.began || b.began,
        changed: a.changed || b.changed,
        finished: a.finished || b.finished,
        reset: false,
    }
}

/// The Command that sets a board's origin and size: for the Canvas the one older Maps and
/// journals already use, for an Artboard the board's own.
pub(super) fn resize(
    editor: &Editor,
    id: Id,
    origin: [f64; 2],
    width: u32,
    height: u32,
) -> Command {
    if id == editor.map().primary_board() {
        Command::ResizeCanvas {
            origin,
            width,
            height,
        }
    } else {
        Command::ResizeBoard {
            id,
            origin,
            width,
            height,
        }
    }
}

/// The Command that sets a board's background: the Canvas's own, or an Artboard's.
pub(super) fn background_command(
    editor: &Editor,
    id: Id,
    background: starscript_core::Background,
) -> Command {
    if id == editor.map().primary_board() {
        Command::SetBackground { background }
    } else {
        Command::SetBoardBackground { id, background }
    }
}
