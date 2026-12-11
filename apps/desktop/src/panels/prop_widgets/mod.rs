//! The building blocks of the Properties panel (#168): section headers, numeric scrub fields,
//! sliders, color swatches, segmented controls and the inherited / overridden states.
//!
//! The widgets never touch the Editor. Each returns an [`Edit`] saying whether a drag or typed
//! entry began, changed the value, or finished, and [`LiveEdit`] turns that into one gesture,
//! so one scrub is one Undo step. A spec can be [`mixed`](ScrubSpec::mixed), for a setting that
//! differs across a multi-selection: the box says "Mixed" and an edit sets every item.

mod color;
mod expr;
mod number;
mod picker;
mod swatch;

use eframe::egui::{self, Color32, Sense, Stroke, StrokeKind, Vec2};
use starscript_core::{Color, Command};

use self::color::hex_text;
pub use self::color::parse_hex;
use self::expr::eval_expression;
pub use self::number::{Handle, MIXED, ScrubSpec, number_field, scrub_field, slider};
pub use self::swatch::{
    SwatchChange, SwatchResponse, swatch, swatch_beside_opacity, swatch_field, swatch_named,
    swatch_shown_as, swatch_unlabelled,
};
use crate::editor::{Editor, GestureId};
use crate::icons::{self, Icon};
use crate::theme::{self, metrics};

// ---------------------------------------------------------------------------------------------
// Scrub maths

/// The speed modifier held during a drag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speed {
    Normal,
    /// ⇧: ×10.
    Coarse,
    /// ⌥: ×0.1.
    Fine,
}

impl Speed {
    pub fn from_modifiers(modifiers: egui::Modifiers) -> Self {
        if modifiers.shift {
            Speed::Coarse
        } else if modifiers.alt {
            Speed::Fine
        } else {
            Speed::Normal
        }
    }

    pub fn factor(self) -> f64 {
        match self {
            Speed::Normal => 1.0,
            Speed::Coarse => 10.0,
            Speed::Fine => 0.1,
        }
    }
}

/// The range a field accepts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub min: f64,
    pub max: f64,
}

impl Range {
    pub const ANY: Range = Range {
        min: f64::NEG_INFINITY,
        max: f64::INFINITY,
    };

    pub fn new(min: f64, max: f64) -> Self {
        Range { min, max }
    }

    pub fn clamp(self, value: f64) -> f64 {
        value.clamp(self.min, self.max)
    }
}

/// The value after dragging `pixels` from `start`: `step` units per pixel, scaled by the
/// speed modifier, clamped to `range`.
pub fn scrub_value(start: f64, pixels: f64, step: f64, speed: Speed, range: Range) -> f64 {
    range.clamp(start + pixels * step * speed.factor())
}

fn round_to(value: f64, decimals: usize) -> f64 {
    let scale = 10f64.powi(decimals as i32);
    (value * scale).round() / scale
}

// ---------------------------------------------------------------------------------------------
// Gestures

/// What a widget did this frame. A scrub drag begins, changes many times, then finishes;
/// typed entry and a click on a segment do all three in one frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Edit {
    pub began: bool,
    pub changed: bool,
    pub finished: bool,
    /// The reset arrow of an overridden property was clicked.
    pub reset: bool,
}

impl Edit {
    pub fn instant() -> Self {
        Edit {
            began: true,
            changed: true,
            finished: true,
            reset: false,
        }
    }
}

/// Turns [`Edit`]s into one gesture on the Editor: one Undo step per scrub.
#[derive(Default)]
pub struct LiveEdit {
    /// The gesture this edit opened; `None` when it opened none, or joins someone else's.
    owns_gesture: Option<GestureId>,
}

impl Drop for LiveEdit {
    fn drop(&mut self) {
        // The Editor goes with the panel state, taking the open gesture with it.
        if let Some(id) = self.owns_gesture.take() {
            std::mem::forget(id);
        }
    }
}

impl LiveEdit {
    /// Applies `command` (built only when the value changed) to the open gesture, opening
    /// it with `label` first, and closes it when the edit finishes. A gesture someone else
    /// opened is joined and left open.
    pub fn apply(
        &mut self,
        editor: &mut Editor,
        edit: Edit,
        label: &str,
        command: impl FnOnce() -> Command,
    ) {
        self.apply_all(editor, edit, label, || vec![command()]);
    }

    /// [`Self::apply`] for an edit that is several Commands, one per selected item: all of them
    /// are one gesture, so one Undo step puts every item back.
    pub fn apply_all(
        &mut self,
        editor: &mut Editor,
        edit: Edit,
        label: &str,
        commands: impl FnOnce() -> Vec<Command>,
    ) {
        let commands = edit.changed.then(commands);
        // An edit of the "new Landmass" settings changes no Map: no gesture, no Undo step. A
        // gesture a drag's first frame opened has done nothing, so closing it adds no step.
        if let Some(commands) = &commands
            && editor.edit_draft(commands)
        {
            if let Some(id) = self.owns_gesture.take() {
                editor.end_gesture(id);
            }
            return;
        }
        if (edit.began || edit.changed) && self.owns_gesture.is_none() && !editor.gesture_open() {
            let id = editor.begin_gesture(label);
            if editor.is_open(&id) {
                self.owns_gesture = Some(id);
            } else {
                editor.cancel_gesture(id);
            }
        }
        // Escape or undo closed the gesture: a later change is a step of its own.
        if let Some(id) = self.owns_gesture.take_if(|id| !editor.is_open(id)) {
            editor.end_gesture(id);
        }
        if let Some(commands) = commands {
            for (i, command) in commands.into_iter().enumerate() {
                match &self.owns_gesture {
                    Some(id) if i == 0 => {
                        editor.gesture_replace(id, command);
                    }
                    Some(id) => {
                        editor.gesture(id, command);
                    }
                    // Joins a gesture someone else opened, or is a step of its own.
                    None => {
                        let _ = editor.run(command);
                    }
                }
            }
        }
        if edit.finished
            && let Some(id) = self.owns_gesture.take()
        {
            editor.end_gesture(id);
        }
    }
}

/// Runs `command` as a step of its own, or takes it into the "new Landmass" settings when it
/// is aimed at their draft id, with no Undo step.
pub(crate) fn run_or_draft(editor: &mut Editor, command: Command) {
    if !editor.edit_draft(std::slice::from_ref(&command)) {
        let _ = editor.run(command);
    }
}

// ---------------------------------------------------------------------------------------------
// Inherited and overridden

/// Where a property's value comes from. Never shown by color alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Provenance {
    /// Set here, with nothing to inherit.
    #[default]
    Plain,
    /// Taken from a default: italic-style value with a link glyph.
    Inherited,
    /// Set here over a default: gold dot, gold label and a reset arrow.
    Overridden,
}

const DOT_WIDTH: f32 = 10.0;
/// The label column: a fixed width, so labels and the fields after them line up across rows,
/// sections and panels. A label that does not fit is cut short with an ellipsis, and shows in
/// full as a tooltip.
const LABEL_COLUMN: f32 = 80.0;

/// The label of a field, with the gold dot when overridden. A label wider than `rect` is cut
/// short with an ellipsis, and the whole of it shows when the pointer rests on it.
fn paint_label(ui: &egui::Ui, rect: egui::Rect, label: &str, provenance: Provenance) {
    let palette = theme::palette(ui.ctx());
    let color = match (ui.is_enabled(), provenance) {
        (false, _) => palette.text_tertiary,
        (_, Provenance::Overridden) => palette.gold_text,
        _ => palette.text_secondary,
    };
    let mut left = rect.left();
    if provenance == Provenance::Overridden {
        ui.painter()
            .circle_filled(egui::pos2(left + 3.0, rect.center().y), 3.0, palette.gold);
        left += DOT_WIDTH;
    }
    let mut job = egui::text::LayoutJob::simple_singleline(
        label.to_owned(),
        egui::FontId::proportional(theme::BODY),
        color,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width((rect.right() - left).max(0.0));
    let galley = ui.painter().layout_job(job);
    let top_left = egui::pos2(left, rect.center().y - galley.size().y / 2.0);
    let elided = galley.elided;
    ui.painter().galley(top_left, galley, color);
    if elided {
        let id = ui.scope_id().with((
            "label tip",
            label,
            rect.min.x.to_bits(),
            rect.min.y.to_bits(),
        ));
        ui.interact(rect, id, Sense::hover()).on_hover_text(label);
    }
}

/// The width the trailing glyph or reset arrow of a provenance takes.
fn trailing_width(provenance: Provenance) -> f32 {
    match provenance {
        Provenance::Plain => 0.0,
        Provenance::Inherited => 20.0,
        Provenance::Overridden => 28.0,
    }
}

/// What the trailing glyph or reset arrow takes from the row, with the gap before it.
fn gap_before_trailing(ui: &egui::Ui, provenance: Provenance) -> f32 {
    match trailing_width(provenance) {
        0.0 => 0.0,
        width => width + ui.spacing().item_spacing.x,
    }
}

/// The trailing part of a row: the link glyph when inherited, the reset arrow when
/// overridden (its accessible name says what it resets). Returns whether reset was clicked.
fn trailing(ui: &mut egui::Ui, label: &str, provenance: Provenance) -> bool {
    match provenance {
        Provenance::Plain => false,
        Provenance::Inherited => {
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
            let palette = theme::palette(ui.ctx());
            icons::paint(ui, rect, Icon::Inherited, 14.0, palette.text_tertiary);
            response.on_hover_text("Inherited from the default");
            false
        }
        Provenance::Overridden => {
            icons::icon_button(ui, Icon::Reset, &format!("Reset {label}")).clicked()
        }
    }
}

fn paint_value(
    ui: &egui::Ui,
    rect: egui::Rect,
    text: &str,
    provenance: Provenance,
    align: egui::Align2,
) {
    let palette = theme::palette(ui.ctx());
    let color = match (ui.is_enabled(), provenance) {
        (false, _) => palette.text_tertiary,
        (_, Provenance::Inherited) => palette.text_secondary,
        _ => palette.text_primary,
    };
    let pos = if align == egui::Align2::RIGHT_CENTER {
        egui::pos2(rect.right() - 6.0, rect.center().y)
    } else {
        egui::pos2(rect.left() + 6.0, rect.center().y)
    };
    let font = egui::FontId::new(theme::MONO, theme::mono_family());
    let text_rect = ui.painter().text(pos, align, text, font, color);
    if provenance == Provenance::Inherited {
        // The bundled fonts have no italic face, so inherited values get a dotted underline
        // as well as the link glyph.
        let y = text_rect.bottom() + 1.0;
        let mut x = text_rect.left();
        while x < text_rect.right() {
            ui.painter().hline(
                x..=(x + 1.5).min(text_rect.right()),
                y,
                Stroke::new(1.0, color),
            );
            x += 3.0;
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Section header

/// What a section header offers.
pub struct SectionHeader<'a> {
    /// Names the section kind. It keeps the section's widgets apart from another's.
    pub kind: &'a str,
    pub title: &'a str,
    /// For example "1 override".
    pub badge: Option<&'a str>,
    /// An action at the right edge, as an icon button with its accessible name.
    pub action: Option<(Icon, &'a str)>,
}

/// A section: a divider line (none above the first), the heading with an optional badge and
/// trailing action, then `body`. Sections do not collapse. Returns whether the trailing action
/// was clicked.
pub fn section(
    ui: &mut egui::Ui,
    header: SectionHeader<'_>,
    body: impl FnOnce(&mut egui::Ui),
) -> bool {
    let palette = theme::palette(ui.ctx());
    let width = ui.available_width();
    let first = ui.min_rect().height() < 1.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::hover());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), header.title)
    });
    if !first {
        theme::panel_rule(ui, rect.top());
    }
    let mut clicked_action = false;
    let mut right = rect.right();
    // The action takes one id when it is there; the fields below must keep theirs when it
    // comes or goes in the middle of a drag.
    if header.action.is_none() {
        ui.skip_ahead_auto_ids(1);
    }
    if let Some((icon, label)) = header.action {
        let button = egui::Rect::from_min_size(
            egui::pos2(right - 24.0, rect.center().y - 12.0),
            Vec2::splat(24.0),
        );
        clicked_action = ui
            .put(button, |ui: &mut egui::Ui| {
                icons::icon_button(ui, icon, label)
            })
            .clicked();
        right -= 28.0;
    }
    let title = ui.painter().text(
        egui::pos2(rect.left(), rect.center().y),
        egui::Align2::LEFT_CENTER,
        header.title,
        egui::FontId::proportional(theme::HEADING),
        palette.text_primary,
    );
    if let Some(badge) = header.badge {
        let galley = ui.painter().layout_no_wrap(
            badge.to_owned(),
            egui::FontId::proportional(theme::CAPTION),
            palette.gold_text,
        );
        let size = galley.size() + Vec2::new(8.0, 2.0);
        let chip = egui::Rect::from_min_size(
            egui::pos2(title.right() + 8.0, rect.center().y - size.y / 2.0),
            size,
        );
        if chip.right() <= right {
            ui.painter()
                .rect_filled(chip, theme::RADIUS_CHIP, palette.gold_subtle);
            ui.painter()
                .galley(chip.min + Vec2::new(4.0, 1.0), galley, palette.gold_text);
        }
    }
    body(ui);
    clicked_action
}

// ---------------------------------------------------------------------------------------------
// Tabs, divider sections and the icon switch

/// A bar of tabs under a panel header. The selected tab is a filled pill; the others are plain, dimmer text. Returns whether
/// the selection changed. Each tab is a button named for its label.
pub fn tab_bar(ui: &mut egui::Ui, tabs: &[&str], selected: &mut usize) -> bool {
    let palette = theme::palette(ui.ctx());
    let mut changed = false;
    let width = ui.available_width();
    let (bar, _) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::hover());
    let each = width / tabs.len().max(1) as f32;
    for (index, &name) in tabs.iter().enumerate() {
        let rect = egui::Rect::from_min_size(
            egui::pos2(bar.left() + each * index as f32, bar.top()),
            Vec2::new(each, bar.height()),
        );
        let on = *selected == index;
        let response = ui.interact(rect, ui.scope_id().with(("tab", name)), Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), on, name)
        });
        let color = if on {
            palette.text_primary
        } else if response.hovered() {
            palette.text_secondary
        } else {
            palette.text_tertiary
        };
        let pill = rect.shrink2(Vec2::new(theme::SPACING[1], theme::SPACING[0] + 1.0));
        if on {
            ui.painter()
                .rect_filled(pill, theme::RADIUS_BUTTON, palette.hover_fill);
        } else if response.hovered() {
            ui.painter().rect_filled(
                pill,
                theme::RADIUS_BUTTON,
                palette.hover_fill.gamma_multiply(0.5),
            );
        }
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            name,
            egui::FontId::proportional(theme::HEADING),
            color,
        );
        if response.clicked() && !on {
            *selected = index;
            changed = true;
        }
    }
    theme::panel_rule(ui, bar.bottom());
    changed
}

/// The space above and below a [`segmented_tabs`] track that has a rule under it. Tabs without
/// one sit in a [`panel_section`], which pads them.
const SEGMENTED_PAD_Y: f32 = theme::SPACING[4];
/// The height of a [`segmented_tabs`] track, its border included.
const SEGMENTED_TRACK: f32 = 36.0;
/// The gap between a [`segmented_tabs`] track's edge and its thumb.
const SEGMENTED_INSET: f32 = 3.0;
/// How long the thumb takes to slide to a clicked tab, in seconds.
const SEGMENTED_SLIDE: f32 = 0.2;

/// A sliding segmented control at the top of a panel, with an icon on each tab: a track the
/// content's width (the panel less its 12 pt insets), and a raised thumb behind the selected tab that slides to
/// a clicked one. With `rule_below`, a panel rule runs under the row; tabs that share a section
/// with their contents have none (docs/design/design-system.md, Sections). Each tab is a button named for its
/// label that reports whether it is selected. Returns whether the selection changed.
pub fn segmented_tabs(
    ui: &mut egui::Ui,
    tabs: &[(Icon, &str)],
    selected: &mut usize,
    rule_below: bool,
) -> bool {
    let palette = theme::palette(ui.ctx());
    let mut changed = false;
    let width = ui.available_width();
    let pad = if rule_below { SEGMENTED_PAD_Y } else { 0.0 };
    let height = SEGMENTED_TRACK + 2.0 * pad;
    let (row, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    // The track spans the content width, between the panel's insets.
    let track = row.shrink2(Vec2::new(0.0, pad));
    ui.painter().rect(
        track,
        theme::RADIUS_POPOVER,
        palette.bg_field,
        Stroke::new(1.0, palette.border_subtle),
        StrokeKind::Inside,
    );
    let inner = track.shrink(SEGMENTED_INSET);
    let count = tabs.len().max(1);
    let each = inner.width() / count as f32;
    let half = |index: f32| {
        egui::Rect::from_min_size(
            egui::pos2(inner.left() + each * index, inner.top()),
            Vec2::new(each, inner.height()),
        )
    };

    let mut target = (*selected).min(count - 1);
    let mut responses = Vec::with_capacity(tabs.len());
    for (index, &(_, name)) in tabs.iter().enumerate() {
        let rect = half(index as f32);
        let response = ui.interact(rect, ui.scope_id().with(("segment", name)), Sense::click());
        if response.clicked() && index != target {
            *selected = index;
            target = index;
            changed = true;
        }
        responses.push(response);
    }

    let thumb = half(slide_position(ui, target));
    ui.painter().rect(
        thumb,
        theme::RADIUS_BUTTON,
        palette.bg_raised,
        Stroke::new(1.0, palette.border_strong),
        StrokeKind::Inside,
    );

    for (index, (&(icon, name), response)) in tabs.iter().zip(&responses).enumerate() {
        let on = index == target;
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), on, name)
        });
        let (text, tint) = if on {
            (palette.text_primary, palette.gold)
        } else if response.hovered() {
            (palette.text_primary, palette.text_primary)
        } else {
            (palette.text_secondary, palette.text_secondary)
        };
        let galley = ui.painter().layout_no_wrap(
            name.to_owned(),
            egui::FontId::proportional(theme::HEADING),
            text,
        );
        let icon_size = 14.0;
        let gap = theme::SPACING[2];
        let content = icon_size + gap + galley.size().x;
        let rect = response.rect;
        let left = rect.center().x - content / 2.0;
        let glyph = egui::Rect::from_center_size(
            egui::pos2(left + icon_size / 2.0, rect.center().y),
            Vec2::splat(icon_size),
        );
        icons::paint(ui, glyph, icon, icon_size, tint);
        let label = egui::pos2(
            left + icon_size + gap,
            rect.center().y - galley.size().y / 2.0,
        );
        ui.painter().galley(label, galley, text);
    }
    if rule_below {
        theme::panel_rule(ui, row.bottom());
    }
    changed
}

/// Where a [`segmented_tabs`] thumb is drawn, in tabs from the left: it slides to `target` over
/// [`SEGMENTED_SLIDE`] seconds and eases out.
fn slide_position(ui: &egui::Ui, target: usize) -> f32 {
    let id = ui.scope_id().with("segment slide");
    // The tab the slide started from, and the one it is going to.
    let from_id = id.with("from");
    let stored = ui.ctx().data(|d| d.get_temp::<(f32, usize)>(from_id));
    let linear = ui
        .ctx()
        .animate_value_with_time(id, target as f32, SEGMENTED_SLIDE);
    let from = match stored {
        Some((from, to)) if to == target => from,
        // First shown, or a new target: start from where the thumb is now.
        _ => {
            ui.ctx()
                .data_mut(|d| d.insert_temp(from_id, (linear, target)));
            linear
        }
    };
    let span = target as f32 - from;
    if span.abs() < f32::EPSILON {
        return target as f32;
    }
    let progress = ((linear - from) / span).clamp(0.0, 1.0);
    from + span * egui::emath::easing::cubic_out(progress)
}

/// A section that is always open: its title, whatever `trailing` puts at the right edge, and a
/// divider line, then `body`. The panels of a tabbed page use these in place of [`section`].
pub fn divider_section(
    ui: &mut egui::Ui,
    title: &str,
    trailing: impl FnOnce(&mut egui::Ui),
    body: impl FnOnce(&mut egui::Ui),
) {
    let palette = theme::palette(ui.ctx());
    ui.add_space(theme::SPACING[2]);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(title)
                .size(theme::HEADING)
                .strong()
                .color(palette.text_primary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), trailing);
    });
    let rect = ui.available_rect_before_wrap();
    theme::panel_rule(ui, rect.top());
    ui.add_space(theme::SPACING[2]);
    body(ui);
}

/// A group inside a section, headed by `title` as a plain label with no rule: the label is the
/// divider, and the 12 pt above it separates it from the row before
/// (docs/design/design-system.md, A tab's page).
pub fn plain_section(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    let palette = theme::palette(ui.ctx());
    // The row before already left `item_spacing.y` under it.
    ui.add_space((theme::SPACING[4] - ui.spacing().item_spacing.y).max(0.0));
    ui.label(
        egui::RichText::new(title)
            .size(theme::HEADING)
            .strong()
            .color(palette.text_primary),
    );
    body(ui);
}

/// One section of a Panel (docs/design/design-system.md, Panels): 12 pt above its first row and
/// below its last, its rows 8 pt apart, then, with `rule_below`, a full-width rule. The `ui` it
/// is added to should space its items 0 pt apart, so the section's own padding is all there is.
pub fn panel_section<R>(
    ui: &mut egui::Ui,
    rule_below: bool,
    body: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.add_space(theme::SPACING[4]);
    let inner = ui
        .scope(|ui| {
            ui.spacing_mut().item_spacing.y = theme::SPACING[3];
            body(ui)
        })
        .inner;
    ui.add_space(theme::SPACING[4]);
    if rule_below {
        theme::panel_rule(ui, ui.cursor().top());
    }
    inner
}

/// Whether the section remembered under `id` shows its fields: closed until the user opens
/// it, then as they left it for the rest of the session (egui temp data).
pub fn disclosure_open(ui: &egui::Ui, id: egui::Id) -> bool {
    ui.ctx().data(|d| d.get_temp::<bool>(id)) == Some(true)
}

/// Opens the section remembered under `id` if it is closed, or closes it.
pub fn toggle_disclosure(ui: &egui::Ui, id: egui::Id) {
    let open = disclosure_open(ui, id);
    ui.ctx().data_mut(|d| d.insert_temp(id, !open));
}

/// What the user did with a [`customize_row`].
#[derive(Clone, Copy, Default, Debug)]
pub struct Customize {
    /// Whether the section's fields show now.
    pub open: bool,
    /// Whether the reset icon at the right end was clicked: put every value back to the preset.
    pub reset: bool,
}

/// The row under a section's preset thumbnails that shows or hides the preset's fields: a
/// chevron, a sliders icon and "Customize <name>", with the reset icon at its right end while
/// `modified`, the values no longer matching the preset (docs/design/presets.md). Clicking the
/// row opens or closes the section remembered under `id`.
pub fn customize_row(ui: &mut egui::Ui, id: egui::Id, name: &str, modified: bool) -> Customize {
    let palette = theme::palette(ui.ctx());
    let label = format!("Customize {name}");
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::click());
    let open = disclosure_open(ui, id);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), open, &label)
    });
    // Added after the row, so it is on top and takes its own clicks.
    let reset = modified && {
        let icon = egui::Rect::from_center_size(
            egui::pos2(rect.right() - RESET_ICON / 2.0, rect.center().y),
            Vec2::splat(RESET_ICON),
        );
        reset_icon_at(ui, icon, name, &format!("Reset all of {name}"))
    };
    if response.hovered() {
        ui.painter().rect_filled(
            rect,
            theme::RADIUS_BUTTON,
            palette.hover_fill.gamma_multiply(0.5),
        );
    }
    let tint = if response.hovered() {
        palette.text_primary
    } else {
        palette.text_secondary
    };
    let icon_at = |left: f32| {
        egui::Rect::from_min_size(
            egui::pos2(left, rect.center().y - icons::GRID / 2.0),
            Vec2::splat(icons::GRID),
        )
    };
    let chevron = if open {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    // The chevron lines up with the thumbnails and heading above it, at the inset.
    let left = rect.left();
    icons::paint(ui, icon_at(left), chevron, icons::GRID, tint);
    let sliders = left + icons::GRID + theme::SPACING[1];
    icons::paint(ui, icon_at(sliders), Icon::Sliders, icons::GRID, tint);
    ui.painter().text(
        egui::pos2(sliders + icons::GRID + theme::SPACING[2], rect.center().y),
        egui::Align2::LEFT_CENTER,
        &label,
        egui::FontId::proportional(theme::BODY),
        tint,
    );
    if response.clicked() {
        toggle_disclosure(ui, id);
    }
    Customize {
        open: disclosure_open(ui, id),
        reset,
    }
}

/// The side of a reset icon's hit area, in points.
const RESET_ICON: f32 = 20.0;

/// The reset icon that puts what is beside it back to its preset (docs/design/presets.md): a
/// 20 pt button with [`Icon::Reset`], named "Reset <name>" for assistive tools, with `tooltip`
/// as its hover text. Laid out at the cursor. Returns whether it was clicked.
pub fn reset_icon(ui: &mut egui::Ui, name: &str, tooltip: &str) -> bool {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(RESET_ICON), Sense::hover());
    reset_icon_at(ui, rect, name, tooltip)
}

/// [`reset_icon`] at `rect`.
fn reset_icon_at(ui: &mut egui::Ui, rect: egui::Rect, name: &str, tooltip: &str) -> bool {
    let palette = theme::palette(ui.ctx());
    let label = format!("Reset {name}");
    let response = ui.interact(
        rect,
        ui.scope_id().with(("reset icon", &label)),
        Sense::click(),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &label));
    let tint = if response.hovered() {
        ui.painter()
            .rect_filled(rect, theme::RADIUS_BUTTON, palette.hover_fill);
        palette.text_primary
    } else {
        palette.text_secondary
    };
    icons::paint(ui, rect, Icon::Reset, icons::GRID, tint);
    response.on_hover_text(tooltip).clicked()
}

/// A section's heading row inside Customize: `heading` at the left, then, while `differs`, the
/// reset icon at the right end that puts back only this section of the preset `preset`.
/// Returns what `heading` returned and whether the reset was clicked.
pub fn section_heading<R>(
    ui: &mut egui::Ui,
    section: &str,
    preset: &str,
    differs: bool,
    heading: impl FnOnce(&mut egui::Ui) -> R,
) -> (R, bool) {
    ui.horizontal(|ui| {
        let inner = heading(ui);
        let reset = differs
            && ui
                .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    reset_icon(ui, section, &format!("Reset {section} to {preset}"))
                })
                .inner;
        (inner, reset)
    })
    .inner
}

/// The pencil that marks a preset thumbnail whose values were changed since it was picked
/// (docs/design/presets.md): the gold line icon alone, 14 pt in a 16 pt box inset 3 pt from
/// the top-right corner of the thumbnail's `image`. A marker, not a button: it only reports
/// hover, and is named "Customized" for assistive tools.
pub fn preset_pencil(ui: &egui::Ui, image: egui::Rect) {
    const BOX: f32 = 16.0;
    const INSET: f32 = 3.0;
    const SIZE: f32 = 14.0;
    let palette = theme::palette(ui.ctx());
    let at = egui::Rect::from_min_size(
        egui::pos2(image.right() - INSET - BOX, image.top() + INSET),
        Vec2::splat(BOX),
    );
    let icon = egui::Rect::from_center_size(at.center(), Vec2::splat(SIZE));
    icons::paint(ui, icon, Icon::Pencil, SIZE, palette.gold);
    let id = ui.scope_id().with((
        "preset pencil",
        image.min.x.to_bits(),
        image.min.y.to_bits(),
    ));
    let response = ui.interact(at, id, Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, "Customized"));
}

/// A group of icon buttons on one track, the height of a field (Align, Format): a `bg_field`
/// track with a subtle border and 28 pt buttons with 16 pt icons. A selected button has the
/// toggle button's on look (gold ring, tinted fill, gold icon) and a hovered one its hover look. `options` are the icon, the name (tooltip and
/// accessible label) and whether it is selected; each reads as `role` (a radio button for one
/// choice, a checkbox for independent toggles). Returns the index clicked, if any.
pub fn icon_group(
    ui: &mut egui::Ui,
    options: &[(Icon, &str, bool)],
    role: egui::Role,
) -> Option<usize> {
    const BUTTON: f32 = 28.0;
    const PAD: f32 = 2.0;
    let palette = theme::palette(ui.ctx());
    let height = metrics::FIELD[0];
    let size = Vec2::new(BUTTON * options.len() as f32 + 2.0 * PAD, height);
    let (track, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect(
        track,
        theme::RADIUS_BUTTON,
        palette.bg_field,
        Stroke::new(1.0, palette.border_subtle),
        StrokeKind::Inside,
    );
    let mut clicked = None;
    for (index, &(icon, name, on)) in options.iter().enumerate() {
        let rect = egui::Rect::from_min_size(
            egui::pos2(
                track.left() + PAD + BUTTON * index as f32,
                track.top() + PAD,
            ),
            Vec2::new(BUTTON, height - 2.0 * PAD),
        );
        let response = ui.interact(
            rect,
            ui.scope_id().with(("icon group", name)),
            Sense::click(),
        );
        response.widget_info(|| egui::WidgetInfo::selected(role, ui.is_enabled(), on, name));
        let hovered = response.hovered();
        let (fill, ring, tint) = toggle_colors(palette, on, hovered, palette.gold);
        // An off button is the track itself; only on and hover draw a button.
        if on || hovered {
            ui.painter().rect(
                rect,
                theme::RADIUS_FIELD,
                fill,
                Stroke::new(1.0, ring),
                StrokeKind::Inside,
            );
        }
        icons::paint(ui, rect, icon, icons::GRID, tint);
        if response.on_hover_text(name).clicked() {
            clicked = Some(index);
        }
    }
    clicked
}

/// A mode control of icon-only buttons side by side, evenly spaced (Paint, Paint Lasso, Erase).
/// `options` are the icon, the name (tooltip and accessible label) and whether the option is the
/// erasing one, which is drawn in the danger color when selected. The selected button has the gold fill and
/// ring of the tool dock's active button. Returns the index clicked, if any.
pub fn mode_buttons(
    ui: &mut egui::Ui,
    options: &[(Icon, &str, bool)],
    selected: usize,
) -> Option<usize> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (index, &(icon, name, danger)) in options.iter().enumerate() {
            let on = selected == index;
            let kind = egui::Role::RadioButton;
            if mode_button(ui, icon, name, on, danger, kind) && !on {
                clicked = Some(index);
            }
        }
    });
    clicked
}

/// [`mode_buttons`] for settings that are on or off independently (Italic, All caps): each of
/// `options` (icon, name, whether it is on) is its own checkbox, drawn like a mode button, and
/// a click on any one is reported. Returns the index clicked, if any.
pub fn mode_toggles(ui: &mut egui::Ui, options: &[(Icon, &str, bool)]) -> Option<usize> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (index, &(icon, name, on)) in options.iter().enumerate() {
            let kind = egui::Role::CheckBox;
            if mode_button(ui, icon, name, on, false, kind) {
                clicked = Some(index);
            }
        }
    });
    clicked
}

/// The fill, ring and icon color of a toggle button (`design-system.md`, Toggle buttons): on is
/// `accent` with its 18% tint on the fill, hover is `hover_fill` with a strong ring, and off is
/// a `bg_raised` square whose subtle ring barely shows. Every on/off button paints with these.
pub(crate) fn toggle_colors(
    palette: &theme::Palette,
    on: bool,
    hovered: bool,
    accent: Color32,
) -> (Color32, Color32, Color32) {
    if on {
        (accent.gamma_multiply(0.18), accent, accent)
    } else if hovered {
        (
            palette.hover_fill,
            palette.border_strong,
            palette.text_primary,
        )
    } else {
        (
            palette.bg_raised,
            palette.border_subtle,
            palette.text_secondary,
        )
    }
}

/// One 40 x 32 mode button, gold (or `danger`) while `on`. Returns whether it was clicked.
fn mode_button(
    ui: &mut egui::Ui,
    icon: Icon,
    name: &str,
    on: bool,
    danger: bool,
    kind: egui::Role,
) -> bool {
    let palette = theme::palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(Vec2::new(40.0, 32.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(kind, ui.is_enabled(), on, name));
    let accent = if danger { palette.danger } else { palette.gold };
    let (fill, ring, glyph) = toggle_colors(palette, on, response.hovered(), accent);
    ui.painter().rect(
        rect,
        theme::RADIUS_FIELD,
        fill,
        Stroke::new(1.0, ring),
        StrokeKind::Inside,
    );
    icons::paint(ui, rect, icon, 18.0, glyph);
    response.on_hover_text(name).clicked()
}

/// A row that turns a setting on or off (a Label's Halo): its name at the left in `BODY`,
/// `text_secondary`, and a 28 × 16 pt switch at the right end, its knob at the right while on.
/// It paints with [`toggle_colors`], gold while on, and reads as a switch named `name`. A click
/// anywhere on the row flips it. Returns whether it was clicked.
pub fn switch_row(ui: &mut egui::Ui, name: &str, on: bool) -> bool {
    const TRACK: Vec2 = Vec2::new(28.0, 16.0);
    const KNOB: f32 = 10.0;
    let palette = theme::palette(ui.ctx());
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, ui.is_enabled(), on, name));
    ui.painter().text(
        rect.left_center(),
        egui::Align2::LEFT_CENTER,
        name,
        egui::FontId::proportional(theme::BODY),
        palette.text_secondary,
    );
    let track = egui::Rect::from_min_size(
        egui::pos2(rect.right() - TRACK.x, rect.center().y - TRACK.y / 2.0),
        TRACK,
    );
    let (fill, ring, knob) = toggle_colors(palette, on, response.hovered(), palette.gold);
    let radius = TRACK.y / 2.0;
    ui.painter().rect(
        track,
        radius,
        fill,
        Stroke::new(1.0, ring),
        StrokeKind::Inside,
    );
    let inset = (TRACK.y - KNOB) / 2.0;
    let x = if on {
        track.right() - inset - KNOB / 2.0
    } else {
        track.left() + inset + KNOB / 2.0
    };
    ui.painter()
        .circle_filled(egui::pos2(x, track.center().y), KNOB / 2.0, knob);
    response.clicked()
}

/// The chain between two linked fields: a broken chain when off and a gold linked chain when on.
/// Flips `linked` and returns whether it was clicked.
pub fn chain_button(ui: &mut egui::Ui, linked: &mut bool) -> bool {
    let palette = theme::palette(ui.ctx());
    let label = if *linked {
        "Unlink width and height"
    } else {
        "Keep aspect ratio"
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *linked, label)
    });
    let (icon, tint) = if *linked {
        (Icon::Link, palette.gold)
    } else if response.hovered() {
        (Icon::Unlink, palette.text_primary)
    } else {
        (Icon::Unlink, palette.text_tertiary)
    };
    icons::paint(ui, rect, icon, icons::GRID, tint);
    let clicked = response.on_hover_text(label).clicked();
    if clicked {
        *linked = !*linked;
    }
    clicked
}

// ---------------------------------------------------------------------------------------------
// Segmented control and checkbox row

/// A row of mutually exclusive options (Paint / Erase, Land / Water / Any). Returns whether
/// the selection changed.
pub fn segmented(ui: &mut egui::Ui, options: &[&str], selected: &mut usize) -> bool {
    let palette = theme::palette(ui.ctx());
    let enabled = ui.is_enabled();
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let width = (ui.available_width() / options.len() as f32).max(48.0);
        for (i, option) in options.iter().enumerate() {
            let (rect, response) = ui.allocate_exact_size(
                Vec2::new(width, metrics::FIELD[0]),
                if enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            let is_selected = *selected == i;
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::RadioButton, enabled, is_selected, *option)
            });
            let (fill, text) = if !enabled {
                (palette.bg_field, palette.text_tertiary)
            } else if is_selected {
                (palette.bg_raised, palette.text_primary)
            } else if response.hovered() {
                (palette.hover_fill, palette.text_primary)
            } else {
                (palette.bg_field, palette.text_secondary)
            };
            let outline = if is_selected && enabled {
                palette.gold
            } else {
                palette.border_subtle
            };
            ui.painter().rect(
                rect,
                theme::RADIUS_FIELD,
                fill,
                Stroke::new(1.0, outline),
                StrokeKind::Inside,
            );
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                *option,
                egui::FontId::proportional(theme::BODY),
                text,
            );
            if response.clicked() && !is_selected {
                *selected = i;
                changed = true;
            }
        }
    });
    changed
}

/// A label with the provenance dot, a control after it (a dropdown, say) and the trailing
/// glyph or reset arrow. Returns whether reset was clicked.
pub fn field_row(
    ui: &mut egui::Ui,
    label: &str,
    provenance: Provenance,
    body: impl FnOnce(&mut egui::Ui),
) -> bool {
    ui.horizontal(|ui| {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(LABEL_COLUMN, metrics::FIELD[0]), Sense::hover());
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), label));
        paint_label(ui, rect, label, provenance);
        ui.scope(|ui| {
            let room = (ui.available_width() - gap_before_trailing(ui, provenance)).max(40.0);
            ui.set_max_width(room);
            body(ui);
        });
        trailing(ui, label, provenance)
    })
    .inner
}

/// A checkbox with its label, at the field height. Returns whether it changed.
pub fn checkbox_row(ui: &mut egui::Ui, label: &str, checked: &mut bool) -> bool {
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = metrics::FIELD[0];
        ui.checkbox(checked, label).changed()
    })
    .inner
}

// ---------------------------------------------------------------------------------------------
// Two-column grid, icon toggles and chips

/// Two fields side by side, each half the row (X / Y, Scale / Rotation).
pub fn pair<A, B>(
    ui: &mut egui::Ui,
    left: impl FnOnce(&mut egui::Ui) -> A,
    right: impl FnOnce(&mut egui::Ui) -> B,
) -> (A, B) {
    ui.columns(2, |columns| {
        let (first, second) = columns.split_at_mut(1);
        (left(&mut first[0]), right(&mut second[0]))
    })
}

/// `body` with `name` above it, small and muted, in the field's provenance style (a gold dot
/// when overridden). The name is painted, not a widget, so the field keeps its own accessible
/// name.
pub fn named_above<R>(
    ui: &mut egui::Ui,
    name: &str,
    provenance: Provenance,
    body: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), theme::CAPTION + 4.0),
            Sense::hover(),
        );
        paint_label(ui, rect, name, provenance);
        body(ui)
    })
    .inner
}

/// The side of an icon toggle or icon action: 26 × 24.
pub(crate) const ICON_BUTTON: Vec2 = Vec2::new(26.0, 24.0);

/// An icon button that stays pressed while `on` (Flip horizontal), in the toggle button's
/// colors ([`toggle_colors`]). Its accessible
/// name is `label` and it reads as checked or not. Returns whether it was clicked.
pub fn icon_toggle(ui: &mut egui::Ui, icon: Icon, label: &str, on: bool) -> bool {
    outlined_icon(ui, icon, label, Some(on), label, false).clicked()
}

/// [`icon_toggle`] `width` wide, for a row of buttons that share its width.
pub fn icon_toggle_wide(ui: &mut egui::Ui, icon: Icon, label: &str, on: bool, width: f32) -> bool {
    let size = Vec2::new(width.max(ICON_BUTTON.x), ICON_BUTTON.y);
    outlined_icon_sized(ui, icon, label, Some(on), label, false, size).clicked()
}

/// [`icon_toggle`] for a state that can hold across only some of a selection. `Mixed` looks
/// like on with a dashed outline; its accessible name and tooltip end in "(Mixed)".
pub fn icon_tristate(ui: &mut egui::Ui, icon: Icon, label: &str, state: ToggleState) -> bool {
    icon_tristate_wide(ui, icon, label, state, ICON_BUTTON.x)
}

/// [`icon_tristate`] `width` wide, for a row of buttons that share its width.
pub fn icon_tristate_wide(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    state: ToggleState,
    width: f32,
) -> bool {
    let mixed = state == ToggleState::Mixed;
    let name = if mixed {
        format!("{label} (Mixed)")
    } else {
        label.to_owned()
    };
    let on = state != ToggleState::Off;
    let size = Vec2::new(width.max(ICON_BUTTON.x), ICON_BUTTON.y);
    outlined_icon_sized(ui, icon, &name, Some(on), &name, mixed, size).clicked()
}

/// How much of a selection has a state on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleState {
    /// None of it.
    Off,
    /// All of it.
    On,
    /// Some of it.
    Mixed,
}

impl ToggleState {
    /// The state of a selection from how many of its `total` items have it on.
    pub fn of(on: usize, total: usize) -> Self {
        if on == 0 {
            Self::Off
        } else if on == total {
            Self::On
        } else {
            Self::Mixed
        }
    }
}

/// An outlined icon button for a one-off action next to icon toggles (Flip vertical).
pub fn icon_action(ui: &mut egui::Ui, icon: Icon, label: &str) -> bool {
    outlined_icon(ui, icon, label, None, label, false).clicked()
}

/// [`icon_action`] that can be disabled and says what it does on hover. Returns whether it
/// was clicked.
pub fn icon_action_enabled(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    enabled: bool,
    hint: &str,
) -> bool {
    ui.add_enabled_ui(enabled, |ui| {
        outlined_icon(ui, icon, label, None, hint, false)
    })
    .inner
    .clicked()
}

fn outlined_icon(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    on: Option<bool>,
    hint: &str,
    mixed: bool,
) -> egui::Response {
    outlined_icon_sized(ui, icon, label, on, hint, mixed, ICON_BUTTON)
}

/// [`outlined_icon`] at `size`.
fn outlined_icon_sized(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    on: Option<bool>,
    hint: &str,
    mixed: bool,
    size: Vec2,
) -> egui::Response {
    let palette = theme::palette(ui.ctx());
    let enabled = ui.is_enabled();
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| match on {
        Some(on) => egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, on, label),
        None => egui::WidgetInfo::labeled(egui::Role::Button, enabled, label),
    });
    let pressed = on == Some(true);
    let (fill, stroke, glyph) = if !enabled {
        (
            palette.bg_field,
            palette.border_subtle,
            palette.text_tertiary,
        )
    } else {
        toggle_colors(palette, pressed, response.hovered(), palette.gold)
    };
    ui.painter().rect(
        rect,
        theme::RADIUS_FIELD,
        fill,
        Stroke::new(1.0, stroke),
        StrokeKind::Inside,
    );
    if mixed && enabled {
        let outline = rect.shrink(0.5);
        let corners = [
            outline.left_top(),
            outline.right_top(),
            outline.right_bottom(),
            outline.left_bottom(),
            outline.left_top(),
        ];
        // The solid outline is covered in the fill color, so the dashes show as gaps.
        ui.painter()
            .add(egui::Shape::line(corners.to_vec(), Stroke::new(1.5, fill)));
        ui.painter().extend(egui::Shape::dashed_line(
            &corners,
            Stroke::new(1.0, stroke),
            3.0,
            2.0,
        ));
    }
    icons::paint(ui, rect, icon, 14.0, glyph);
    response.on_hover_text(hint)
}

/// A rounded chip that is on or off ("Randomise: Flip · Variant"). It keeps its pill shape, for
/// a text label, with the toggle button's colors ([`toggle_colors`]). Flips `on` and returns
/// whether it was clicked.
pub fn chip_toggle(ui: &mut egui::Ui, label: &str, on: &mut bool) -> bool {
    let palette = theme::palette(ui.ctx());
    let enabled = ui.is_enabled();
    let font = egui::FontId::proportional(theme::BODY);
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE)
        .size()
        .x;
    let height = metrics::FIELD[0];
    let (rect, response) = ui.allocate_exact_size(Vec2::new(text_w + 20.0, height), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, *on, label));
    let (fill, stroke, text) = if !enabled {
        (
            Color32::TRANSPARENT,
            palette.border_subtle,
            palette.text_tertiary,
        )
    } else {
        toggle_colors(palette, *on, response.hovered(), palette.gold)
    };
    ui.painter().rect(
        rect,
        height / 2.0,
        fill,
        Stroke::new(1.0, stroke),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        font,
        text,
    );
    let clicked = enabled && response.clicked();
    if clicked {
        *on = !*on;
    }
    clicked
}

// ---------------------------------------------------------------------------------------------
// Gallery

/// Every widget in every state, to compare with `Components.html`. The gallery test renders it.
pub struct Gallery {
    values: [f64; 4],
    color: Option<Color>,
    segment: usize,
    check: bool,
}

impl Default for Gallery {
    fn default() -> Self {
        Gallery {
            values: [2716.0, 50.0, 12.0, 30.0],
            color: Some(Color::rgb(200, 160, 60)),
            segment: 0,
            check: false,
        }
    }
}

impl Gallery {
    pub fn show(&mut self, ui: &mut egui::Ui) {
        let header = SectionHeader {
            kind: "gallery",
            title: "Gallery section",
            badge: Some("1 override"),
            action: Some((Icon::Add, "Add gallery item")),
        };
        section(ui, header, |ui| {
            let values = &mut self.values;
            scrub_field(
                ui,
                &mut values[0],
                &ScrubSpec::new("Width").unit("px").range(0.0, 10000.0),
            );
            scrub_field(
                ui,
                &mut values[1],
                &ScrubSpec::new("Tall field")
                    .unit("%")
                    .range(0.0, 100.0)
                    .tall(),
            );
            scrub_field(
                ui,
                &mut values[2],
                &ScrubSpec::new("Inherited angle")
                    .unit("°")
                    .provenance(Provenance::Inherited),
            );
            scrub_field(
                ui,
                &mut values[3],
                &ScrubSpec::new("Overridden size")
                    .unit("pt")
                    .provenance(Provenance::Overridden),
            );
            ui.add_enabled_ui(false, |ui| {
                let mut v = 5.0;
                scrub_field(ui, &mut v, &ScrubSpec::new("Disabled field").unit("px"));
                let mut s = 40.0;
                let spec = ScrubSpec::new("Disabled slider")
                    .unit("%")
                    .range(0.0, 100.0);
                slider(ui, &mut s, &spec);
            });
            let mut opacity = values[1];
            let spec = ScrubSpec::new("Opacity").unit("%").range(0.0, 100.0);
            slider(ui, &mut opacity, &spec);
            swatch(ui, "Fill", &mut self.color, true, Provenance::Plain);
            segmented(ui, &["Paint", "Erase"], &mut self.segment);
            checkbox_row(ui, "Snap to grid", &mut self.check);
            let (x, scale) = values.split_at_mut(1);
            pair(
                ui,
                |ui| {
                    scrub_field(
                        ui,
                        &mut x[0],
                        &ScrubSpec::new("X").handle(Handle::Text("X")),
                    )
                },
                |ui| {
                    let spec = ScrubSpec::new("Scale")
                        .unit("%")
                        .handle(Handle::Text("S"))
                        .mixed(true);
                    scrub_field(ui, &mut scale[0], &spec)
                },
            );
            ui.horizontal(|ui| {
                icon_toggle(ui, Icon::FlipHorizontal, "Flip horizontal", self.check);
                icon_action(ui, Icon::FlipVertical, "Flip vertical");
                chip_toggle(ui, "Variant", &mut self.check);
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrub_applies_the_modifiers() {
        let any = Range::ANY;
        assert_eq!(scrub_value(10.0, 5.0, 1.0, Speed::Normal, any), 15.0);
        assert_eq!(scrub_value(10.0, 5.0, 1.0, Speed::Coarse, any), 60.0);
        assert!((scrub_value(10.0, 5.0, 1.0, Speed::Fine, any) - 10.5).abs() < 1e-9);
        assert_eq!(scrub_value(10.0, -5.0, 2.0, Speed::Normal, any), 0.0);
    }

    #[test]
    fn scrub_clamps_to_the_range() {
        let range = Range::new(0.0, 100.0);
        assert_eq!(scrub_value(90.0, 50.0, 1.0, Speed::Normal, range), 100.0);
        assert_eq!(scrub_value(10.0, -50.0, 1.0, Speed::Coarse, range), 0.0);
        assert_eq!(range.clamp(-1.0), 0.0);
        assert_eq!(range.clamp(101.0), 100.0);
    }

    #[test]
    fn modifiers_choose_the_speed() {
        let shift = egui::Modifiers {
            shift: true,
            ..Default::default()
        };
        let alt = egui::Modifiers {
            alt: true,
            ..Default::default()
        };
        assert_eq!(Speed::from_modifiers(shift), Speed::Coarse);
        assert_eq!(Speed::from_modifiers(alt), Speed::Fine);
        assert_eq!(Speed::from_modifiers(egui::Modifiers::NONE), Speed::Normal);
    }

    #[test]
    fn icon_toggles_and_chips_read_as_checked_and_a_compact_field_keeps_its_name() {
        use egui::accesskit::Toggled;
        use egui_kittest::Harness;
        use egui_kittest::kittest::{NodeT as _, Queryable, by};

        let mut harness = Harness::new_ui(|ui| {
            icon_toggle(ui, Icon::FlipHorizontal, "Flip horizontal", true);
            icon_action(ui, Icon::FlipVertical, "Flip vertical");
            chip_toggle(ui, "Variant", &mut false);
            let mut scale = 150.0;
            let spec = ScrubSpec::new("Scale").unit("%").handle(Handle::Text("S"));
            scrub_field(ui, &mut scale, &spec);
        });
        harness.run();
        let toggled = |label| harness.get_by_label(label).accesskit_node().toggled();
        assert_eq!(toggled("Flip horizontal"), Some(Toggled::True));
        assert_eq!(toggled("Flip vertical"), None);
        assert_eq!(toggled("Variant"), Some(Toggled::False));
        // The handle inside the box keeps the field's name; the value carries the unit.
        harness.get_by_label("Scale");
        harness.get(by().value("150%"));
    }

    #[test]
    fn a_prefixed_field_paints_its_word_but_keeps_the_whole_name_and_the_unit() {
        use egui_kittest::Harness;
        use egui_kittest::kittest::{Queryable, by};

        let mut harness = Harness::builder()
            .with_size(Vec2::new(120.0, 60.0))
            .build_ui(|ui| {
                let mut strength = 0.35;
                let spec = ScrubSpec::new("Texture strength")
                    .prefix("Strength")
                    .range(0.0, 1.0)
                    .decimals(2);
                scrub_field(ui, &mut strength, &spec);
            });
        harness.run();
        // The word is painted, not a widget: the field is found by its name, and its value
        // still reads as a number.
        harness.get_by_label("Texture strength");
        assert!(harness.query_by_label("Strength").is_none());
        harness.get(by().value("0.35"));
        // The drag handle is the word's width, not the whole box.
        let handle = harness.get_by_label("Texture strength").rect();
        assert!(handle.width() > 22.0 && handle.width() < 70.0, "{handle:?}");
    }

    #[test]
    fn a_live_edit_makes_one_undo_step() {
        use starscript_core::{Canvas, DistanceUnit, Map, Scale};

        let mut editor = Editor::new(Map::new(Canvas::new(
            100,
            100,
            Scale::new(1.0, DistanceUnit::Miles),
        )));
        let group = editor.new_empty_group().expect("a Layer is made");
        let mut live = LiveEdit::default();
        let scrub = |began, changed, finished| Edit {
            began,
            changed,
            finished,
            reset: false,
        };
        for (i, opacity) in [0.8, 0.5, 0.2].into_iter().enumerate() {
            live.apply(
                &mut editor,
                scrub(i == 0, true, false),
                "Change Opacity",
                || Command::SetOpacity { id: group, opacity },
            );
            assert!(editor.gesture_open());
        }
        live.apply(
            &mut editor,
            scrub(false, false, true),
            "Change Opacity",
            || unreachable!("nothing changed"),
        );
        assert!(!editor.gesture_open());
        assert_eq!(editor.undo_label(), Some("Change Opacity"));
        editor.undo();
        assert_ne!(editor.undo_label(), Some("Change Opacity"));
    }

    #[test]
    fn a_live_edit_of_the_new_landmass_settings_makes_no_undo_step() {
        use starscript_core::{
            Canvas, DistanceUnit, Id, Map, MultiPolygon, Polygon, Roughness, Scale,
        };

        let mut editor = Editor::new(Map::new(Canvas::new(
            100,
            100,
            Scale::new(1.0, DistanceUnit::Miles),
        )));
        let island = Id::new();
        let square = MultiPolygon(vec![Polygon {
            exterior: vec![[0.0, 0.0], [40.0, 0.0], [40.0, 40.0], [0.0, 40.0]],
            holes: Vec::new(),
        }]);
        assert!(
            editor
                .run(Command::CreateLandmass {
                    id: island,
                    parent: None,
                    index: None,
                    geometry: square,
                    fill: None,
                })
                .is_ok()
        );
        let steps_before = editor.undo_label().map(str::to_owned);
        let revision = editor.map().revision();
        let draft = editor.new_landmass().id();
        let rough = Roughness::new(7.0, 30.0, 3);
        let set = |id| Command::SetRoughness {
            ids: vec![id],
            roughness: Some(rough.clone()),
        };
        let scrub = |began, changed, finished| Edit {
            began,
            changed,
            finished,
            reset: false,
        };

        // A scrub of the draft: its first frame only begins, as a drag does.
        let mut live = LiveEdit::default();
        live.apply(
            &mut editor,
            scrub(true, false, false),
            "Change Roughness",
            || unreachable!("nothing changed"),
        );
        live.apply(
            &mut editor,
            scrub(false, true, false),
            "Change Roughness",
            || set(draft),
        );
        live.apply(
            &mut editor,
            scrub(false, false, true),
            "Change Roughness",
            || unreachable!("nothing changed"),
        );
        assert!(!editor.gesture_open());
        assert_eq!(editor.undo_label().map(str::to_owned), steps_before);
        assert_eq!(editor.map().revision(), revision);
        assert_eq!(editor.new_landmass().roughness.as_ref(), Some(&rough));

        // A reset of the draft goes back to the Map default, again with no Undo step.
        run_or_draft(
            &mut editor,
            Command::SetRoughness {
                ids: vec![draft],
                roughness: None,
            },
        );
        assert_eq!(editor.undo_label().map(str::to_owned), steps_before);
        assert_eq!(editor.map().revision(), revision);
        assert_eq!(editor.new_landmass().roughness, None);

        // The same edit of a real Landmass is one Undo step.
        let mut live = LiveEdit::default();
        live.apply(&mut editor, Edit::instant(), "Change Roughness", || {
            set(island)
        });
        assert_eq!(editor.undo_label(), Some("Change Roughness"));
        assert_ne!(editor.map().revision(), revision);
        assert_eq!(editor.new_landmass().roughness, None);
    }

    #[test]
    fn segmented_tabs_fill_the_padded_row_and_select_the_clicked_half() {
        use egui::accesskit::Toggled;
        use egui_kittest::Harness;
        use egui_kittest::kittest::{NodeT as _, Queryable};

        // The selected tab, and the panel's left edge, width and top.
        type State = (usize, egui::Rect);
        let mut harness = Harness::builder()
            .with_size(Vec2::new(288.0, 120.0))
            .build_ui_state(
                |ui, (selected, panel): &mut State| {
                    *panel = ui.max_rect();
                    theme::panel_scope(ui, panel.x_range(), |ui| {
                        let tabs = [(Icon::PaintBucket, "Fills"), (Icon::Waves, "Shores")];
                        segmented_tabs(ui, &tabs, selected, true);
                    });
                },
                (0, egui::Rect::NOTHING),
            );
        harness.run();
        let toggled = |harness: &Harness<'_, State>, label| {
            harness.get_by_label(label).accesskit_node().toggled()
        };
        assert_eq!(toggled(&harness, "Fills"), Some(Toggled::True));
        assert_eq!(toggled(&harness, "Shores"), Some(Toggled::False));

        // The track spans the content width, 12 pt down and 36 pt tall; each tab is half of it
        // inside the 3 pt inset.
        let panel = harness.state().1;
        let fills = harness.get_by_label("Fills").rect();
        let shores = harness.get_by_label("Shores").rect();
        let near = |a: f32, b: f32| (a - b).abs() < 0.5;
        assert!(
            near(fills.left(), panel.left() + 3.0),
            "{fills:?} {panel:?}"
        );
        assert!(
            near(shores.right(), panel.right() - 3.0),
            "{shores:?} {panel:?}"
        );
        assert!(near(fills.top(), panel.top() + 15.0), "{fills:?} {panel:?}");
        assert!(near(fills.height(), 30.0), "{fills:?}");
        assert!(
            near(fills.width(), (panel.width() - 6.0) / 2.0),
            "{fills:?}"
        );
        assert!(near(shores.left(), fills.right()), "{fills:?} {shores:?}");

        harness.get_by_label("Shores").click();
        harness.run();
        assert_eq!(harness.state().0, 1);
        assert_eq!(toggled(&harness, "Shores"), Some(Toggled::True));
        assert_eq!(toggled(&harness, "Fills"), Some(Toggled::False));
    }

    /// The fill, ring and icon color painted for the button named `label`: the rounded rect
    /// that covers it and the icon (a textured mesh) at its center.
    fn painted_toggle(
        harness: &egui_kittest::Harness<'_>,
        label: &str,
    ) -> (Color32, Color32, Color32) {
        use egui::accesskit::Role;
        use egui::epaint::Shape;
        use egui_kittest::kittest::{NodeT as _, Queryable};

        // The tooltip has the same name once it's hovered; the button is the one with a role.
        let rect = harness
            .get_all_by_label(label)
            .find(|node| {
                matches!(
                    node.accesskit_node().role(),
                    Role::RadioButton | Role::CheckBox | Role::Button
                )
            })
            .expect("the button")
            .rect();
        let shapes = &harness.output().shapes;
        let (fill, ring) = shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Rect(shape) if shape.rect.contains_rect(rect.shrink(0.5)) => {
                    Some((shape.rect.area(), shape.fill, shape.stroke.color))
                }
                _ => None,
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, fill, ring)| (fill, ring))
            .unwrap_or((Color32::TRANSPARENT, Color32::TRANSPARENT));
        let icon = shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Mesh(mesh)
                    if mesh.texture_id != egui::TextureId::default()
                        && !mesh.vertices.is_empty()
                        && rect.contains(mesh.calc_bounds().center()) =>
                {
                    Some(mesh.vertices[0].color)
                }
                _ => None,
            })
            .expect("the button's icon");
        (fill, ring, icon)
    }

    /// Paints `ui` with "Off" and "On" buttons, hovers "Off", and checks each against the
    /// toggle button colors: off as a subtle square, on in gold, hover with a strong ring.
    fn assert_toggle_states(off_draws_a_button: bool, ui: impl FnMut(&mut egui::Ui) + 'static) {
        use egui_kittest::Harness;
        use egui_kittest::kittest::Queryable;

        let mut harness = Harness::new_ui(ui);
        harness.run();
        let palette = *theme::palette(&harness.ctx);
        let gold = palette.gold;
        assert_eq!(
            painted_toggle(&harness, "On"),
            (gold.gamma_multiply(0.18), gold, gold),
            "on: gold ring, gold tint on the fill, gold icon"
        );
        let off = painted_toggle(&harness, "Off");
        if off_draws_a_button {
            assert_eq!(
                off,
                (
                    palette.bg_raised,
                    palette.border_subtle,
                    palette.text_secondary
                ),
                "off: a raised square with a subtle ring"
            );
        } else {
            assert_eq!(off.2, palette.text_secondary, "off: a secondary icon");
        }
        harness.get_by_label("Off").hover();
        harness.run();
        assert_eq!(
            painted_toggle(&harness, "Off"),
            (
                palette.hover_fill,
                palette.border_strong,
                palette.text_primary
            ),
            "hover: hover fill, strong ring, primary icon"
        );
    }

    #[test]
    fn mode_buttons_are_off_on_and_hovered_in_the_toggle_colors() {
        assert_toggle_states(true, |ui| {
            let options = [(Icon::LandBrush, "On", false), (Icon::Lasso, "Off", false)];
            mode_buttons(ui, &options, 0);
        });
    }

    #[test]
    fn icon_toggles_are_off_on_and_hovered_like_the_mode_buttons() {
        assert_toggle_states(true, |ui| {
            ui.horizontal(|ui| {
                icon_toggle(ui, Icon::FlipHorizontal, "On", true);
                icon_toggle(ui, Icon::FlipVertical, "Off", false);
            });
        });
    }

    #[test]
    fn a_mixed_icon_tristate_has_the_on_colors() {
        use egui_kittest::Harness;

        let mut harness = Harness::new_ui(|ui| {
            icon_tristate(ui, Icon::Lock, "Lock", ToggleState::Mixed);
        });
        harness.run();
        let gold = theme::palette(&harness.ctx).gold;
        let (_, _, icon) = painted_toggle(&harness, "Lock (Mixed)");
        assert_eq!(icon, gold);
    }

    #[test]
    fn an_icon_group_selects_and_hovers_like_the_mode_buttons() {
        assert_toggle_states(false, |ui| {
            let options = [
                (Icon::AlignLeft, "On", true),
                (Icon::AlignCenter, "Off", false),
            ];
            icon_group(ui, &options, egui::Role::RadioButton);
        });
    }
}
