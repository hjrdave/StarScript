//! A Windrose's sections (issue 1195): Size and Rotation, then the Rose and Rhumb Lines tabs.
//!
//! The sections edit a [`Windrose`] value and say what changed, so the same sections can edit
//! a selected Windrose (through `SetWindrose`, one Undo step per change) or the Cartography
//! tool's settings for the next Windrose it places (#1198).

use eframe::egui;
use starscript_core::{
    AssetRef, Command, Id, MAX_PATH_WIDTH, MAX_RHUMB_LENGTH, MAX_RHUMB_LINES, MAX_WINDROSE_SIZE,
    MIN_PATH_WIDTH, MIN_WINDROSE_SIZE, Map, Node, Object, ObjectKind, PathPattern, RhumbLines,
    RoseStyle, WINDROSE_POINTS, Windrose,
};

use super::PropertiesPanel;
use super::map::{color_row, merge_edits};
use super::shore_presets::{thumbnail_button_with, thumbnail_grid};
use crate::editor::Editor;
use crate::icons::Icon;
use crate::layer_tree::node_name;
use crate::prop_widgets::{self, Edit, Provenance, ScrubSpec};
use crate::theme;

/// The paper the Rose thumbnails are drawn on.
const THUMBNAIL_PAPER: egui::Color32 = egui::Color32::from_rgb(0xde, 0xd4, 0xbc);

/// How long a custom Rhumb line starts, in sizes of its Windrose.
const CUSTOM_LENGTH_IN_SIZES: f64 = 4.0;

const PATTERNS: [(PathPattern, &str); 2] = [
    (PathPattern::Solid, "Solid"),
    (PathPattern::Dashed, "Dashed"),
];

/// A Windrose waiting for the Asset its "Use an Asset…" asked the Asset picker for.
#[derive(Default)]
pub(super) struct AssetRequest {
    /// Where the picked Asset goes.
    target: Option<AssetTarget>,
    /// The picker is to be opened; taken by the window.
    open: bool,
}

/// The Windrose a picked Asset goes to.
#[derive(Clone, Copy)]
enum AssetTarget {
    /// The Windrose with this id, as one Undo step.
    Placed(Id),
    /// The Cartography tool's settings for the next Windrose it places.
    Next,
}

/// What the Windrose sections did this frame.
pub(super) struct WindroseEdit {
    /// How the value changed: one Undo step per change, a slider drag being one.
    pub(super) edit: Edit,
    /// "Use an Asset…" was clicked: the caller has the Asset picker hand back the next Asset
    /// picked, for the rose.
    pub(super) pick_asset: bool,
}

/// The tabs under a Windrose's main fields.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum WindroseTab {
    Rose,
    RhumbLines,
}

impl WindroseTab {
    const ALL: [WindroseTab; 2] = [WindroseTab::Rose, WindroseTab::RhumbLines];
    const TABS: [(Icon, &str); 2] = [(Icon::Shape, "Rose"), (Icon::Nodes, "Rhumb Lines")];
}

/// The Windrose, if `id` is one.
pub(super) fn windrose_of(map: &Map, id: Id) -> Option<Windrose> {
    match map.node(id) {
        Some(Node::Object(Object {
            kind: ObjectKind::Windrose(windrose),
            ..
        })) => Some((**windrose).clone()),
        _ => None,
    }
}

fn set_windrose(id: Id, windrose: Windrose) -> Command {
    Command::SetWindrose {
        id,
        windrose: Box::new(windrose),
    }
}

impl PropertiesPanel {
    /// A selected Windrose: the breadcrumb with the lock, then [`windrose_sections`], each
    /// change one Undo step through `SetWindrose`.
    pub(super) fn windrose_properties(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        id: Id,
        windrose: &Windrose,
    ) {
        let title = node_name(editor.map(), id);
        self.object_header(ui, editor, &[id], &title, "Windrose", |_| {});
        ui.add_space(theme::SPACING[2]);
        self.edit_windrose(ui, editor, id, windrose);
    }

    /// [`windrose_sections`] for the Windrose `id`, each change one Undo step through
    /// `SetWindrose`. Returns the Windrose as changed, if a field changed it.
    fn edit_windrose(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        id: Id,
        windrose: &Windrose,
    ) -> Option<Windrose> {
        let asset_name = rose_asset_name(editor, windrose);
        let mut next = windrose.clone();
        let mut out = windrose_sections(ui, &mut next, asset_name.as_deref());
        // A pick that changes nothing makes no Undo step.
        out.edit.changed &= next != *windrose;
        let changed = out.edit.changed.then(|| next.clone());
        self.live.apply(editor, out.edit, "Change Windrose", || {
            set_windrose(id, next)
        });
        if out.pick_asset {
            self.windrose_asset = AssetRequest {
                target: Some(AssetTarget::Placed(id)),
                open: true,
            };
        }
        changed
    }

    /// The Cartography tool's Windrose sections (#1198): the selected Windrose's, which the
    /// next one placed starts from (however it was last changed), or with none selected, the
    /// settings for the next one, which are no edit to the Map.
    pub(super) fn cartography_windrose(&mut self, ui: &mut egui::Ui, editor: &mut Editor) {
        let selected = editor
            .cartography_target()
            .and_then(|id| Some((id, editor.windrose(id)?.clone())));
        if let Some((id, windrose)) = selected {
            let changed = self.edit_windrose(ui, editor, id, &windrose);
            editor.cartography_windrose = changed.unwrap_or(windrose);
            return;
        }
        let asset_name = rose_asset_name(editor, &editor.cartography_windrose);
        let out = windrose_sections(ui, &mut editor.cartography_windrose, asset_name.as_deref());
        if out.pick_asset {
            self.windrose_asset = AssetRequest {
                target: Some(AssetTarget::Next),
                open: true,
            };
        }
    }

    /// Whether "Use an Asset…" asked for the Asset picker since the last call. The Asset
    /// picked next goes to [`Self::use_picked_asset`].
    pub(crate) fn take_pick_asset(&mut self) -> bool {
        std::mem::take(&mut self.windrose_asset.open)
    }

    /// Makes `asset` the rose of the Windrose that asked for it, as one Undo step. Nothing
    /// happens when none asked, or it is no longer a Windrose.
    pub(crate) fn use_picked_asset(&mut self, editor: &mut Editor, asset: AssetRef) {
        let id = match self.windrose_asset.target.take() {
            Some(AssetTarget::Placed(id)) => id,
            Some(AssetTarget::Next) => {
                editor.cartography_windrose.rose = RoseStyle::Asset { asset };
                return;
            }
            None => return,
        };
        let Some(windrose) = windrose_of(editor.map(), id) else {
            return;
        };
        let next = Windrose {
            rose: RoseStyle::Asset { asset },
            ..windrose
        };
        // A refusal (a locked Windrose, say) shows in the status bar; there is nothing more to do.
        let _ = editor.run(set_windrose(id, next));
    }
}

/// The name of the Asset drawn for `windrose`'s rose, when it is one.
fn rose_asset_name(editor: &Editor, windrose: &Windrose) -> Option<String> {
    match &windrose.rose {
        RoseStyle::Asset { asset } => Some(editor.asset_card(asset).0),
        RoseStyle::Star { .. } => None,
    }
}

/// Size and Rotation, then the Rose and Rhumb Lines tabs, editing `windrose`. `asset_name`
/// names the rose's Asset, when it is one.
pub(super) fn windrose_sections(
    ui: &mut egui::Ui,
    windrose: &mut Windrose,
    asset_name: Option<&str>,
) -> WindroseEdit {
    let mut edit = main_fields(ui, windrose);
    let mut pick_asset = false;
    ui.add_space(theme::SPACING[2]);
    match windrose_tab(ui) {
        WindroseTab::Rose => {
            let (rose, pick) = rose_tab(ui, windrose, asset_name);
            edit = merge_edits(edit, rose);
            pick_asset = pick;
        }
        WindroseTab::RhumbLines => edit = merge_edits(edit, rhumb_lines_tab(ui, windrose)),
    }
    WindroseEdit { edit, pick_asset }
}

/// The Rose / Rhumb Lines control and the tab chosen: Rose until another is picked, then the
/// same for every Windrose for as long as the app is open.
fn windrose_tab(ui: &mut egui::Ui) -> WindroseTab {
    let id = egui::Id::unique("windrose tab");
    let mut tab = ui
        .ctx()
        .data(|d| d.get_temp::<usize>(id))
        .unwrap_or(0)
        .min(WindroseTab::ALL.len() - 1);
    if prop_widgets::segmented_tabs(ui, &WindroseTab::TABS, &mut tab, false) {
        ui.ctx().data_mut(|d| d.insert_temp(id, tab));
    }
    WindroseTab::ALL[tab]
}

fn main_fields(ui: &mut egui::Ui, windrose: &mut Windrose) -> Edit {
    let defaults = Windrose::default();
    let size = prop_widgets::slider(
        ui,
        &mut windrose.size,
        &ScrubSpec::new("Size")
            .range(MIN_WINDROSE_SIZE, MAX_WINDROSE_SIZE)
            .slider_max(1000.0)
            .logarithmic()
            .decimals(0)
            .unit("u")
            .default_value(defaults.size),
    );
    let rotation = prop_widgets::slider(
        ui,
        &mut windrose.rotation,
        &ScrubSpec::new("Rotation")
            .range(-180.0, 180.0)
            .unit("°")
            .default_value(0.0),
    );
    merge_edits(size, rotation)
}

/// The points thumbnails, then Customize Rose with Light and Dark (or the Asset drawn) and
/// "Use an Asset…". Picking a thumbnail gives the star that many points in the default
/// colors; the chosen one opens or closes Customize (docs/design/presets.md). Returns the edit
/// and whether "Use an Asset…" was clicked.
fn rose_tab(ui: &mut egui::Ui, windrose: &mut Windrose, asset_name: Option<&str>) -> (Edit, bool) {
    let customize = egui::Id::unique("windrose customize rose");
    let customized = windrose.rose != RoseStyle::default();
    let mut edit = Edit::default();
    let gap = theme::SPACING[1];
    let count = WINDROSE_POINTS.len() as f32;
    let side = ((ui.available_width() - (count - 1.0) * gap) / count).max(24.0);
    thumbnail_grid(ui, |ui| {
        for points in WINDROSE_POINTS {
            let on = windrose.points == points;
            let name = format!("{points} points");
            let clicked = thumbnail_button_with(
                ui,
                &name,
                egui::Vec2::splat(side),
                on,
                on && customized,
                |ui, rect| paint_rose(ui, rect, points),
            );
            if !clicked {
                continue;
            }
            if on {
                prop_widgets::toggle_disclosure(ui, customize);
            } else {
                windrose.points = points;
                windrose.rose = RoseStyle::default();
                edit = Edit::instant();
            }
        }
    });
    let row = prop_widgets::customize_row(ui, customize, "Rose", customized);
    if row.reset {
        windrose.rose = RoseStyle::default();
        return (Edit::instant(), false);
    }
    if !row.open {
        return (edit, false);
    }
    match &mut windrose.rose {
        RoseStyle::Star { light, dark } => {
            edit = merge_edits(edit, color_row(ui, "Light", light));
            edit = merge_edits(edit, color_row(ui, "Dark", dark));
        }
        RoseStyle::Asset { asset } => {
            let name = asset_name.map_or_else(|| asset.to_string(), str::to_owned);
            prop_widgets::field_row(ui, "Asset", Provenance::Plain, |ui| {
                ui.label(name);
            });
        }
    }
    let pick = ui.button("Use an Asset…").clicked();
    (edit, pick)
}

/// The switch, Count and Length, then Customize Rhumb Lines with Pattern, Width, Color and
/// Opacity. Its reset puts those four back to their defaults.
fn rhumb_lines_tab(ui: &mut egui::Ui, windrose: &mut Windrose) -> Edit {
    let points = windrose.points;
    let size = windrose.size;
    let lines = &mut windrose.rhumb_lines;
    let mut edit = Edit::default();
    if prop_widgets::switch_row(ui, "Rhumb lines", lines.shown) {
        lines.shown = !lines.shown;
        edit = Edit::instant();
    }

    let mut custom = lines.count.is_some();
    let names = [(false, "One per point"), (true, "Custom")];
    if choice_row(ui, "Count", &names, &mut custom) {
        lines.count = custom.then_some(points.min(MAX_RHUMB_LINES));
        edit = Edit::instant();
    }
    if let Some(count) = lines.count {
        let mut value = f64::from(count);
        let changed = prop_widgets::slider(
            ui,
            &mut value,
            &ScrubSpec::new("Lines")
                .range(1.0, f64::from(MAX_RHUMB_LINES))
                .step(1.0)
                .decimals(0)
                .default_value(f64::from(points)),
        );
        lines.count = Some(value.round().clamp(1.0, f64::from(MAX_RHUMB_LINES)) as u32);
        edit = merge_edits(edit, changed);
    }

    let mut custom = lines.length.is_some();
    let names = [(false, "To the edge"), (true, "Custom")];
    if choice_row(ui, "Length", &names, &mut custom) {
        lines.length =
            custom.then_some((size * CUSTOM_LENGTH_IN_SIZES).clamp(1.0, MAX_RHUMB_LENGTH));
        edit = Edit::instant();
    }
    if let Some(mut length) = lines.length {
        let changed = prop_widgets::slider(
            ui,
            &mut length,
            &ScrubSpec::new("Distance")
                .range(1.0, MAX_RHUMB_LENGTH)
                .slider_max(10_000.0)
                .logarithmic()
                .decimals(0)
                .unit("u"),
        );
        lines.length = Some(length.clamp(1.0, MAX_RHUMB_LENGTH));
        edit = merge_edits(edit, changed);
    }

    let customize = egui::Id::unique("windrose customize rhumb lines");
    let defaults = RhumbLines::default();
    let row =
        prop_widgets::customize_row(ui, customize, "Rhumb Lines", !same_look(lines, &defaults));
    if row.reset {
        lines.pattern = defaults.pattern;
        lines.thickness = defaults.thickness;
        lines.color = defaults.color;
        lines.opacity = defaults.opacity;
        return Edit::instant();
    }
    if row.open {
        edit = merge_edits(edit, rhumb_look(ui, lines, &defaults));
    }
    edit
}

/// Whether `lines` are drawn as `other` are: the same Pattern, Width, Color and Opacity.
fn same_look(lines: &RhumbLines, other: &RhumbLines) -> bool {
    lines.pattern == other.pattern
        && lines.thickness == other.thickness
        && lines.color == other.color
        && lines.opacity == other.opacity
}

/// Pattern, Width, Color and Opacity.
fn rhumb_look(ui: &mut egui::Ui, lines: &mut RhumbLines, defaults: &RhumbLines) -> Edit {
    let mut edit = Edit::default();
    let mut pattern = lines.pattern;
    if choice_row(ui, "Pattern", &PATTERNS, &mut pattern) {
        lines.pattern = pattern;
        edit = Edit::instant();
    }
    let width = prop_widgets::slider(
        ui,
        &mut lines.thickness,
        &ScrubSpec::new("Width")
            .range(MIN_PATH_WIDTH, MAX_PATH_WIDTH)
            .slider_max(20.0)
            .step(0.25)
            .decimals(2)
            .unit("u")
            .default_value(defaults.thickness),
    );
    edit = merge_edits(edit, width);
    edit = merge_edits(edit, color_row(ui, "Color", &mut lines.color));
    let mut opacity = f64::from(lines.opacity) * 100.0;
    let changed = prop_widgets::slider(
        ui,
        &mut opacity,
        &ScrubSpec::new("Opacity")
            .range(0.0, 100.0)
            .unit("%")
            .default_value(f64::from(defaults.opacity) * 100.0),
    );
    lines.opacity = (opacity / 100.0).clamp(0.0, 1.0) as f32;
    merge_edits(edit, changed)
}

/// A labelled segmented control over `options`. Returns whether a different one was picked.
fn choice_row<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    label: &str,
    options: &[(T, &str)],
    value: &mut T,
) -> bool {
    let mut chosen = options
        .iter()
        .position(|&(option, _)| option == *value)
        .unwrap_or(usize::MAX);
    let names: Vec<&str> = options.iter().map(|&(_, name)| name).collect();
    let mut changed = false;
    prop_widgets::field_row(ui, label, Provenance::Plain, |ui| {
        if prop_widgets::segmented(ui, &names, &mut chosen)
            && let Some(&(option, _)) = options.get(chosen)
            && option != *value
        {
            *value = option;
            changed = true;
        }
    });
    changed
}

/// A star of `points` points in the default colors, on paper, filling `rect`.
fn paint_rose(ui: &egui::Ui, rect: egui::Rect, points: u32) {
    ui.painter()
        .rect_filled(rect, theme::RADIUS_FIELD, THUMBNAIL_PAPER);
    let center = rect.center();
    let size = f64::from(rect.width().min(rect.height())) * 0.42;
    let star = Windrose::new([f64::from(center.x), f64::from(center.y)], size, points);
    let RoseStyle::Star { light, dark } = RoseStyle::default() else {
        return;
    };
    let color = |c: starscript_core::Color| egui::Color32::from_rgb(c.r, c.g, c.b);
    let mut mesh = egui::Mesh::default();
    for point in star.star() {
        for (triangle, fill) in [(point.light, color(light)), (point.dark, color(dark))] {
            let base = mesh.vertices.len() as u32;
            for [x, y] in triangle {
                mesh.colored_vertex(egui::pos2(x as f32, y as f32), fill);
            }
            mesh.add_triangle(base, base + 1, base + 2);
        }
    }
    ui.painter().add(mesh);
    // The dark outline keeps the light halves from melting into the paper.
    for point in star.star() {
        let outline = [point.light[2], point.light[1], point.dark[2]]
            .map(|[x, y]| egui::pos2(x as f32, y as f32));
        ui.painter().add(egui::Shape::line(
            outline.to_vec(),
            egui::Stroke::new(0.5, color(dark)),
        ));
    }
}
