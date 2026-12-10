//! The active tool's settings, as sections of Properties laid out like a selected Object's:
//! the Land Brush's size, mode and shape, the Water Brush's mode with its Lake shape or River
//! width and bending, the Stamp's scatter settings and the Stamp Eraser's size. Tools without settings get no section.
//! [`tool_sections`] lays them out; the Stamp's chosen Asset is [`ToolSection::stamp_asset`].

use eframe::egui;
use starscript_core::scatter::{Placement, ScatterBrush, VariantMode};

use crate::asset_browser::{self, ThumbArt};
use crate::editor::{DrawMode, Editor, LandMode, WaterMode};
use crate::icons::{self, Icon};
use crate::prop_widgets::{self, Provenance, ScrubSpec, SectionHeader};
use crate::theme;
use crate::tools::{self, ToolId};

#[derive(Default)]
pub(crate) struct ToolSection {
    /// The Asset card was clicked since the last [`ToolSection::take_open_assets`].
    open_assets: bool,
}

/// The icon of a tool.
pub(crate) fn icon(tool: ToolId) -> Icon {
    match tool {
        ToolId::Select => Icon::Select,
        ToolId::Pan => Icon::Pan,
        ToolId::LandBrush => Icon::LandBrush,
        ToolId::WaterBrush => Icon::WaterBrush,
        ToolId::Label => Icon::Label,
        ToolId::Stamp => Icon::Stamp,
        ToolId::StampEraser => Icon::StampEraser,
        ToolId::Canvas | ToolId::ExportRegion => Icon::ExportRegion,
    }
}

/// What the Properties header shows for the active tool: its name, and a chip naming its mode.
pub(crate) struct ToolHeader {
    /// The tool's name.
    pub(crate) name: &'static str,
    /// The mode chip for a tool with modes, and whether it is the erasing one.
    pub(crate) chip: Option<(&'static str, bool)>,
}

/// The header for `tool`. `alt` is whether the erase modifier is held, which gives the other
/// mode, so the chip says what a stroke will do.
pub(crate) fn tool_header(editor: &Editor, alt: bool) -> ToolHeader {
    let tool = editor.active_tool;
    let erasing = alt != editor.erase_default;
    let chip = match tool {
        ToolId::LandBrush => Some(match (editor.draw_mode, erasing) {
            (DrawMode::Select, _) => ("Select", false),
            (DrawMode::Brush, false) => ("Paint", false),
            (DrawMode::Lasso, false) => ("Paint Lasso", false),
            (DrawMode::Brush, true) => ("Erase", true),
            (DrawMode::Lasso, true) => ("Erase Lasso", true),
            (DrawMode::Sculpt, false) => ("Raise", false),
            (DrawMode::Sculpt, true) => ("Lower", true),
        }),
        ToolId::WaterBrush => Some(match editor.water_mode() {
            WaterMode::River => ("River", false),
            _ if erasing => ("Erase", true),
            _ => ("Lake", false),
        }),
        ToolId::Stamp => Some((
            match editor.scatter.placement {
                Placement::Land => "Land",
                Placement::Water => "Water",
                Placement::Anywhere => "Anywhere",
            },
            false,
        )),
        _ => None,
    };
    ToolHeader {
        name: tool.label(),
        chip,
    }
}

/// Whether the tool has settings in Properties.
pub(crate) fn has_settings(tool: ToolId) -> bool {
    matches!(
        tool,
        ToolId::LandBrush | ToolId::WaterBrush | ToolId::Stamp | ToolId::StampEraser
    )
}

impl ToolSection {
    /// Whether the Asset card was clicked since the last call.
    pub(crate) fn take_open_assets(&mut self) -> bool {
        std::mem::take(&mut self.open_assets)
    }
}

impl ToolSection {
    /// The Asset the Stamp places, as a card that opens the Assets section where it is chosen.
    /// Shown by the Stamp tool when no Stamp is selected; a selected Stamp has its own card.
    pub(crate) fn stamp_asset(
        &mut self,
        ui: &mut egui::Ui,
        editor: &Editor,
        art: Option<ThumbArt>,
    ) {
        let palette = theme::palette(ui.ctx());
        let card = editor
            .selected_asset
            .as_ref()
            .map(|reference| editor.asset_card(reference));
        let (name, subtitle) = card
            .clone()
            .unwrap_or_else(|| ("None chosen".to_owned(), "Pick one in Assets".to_owned()));
        let label = match &card {
            Some((name, _)) => format!("Choose Asset: {name}"),
            None => "Choose Asset".to_owned(),
        };
        let response = asset_browser::asset_card(ui, art, &name, &subtitle, |ui| {
            let (rect, _) =
                ui.allocate_exact_size(egui::Vec2::splat(icons::GRID), egui::Sense::hover());
            icons::paint(ui, rect, Icon::ChevronRight, 14.0, palette.text_tertiary);
        })
        .interact(egui::Sense::click());
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &label));
        if response.clicked() {
            self.open_assets = true;
        }
    }
}

/// The actions at the right end of the active tool's header: the Stamp tool's Reset, which
/// puts all of its settings back to their defaults ([`Editor::reset_stamp_settings`]).
pub(crate) fn header_actions(ui: &mut egui::Ui, editor: &mut Editor) {
    if editor.active_tool != ToolId::Stamp {
        return;
    }
    let reset = ui
        .add_enabled_ui(!editor.stamp_settings_are_default(), |ui| {
            icons::icon_button(ui, Icon::Reset, "Reset Stamp tool settings")
        })
        .inner
        .clicked();
    if reset {
        editor.reset_stamp_settings();
    }
}

/// The settings of the active tool, as sections that group them by what they do, like the
/// Map section's. The Stamp's are the Scatter and Randomise sections.
pub(crate) fn tool_sections(ui: &mut egui::Ui, editor: &mut Editor, alt: bool) {
    let header = |kind, title| SectionHeader {
        kind,
        title,
        badge: None,
        action: None,
    };
    match editor.active_tool {
        ToolId::LandBrush | ToolId::WaterBrush => {
            // The mode comes first, under the header. The brush's own settings follow it in the
            // same section, with no heading or rule (docs/design/design-system.md, Modes).
            let land = editor.active_tool == ToolId::LandBrush;
            mode_control(ui, editor, land);
            let erase = alt != editor.erase_default;
            if !land && editor.water_mode() == WaterMode::River {
                river(ui, editor);
            } else if land && editor.sculpting() {
                size(ui, editor, erase);
                sculpt(ui, editor, erase);
            } else if !(land
                && matches!(editor.land_mode(), LandMode::PaintLasso | LandMode::Select))
            {
                size(ui, editor, erase);
                if land {
                    irregularity(ui, editor, erase);
                } else if !erase {
                    lake_shape(ui, editor);
                }
            }
        }
        ToolId::StampEraser => {
            prop_widgets::section(ui, header("eraser", "Eraser"), |ui| size(ui, editor, false));
        }
        ToolId::Stamp => scatter_sections(ui, editor),
        _ => {}
    }
}

/// The brush size of the Land Brush, Water Brush and Stamp Eraser: a logarithmic slider,
/// where dragging along the track is the point. The Stamp tool calls it Scatter size, so it
/// isn't read as the size of its Stamps.
fn size(ui: &mut egui::Ui, editor: &mut Editor, erase: bool) {
    let label = if editor.active_tool == ToolId::Stamp {
        "Scatter size"
    } else {
        "Size"
    };
    let tool = editor.active_tool;
    let default = if tool == ToolId::LandBrush && editor.sculpting() {
        crate::editor::SculptSettings::default().size
    } else {
        crate::editor::DEFAULT_BRUSH_SIZE
    };
    let spec = ScrubSpec::new(label)
        .range(*tools::BRUSH_SIZES.start(), *tools::BRUSH_SIZES.end())
        .slider_max(tools::BRUSH_SIZE_SLIDER_MAX)
        .logarithmic()
        .default_value(default);
    prop_widgets::slider(ui, editor.brush_size_mut(tool, erase), &spec);
}

/// The Land Brush's mode as six evenly spaced icon buttons (Select, Paint,
/// Paint Lasso, Erase, Raise, Lower), or the Water Brush's as three (Lake, Erase, River), with
/// a hint: what Select or River does, or how to get the other mode.
fn mode_control(ui: &mut egui::Ui, editor: &mut Editor, land: bool) {
    let modifier = tools::ERASE_MODIFIER;
    let hint = if !land {
        match editor.water_mode() {
            WaterMode::Lake => format!("Hold {modifier} to erase."),
            WaterMode::Erase => format!("Hold {modifier} to paint a Lake."),
            WaterMode::River => format!(
                "Click from source to mouth; double-click or Enter to finish. Hold \
                 {modifier} for a straight stretch."
            ),
        }
    } else if editor.land_mode() == LandMode::Select {
        "Drag the box to move this Landmass, or a handle to resize it.".to_string()
    } else if editor.sculpting() {
        format!("Hold {modifier} to switch between Raise and Lower.")
    } else {
        format!("Hold {modifier} to get the other mode.")
    };
    ui.horizontal(|ui| {
        if land {
            const MODES: [LandMode; 6] = [
                LandMode::Select,
                LandMode::Paint,
                LandMode::PaintLasso,
                LandMode::Erase,
                LandMode::Raise,
                LandMode::Lower,
            ];
            let options = [
                (Icon::Select, "Select", false),
                (Icon::Paint, "Paint", false),
                (Icon::Lasso, "Paint Lasso", false),
                (Icon::Eraser, "Erase", true),
                (Icon::LandRaise, "Raise", false),
                (Icon::LandLower, "Lower", true),
            ];
            let selected = MODES
                .iter()
                .position(|&mode| mode == editor.land_mode())
                .unwrap_or(0);
            if let Some(index) = prop_widgets::mode_buttons(ui, &options, selected) {
                editor.set_land_mode(MODES[index]);
            }
        } else {
            const MODES: [WaterMode; 3] = [WaterMode::Lake, WaterMode::Erase, WaterMode::River];
            let options = [
                (Icon::Lake, "Lake", false),
                (Icon::Eraser, "Erase", true),
                (Icon::River, "River", false),
            ];
            let selected = MODES
                .iter()
                .position(|&mode| mode == editor.water_mode())
                .unwrap_or(0);
            if let Some(index) = prop_widgets::mode_buttons(ui, &options, selected) {
                editor.set_water_mode(MODES[index]);
            }
        }
    });
    // The hint wraps, so it never pushes the panel wider than its fixed width.
    ui.add(
        egui::Label::new(
            egui::RichText::new(hint)
                .size(theme::CAPTION)
                .color(theme::palette(ui.ctx()).text_tertiary),
        )
        .wrap(),
    );
}

/// Which Asset of the Variant group each scattered Stamp gets: Random, Cycle or Fixed.
fn variant_mode(ui: &mut egui::Ui, brush: &mut ScatterBrush) {
    const MODES: [VariantMode; 3] = [VariantMode::Random, VariantMode::Cycle, VariantMode::Fixed];
    let mut mode = MODES.iter().position(|&m| m == brush.variant).unwrap_or(0);
    prop_widgets::field_row(ui, "Variant", Provenance::Plain, |ui| {
        if prop_widgets::segmented(ui, &["Random", "Cycle", "Fixed"], &mut mode) {
            brush.variant = MODES[mode];
        }
    });
}

/// Where the Stamp tool places: on Land, on Water or Anywhere. It sits under the header, above
/// the Asset card, because it changes what a click does.
pub(crate) fn place_on(ui: &mut egui::Ui, editor: &mut Editor) {
    let brush = &mut editor.scatter;
    let mut place = match brush.placement {
        Placement::Land => 0,
        Placement::Water => 1,
        Placement::Anywhere => 2,
    };
    prop_widgets::field_row(ui, "Place on", Provenance::Plain, |ui| {
        if prop_widgets::segmented(ui, &["Land", "Water", "Any"], &mut place) {
            brush.placement = [Placement::Land, Placement::Water, Placement::Anywhere][place];
        }
    });
}

/// How far the Land Brush pushes a stroke's outline out and in, as a percentage of its radius:
/// 0 paints round strokes.
fn irregularity(ui: &mut egui::Ui, editor: &mut Editor, erase: bool) {
    let settings = editor.land_settings_mut(erase);
    let mut percent = settings.irregularity * 100.0;
    let spec = ScrubSpec::new("Irregularity")
        .range(0.0, starscript_core::land::MAX_IRREGULARITY * 100.0)
        .unit("%")
        .default_value(crate::editor::DEFAULT_BRUSH_IRREGULARITY * 100.0);
    if prop_widgets::slider(ui, &mut percent, &spec).changed {
        settings.irregularity = percent / 100.0;
    }
}

/// The Water Brush's Lake Irregularity (how far the noise pushes a Lake's outline out and in, as a
/// percentage: 0 paints round Lakes) and Detail (how fine the noise goes, 1 to 3). Erasing is
/// always round, so it has neither.
fn lake_shape(ui: &mut egui::Ui, editor: &mut Editor) {
    use starscript_core::land::{MAX_LAKE_DETAIL, MAX_LAKE_IRREGULARITY, MIN_LAKE_DETAIL};
    let settings = editor.brush_settings_mut();
    let mut percent = settings.water_irregularity * 100.0;
    let spec = ScrubSpec::new("Irregularity")
        .range(0.0, MAX_LAKE_IRREGULARITY * 100.0)
        .unit("%")
        .default_value(starscript_core::DEFAULT_LAKE_IRREGULARITY * 100.0);
    if prop_widgets::slider(ui, &mut percent, &spec).changed {
        settings.water_irregularity = percent / 100.0;
    }
    let mut detail = f64::from(settings.water_detail);
    let spec = ScrubSpec::new("Detail")
        .range(f64::from(MIN_LAKE_DETAIL), f64::from(MAX_LAKE_DETAIL))
        .default_value(f64::from(starscript_core::DEFAULT_LAKE_DETAIL));
    if prop_widgets::slider(ui, &mut detail, &spec).changed {
        // The slider keeps to whole numbers, but a fine nudge can leave a fraction.
        let detail = detail
            .round()
            .clamp(f64::from(MIN_LAKE_DETAIL), f64::from(MAX_LAKE_DETAIL));
        settings.water_detail = detail as u32;
    }
}

/// Raise and Lower's Strength (how much one click or pass moves the coast) and Irregularity
/// (how lobed the outline it makes is: the bays and headlands stored in it), as percentages.
fn sculpt(ui: &mut egui::Ui, editor: &mut Editor, lower: bool) {
    let defaults = crate::editor::SculptSettings::default();
    let settings = editor.sculpt_settings_mut(lower);
    let mut strength = settings.strength * 100.0;
    let spec = ScrubSpec::new("Strength")
        .range(starscript_core::MIN_SCULPT_STRENGTH * 100.0, 100.0)
        .unit("%")
        .default_value(defaults.strength * 100.0);
    if prop_widgets::slider(ui, &mut strength, &spec).changed {
        settings.strength = strength / 100.0;
    }
    let mut irregularity = settings.irregularity * 100.0;
    let spec = ScrubSpec::new("Irregularity")
        .range(0.0, 100.0)
        .unit("%")
        .default_value(defaults.irregularity * 100.0);
    if prop_widgets::slider(ui, &mut irregularity, &spec).changed {
        settings.irregularity = irregularity / 100.0;
    }
    let caption = if lower {
        "Click to wear land down a little at a time; drag to break it up."
    } else {
        "Click to build land up a little at a time; drag to scatter islets."
    };
    ui.label(
        egui::RichText::new(caption)
            .size(theme::CAPTION)
            .color(theme::palette(ui.ctx()).text_tertiary),
    );
}

/// The width the next River point gets, which `[` and `]` also change, and how much new Rivers
/// bend. How to draw one is the mode's hint ([`mode_control`]).
fn river(ui: &mut egui::Ui, editor: &mut Editor) {
    let spec = ScrubSpec::new("Width")
        .range(
            starscript_core::MIN_RIVER_WIDTH,
            starscript_core::MAX_RIVER_WIDTH,
        )
        .slider_max(tools::BRUSH_SIZE_SLIDER_MAX)
        .logarithmic()
        .default_value(crate::editor::DEFAULT_RIVER_WIDTH);
    prop_widgets::slider(ui, &mut editor.river_width, &spec);
    let mut bends = editor.river_meander * 100.0;
    let spec = ScrubSpec::new("Bends")
        .range(0.0, starscript_core::MAX_MEANDER * 100.0)
        .unit("%")
        .default_value(starscript_core::River::DEFAULT_MEANDER * 100.0);
    if prop_widgets::slider(ui, &mut bends, &spec).changed {
        editor.river_meander = bends / 100.0;
    }
}

/// The Stamp tool's settings as the sections Properties uses for a selected Stamp: where and
/// how densely it scatters, then what it randomises.
pub(crate) fn scatter_sections(ui: &mut egui::Ui, editor: &mut Editor) {
    let header = |kind, title| SectionHeader {
        kind,
        title,
        badge: None,
        action: None,
    };
    let defaults = ScatterBrush::default();
    prop_widgets::section(ui, header("scatter", "Scatter"), |ui| {
        stamp_scale(ui, editor);
        size(ui, editor, false);
        let brush = &mut editor.scatter;
        let density = ScrubSpec::new("Density")
            .range(0.5, 100.0)
            .decimals(1)
            .step(0.1)
            .logarithmic()
            .default_value(defaults.density);
        prop_widgets::slider(ui, &mut brush.density, &density);
        let spacing = ScrubSpec::new("Spacing")
            .range(0.0, 2000.0)
            .slider_max(200.0)
            .default_value(defaults.spacing);
        prop_widgets::slider(ui, &mut brush.spacing, &spacing);
        ui.label(
            egui::RichText::new("Click to place · drag to scatter")
                .size(theme::CAPTION)
                .color(theme::palette(ui.ctx()).text_tertiary),
        );
    });
    prop_widgets::section(ui, header("randomise", "Randomise"), |ui| {
        let brush = &mut editor.scatter;
        prop_widgets::field_row(ui, "Random", Provenance::Plain, |ui| {
            prop_widgets::chip_toggle(ui, "Flip", &mut brush.random_flip);
        });
        variant_mode(ui, brush);
        let mut jitter = brush.size_jitter * 100.0;
        let spec = ScrubSpec::new("Size jitter")
            .range(0.0, 90.0)
            .unit("%")
            .default_value(defaults.size_jitter * 100.0);
        if prop_widgets::slider(ui, &mut jitter, &spec).changed {
            brush.size_jitter = jitter / 100.0;
        }
        let tilt = ScrubSpec::new("Tilt jitter")
            .range(0.0, 180.0)
            .unit("°")
            .default_value(defaults.rotation_jitter);
        prop_widgets::slider(ui, &mut brush.rotation_jitter, &tilt);
    });
}

/// The scale the Stamp tool's new Stamps start at, by a click or a scatter stroke. It changes
/// only Stamps placed afterwards.
fn stamp_scale(ui: &mut egui::Ui, editor: &mut Editor) {
    let mut percent = editor.stamp_scale * 100.0;
    let spec = ScrubSpec::new("Scale")
        .range(1.0, 10_000.0)
        .slider_max(400.0)
        .logarithmic()
        .unit("%")
        .default_value(crate::editor::DEFAULT_STAMP_SCALE * 100.0);
    if prop_widgets::slider(ui, &mut percent, &spec).changed {
        editor.stamp_scale = percent / 100.0;
    }
}
