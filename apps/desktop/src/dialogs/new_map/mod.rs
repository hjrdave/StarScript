//! The New Map dialog: the Canvas size and real-world scale a new Map starts with. The Map
//! itself comes from the starter template (see [`start_map`]).

mod land;
mod layout;
mod preview;

use std::path::{Path, PathBuf};

use eframe::egui;
use serde::{Deserialize, Serialize};
use starscript_core::asset::TrashError;
use starscript_core::{
    BackgroundTexture, Canvas, DefaultGroups, DistanceUnit, LabelStyles, Map, MapTemplate, Scale,
    TemplateError,
};

pub(crate) use self::land::start_map_with_land;
use self::land::{LandChoice, RememberedLand};
use crate::editor::WizardSettings;
use crate::{dialog, file_actions};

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
    /// The kind of random land, or `None` for no land.
    #[serde(default)]
    land: Option<RememberedLand>,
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
        if let Some(land) = remembered.land {
            self.land = LandChoice::random(land);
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
        let shown = dialog::show(ctx, "new_map", "New Map", layout::BODY.x, |ui| {
            self.body(ui);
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
                land: self.land.remembered(),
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
                    if dialog::danger_button(ui, "Delete").clicked() {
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
                // First, as the messages scroll and this one answers what was just done.
                Err(err) => self
                    .problems
                    .insert(0, format!("Couldn’t delete “{name}”: {err}")),
            }
        } else if cancel {
            self.delete_prompt = None;
        }
    }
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

#[cfg(test)]
mod tests;
