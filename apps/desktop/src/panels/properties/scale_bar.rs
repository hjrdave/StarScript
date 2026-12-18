//! A Scale bar's settings (issue 1196, mock-up in #1187): Length and Unit, then the Style tab
//! (the Blocks, Ticks and Double line thumbnails and Customize Style) and the Numbers tab.
//!
//! The sections edit a [`ScaleBar`] value and return what changed, so the same sections can
//! edit a selected Scale bar here or, in the Cartography tool, the settings for the next one.

use eframe::egui;
use starscript_core::{
    Color, Command, DistanceUnit, Id, MAX_SCALE_BAR_DIVISIONS, Scale, ScaleBar, ScaleBarLabels,
    ScaleBarStyle,
};

use super::PropertiesPanel;
use super::map::{color_row, merge_edits};
use super::shore_presets::{thumbnail_button_with, thumbnail_grid, thumbnail_size};
use crate::editor::Editor;
use crate::icons::Icon;
use crate::layer_tree::node_name;
use crate::prop_widgets::{self, Edit, Provenance, ScrubSpec};
use crate::theme;

const STYLES: [(ScaleBarStyle, &str); 3] = [
    (ScaleBarStyle::Blocks, "Blocks"),
    (ScaleBarStyle::Ticks, "Ticks"),
    (ScaleBarStyle::DoubleLine, "Double line"),
];

const UNITS: [(DistanceUnit, &str); 3] = [
    (DistanceUnit::Miles, "Miles"),
    (DistanceUnit::Kilometres, "Km"),
    (DistanceUnit::Leagues, "Leagues"),
];

const NUMBERS: [(ScaleBarLabels, &str); 3] = [
    (ScaleBarLabels::None, "None"),
    (ScaleBarLabels::Ends, "Ends"),
    (ScaleBarLabels::Divisions, "Each"),
];

/// The shape of a Style thumbnail, width to height.
const THUMBNAIL: [u32; 2] = [2, 1];

/// The size of the numbers and unit painted in a Style thumbnail: smaller than any UI text, as
/// they are part of the picture, not labels to read.
const THUMBNAIL_TEXT: f32 = theme::CAPTION - 3.0;

/// What the Scale bar sections did this frame.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ScaleBarEdit {
    /// How the value was changed: one Undo step per click, typed value or drag.
    pub(super) edit: Edit,
    /// The Numbers tab's link to the Artboards section, where the Map's scale is, was clicked.
    pub(super) open_artboards: bool,
}

/// The tabs of a Scale bar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    Style,
    Numbers,
}

impl Tab {
    const ALL: [Tab; 2] = [Tab::Style, Tab::Numbers];
    const TABS: [(Icon, &str); 2] = [(Icon::Paint, "Style"), (Icon::LabelKind, "Numbers")];
}

/// `bar` in `style`'s preset: the style with the Customize Style fields (Divisions, Rotation,
/// Color and Fill) at their defaults. Where it is, its length and its numbers are kept.
fn preset(bar: &ScaleBar, style: ScaleBarStyle) -> ScaleBar {
    let defaults = ScaleBar::default();
    ScaleBar {
        style,
        divisions: defaults.divisions,
        rotation: defaults.rotation,
        color: defaults.color,
        fill: defaults.fill,
        ..bar.clone()
    }
}

/// Where the Customize Style row's open state is kept for the session.
pub(super) fn scale_bar_customize() -> egui::Id {
    egui::Id::unique("scale bar customize style")
}

impl PropertiesPanel {
    /// Whether the Numbers tab's link to the Artboards section was clicked since the last call.
    pub(crate) fn take_open_artboards(&mut self) -> bool {
        std::mem::take(&mut self.open_artboards)
    }

    /// A selected Scale bar: the header with the lock, then its sections. Each change is one
    /// `SetScaleBar`, and one Undo step.
    pub(super) fn scale_bar_properties(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        id: Id,
        bar: &ScaleBar,
    ) {
        let title = node_name(editor.map(), id);
        self.object_header(ui, editor, &[id], &title, "Scale Bar", |_| {});
        ui.add_space(theme::SPACING[2]);
        self.edit_scale_bar(ui, editor, id, bar);
    }

    /// Length and Unit, then the tabs, for the Scale bar `id`. Each change is one
    /// `SetScaleBar`, and one Undo step. Returns the bar as changed, if a field changed it.
    fn edit_scale_bar(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        id: Id,
        bar: &ScaleBar,
    ) -> Option<ScaleBar> {
        let mut next = bar.clone();
        let mut edit = self.scale_bar_sections(ui, &editor.map().canvas().scale.clone(), &mut next);
        // A click on the value already chosen changes nothing and makes no Undo step.
        edit.changed &= next != *bar;
        let changed = edit.changed.then(|| next.clone());
        self.live
            .apply(editor, edit, "Change Scale Bar", || Command::SetScaleBar {
                id,
                scale_bar: Box::new(next),
            });
        changed
    }

    /// Length and Unit, then the tabs, editing `bar` at the Map's `scale`.
    fn scale_bar_sections(&mut self, ui: &mut egui::Ui, scale: &Scale, bar: &mut ScaleBar) -> Edit {
        let edit = main_fields(ui, bar);
        let tabs = scale_bar_tabs(ui, bar, scale);
        self.open_artboards |= tabs.open_artboards;
        merge_edits(edit, tabs.edit)
    }

    /// The Cartography tool's Scale bar sections (#1198): the selected Scale bar's, which the
    /// next one placed starts from (however it was last changed), or with none selected, the
    /// settings for the next one, which are no edit to the Map.
    pub(super) fn cartography_scale_bar(&mut self, ui: &mut egui::Ui, editor: &mut Editor) {
        let selected = editor
            .cartography_target()
            .and_then(|id| Some((id, editor.scale_bar(id)?.clone())));
        if let Some((id, bar)) = selected {
            let changed = self.edit_scale_bar(ui, editor, id, &bar);
            editor.cartography_scale_bar = changed.unwrap_or(bar);
            return;
        }
        let scale = editor.map().canvas().scale.clone();
        self.scale_bar_sections(ui, &scale, &mut editor.cartography_scale_bar);
    }
}

/// Length and Unit, the fields under the Cartography tool's hint.
fn main_fields(ui: &mut egui::Ui, bar: &mut ScaleBar) -> Edit {
    let length = prop_widgets::slider(
        ui,
        &mut bar.length,
        &ScrubSpec::new("Length")
            .range(0.01, 1_000_000.0)
            .slider_max(1000.0)
            .logarithmic()
            .unit(bar.unit.abbreviation())
            .default_value(ScaleBar::default().length),
    );
    merge_edits(length, choice_row(ui, "Unit", &UNITS, &mut bar.unit))
}

/// The Style and Numbers tabs and the page of the one chosen. The tab is remembered for the
/// session.
pub(super) fn scale_bar_tabs(ui: &mut egui::Ui, bar: &mut ScaleBar, scale: &Scale) -> ScaleBarEdit {
    let id = egui::Id::unique("scale bar tab");
    let mut tab = ui
        .ctx()
        .data(|d| d.get_temp::<usize>(id))
        .unwrap_or(0)
        .min(Tab::ALL.len() - 1);
    ui.add_space(theme::SPACING[2]);
    if prop_widgets::segmented_tabs(ui, &Tab::TABS, &mut tab, false) {
        ui.ctx().data_mut(|d| d.insert_temp(id, tab));
    }
    match Tab::ALL[tab] {
        Tab::Style => ScaleBarEdit {
            edit: style_tab(ui, bar),
            open_artboards: false,
        },
        Tab::Numbers => numbers_tab(ui, bar, scale),
    }
}

/// The Style thumbnails, then Customize Style with Divisions, Rotation, Color and Fill
/// (docs/design/presets.md).
fn style_tab(ui: &mut egui::Ui, bar: &mut ScaleBar) -> Edit {
    let customize = scale_bar_customize();
    let modified = *bar != preset(bar, bar.style);
    let mut picked = None;
    ui.add_space(theme::SPACING[2]);
    let size = thumbnail_size(ui, THUMBNAIL);
    thumbnail_grid(ui, |ui| {
        for (style, name) in STYLES {
            let on = bar.style == style;
            let clicked = thumbnail_button_with(ui, name, size, on, on && modified, |ui, rect| {
                paint_thumbnail(ui, rect, style);
            });
            if clicked {
                // The chosen thumbnail opens or closes Customize; only the reset puts the
                // preset back.
                if on {
                    prop_widgets::toggle_disclosure(ui, customize);
                } else {
                    picked = Some(style);
                }
            }
        }
    });
    let row = prop_widgets::customize_row(ui, customize, "Style", modified);
    let mut edit = Edit::default();
    if row.open {
        edit = style_fields(ui, bar);
    }
    if let Some(style) = picked.or(row.reset.then_some(bar.style)) {
        *bar = preset(bar, style);
        edit = Edit::instant();
    }
    edit
}

/// Divisions, Rotation, Color and Fill.
fn style_fields(ui: &mut egui::Ui, bar: &mut ScaleBar) -> Edit {
    let defaults = ScaleBar::default();
    let mut divisions = f64::from(bar.divisions);
    let sliders = [
        prop_widgets::slider(
            ui,
            &mut divisions,
            &ScrubSpec::new("Divisions")
                .range(1.0, f64::from(MAX_SCALE_BAR_DIVISIONS))
                .slider_max(10.0)
                .step(1.0)
                .decimals(0)
                .default_value(f64::from(defaults.divisions)),
        ),
        prop_widgets::slider(
            ui,
            &mut bar.rotation,
            &ScrubSpec::new("Rotation")
                .range(-180.0, 180.0)
                .unit("°")
                .default_value(defaults.rotation),
        ),
    ];
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 1..=MAX_SCALE_BAR_DIVISIONS first"
    )]
    {
        bar.divisions = divisions
            .round()
            .clamp(1.0, f64::from(MAX_SCALE_BAR_DIVISIONS)) as u32;
    }
    let mut edit = sliders.into_iter().fold(Edit::default(), merge_edits);
    edit = merge_edits(edit, color_row(ui, "Color", &mut bar.color));
    merge_edits(edit, color_row(ui, "Fill", &mut bar.fill))
}

/// None, Ends or Each, then the Map's scale with the link to the Artboards section.
fn numbers_tab(ui: &mut egui::Ui, bar: &mut ScaleBar, scale: &Scale) -> ScaleBarEdit {
    ui.add_space(theme::SPACING[2]);
    let edit = choice_row(ui, "Numbers", &NUMBERS, &mut bar.labels);
    let text = format!(
        "{} {} per unit",
        scale.distance_per_unit,
        scale.unit.abbreviation()
    );
    prop_widgets::field_row(ui, "Map scale", Provenance::Plain, |ui| {
        ui.label(text);
    });
    let open_artboards = ui.link("Set the scale in Artboards").clicked();
    ScaleBarEdit {
        edit,
        open_artboards,
    }
}

/// A labelled segmented control over `options`. A value missing from `options` shows none
/// chosen.
fn choice_row<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    label: &str,
    options: &[(T, &str)],
    value: &mut T,
) -> Edit {
    let mut chosen = options
        .iter()
        .position(|&(option, _)| option == *value)
        .unwrap_or(usize::MAX);
    let names: Vec<&str> = options.iter().map(|&(_, name)| name).collect();
    let mut edit = Edit::default();
    prop_widgets::field_row(ui, label, Provenance::Plain, |ui| {
        if prop_widgets::segmented(ui, &names, &mut chosen)
            && let Some(&(option, _)) = options.get(chosen)
        {
            *value = option;
            edit = Edit::instant();
        }
    });
    edit
}

/// A small parchment card with a four-division bar in `style`, numbered at its ends, and its
/// unit under it, painted from [`ScaleBar::geometry`].
fn paint_thumbnail(ui: &egui::Ui, rect: egui::Rect, style: ScaleBarStyle) {
    let paper = Color::rgb(0xde, 0xd4, 0xbc);
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_FIELD, to_egui(paper));
    let sample = ScaleBar {
        style,
        labels: ScaleBarLabels::Ends,
        show_unit: false,
        ..ScaleBar::default()
    };
    let scale = Scale::new(1.0, DistanceUnit::Miles);
    let Some(geometry) = sample.geometry(&scale) else {
        return;
    };
    // The bar spans 80% of the card, centered, a little below the middle to leave room for
    // the numbers.
    let k = (rect.width() * 0.8 / sample.length as f32).max(0.01);
    let left = rect.left() + rect.width() * 0.1;
    let middle = rect.center().y;
    let at = |[x, y]: [f64; 2]| egui::pos2(left + x as f32 * k, middle + y as f32 * k);
    let ink = to_egui(sample.color);
    for block in &geometry.blocks {
        let color = if block.filled {
            ink
        } else {
            to_egui(sample.fill)
        };
        let points = block.corners.iter().map(|&p| at(p)).collect();
        painter.add(egui::Shape::convex_polygon(
            points,
            color,
            egui::Stroke::NONE,
        ));
    }
    let stroke = egui::Stroke::new((sample.thickness as f32 * k).max(1.0), ink);
    for &[a, b] in &geometry.lines {
        painter.line_segment([at(a), at(b)], stroke);
    }
    let font = egui::FontId::proportional(THUMBNAIL_TEXT);
    for label in &geometry.labels {
        painter.text(
            at(label.position),
            egui::Align2::CENTER_BOTTOM,
            &label.text,
            font.clone(),
            ink,
        );
    }
    let below = middle + (sample.height as f32 * k) / 2.0 + 2.0;
    painter.text(
        egui::pos2(rect.center().x, below),
        egui::Align2::CENTER_TOP,
        "Miles",
        font,
        ink,
    );
}

fn to_egui(color: Color) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(color.r, color.g, color.b, color.a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preset_keeps_where_the_bar_is_its_length_and_its_numbers() {
        let bar = ScaleBar {
            position: [4.0, 5.0],
            length: 300.0,
            unit: DistanceUnit::Leagues,
            labels: ScaleBarLabels::Ends,
            divisions: 7,
            rotation: 20.0,
            color: Color::rgb(1, 2, 3),
            fill: Color::rgb(4, 5, 6),
            ..ScaleBar::default()
        };
        assert_eq!(
            preset(&bar, ScaleBarStyle::DoubleLine),
            ScaleBar {
                style: ScaleBarStyle::DoubleLine,
                position: bar.position,
                length: bar.length,
                unit: bar.unit,
                labels: bar.labels,
                ..ScaleBar::default()
            }
        );
    }
}
