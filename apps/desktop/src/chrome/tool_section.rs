//! The active tool's settings, as sections of Properties laid out like a selected Object's:
//! the Land Brush's size, mode and shape, the Water Brush's mode with its Lake shape or River
//! width and bending, and the Stamp tool's modes, scatter settings and erase size. Tools
//! without settings get no section.
//! [`tool_sections`] lays them out; the Stamp's chosen Asset is [`ToolSection::stamp_asset`].

use eframe::egui;
use starscript_core::scatter::{Direction, Placement, ScatterBrush, VariantMode};

use crate::asset_browser::{self, ThumbArt};
use crate::editor::{CartographyMode, DrawMode, Editor, LandMode, PathMode, StampMode, WaterMode};
use crate::icons::{self, Icon};
use crate::prop_widgets::{self, Provenance, ScrubSpec};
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
        ToolId::Path => Icon::Path,
        ToolId::Label => Icon::Label,
        ToolId::Stamp => Icon::Stamp,
        ToolId::Cartography => Icon::Cartography,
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
        ToolId::Stamp => Some(if editor.stamp_erasing(alt) {
            ("Erase", true)
        } else {
            ("Stamp", false)
        }),
        ToolId::Cartography => Some((cartography_mode_name(editor.cartography_mode), false)),
        ToolId::Path => Some((path_mode_name(editor.path_mode), false)),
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
        ToolId::LandBrush | ToolId::WaterBrush | ToolId::Stamp | ToolId::Cartography | ToolId::Path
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

/// The settings of the active tool, as sections that group them by what they do, like the
/// Map section's. The Stamp tool's are laid out by the Properties panel around its Asset card
/// ([`stamp_modes`], [`stamp_groups`]).
pub(crate) fn tool_sections(ui: &mut egui::Ui, editor: &mut Editor, alt: bool) {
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
        _ => {}
    }
}

/// The brush size of the Land Brush, Water Brush and Stamp tool: a logarithmic slider, where
/// dragging along the track is the point. The Stamp tool's is under its Scatter heading (or
/// alone in Erase), so it isn't read as the size of its Stamps.
fn size(ui: &mut egui::Ui, editor: &mut Editor, erase: bool) {
    let label = "Size";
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

/// The Stamp tool's mode buttons (Stamp, and Erase in the danger color) and the hint under
/// them (#1007). The erase modifier gives the other mode while held.
pub(crate) fn stamp_modes(ui: &mut egui::Ui, editor: &mut Editor) {
    const MODES: [StampMode; 2] = [StampMode::Stamp, StampMode::Erase];
    let options = [
        (Icon::Stamp, "Stamp", false),
        (Icon::StampEraser, "Erase", true),
    ];
    let selected = usize::from(editor.stamp_mode() == StampMode::Erase);
    if let Some(index) = prop_widgets::mode_buttons(ui, &options, selected) {
        editor.set_stamp_mode(MODES[index]);
    }
    let modifier = tools::ERASE_MODIFIER;
    let hint = match editor.stamp_mode() {
        StampMode::Stamp => format!("Click to place · drag to scatter. Hold {modifier} to erase."),
        StampMode::Erase => {
            format!("Drag over Stamps to erase them. Hold {modifier} to stamp instead.")
        }
    };
    ui.add(
        egui::Label::new(
            egui::RichText::new(hint)
                .size(theme::CAPTION)
                .color(theme::palette(ui.ctx()).text_tertiary),
        )
        .wrap(),
    );
}

/// The Cartography tool's modes, in the order of its mode buttons.
const CARTOGRAPHY_MODES: [CartographyMode; 3] = [
    CartographyMode::Select,
    CartographyMode::Windrose,
    CartographyMode::ScaleBar,
];

/// The name of a Cartography mode, on its button and the header's chip.
fn cartography_mode_name(mode: CartographyMode) -> &'static str {
    match mode {
        CartographyMode::Select => "Select",
        CartographyMode::Windrose => "Windrose",
        CartographyMode::ScaleBar => "Scale Bar",
    }
}

/// What the Cartography tool's hint says in `mode` (#1187).
pub(crate) fn cartography_hint(mode: CartographyMode) -> &'static str {
    match mode {
        CartographyMode::Select => "Drag the box to move it, or a handle to resize or turn it.",
        CartographyMode::Windrose => {
            "Click to place a Windrose. Its rhumb lines run to the edge of the Canvas."
        }
        CartographyMode::ScaleBar => {
            "Click to place a Scale Bar. Its length follows the Map's scale."
        }
    }
}

/// The Cartography tool's mode buttons (Select, Windrose, Scale Bar) and the hint under them
/// (#1194).
pub(crate) fn cartography_modes(ui: &mut egui::Ui, editor: &mut Editor) {
    let options = [
        (
            Icon::Select,
            cartography_mode_name(CartographyMode::Select),
            false,
        ),
        (
            Icon::PlaceWindrose,
            cartography_mode_name(CartographyMode::Windrose),
            false,
        ),
        (
            Icon::PlaceScaleBar,
            cartography_mode_name(CartographyMode::ScaleBar),
            false,
        ),
    ];
    let selected = CARTOGRAPHY_MODES
        .iter()
        .position(|&mode| mode == editor.cartography_mode)
        .unwrap_or(0);
    if let Some(index) = prop_widgets::mode_buttons(ui, &options, selected) {
        editor.cartography_mode = CARTOGRAPHY_MODES[index];
    }
    ui.add(
        egui::Label::new(
            egui::RichText::new(cartography_hint(editor.cartography_mode))
                .size(theme::CAPTION)
                .color(theme::palette(ui.ctx()).text_tertiary),
        )
        .wrap(),
    );
}

/// The Path tool's modes, in the order of its mode buttons.
const PATH_MODES: [PathMode; 3] = [PathMode::Select, PathMode::Draw, PathMode::EditPoints];

/// The name of a Path tool mode, on its button and the header's chip.
fn path_mode_name(mode: PathMode) -> &'static str {
    match mode {
        PathMode::Select => "Select",
        PathMode::Draw => "Draw",
        PathMode::EditPoints => "Edit Points",
    }
}

/// What the Path tool's hint says in `mode` (#1205).
pub(crate) fn path_hint(mode: PathMode) -> String {
    match mode {
        PathMode::Select => "Click a Path to select it, then drag it to move it. Double-click a \
                             Path to edit its points."
            .to_owned(),
        PathMode::Draw => "Click to add points. Double-click or press Enter to finish, Esc to \
                           cancel. Click the first point to close the Path."
            .to_owned(),
        PathMode::EditPoints => format!(
            "Drag a point to move it. Click the line to add one. Delete removes the selected \
             point; {}-click makes its segment straight.",
            tools::ERASE_MODIFIER
        ),
    }
}

/// The Path tool's mode buttons (Select, Draw, Edit Points), the hint under them and, in
/// Draw, the keys that shape the next segment (#1205).
pub(crate) fn path_modes(ui: &mut egui::Ui, editor: &mut Editor) {
    let options = [
        (Icon::Select, path_mode_name(PathMode::Select), false),
        (Icon::Pencil, path_mode_name(PathMode::Draw), false),
        (Icon::Nodes, path_mode_name(PathMode::EditPoints), false),
    ];
    let selected = PATH_MODES
        .iter()
        .position(|&mode| mode == editor.path_mode)
        .unwrap_or(0);
    if let Some(index) = prop_widgets::mode_buttons(ui, &options, selected) {
        editor.set_path_mode(PATH_MODES[index]);
    }
    let palette = theme::palette(ui.ctx());
    ui.add(
        egui::Label::new(
            egui::RichText::new(path_hint(editor.path_mode))
                .size(theme::CAPTION)
                .color(palette.text_tertiary),
        )
        .wrap(),
    );
    if editor.path_mode == PathMode::Draw {
        key_row(ui, "Shift", "Straight segment to the next point");
        key_row(ui, tools::ERASE_MODIFIER, "Snap the segment's angle to 15°");
    }
}

/// One row of a tool's key list: the key in a keycap, then what it does.
fn key_row(ui: &mut egui::Ui, key: &str, what: &str) {
    let palette = theme::palette(ui.ctx());
    ui.horizontal(|ui| {
        egui::Frame::NONE
            .stroke(egui::Stroke::new(1.0, palette.border_strong))
            .corner_radius(theme::RADIUS_CHIP)
            .inner_margin(egui::Margin::symmetric(
                theme::SPACING[1] as i8,
                theme::SPACING[0] as i8 / 2,
            ))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(key)
                        .font(egui::FontId::new(theme::MONO, theme::mono_family()))
                        .color(palette.text_secondary),
                );
            });
        ui.label(
            egui::RichText::new(what)
                .size(theme::CAPTION)
                .color(palette.text_secondary),
        );
    });
}

/// The Stamp tool's Erase mode: its brush Size, the only setting it has.
pub(crate) fn stamp_erase_size(ui: &mut egui::Ui, editor: &mut Editor) {
    size(ui, editor, true);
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

/// Where the Stamp tool places: on Land, on Water or Both (anywhere), as a segmented control
/// like Variant's.
fn place_on(ui: &mut egui::Ui, editor: &mut Editor) {
    let brush = &mut editor.scatter;
    let mut place = match brush.placement {
        Placement::Land => 0,
        Placement::Water => 1,
        Placement::Anywhere => 2,
    };
    prop_widgets::field_row(ui, "Place on", Provenance::Plain, |ui| {
        if prop_widgets::segmented(ui, &["Land", "Water", "Both"], &mut place) {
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

/// The Stamp tool's settings under its Asset card (#1007), as groups under plain headings
/// with no rules: Stamp (Scale, Place on, Direction), Scatter (Size, Density, Spacing) and
/// Randomize (Variant, Size jitter, Tilt jitter).
pub(crate) fn stamp_groups(ui: &mut egui::Ui, editor: &mut Editor) {
    let defaults = ScatterBrush::default();
    prop_widgets::plain_section(ui, "Stamp", |ui| {
        stamp_scale(ui, editor);
        place_on(ui, editor);
        direction(ui, editor);
    });
    prop_widgets::plain_section(ui, "Scatter", |ui| {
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
    });
    prop_widgets::plain_section(ui, "Randomize", |ui| {
        let brush = &mut editor.scatter;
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

/// Which way every Stamp the tool places faces: Right (as drawn), Left, Up or Down, as four
/// icon buttons with one on at a time.
fn direction(ui: &mut egui::Ui, editor: &mut Editor) {
    let options = [
        (Icon::DirectionRight, "Right", false),
        (Icon::DirectionLeft, "Left", false),
        (Icon::DirectionUp, "Up", false),
        (Icon::DirectionDown, "Down", false),
    ];
    let selected = Direction::ALL
        .iter()
        .position(|&d| d == editor.scatter.direction)
        .unwrap_or(0);
    prop_widgets::field_row(ui, "Direction", Provenance::Plain, |ui| {
        if let Some(index) = prop_widgets::mode_buttons(ui, &options, selected) {
            editor.scatter.direction = Direction::ALL[index];
        }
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
