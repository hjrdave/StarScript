//! One Shore group's fields: the box that turns it on or off, its numbers, its color and
//! opacity, and how their edits and resets are written.

use eframe::egui;
use starscript_core::{ShoreKind, ShoreStyle};

use super::super::{Inherit, PropertiesPanel};
use super::specs::{Group, Number};
use crate::editor::Editor;
use crate::prop_widgets::{self, Edit, ScrubSpec};
use crate::theme;

impl PropertiesPanel {
    /// One group: the box that turns it on or off and, while on, its fields.
    pub(super) fn shore_group(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        kind: ShoreKind,
        group: &Inherit<'_, ShoreStyle>,
        each: &Group,
        (presets, preset): (&[Option<ShoreStyle>], &str),
    ) {
        let switch = &each.rows[0].0;
        let was_on = (switch.get)(group.current()) > 0.0;
        let mut on = was_on;
        ui.add_space(theme::SPACING[2]);
        let palette = theme::palette(ui.ctx());
        let name = egui::RichText::new(each.name)
            .size(theme::CAPTION)
            .color(palette.text_secondary);
        let differs = group
            .members
            .iter()
            .zip(presets)
            .any(|(s, p)| p.as_ref().is_some_and(|p| !(each.same)(s, p)));
        let (toggled, reset) =
            prop_widgets::section_heading(ui, each.name, preset, differs, |ui| {
                ui.checkbox(&mut on, name).changed()
            });
        if reset {
            self.back_to_presets(editor, group, presets, each.restore);
            return;
        }
        if toggled {
            let value = if on {
                on_value(kind, group, switch, each.on)
            } else {
                0.0
            };
            self.live
                .apply_all(editor, Edit::instant(), group.label, || {
                    group.commands(|s| (switch.set)(s, value))
                });
        }
        if !was_on {
            return;
        }
        ui.add_space(theme::SPACING[1]);
        for (left, right) in &each.rows {
            let (a, b) = prop_widgets::pair(
                ui,
                |ui| number_field(ui, group, left),
                |ui| right.as_ref().map(|n| number_field(ui, group, n)),
            );
            self.apply_number(editor, group, left, a);
            if let (Some(n), Some(b)) = (right, b) {
                self.apply_number(editor, group, n, b);
            }
        }
        let ((color_edit, color), opacity) = prop_widgets::pair(
            ui,
            |ui| {
                let shown = (each.color.get)(group.current());
                let mut value = Some(shown);
                let provenance = group.provenance_of(each.color.get);
                let edit = prop_widgets::swatch_beside_opacity(
                    ui,
                    each.color.label,
                    &mut value,
                    provenance,
                )
                .edit;
                (edit, value.unwrap_or(shown))
            },
            |ui| number_field(ui, group, &each.opacity),
        );
        let field = &each.color;
        if color_edit.reset {
            self.reset_shore(editor, group, |s, d| (field.set)(s, (field.get)(d)));
        } else {
            self.live.apply_all(editor, color_edit, group.label, || {
                group.commands(|s| (field.set)(s, color))
            });
        }
        self.apply_number(editor, group, &each.opacity, opacity);
    }

    /// Writes what a number field did: its value on every member, or with its reset arrow,
    /// the default's value.
    fn apply_number(
        &mut self,
        editor: &mut Editor,
        group: &Inherit<'_, ShoreStyle>,
        number: &Number,
        (edit, shown): (Edit, f64),
    ) {
        if edit.reset {
            self.reset_shore(editor, group, |s, d| (number.set)(s, (number.get)(d)));
            return;
        }
        let value = shown / number.scale;
        self.live.apply_all(editor, edit, group.label, || {
            group.commands(|s| (number.set)(s, value))
        });
    }

    /// Gives one field of each member its default's value, as one Undo step. A member left
    /// drawing the same as its default follows the default again.
    fn reset_shore(
        &mut self,
        editor: &mut Editor,
        group: &Inherit<'_, ShoreStyle>,
        copy: impl Fn(&mut ShoreStyle, &ShoreStyle),
    ) {
        let Some(defaults) = &group.defaults else {
            return;
        };
        let commands = group
            .members
            .iter()
            .zip(defaults.values)
            .enumerate()
            .filter_map(|(i, (member, default))| {
                let mut next = member.clone();
                copy(&mut next, default);
                if next == *member {
                    None
                } else if next.same_look(default) {
                    Some((defaults.clear)(i))
                } else {
                    Some((group.set)(i, next))
                }
            })
            .collect();
        self.live
            .apply_all(editor, Edit::instant(), group.label, || commands);
    }
}

/// A number's field in a half-width column, with its short name in the box. Returns what it
/// did and the value it shows.
fn number_field(
    ui: &mut egui::Ui,
    group: &Inherit<'_, ShoreStyle>,
    number: &Number,
) -> (Edit, f64) {
    let mut shown = (number.get)(group.current()) * number.scale;
    let spec = ScrubSpec::new(number.label)
        .prefix(number.short)
        .unit(number.unit)
        .range(number.min * number.scale, number.max)
        .step(number.step)
        .decimals(number.decimals)
        .provenance(group.provenance_of(number.get))
        .mixed(group.mixed(number.get));
    (prop_widgets::scrub_field(ui, &mut shown, &spec), shown)
}

/// What a group's first number becomes when it is turned on: the value in the preset last
/// picked, else the default's, else the first preset's that has it on, else `fallback`.
fn on_value(
    kind: ShoreKind,
    group: &Inherit<'_, ShoreStyle>,
    number: &Number,
    fallback: f64,
) -> f64 {
    let picked = group
        .current()
        .preset
        .as_deref()
        .and_then(|name| ShoreStyle::picked(kind, name));
    let default = group
        .defaults
        .as_ref()
        .and_then(|d| d.values.first())
        .cloned();
    let presets = ShoreStyle::presets(kind)
        .into_iter()
        .chain(ShoreStyle::presets(ShoreKind::Landmass))
        .map(|(_, style)| style);
    picked
        .into_iter()
        .chain(default)
        .chain(presets)
        .map(|style| (number.get)(&style))
        .find(|&value| value > 0.0)
        .unwrap_or(fallback)
}
