//! The properties panel: shows and edits what is selected, through Commands.

mod background_thumbnails;
pub(crate) use background_thumbnails::install as install_background_thumbnails;
mod board;
mod fill_thumbnails;
pub(crate) use fill_thumbnails::install as install_fill_thumbnails;
mod header;
pub(crate) use board::BoardRequest;
mod label;
mod map;
mod object_style;
mod path;
mod path_tool;
mod river;
mod roughness_presets;
mod scale_bar;
mod shore;
mod shore_presets;
pub(crate) use shore_presets::install as install_shore_thumbnails;
mod stamp;
#[cfg(test)]
mod tests;
mod windrose;

use eframe::egui;
use starscript_core::{
    AssetRef, Color, Command, FillStyle, Id, Map, MapTemplate, Node, ObjectKind,
};

use self::object_style::{FillTarget, Frame};
use crate::asset_browser::ThumbArt;
use crate::editor::Editor;
use crate::icons::Icon;
use crate::label_styles::StylePreviews;
use crate::layer_tree::node_name;
use crate::prop_widgets::{self, Edit, LiveEdit, Provenance, SectionHeader};
use crate::theme;
use crate::tool_section::ToolSection;

#[derive(Default)]
pub(crate) struct PropertiesPanel {
    /// The text being typed for a Label, committed when the field loses focus.
    text_edit: Option<(Id, String)>,
    /// Turns the scrubs, sliders and swatches into one Undo step each.
    live: LiveEdit,
    /// "Manage Label styles…" was clicked; the window is opened by the owner of the tab.
    manage_label_styles: bool,
    /// The Label style picker's previews, kept while a style is unchanged.
    style_previews: StylePreviews,
    /// What the board buttons asked the window for.
    board_requests: Vec<board::BoardRequest>,
    /// What the Stamp tool's Asset card asked for.
    tool_section: ToolSection,
    /// The Stamp section's "Replace Asset" was clicked; the window opens the Assets section.
    open_assets: bool,
    /// A Scale bar's link to the Artboards section was clicked; the window opens it.
    open_artboards: bool,
    /// The selected Stamp's Asset and its thumbnail, loaded once per Asset.
    stamp_thumb: Option<(AssetRef, Option<ThumbArt>)>,
    /// The Canvas point that stays put when it is resized, as (column, row) of the 3×3
    /// anchor grid: 0 is left / top, 1 the middle, 2 right / bottom.
    canvas_anchor: (u8, u8),
    /// The board whose width and height are chained, and the aspect ratio (width over height)
    /// from when the chain was turned on, so repeated rounding cannot make it drift.
    chain_ratio: Option<(Id, f64)>,
    /// The board being resized by a drag, and its box when the drag began.
    resize_base: Option<(Id, starscript_core::Canvas)>,
    /// The templates whose look the background can take, read when the Map section first
    /// opens.
    templates: Option<Vec<MapTemplate>>,
    /// The Windrose whose "Use an Asset…" is waiting for the Asset picker.
    windrose_asset: windrose::AssetRequest,
}

/// A group of settings that may be inherited from a default: the value shown, where it
/// comes from, how an edit is written and how it is reset.
struct Inherit<'a, T> {
    /// The value of each selected item (one for a single item or a Map default). The fields
    /// show the first; where the others differ they show "Mixed". Never empty: every
    /// `Inherit` is built from at least one selected item or a Map default.
    members: &'a [T],
    provenance: Provenance,
    label: &'a str,
    /// The Command that gives member `index` the new value.
    set: &'a dyn Fn(usize, T) -> Command,
    /// Goes back to the default. `None` where there is nothing to go back to.
    reset: Option<Command>,
    /// What each member inherits, where the fields show one by one which override it. `None`:
    /// every field shows `provenance`.
    defaults: Option<Defaults<'a, T>>,
}

/// The defaults behind the members of an [`Inherit`], one per member.
struct Defaults<'a, T> {
    /// The default member `index` falls back to.
    values: &'a [T],
    /// The Command that makes member `index` follow its default again.
    clear: &'a dyn Fn(usize) -> Command,
}

impl<T: Clone> Inherit<'_, T> {
    fn current(&self) -> &T {
        // Never empty, see `members`.
        &self.members[0]
    }

    /// Whether the setting `field` reads differs between the members.
    fn mixed(&self, field: impl Fn(&T) -> f64) -> bool {
        let Some(first) = self.members.first().map(&field) else {
            return false;
        };
        self.members.iter().any(|m| field(m) != first)
    }

    /// How the setting `field` reads is shown: with defaults, overridden where it differs from
    /// the default of any member and plain where it follows them all; else `provenance`.
    fn provenance_of<V: PartialEq>(&self, field: impl Fn(&T) -> V) -> Provenance {
        let Some(defaults) = &self.defaults else {
            return self.provenance;
        };
        let differs = self
            .members
            .iter()
            .zip(defaults.values)
            .any(|(member, default)| field(member) != field(default));
        if differs {
            Provenance::Overridden
        } else {
            Provenance::Plain
        }
    }

    /// One Command per member, each with `apply` done to its own value, so the other settings
    /// of each item are kept.
    fn commands(&self, apply: impl Fn(&mut T)) -> Vec<Command> {
        self.members
            .iter()
            .enumerate()
            .map(|(i, member)| {
                let mut value = member.clone();
                apply(&mut value);
                (self.set)(i, value)
            })
            .collect()
    }
}

impl PropertiesPanel {
    /// Whether "Manage Label styles…" was clicked since the last call.
    pub(crate) fn take_manage_label_styles(&mut self) -> bool {
        std::mem::take(&mut self.manage_label_styles)
    }

    /// Whether the Stamp tool's Asset card or "Replace Asset" on a selected Stamp was clicked
    /// since the last call.
    pub(crate) fn take_open_assets(&mut self) -> bool {
        let replace = std::mem::take(&mut self.open_assets);
        self.tool_section.take_open_assets() || replace
    }

    /// The panel's header: the active tool's icon and name with its mode chip, while the tool
    /// has settings, is not Select or nothing is selected; with Select and a selection, the
    /// "Select" beside the Select tool's icon (the breadcrumb below names the selection).
    fn header(&self, ui: &mut egui::Ui, editor: &mut Editor) {
        let tool = editor.active_tool;
        let nothing = editor.selection().is_empty() && editor.selected_board().is_none();
        if !(crate::tool_section::has_settings(tool)
            || nothing
            || tool != crate::tools::ToolId::Select)
        {
            // A selected Label is titled by its kind, with the Label tool's icon; the
            // breadcrumb under it carries its name.
            if let [id] = editor.selection()
                && is_label(editor.map(), *id)
            {
                crate::shell::icon_header(ui, Icon::Label, "Label", |_| {});
                return;
            }
            // The breadcrumb under the header says which item is selected.
            let icon = crate::tool_section::icon(crate::tools::ToolId::Select);
            crate::shell::icon_header(ui, icon, "Select", |_| {});
            return;
        }
        let alt = ui.input(|i| i.modifiers.alt);
        let header = crate::tool_section::tool_header(editor, alt);
        // Only the chip carries the mode's color; the icon and title stay plain.
        crate::shell::icon_header(ui, crate::tool_section::icon(tool), header.name, |ui| {
            if let Some((text, danger)) = header.chip {
                crate::shell::mode_chip(ui, text, danger);
            }
        });
    }

    /// The panel: its header, then what the active tool or the selection shows. `show_bounds`
    /// is the Layers panel's Show Bounds, which the Land Brush's Selected Layer section shares.
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, editor: &mut Editor, show_bounds: &mut bool) {
        // A change ends when the pointer is released, or when Escape canceled it.
        self.live.apply(editor, Edit::default(), "", || {
            unreachable!("nothing changed")
        });
        let tool = editor.active_tool;
        // Every tool with settings is laid out like the Land Brush.
        let brush = crate::tool_section::has_settings(tool);
        if brush {
            // The brushes' sections pad themselves (prop_widgets::panel_section), from the
            // header's rule on.
            ui.spacing_mut().item_spacing.y = 0.0;
        }
        self.header(ui, editor);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // A tool with settings shows only those, so the selection's properties don't
                // sit above them. Select, Pan, Label and Canvas have none, and show the
                // selection's.
                let alt = ui.input(|i| i.modifiers.alt);
                if brush {
                    // The Land Brush, Water Brush and Stamp tool share one layout: the layer
                    // row, then the mode section, then for the brushes the Fill and Shore tabs
                    // of the Layer in the row (docs/design/design-system.md, Panels).
                    self.selected_layer(ui, editor, show_bounds);
                    if tool == crate::tools::ToolId::Stamp {
                        prop_widgets::panel_section(ui, false, |ui| {
                            self.stamp_settings(ui, editor, alt);
                        });
                    } else if tool == crate::tools::ToolId::Cartography {
                        prop_widgets::panel_section(ui, false, |ui| {
                            crate::tool_section::cartography_modes(ui, editor);
                            self.cartography_settings(ui, editor);
                        });
                    } else if tool == crate::tools::ToolId::Path {
                        // The Path style sections (#1206) follow the modes in Select and Edit
                        // Points, pointed at the selected Path; Draw's come with #1208.
                        prop_widgets::panel_section(ui, false, |ui| {
                            crate::tool_section::path_modes(ui, editor);
                        });
                    } else {
                        prop_widgets::panel_section(ui, true, |ui| {
                            crate::tool_section::tool_sections(ui, editor, alt);
                        });
                        self.brush_tabs(ui, editor);
                    }
                } else if tool == crate::tools::ToolId::Select || editor.selection().is_empty() {
                    // Other tools hide a selection but keep it for the way back; with none,
                    // the hint or a selected board still shows.
                    self.selection(ui, editor, show_bounds);
                }
            });
    }

    fn selection(&mut self, ui: &mut egui::Ui, editor: &mut Editor, show_bounds: &mut bool) {
        // Stamps name themselves in their header.
        if let Some(members) = stamp::stamps(editor.map(), editor.selection()) {
            self.stamp_properties(ui, editor, &members);
            return;
        }
        if let Some(members) = path::paths(editor.map(), editor.selection()) {
            self.path_properties(ui, editor, &members);
            return;
        }
        match editor.selection() {
            [] => {
                if !crate::tool_section::has_settings(editor.active_tool) {
                    caption(
                        ui,
                        "Nothing selected. The Map's own settings are in the Map section of the left bar, and the Canvas and Artboards in the Artboards section.",
                    );
                }
            }
            [id] => {
                let id = *id;
                match editor.map().node(id).cloned() {
                    // A Group's own fields are edited in the Layers panel.
                    Some(Node::Group(_)) => {
                        breadcrumb(ui, editor.map(), id);
                    }
                    Some(Node::Object(object)) if matches!(object.kind, ObjectKind::Label(_)) => {
                        let ObjectKind::Label(label) = object.kind else {
                            unreachable!("matched above")
                        };
                        self.label_properties(ui, editor, id, &label, show_bounds);
                    }
                    Some(Node::Object(starscript_core::Object {
                        kind: ObjectKind::ScaleBar(bar),
                        ..
                    })) => self.scale_bar_properties(ui, editor, id, &bar),
                    Some(Node::Object(starscript_core::Object {
                        kind: ObjectKind::Windrose(windrose),
                        ..
                    })) => {
                        self.windrose_properties(ui, editor, id, &windrose);
                    }
                    Some(Node::Object(object)) => {
                        self.object_properties(ui, editor, id, &object);
                    }
                    None => {}
                }
                path_tool::edit_points_button(ui, editor);
            }
            many => {
                let many = many.to_vec();
                let summary = selection_summary(editor.map(), &many);
                let all_objects = many
                    .iter()
                    .all(|&id| matches!(editor.map().node(id), Some(Node::Object(_))));
                if all_objects {
                    self.object_header(ui, editor, &many, &summary, "Objects", |_| {});
                } else {
                    heading(ui, &summary);
                }
                align_row(ui, editor);
                // Landmasses and Lakes share Roughness and Shore style; a setting that differs
                // between them shows "Mixed", and an edit sets all of them.
                self.object_roughness(ui, editor, &many, Frame::Section);
                self.object_shore(ui, editor, &many, Frame::Section);
                self.combine(ui, editor, Frame::Section);
            }
        }
    }

    /// A Landmass, Lake or River: the header with the lock, then for a River its own settings,
    /// Appearance and Shore style, and for a Landmass or Lake the Fill and Shore tabs.
    fn object_properties(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        id: Id,
        object: &starscript_core::Object,
    ) {
        let title = node_name(editor.map(), id);
        let noun = match object.kind {
            ObjectKind::Lake(_) => "Lake",
            ObjectKind::River(_) => "River",
            _ => "Landmass",
        };
        self.object_header(ui, editor, &[id], &title, noun, |_| {});
        if let ObjectKind::River(river) = &object.kind {
            self.river_section(ui, editor, id, river);
            if let Some(fill) = object.kind.fill() {
                let header = SectionHeader {
                    kind: "appearance",
                    title: "Appearance",
                    badge: None,
                    action: None,
                };
                prop_widgets::section(ui, header, |ui| {
                    self.fill(ui, editor, id, fill, Provenance::Plain);
                });
            }
            self.object_shore(ui, editor, &[id], Frame::Section);
            return;
        }
        self.object_tabs(ui, editor, id, false);
    }

    /// The Stamp tool's one section under its layer row (#1007): the modes and hint, then in
    /// Stamp mode the Asset card (which opens Assets) and the Stamp, Scatter and Randomize
    /// groups; in Erase, or with the erase modifier held, only the Size.
    fn stamp_settings(&mut self, ui: &mut egui::Ui, editor: &mut Editor, alt: bool) {
        crate::tool_section::stamp_modes(ui, editor);
        if editor.stamp_erasing(alt) {
            crate::tool_section::stamp_erase_size(ui, editor);
            return;
        }
        let art = editor
            .selected_asset
            .clone()
            .and_then(|asset| self.thumb_art(ui, editor, &asset));
        self.tool_section.stamp_asset(ui, editor, art);
        crate::tool_section::stamp_groups(ui, editor);
    }

    /// Under a brush's settings, the Fill and Shore tabs of the Layer in its layer row
    /// ([`brush_layer`]), each edit one Undo step as with Select. With none, the same tabs
    /// edit the session's settings for the next new Landmass, Lake or River, with no Undo
    /// step. The Water Brush's Erase makes nothing, so with no Layer it has no tabs.
    fn brush_tabs(&mut self, ui: &mut egui::Ui, editor: &mut Editor) {
        let layer = brush_layer(editor);
        let Some(id) = layer
            .target
            .or_else(|| layer.draft.map(|kind| editor.new_object(kind).id()))
        else {
            return;
        };
        // The last section: the tabs and their page, with no rule under it.
        prop_widgets::panel_section(ui, false, |ui| self.object_tabs(ui, editor, id, true));
    }

    /// The Fill and Shore tabs of Landmass or Lake `id`, or of the session's "new Landmass"
    /// settings when `id` is their draft: one section, the tabs and their contents, whose groups
    /// are headed by plain labels (docs/design/design-system.md, A tab's page). With Select (not `brush`) a
    /// Landmass's Shore tab ends with Combine; under the Land Brush it has none, since Combine
    /// is for the Selection.
    fn object_tabs(&mut self, ui: &mut egui::Ui, editor: &mut Editor, id: Id, brush: bool) {
        let Some(target) = TabTarget::of(editor, id) else {
            return;
        };
        match object_tab(ui) {
            ObjectTab::Fill => self.fill_tab(ui, editor, id, target),
            ObjectTab::Shore => {
                self.object_roughness(ui, editor, &[id], Frame::Tab);
                self.object_shore(ui, editor, &[id], Frame::Tab);
                if !brush && target.landmass && !target.draft {
                    self.combine(ui, editor, Frame::Tab);
                }
            }
        }
    }

    /// The Fill tab: for a Landmass, under a plain "Finish" heading, the finish thumbnails and
    /// the Customize row, whose dropdown starts with the Color; for a Lake, which has no finish,
    /// the Color alone with no heading. No heading repeats the tab's name
    /// (docs/design/design-system.md, A tab's page).
    fn fill_tab(&mut self, ui: &mut egui::Ui, editor: &mut Editor, id: Id, target: TabTarget) {
        let Some(fill) = target.fill else {
            return;
        };
        if target.landmass {
            prop_widgets::plain_section(ui, "Finish", |ui| {
                let customize = object_style::object_fill_customize();
                let style = target.fill_style;
                let color = (id, fill, target.fill_provenance);
                self.fill_style(
                    ui,
                    editor,
                    FillTarget::Landmass(id),
                    style,
                    (customize, Some(color)),
                );
            });
        } else {
            self.fill(ui, editor, id, fill, target.fill_provenance);
        }
    }

    /// The fill swatch, whose popover changes the fill live. Everything picked until the
    /// pointer is released is one Undo step. The "new Landmass" settings' reset arrow puts
    /// their fill back to the Map default.
    fn fill(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        id: Id,
        fill: Color,
        provenance: Provenance,
    ) {
        let mut color = Some(fill);
        let response =
            prop_widgets::swatch_shown_as(ui, "Fill color", "Color", &mut color, false, provenance);
        if response.edit.reset {
            if let Some(kind) = editor.draft(id).map(|draft| draft.kind()) {
                editor.new_object_mut(kind).fill = None;
            }
            return;
        }
        let fill = color.unwrap_or(fill);
        self.live
            .apply(editor, response.edit, "Change Fill", || Command::SetFill {
                ids: vec![id],
                fill,
            });
    }

    /// Union, Subtract and Split Apart, with the same rules as the Edit actions.
    fn combine(&mut self, ui: &mut egui::Ui, editor: &mut Editor, frame: Frame) {
        let header = SectionHeader {
            kind: "combine",
            title: "Combine",
            badge: None,
            action: None,
        };
        let body = |ui: &mut egui::Ui| {
            ui.horizontal(|ui| {
                let combine = editor.can_combine();
                if prop_widgets::icon_action_enabled(
                    ui,
                    Icon::Union,
                    "Union",
                    combine,
                    "Merge the selected Landmasses into the topmost one",
                ) {
                    editor.union_selection();
                }
                if prop_widgets::icon_action_enabled(
                    ui,
                    Icon::Subtract,
                    "Subtract",
                    combine,
                    "Cut the topmost selected Landmass out of the others",
                ) {
                    editor.subtract_selection();
                }
                if prop_widgets::icon_action_enabled(
                    ui,
                    Icon::SplitApart,
                    "Split Apart",
                    editor.can_split(),
                    "Make each part of the selected Landmasses a Landmass of its own",
                ) {
                    editor.split_selection();
                }
            });
            caption(
                ui,
                "Subtract removes the top Landmass from the one below it.",
            );
        };
        match frame {
            Frame::Section => {
                prop_widgets::section(ui, header, body);
            }
            Frame::Tab => prop_widgets::plain_section(ui, header.title, body),
        }
    }
}

/// The Layer a brush's layer row shows and its tabs edit, and when there is none, the kind
/// of Object whose draft the tabs edit instead.
pub(super) struct BrushLayer {
    /// The Landmass, Lake or River in the row.
    pub(super) target: Option<Id>,
    /// What the next stroke makes when there is no target: `None` for the Water Brush's
    /// Erase, which makes nothing.
    pub(super) draft: Option<crate::editor::DraftKind>,
    /// What the row says with no target.
    pub(super) empty: &'static str,
}

/// The layer row of the active tool: the Land Brush's Landmass, the Water Brush's Lake or
/// River as its mode picks ([`Editor::water_brush_target`]), or the Group the Stamp tool
/// places into ([`Editor::stamp_layer`]).
pub(super) fn brush_layer(editor: &Editor) -> BrushLayer {
    use crate::editor::{DraftKind, WaterMode};
    match editor.active_tool {
        crate::tools::ToolId::LandBrush => {
            return BrushLayer {
                target: editor.land_brush_target(),
                draft: Some(DraftKind::Landmass),
                empty: header::NO_LAYER,
            };
        }
        crate::tools::ToolId::Stamp => {
            return BrushLayer {
                target: editor.stamp_layer(),
                draft: None,
                empty: "Click the Canvas to place Stamps.",
            };
        }
        crate::tools::ToolId::Cartography => {
            return BrushLayer {
                target: editor.cartography_target(),
                draft: None,
                empty: cartography_empty(editor.cartography_mode),
            };
        }
        crate::tools::ToolId::Path => {
            return BrushLayer {
                target: editor.path_target(),
                draft: None,
                empty: path_tool::path_empty(editor.path_mode),
            };
        }
        _ => {}
    }
    let (draft, empty) = match editor.water_mode() {
        WaterMode::Lake => (Some(DraftKind::Lake), "Click the Canvas to create a Lake."),
        WaterMode::River => (
            Some(DraftKind::River),
            "Click the Canvas to create a River.",
        ),
        WaterMode::Erase => (None, "Erase cuts every Lake and River it touches."),
    };
    BrushLayer {
        target: editor.water_brush_target(),
        draft,
        empty,
    }
}

impl PropertiesPanel {
    /// The Cartography tool's settings sections, under its hint (#1198): those of the kind
    /// the mode places, or in Select mode of the selected kind (none with nothing selected).
    fn cartography_settings(&mut self, ui: &mut egui::Ui, editor: &mut Editor) {
        use crate::editor::CartographyMode;
        let windrose = match editor.cartography_mode {
            CartographyMode::Windrose => true,
            CartographyMode::ScaleBar => false,
            CartographyMode::Select => match editor.cartography_target() {
                Some(id) => editor.windrose(id).is_some(),
                None => return,
            },
        };
        ui.add_space(theme::SPACING[3]);
        if windrose {
            self.cartography_windrose(ui, editor);
        } else {
            self.cartography_scale_bar(ui, editor);
        }
    }
}

/// What the Cartography tool's Selected Layer section says with no Windrose or Scale bar
/// selected (#1194).
pub(super) fn cartography_empty(mode: crate::editor::CartographyMode) -> &'static str {
    use crate::editor::CartographyMode;
    match mode {
        CartographyMode::Select => "Click a Windrose or Scale Bar to select it.",
        CartographyMode::Windrose => "Click the Canvas to place a Windrose.",
        CartographyMode::ScaleBar => "Click the Canvas to place a Scale Bar.",
    }
}

/// What the Fill and Shore tabs show for a Landmass, a Lake, a River, or the settings for the
/// next new one.
struct TabTarget {
    /// A Landmass (or the "new Landmass" settings), with a Fill style; else a Lake or River.
    landmass: bool,
    /// A draft's settings, not an Object on the Map.
    draft: bool,
    /// The fill color shown.
    fill: Option<Color>,
    /// Where the fill color comes from: the "new Landmass" settings follow the Map default
    /// until set.
    fill_provenance: Provenance,
    /// The Fill style shown, the Map default where there is none of its own.
    fill_style: FillStyle,
}

impl TabTarget {
    /// The tabs' values for `id`: a Landmass, Lake or River on the Map, or the id of a draft.
    /// `None` for anything else.
    fn of(editor: &Editor, id: Id) -> Option<Self> {
        let map = editor.map();
        if let Some(draft) = object_style::draft(editor, id) {
            let defaults = map.defaults();
            return Some(TabTarget {
                landmass: draft.kind() == crate::editor::DraftKind::Landmass,
                draft: true,
                fill: Some(draft.fill.unwrap_or(draft.kind().default_fill(map))),
                fill_provenance: if draft.fill.is_some() {
                    Provenance::Overridden
                } else {
                    Provenance::Inherited
                },
                fill_style: draft
                    .fill_style
                    .clone()
                    .unwrap_or_else(|| defaults.fill_style.clone()),
            });
        }
        let Some(Node::Object(object)) = map.node(id) else {
            return None;
        };
        let landmass = match object.kind {
            ObjectKind::Landmass(_) => true,
            ObjectKind::Lake(_) | ObjectKind::River(_) => false,
            _ => return None,
        };
        Some(TabTarget {
            landmass,
            draft: false,
            fill: object.kind.fill(),
            fill_provenance: Provenance::Plain,
            fill_style: map.fill_style(id),
        })
    }
}

/// The tabs of a Landmass or Lake, and of the Land Brush's "new Landmass" settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ObjectTab {
    Fill,
    Shore,
}

impl ObjectTab {
    const ALL: [ObjectTab; 2] = [ObjectTab::Fill, ObjectTab::Shore];
    const TABS: [(Icon, &str); 2] = [(Icon::PaintBucket, "Fill"), (Icon::Waves, "Shore")];
}

/// Where the chosen tab is kept in UI memory: for as long as the app is open, and the same for
/// every Landmass and Lake, so selecting another keeps the tab.
fn object_tab_id() -> egui::Id {
    egui::Id::unique("object panel tab")
}

/// The segmented Fill / Shore control of a Landmass or Lake, and the tab chosen. Shore until
/// another is picked.
fn object_tab(ui: &mut egui::Ui) -> ObjectTab {
    let id = object_tab_id();
    let mut tab = ui
        .ctx()
        .data(|d| d.get_temp::<usize>(id))
        .unwrap_or(1)
        .min(ObjectTab::ALL.len() - 1);
    if prop_widgets::segmented_tabs(ui, &ObjectTab::TABS, &mut tab, false) {
        ui.ctx().data_mut(|d| d.insert_temp(id, tab));
    }
    ObjectTab::ALL[tab]
}

/// "Group › Object" for a selected Object, or the Group's own name.
/// Whether `id` is a Label.
fn is_label(map: &Map, id: Id) -> bool {
    matches!(
        map.node(id),
        Some(Node::Object(object)) if matches!(object.kind, ObjectKind::Label(_))
    )
}

fn breadcrumb(ui: &mut egui::Ui, map: &Map, id: Id) {
    let text = match (map.node(id), map.parent(id)) {
        (Some(Node::Object(_)), Some(group)) => {
            format!("{} › {}", node_name(map, group), node_name(map, id))
        }
        _ => node_name(map, id),
    };
    heading(ui, &text);
}

fn heading(ui: &mut egui::Ui, text: &str) {
    let palette = theme::palette(ui.ctx());
    ui.label(
        egui::RichText::new(text)
            .size(theme::BODY)
            .color(palette.text_secondary),
    );
}

fn caption(ui: &mut egui::Ui, text: &str) {
    let palette = theme::palette(ui.ctx());
    ui.label(
        egui::RichText::new(text)
            .size(theme::CAPTION)
            .color(palette.text_tertiary),
    );
}

/// A quiet caption that starts a group of rows inside a section ("Water", "Texture"): 8 above
/// and 4 below, sentence case. Painted, so it adds no accessible node.
fn group_caption(ui: &mut egui::Ui, text: &str) {
    let palette = theme::palette(ui.ctx());
    ui.add_space(theme::SPACING[3]);
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        egui::FontId::proportional(theme::CAPTION),
        palette.text_tertiary,
    );
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), galley.size().y),
        egui::Sense::hover(),
    );
    ui.painter().galley(rect.min, galley, palette.text_tertiary);
    ui.add_space(theme::SPACING[1]);
}

/// [`group_caption`] with the reset icon at its right end while `differs`, which puts the
/// group back to the preset `preset` (docs/design/presets.md). Returns whether it was clicked.
fn group_caption_with_reset(ui: &mut egui::Ui, text: &str, preset: &str, differs: bool) -> bool {
    if !differs {
        group_caption(ui, text);
        return false;
    }
    let palette = theme::palette(ui.ctx());
    ui.add_space(theme::SPACING[3]);
    let ((), reset) = prop_widgets::section_heading(ui, text, preset, true, |ui| {
        ui.label(
            egui::RichText::new(text)
                .size(theme::CAPTION)
                .color(palette.text_tertiary),
        );
    });
    ui.add_space(theme::SPACING[1]);
    reset
}

/// "2 Landmasses + 1 Lake": what a multi-selection holds.
/// The align and distribute buttons for a selection of several Objects (issue 772): one row,
/// or in a narrow panel the distribute buttons on a row of their own.
fn align_row(ui: &mut egui::Ui, editor: &mut Editor) {
    use crate::editor::{Alignment, ButtonIcon, Distribute};
    let can_align = editor.can_align();
    let can_distribute = editor.can_distribute();
    let gap = theme::SPACING[0];
    let between = theme::SPACING[2];
    let button = prop_widgets::ICON_BUTTON.x;
    let buttons = (Alignment::ALL.len() + Distribute::ALL.len()) as f32;
    let one_row = buttons * button + (buttons - 2.0) * gap + between;
    let wide = ui.available_width() >= one_row;
    let aligned = |ui: &mut egui::Ui, editor: &mut Editor| {
        for align in Alignment::ALL {
            if prop_widgets::icon_action_enabled(
                ui,
                align.icon(),
                align.label(),
                can_align,
                align.label(),
            ) {
                editor.align_selection(align);
            }
        }
    };
    let distributed = |ui: &mut egui::Ui, editor: &mut Editor| {
        for distribute in Distribute::ALL {
            if prop_widgets::icon_action_enabled(
                ui,
                distribute.icon(),
                distribute.label(),
                can_distribute,
                "Spread three or more Objects out with equal gaps",
            ) {
                editor.distribute_selection(distribute);
            }
        }
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        aligned(ui, editor);
        if wide {
            ui.add_space(between - gap);
            distributed(ui, editor);
        }
    });
    if !wide {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            distributed(ui, editor);
        });
    }
}

fn selection_summary(map: &Map, ids: &[Id]) -> String {
    const KINDS: [(&str, &str); 9] = [
        ("Group", "Groups"),
        ("Landmass", "Landmasses"),
        ("Lake", "Lakes"),
        ("River", "Rivers"),
        ("Stamp", "Stamps"),
        ("Label", "Labels"),
        ("Path", "Paths"),
        ("Windrose", "Windroses"),
        ("Scale Bar", "Scale Bars"),
    ];
    let mut counts = [0usize; 9];
    for &id in ids {
        let kind = match map.node(id) {
            Some(Node::Group(_)) => 0,
            Some(Node::Object(object)) => match object.kind {
                ObjectKind::Landmass(_) => 1,
                ObjectKind::Lake(_) => 2,
                ObjectKind::River(_) => 3,
                ObjectKind::Stamp(_) => 4,
                ObjectKind::Label(_) => 5,
                ObjectKind::Path(_) => 6,
                ObjectKind::Windrose(_) => 7,
                ObjectKind::ScaleBar(_) => 8,
            },
            None => continue,
        };
        counts[kind] += 1;
    }
    KINDS
        .iter()
        .zip(counts)
        .filter(|&(_, n)| n > 0)
        .map(|(&(one, many), n)| format!("{n} {}", if n == 1 { one } else { many }))
        .collect::<Vec<_>>()
        .join(" + ")
}
