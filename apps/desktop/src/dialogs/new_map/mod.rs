//! The New Map dialog: the Canvas size and real-world scale a new Map starts with. The Map
//! itself comes from the starter template (see [`start_map`]).

mod land;

use std::path::{Path, PathBuf};

use eframe::egui;
use serde::{Deserialize, Serialize};
use starscript_core::asset::TrashError;
use starscript_core::{
    BackgroundTexture, Canvas, DefaultGroups, DistanceUnit, LabelStyles, Map, MapTemplate, Scale,
    TemplateError,
};

use self::land::LandChoice;
pub(crate) use self::land::start_map_with_land;
use crate::editor::WizardSettings;
use crate::{dialog, file_actions, landmass_wizard, theme};

/// The smallest and largest side of a Canvas, in nominal pixels.
pub const SIDE_RANGE: std::ops::RangeInclusive<u32> = 256..=16384;

/// What the dialog starts with: the Standard preset.
const DEFAULT_SIDES: (u32, u32) = (4096, 3072);

/// A Canvas size offered by name, given the long side across (or square).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SizePreset {
    pub name: &'static str,
    pub width: u32,
    pub height: u32,
}

/// The sizes the Preset menu offers, in its order.
pub const SIZE_PRESETS: [SizePreset; 6] = [
    SizePreset {
        name: "HD",
        width: 1920,
        height: 1080,
    },
    SizePreset {
        name: "4K",
        width: 3840,
        height: 2160,
    },
    SizePreset {
        name: "Standard",
        width: DEFAULT_SIDES.0,
        height: DEFAULT_SIDES.1,
    },
    SizePreset {
        name: "Square",
        width: 4096,
        height: 4096,
    },
    SizePreset {
        name: "A4 at 300 DPI",
        width: 3508,
        height: 2480,
    },
    SizePreset {
        name: "A3 at 300 DPI",
        width: 4961,
        height: 3508,
    },
];

/// Which way round the Canvas is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Orientation {
    /// Wider than tall.
    Landscape,
    /// Taller than wide.
    Portrait,
    /// As wide as tall.
    Square,
}

impl Orientation {
    pub const ALL: [Orientation; 3] = [
        Orientation::Landscape,
        Orientation::Portrait,
        Orientation::Square,
    ];
    const LABELS: [&'static str; 3] = ["Landscape", "Portrait", "Square"];

    /// The orientation of a `width` × `height` Canvas.
    pub fn of(width: u32, height: u32) -> Self {
        match width.cmp(&height) {
            std::cmp::Ordering::Greater => Orientation::Landscape,
            std::cmp::Ordering::Less => Orientation::Portrait,
            std::cmp::Ordering::Equal => Orientation::Square,
        }
    }

    /// `width` × `height` turned this way round: the longer side across for Landscape, down
    /// for Portrait. Square makes the height the width. A square size stays square.
    pub fn apply(self, width: u32, height: u32) -> (u32, u32) {
        let (long, short) = (width.max(height), width.min(height));
        match self {
            Orientation::Landscape => (long, short),
            Orientation::Portrait => (short, long),
            Orientation::Square => (width, width),
        }
    }
}
const DEFAULT_DISTANCE: f64 = 0.25;
const DEFAULT_UNIT: DistanceUnit = DistanceUnit::Miles;
/// Where the remembered settings ("Use these settings next time") are stored.
const STORAGE_KEY: &str = "new_map_settings";

/// The settings remembered for the next New Map, by "Use these settings next time".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Remembered {
    width: u32,
    height: u32,
    distance: f64,
    unit: DistanceUnit,
    /// The file-name id of the template; the first one is used if it is gone.
    template: Option<String>,
    /// The Amount and Feature size of random land, or `None` for no land. The seed is not kept,
    /// so each Map gets land of its own.
    #[serde(default)]
    land: Option<(f64, f64)>,
}

/// A new Map from the starter template, with `canvas`, and the Groups new Objects go into at
/// first. If the template can't be read, the Map is blank apart from the starter Label styles,
/// and the problem is returned beside it.
pub fn start_map(canvas: Canvas) -> (Map, DefaultGroups, Option<String>) {
    start_map_from(MapTemplate::starter(), canvas)
}

/// Like [`start_map`], from any template that was loaded.
pub fn start_map_from(
    template: Result<MapTemplate, TemplateError>,
    canvas: Canvas,
) -> (Map, DefaultGroups, Option<String>) {
    match template {
        // Each new Map draws its own sheet of the template's background, so no two match.
        Ok(template) => (
            template.new_map_with_seed(canvas, BackgroundTexture::random_seed()),
            template.default_groups(),
            None,
        ),
        Err(err) => (
            Map::new(canvas).with_label_styles(LabelStyles::starter()),
            DefaultGroups::default(),
            Some(format!("Couldn’t read the starter template: {err}")),
        ),
    }
}

/// The width of a template card and of the preview above the cards, in points.
const CARD_WIDTH: f32 = 128.0;
const CARD_GAP: f32 = 8.0;
const CARDS_PER_ROW: usize = 3;
const CARD_THUMB_HEIGHT: f32 = 80.0;
/// The height of a template card: its thumbnail and its name.
const CARD_HEIGHT: f32 = CARD_THUMB_HEIGHT + 26.0;
/// How many rows of template cards show before the rest scroll.
const CARD_ROWS_SHOWN: usize = 2;
const PREVIEW_HEIGHT: f32 = 170.0;
/// The height of the dialog around its settings: its margins, title and buttons, and some room
/// to the window's edges.
const DIALOG_CHROME: f32 = 150.0;

/// What Create makes a Map from.
pub struct NewMap {
    pub canvas: Canvas,
    pub template: Result<MapTemplate, TemplateError>,
    /// The random land it starts with, or `None` for none.
    pub land: Option<WizardSettings>,
}

pub struct NewMapDialog {
    pub open: bool,
    width: u32,
    height: u32,
    distance: f64,
    unit: DistanceUnit,
    /// Every template that could be loaded, the built-in ones first.
    templates: Vec<MapTemplate>,
    /// What went wrong with the template files that could not be loaded.
    problems: Vec<String>,
    /// The Land row: none, or random land.
    land: LandChoice,
    /// The index in `templates` of the one the Map will start from.
    selected: usize,
    /// The folder user templates are read from.
    user_dir: Option<PathBuf>,
    /// The index in `templates` of the user template a Delete asked about; the dialog
    /// confirms before it is trashed.
    delete_prompt: Option<usize>,
    /// Moves a template file to the Trash; tests swap it for one that touches nothing.
    trash: fn(&Path) -> Result<(), TrashError>,
    /// The "Use these settings next time" checkbox.
    remember: bool,
    /// The settings the last Create remembered, kept in the app's storage.
    remembered: Option<Remembered>,
}

impl Default for NewMapDialog {
    fn default() -> Self {
        Self::with_user_dir(MapTemplate::user_dir())
    }
}

impl NewMapDialog {
    /// A dialog that lists the user templates found in `user_dir` beside the built-in ones.
    pub fn with_user_dir(user_dir: Option<PathBuf>) -> Self {
        let mut dialog = Self {
            open: false,
            width: DEFAULT_SIDES.0,
            height: DEFAULT_SIDES.1,
            distance: DEFAULT_DISTANCE,
            unit: DEFAULT_UNIT,
            land: LandChoice::default(),
            templates: Vec::new(),
            problems: Vec::new(),
            selected: 0,
            user_dir,
            delete_prompt: None,
            trash: file_actions::move_to_trash,
            remember: false,
            remembered: None,
        };
        dialog.reload();
        dialog
    }

    /// Starts from the settings a Create with "Use these settings next time" stored, if there
    /// are any and they make a Canvas. A remembered template that is gone selects the first.
    pub fn load_remembered(&mut self, storage: Option<&dyn eframe::Storage>) {
        let Some(remembered) = storage
            .and_then(|storage| storage.get_string(STORAGE_KEY))
            .and_then(|json| serde_json::from_str::<Remembered>(&json).ok())
        else {
            return;
        };
        let before = (self.width, self.height, self.distance, self.unit);
        (self.width, self.height) = (remembered.width, remembered.height);
        (self.distance, self.unit) = (remembered.distance, remembered.unit);
        if self.problem().is_some() {
            (self.width, self.height, self.distance, self.unit) = before;
            return;
        }
        let found = remembered
            .template
            .as_deref()
            .is_some_and(|id| self.select(id));
        if !found {
            self.selected = 0;
        }
        if let Some((land, scale)) = remembered.land {
            self.land = LandChoice::random(land, scale);
        }
        self.remember = true;
        self.remembered = Some(remembered);
    }

    /// Stores the remembered settings for the next launch, or forgets them if the last Create
    /// had "Use these settings next time" off.
    pub fn store(&self, storage: &mut dyn eframe::Storage) {
        let Some(remembered) = &self.remembered else {
            storage.remove_string(STORAGE_KEY);
            return;
        };
        match serde_json::to_string(remembered) {
            Ok(json) => storage.set_string(STORAGE_KEY, json),
            Err(err) => eprintln!("could not store the New Map settings: {err}"),
        }
    }

    /// Whether "Use these settings next time" is ticked.
    pub fn remember(&self) -> bool {
        self.remember
    }

    /// Ticks or clears "Use these settings next time".
    pub fn set_remember(&mut self, remember: bool) {
        self.remember = remember;
    }

    /// The folder user templates are read from and saved to.
    pub fn user_dir(&self) -> Option<&Path> {
        self.user_dir.as_deref()
    }

    /// Reads the templates again, keeping the selected one selected if it is still there.
    pub fn reload(&mut self) {
        let kept = self
            .templates
            .get(self.selected)
            .map(|t| t.name().to_owned());
        let (templates, problems) = MapTemplate::load_all_with_user(self.user_dir.as_deref());
        self.templates = templates;
        self.problems = problems.iter().map(ToString::to_string).collect();
        self.selected = kept
            .and_then(|name| self.templates.iter().position(|t| t.name() == name))
            .unwrap_or(0);
    }

    /// Selects the template with the given name, as after saving one. Returns whether there
    /// is one.
    pub fn select_named(&mut self, name: &str) -> bool {
        match self.templates.iter().position(|t| t.name() == name) {
            Some(index) => {
                self.selected = index;
                true
            }
            None => false,
        }
    }

    /// Why some template files were left out of the list, one message each.
    pub fn problems(&self) -> &[String] {
        &self.problems
    }

    /// Sets what moves a template to the Trash, for tests.
    pub fn set_trash(&mut self, trash: fn(&Path) -> Result<(), TrashError>) {
        self.trash = trash;
    }

    /// Whether the delete-template confirmation is showing, for tests.
    pub fn delete_prompt_open(&self) -> bool {
        self.delete_prompt.is_some()
    }

    /// The templates on offer, the starter first.
    pub fn templates(&self) -> &[MapTemplate] {
        &self.templates
    }

    /// The name of the template the Map will start from.
    pub fn selected_name(&self) -> Option<&str> {
        self.templates.get(self.selected).map(MapTemplate::name)
    }

    /// Selects the template with the given file-name id. Returns whether there is one.
    pub fn select(&mut self, id: &str) -> bool {
        match self.templates.iter().position(|t| t.id() == id) {
            Some(index) => {
                self.selected = index;
                true
            }
            None => false,
        }
    }

    /// The template to start the Map from, or the starter's own error if none could be loaded.
    pub fn chosen_template(&self) -> Result<MapTemplate, TemplateError> {
        match self.templates.get(self.selected) {
            Some(template) => Ok(template.clone()),
            None => MapTemplate::starter(),
        }
    }

    /// Why the settings can't make a Canvas, if they can't.
    pub fn problem(&self) -> Option<String> {
        if !SIDE_RANGE.contains(&self.width) || !SIDE_RANGE.contains(&self.height) {
            return Some(format!(
                "Each side must be from {} to {} pixels.",
                SIDE_RANGE.start(),
                SIDE_RANGE.end()
            ));
        }
        if !(self.distance.is_finite() && self.distance > 0.0) {
            return Some("The scale must be greater than 0.".into());
        }
        None
    }

    /// The Canvas the settings describe, unless they have a [`problem`](Self::problem).
    pub fn canvas(&self) -> Option<Canvas> {
        self.problem().is_none().then(|| {
            Canvas::new(
                self.width,
                self.height,
                Scale::new(self.distance, self.unit),
            )
        })
    }

    /// The size preset the Canvas size is, either way round; `None` for a custom size.
    pub fn preset(&self) -> Option<SizePreset> {
        SIZE_PRESETS.into_iter().find(|preset| {
            (preset.width, preset.height) == (self.width, self.height)
                || (preset.height, preset.width) == (self.width, self.height)
        })
    }

    /// Sets the Canvas size to `preset`, keeping the orientation unless the preset is square.
    pub fn choose_preset(&mut self, preset: SizePreset) {
        (self.width, self.height) = match Orientation::of(self.width, self.height) {
            Orientation::Portrait => Orientation::Portrait.apply(preset.width, preset.height),
            _ => (preset.width, preset.height),
        };
    }

    /// The orientation of the Canvas size.
    pub fn orientation(&self) -> Orientation {
        Orientation::of(self.width, self.height)
    }

    /// Turns the Canvas size to `orientation`.
    pub fn set_orientation(&mut self, orientation: Orientation) {
        (self.width, self.height) = orientation.apply(self.width, self.height);
    }

    /// The Canvas size, width then height, in nominal pixels.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// What the Canvas takes in memory at 1x, like "About 48 MB in memory".
    pub fn memory(&self) -> String {
        format!(
            "About {} in memory",
            crate::export_dialog::image_memory(self.width, self.height)
        )
    }

    /// The real-world area the Canvas covers, like "1,024 × 768 mi".
    pub fn coverage(&self) -> String {
        coverage_text(self.width, self.height, self.distance, self.unit)
    }

    /// Shows the dialog while it is open. Once the user presses Create, returns what to
    /// make the Map from.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<NewMap> {
        if !self.open {
            return None;
        }
        let mut created = None;
        let mut canceled = false;
        let width = CARD_WIDTH * CARDS_PER_ROW as f32 + CARD_GAP * (CARDS_PER_ROW - 1) as f32;
        let shown = dialog::show(ctx, "new_map", "New Map", width, |ui| {
            // In a window too short for all of it the settings scroll, so the buttons stay on
            // screen.
            let room = (ui.ctx().content_rect().height() - DIALOG_CHROME).max(PREVIEW_HEIGHT);
            egui::ScrollArea::vertical()
                .id_salt("new map")
                .max_height(room)
                // All of it from the first frame, or the dialog grows over several.
                .min_scrolled_height(room)
                .show(ui, |ui| self.settings(ui, width));
            let problem = self.problem();
            dialog::buttons(ui, |ui| {
                if dialog::primary_button(ui, problem.is_none(), "Create").clicked() {
                    created = self.canvas();
                }
                if ui.button("Cancel").clicked() {
                    canceled = true;
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.checkbox(&mut self.remember, "Use these settings next time");
                });
            });
        });
        self.delete_dialog(ctx);
        if created.is_none() && self.delete_prompt.is_none() && dialog::enter_confirms(ctx) {
            created = self.canvas();
        }
        if canceled || shown.canceled {
            // The checkbox only takes effect on Create.
            self.remember = self.remembered.is_some();
        }
        if created.is_some() || canceled || shown.canceled {
            self.open = false;
        }
        let canvas = created?;
        // Before `create`, which may put the settings back.
        let land = self.land.wizard();
        Some(NewMap {
            canvas,
            template: self.create(),
            land,
        })
    }

    /// What pressing Create does besides making the Canvas: remembers the settings, or forgets
    /// them and goes back to the built-in ones. Returns the template to start the Map from.
    pub fn create(&mut self) -> Result<MapTemplate, TemplateError> {
        let template = self.chosen_template();
        if self.remember {
            self.remembered = Some(Remembered {
                width: self.width,
                height: self.height,
                distance: self.distance,
                unit: self.unit,
                template: self.templates.get(self.selected).map(|t| t.id().to_owned()),
                land: self.land.wizard().map(|w| (w.land, w.scale)),
            });
            self.land.new_seed();
        } else {
            self.remembered = None;
            (self.width, self.height) = DEFAULT_SIDES;
            (self.distance, self.unit) = (DEFAULT_DISTANCE, DEFAULT_UNIT);
            self.land = LandChoice::default();
            self.selected = 0;
        }
        template
    }
}

impl NewMapDialog {
    /// Everything between the dialog's title and its buttons.
    fn settings(&mut self, ui: &mut egui::Ui, width: f32) {
        if !self.templates.is_empty() {
            self.template_picker(ui, width);
            ui.add_space(12.0);
        }
        if !self.problems.is_empty() {
            let danger = theme::palette(ui.ctx()).danger;
            for problem in &self.problems {
                ui.colored_label(danger, problem);
            }
            ui.add_space(12.0);
        }
        egui::Grid::new("new map settings")
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                self.size_rows(ui);
                let label = ui.label("Width");
                ui.add(
                    egui::DragValue::new(&mut self.width)
                        .range(SIDE_RANGE)
                        .suffix(" px"),
                )
                .labelled_by(label.id);
                ui.end_row();
                let label = ui.label("Height");
                ui.add(
                    egui::DragValue::new(&mut self.height)
                        .range(SIDE_RANGE)
                        .suffix(" px"),
                )
                .labelled_by(label.id);
                ui.end_row();
                let label = ui.label("One pixel is");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::DragValue::new(&mut self.distance)
                            .speed(0.01)
                            .range(0.0001..=100_000.0),
                    )
                    .labelled_by(label.id);
                    egui::ComboBox::from_id_salt("new map unit")
                        .selected_text(unit_name(self.unit))
                        .show_ui(ui, |ui| {
                            for unit in [
                                DistanceUnit::Miles,
                                DistanceUnit::Kilometres,
                                DistanceUnit::Leagues,
                            ] {
                                ui.selectable_value(&mut self.unit, unit, unit_name(unit));
                            }
                        })
                        .response
                        .accessible_name("Unit");
                });
                ui.end_row();
                self.land.row(ui);
            });
        self.land.setting_rows(ui);
        ui.add_space(8.0);
        let problem = self.problem();
        let p = theme::palette(ui.ctx());
        match &problem {
            Some(problem) => {
                ui.colored_label(p.danger, problem);
            }
            None => {
                ui.label(egui::RichText::new(self.coverage()).color(p.text_secondary));
                ui.label(egui::RichText::new(self.memory()).color(p.text_secondary));
            }
        }
    }

    /// The Preset menu and the Orientation switch, as two rows of the settings grid.
    fn size_rows(&mut self, ui: &mut egui::Ui) {
        let label = ui.label("Preset");
        let shown = match self.preset() {
            Some(preset) => {
                let (width, height) = self.size();
                format!("{} · {width} × {height}", preset.name)
            }
            None => "Custom".to_owned(),
        };
        let mut chosen = None;
        egui::ComboBox::from_id_salt("new map preset")
            .selected_text(shown)
            .width(220.0)
            .show_ui(ui, |ui| {
                for preset in SIZE_PRESETS {
                    let text = format!("{} · {} × {}", preset.name, preset.width, preset.height);
                    if ui
                        .selectable_label(self.preset() == Some(preset), text)
                        .clicked()
                    {
                        chosen = Some(preset);
                    }
                }
            })
            .response
            .labelled_by(label.id);
        if let Some(preset) = chosen {
            self.choose_preset(preset);
        }
        ui.end_row();

        ui.label("Orientation");
        let mut selected = Orientation::ALL
            .iter()
            .position(|&o| o == self.orientation())
            .unwrap_or(0);
        if crate::prop_widgets::segmented(ui, &Orientation::LABELS, &mut selected)
            && let Some(&orientation) = Orientation::ALL.get(selected)
        {
            self.set_orientation(orientation);
        }
        ui.end_row();
    }

    /// The confirmation before a user template is moved to the Trash.
    fn delete_dialog(&mut self, ctx: &egui::Context) {
        let Some(index) = self.delete_prompt else {
            return;
        };
        let Some(template) = self.templates.get(index).cloned() else {
            self.delete_prompt = None;
            return;
        };
        let name = template.name().to_owned();
        let (mut delete, mut cancel) = (false, false);
        let shown = dialog::show(
            ctx,
            "delete_template",
            &format!("Delete “{name}”?"),
            380.0,
            |ui| {
                ui.label(format!(
                    "The template is moved to the {}, so you can put it back from there. \
                     Maps made from it are not changed.",
                    file_actions::TRASH_NAME
                ));
                dialog::buttons(ui, |ui| {
                    let danger = theme::palette(ui.ctx()).danger;
                    let button =
                        egui::Button::new(egui::RichText::new("Delete").strong()).fill(danger);
                    if ui.add(button).clicked() {
                        delete = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            },
        );
        if shown.canceled {
            cancel = true;
        }
        if delete {
            self.delete_prompt = None;
            // The template refuses to be deleted if it is built in.
            match template.delete(self.trash) {
                Ok(()) => self.reload(),
                Err(err) => self
                    .problems
                    .push(format!("Couldn’t delete “{name}”: {err}")),
            }
        } else if cancel {
            self.delete_prompt = None;
        }
    }

    /// The live preview of the selected template and a card for each template.
    fn template_picker(&mut self, ui: &mut egui::Ui, width: f32) {
        let p = theme::palette(ui.ctx());
        let aspect = self.width as f32 / self.height as f32;
        let (preview, _) =
            ui.allocate_exact_size(egui::vec2(width, PREVIEW_HEIGHT), egui::Sense::hover());
        let canvas = self.canvas();
        let outlines = canvas.as_ref().and_then(|c| self.land.outlines(c));
        let made = outlines.map(<[_]>::len);
        if let Some(template) = self.templates.get(self.selected) {
            let fitted = fit(preview, aspect);
            match (&canvas, outlines) {
                (Some(canvas), Some(outlines)) => {
                    paint_water(ui.painter(), fitted, template);
                    land::paint_land(ui.painter(), fitted, canvas, outlines, template);
                }
                _ => paint_template(ui.painter(), fitted, template),
            }
            ui.painter().rect_stroke(
                fitted,
                egui::CornerRadius::same(theme::RADIUS_FIELD),
                egui::Stroke::new(1.0, p.border_strong),
                egui::StrokeKind::Outside,
            );
        }
        ui.add_space(4.0);
        let caption = match (self.selected_name(), made) {
            (Some(name), Some(made)) => {
                format!("Preview: {name}, {}", landmass_wizard::count_text(made))
            }
            (Some(name), None) => format!("Preview: {name}"),
            (None, _) => String::new(),
        };
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(caption).color(p.text_secondary));
            let user = self
                .templates
                .get(self.selected)
                .is_some_and(|t| !t.is_built_in());
            if user && ui.small_button("Delete…").clicked() {
                self.delete_prompt = Some(self.selected);
            }
        });
        ui.add_space(8.0);
        ui.spacing_mut().item_spacing = egui::vec2(CARD_GAP, CARD_GAP);
        let mut chosen = self.selected;
        // At most this many rows show at once; more scroll, so the dialog's buttons stay on
        // screen however many templates there are.
        let rows_shown = CARD_ROWS_SHOWN as f32;
        let max_height = CARD_HEIGHT * rows_shown + CARD_GAP * (rows_shown - 1.0);
        egui::ScrollArea::vertical()
            .id_salt("template cards")
            .max_height(max_height)
            .show(ui, |ui| {
                for (row, templates) in self.templates.chunks(CARDS_PER_ROW).enumerate() {
                    ui.horizontal(|ui| {
                        for (i, template) in templates.iter().enumerate() {
                            let index = row * CARDS_PER_ROW + i;
                            if template_card(ui, template, index == self.selected).clicked() {
                                chosen = index;
                            }
                        }
                    });
                }
            });
        self.selected = chosen;
    }
}

/// The largest rectangle with the given width ÷ height ratio centered in `outer`.
fn fit(outer: egui::Rect, aspect: f32) -> egui::Rect {
    let mut size = egui::vec2(outer.width(), outer.width() / aspect);
    if size.y > outer.height() {
        size = egui::vec2(outer.height() * aspect, outer.height());
    }
    egui::Rect::from_center_size(outer.center(), size)
}

/// One selectable card: the template's look and its name.
fn template_card(ui: &mut egui::Ui, template: &MapTemplate, selected: bool) -> egui::Response {
    let p = theme::palette(ui.ctx());
    let size = egui::vec2(CARD_WIDTH, CARD_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, template.name())
    });
    let thumb = egui::Rect::from_min_size(rect.min, egui::vec2(CARD_WIDTH, CARD_THUMB_HEIGHT));
    let radius = egui::CornerRadius::same(theme::RADIUS_FIELD);
    ui.painter().rect_filled(rect, radius, p.bg_field);
    paint_template(ui.painter(), thumb.shrink(2.0), template);
    let stroke = if selected {
        egui::Stroke::new(2.0, p.gold)
    } else if response.hovered() {
        egui::Stroke::new(1.0, p.gold_ring)
    } else {
        egui::Stroke::new(1.0, p.border_strong)
    };
    ui.painter()
        .rect_stroke(rect, radius, stroke, egui::StrokeKind::Inside);
    ui.painter().text(
        egui::pos2(rect.center().x, thumb.max.y + 13.0),
        egui::Align2::CENTER_CENTER,
        template.name(),
        egui::FontId::new(theme::BODY, theme::ui_family()),
        if selected {
            p.text_primary
        } else {
            p.text_secondary
        },
    );
    response
}

fn color(c: starscript_core::Color) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

/// Paints the water of a Map of `template` into `rect`, with its texture's light and dark
/// mottling.
fn paint_water(painter: &egui::Painter, rect: egui::Rect, template: &MapTemplate) {
    let painter = painter.with_clip_rect(rect);
    let background = template.background();
    painter.rect_filled(rect, 0.0, color(background.water));
    // Soft blotches stand in for the noise; a fixed pattern, so the preview doesn't flicker.
    let texture = &background.texture;
    let strength = texture.strength.clamp(0.0, 1.0);
    let spread = (rect.width() / 5.0) * texture.scale.clamp(0.25, 4.0);
    for i in 0..14 {
        let t = i as f32;
        let at = egui::pos2(
            rect.min.x + rect.width() * ((t * 0.37 + 0.11).fract()),
            rect.min.y + rect.height() * ((t * 0.61 + 0.29).fract()),
        );
        let tint = if i % 2 == 0 {
            texture.light
        } else {
            texture.dark
        };
        let alpha = (strength * 70.0) as u8;
        let tint = egui::Color32::from_rgba_unmultiplied(tint.r, tint.g, tint.b, alpha);
        painter.circle_filled(at, spread * (0.6 + 0.4 * ((t * 0.53).fract())), tint);
    }
}

/// Paints a small stand-in for a Map of `template` into `rect`: its water, and an island in the
/// template's land fill with its shore.
fn paint_template(painter: &egui::Painter, rect: egui::Rect, template: &MapTemplate) {
    paint_water(painter, rect, template);
    let painter = painter.with_clip_rect(rect);
    let defaults = template.defaults();
    let shore = &defaults.shore;
    let center = rect.center();
    let radius = egui::vec2(rect.width() * 0.3, rect.height() * 0.32);
    let blob = |grow: f32| -> Vec<egui::Pos2> {
        (0..48)
            .map(|k| {
                let a = k as f32 / 48.0 * std::f32::consts::TAU;
                let wobble = 1.0 + 0.08 * (3.0 * a).sin() + 0.05 * (5.0 * a + 1.0).sin();
                center + egui::vec2(a.cos() * radius.x, a.sin() * radius.y) * wobble * grow
            })
            .collect()
    };
    painter.add(egui::Shape::convex_polygon(
        blob(1.18),
        color(shore.shading.color),
        egui::Stroke::NONE,
    ));
    let width = (shore.outline.width as f32).clamp(0.5, 2.0);
    painter.add(egui::Shape::convex_polygon(
        blob(1.0),
        color(defaults.land_fill),
        egui::Stroke::new(width, color(shore.outline.color)),
    ));
}

/// The real-world size of a `width` × `height` px Canvas at `distance` per pixel.
pub fn coverage_text(width: u32, height: u32, distance: f64, unit: DistanceUnit) -> String {
    format!(
        "{} × {} {}",
        group_digits(f64::from(width) * distance),
        group_digits(f64::from(height) * distance),
        unit_abbreviation(unit)
    )
}

/// `value` to at most two decimals, with thousands separators.
fn group_digits(value: f64) -> String {
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    let mut grouped = String::new();
    for (i, digit) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    if fraction.is_empty() {
        grouped
    } else {
        format!("{grouped}.{fraction}")
    }
}

fn unit_abbreviation(unit: DistanceUnit) -> &'static str {
    match unit {
        DistanceUnit::Miles => "mi",
        DistanceUnit::Kilometres => "km",
        DistanceUnit::Leagues => "lea",
    }
}

fn unit_name(unit: DistanceUnit) -> &'static str {
    match unit {
        DistanceUnit::Miles => "miles",
        DistanceUnit::Kilometres => "kilometres",
        DistanceUnit::Leagues => "leagues",
    }
}

#[cfg(test)]
mod tests;
