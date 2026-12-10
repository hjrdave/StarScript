//! The Label section of the properties panel, laid out like the Land Brush's (issue 1006): the
//! Selected Layer section, then Style: the Label styles as preset thumbnails, "Customize
//! <style>" with the Type and Color groups, and Layout. A Label's text is edited only on the
//! Canvas. Every number and color field carries its name inside its box.

use eframe::egui;
use starscript_core::{
    Align, Color, Command, FontFace, Id, Label, LabelStyle, LabelStyles, ResolvedLabel,
};
use starscript_fonts::LABEL_FAMILIES;

use super::PropertiesPanel;
use super::shore_presets::{thumbnail_button_with, thumbnail_grid, thumbnail_size};
use crate::editor::Editor;
use crate::icons::{self, Icon};
use crate::label_styles::{Preview, Sample, style_sample};
use crate::prop_widgets::{self, Edit, Provenance, ScrubSpec};
use crate::theme;

/// The height the Font picker scrolls at.
const STYLE_LIST_HEIGHT: f32 = 320.0;
/// The side of a card's thumbnail.
const CARD_THUMB: f32 = 40.0;
/// The padding inside a card.
const CARD_PAD: f32 = 6.0;
/// The space between the two halves of a row.
const ROW_GAP: f32 = 8.0;
/// The halo width that turning Halo on gives, when the style has none.
const DEFAULT_HALO: f64 = 2.0;
/// Remembers for the session whether "Customize <style>" is open.
const CUSTOMIZE: &str = "label style customize";

/// Where the session remembers whether "Customize <style>" is open.
pub(super) fn label_customize() -> egui::Id {
    egui::Id::unique(CUSTOMIZE)
}

/// What a Label field needs to write its edit back.
struct LabelEdit<'a> {
    id: Id,
    label: &'a Label,
    styles: &'a LabelStyles,
}

/// A Label field is marked only when this Label overrides its style: its in-box name in gold
/// and a reset arrow. A value taken from the style carries no mark (no link glyph).
fn provenance(overridden: bool) -> Provenance {
    if overridden {
        Provenance::Overridden
    } else {
        Provenance::Plain
    }
}

/// Whether the Label overrides any of its style's Type settings: font, size, line height,
/// letter spacing or All caps.
fn type_overridden(label: &Label) -> bool {
    label.font.is_some()
        || label.size.is_some()
        || label.line_height.is_some()
        || label.letter_spacing.is_some()
        || label.all_caps.is_some()
}

/// Whether the Label overrides its style's Color settings: fill or halo.
fn color_overridden(label: &Label) -> bool {
    label.fill.is_some() || label.halo.is_some()
}

/// The Label without its Type overrides.
fn without_type(label: &Label) -> Label {
    Label {
        font: None,
        size: None,
        line_height: None,
        letter_spacing: None,
        all_caps: None,
        ..label.clone()
    }
}

/// The Label without its Color overrides.
fn without_color(label: &Label) -> Label {
    Label {
        fill: None,
        halo: None,
        ..label.clone()
    }
}

/// The Label without any override: it looks like its style again.
fn without_overrides(label: &Label) -> Label {
    Label {
        arch: None,
        opacity: None,
        ..without_color(&without_type(label))
    }
}

/// The subtitle of a font's card: the kind of lettering and the faces the bundled files give,
/// "Capitals · Weights 400–900".
fn font_subtitle(family: &str) -> String {
    let parts: Vec<String> = [
        starscript_fonts::kind(family).map(str::to_owned),
        starscript_fonts::faces(family),
    ]
    .into_iter()
    .flatten()
    .collect();
    parts.join(" · ")
}

/// What a font's card sample looks like: "Aa" in the regular face of `family`, in `ink`.
fn font_sample(family: &str, ink: Color) -> ResolvedLabel {
    ResolvedLabel {
        font: FontFace {
            family: family.to_owned(),
            ..FontFace::default()
        },
        fill: ink,
        ..ResolvedLabel::default()
    }
}

/// A section's plain heading ("Style", "Layout"): `HEADING`, strong, `text_primary`, no rule.
fn heading_text(ui: &egui::Ui, title: &str) -> egui::RichText {
    egui::RichText::new(title)
        .size(theme::HEADING)
        .strong()
        .color(theme::palette(ui.ctx()).text_primary)
}

/// What the Style heading's ⋯ menu asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum StyleAction {
    /// Make a new Label style that looks like this Label, and give the Label it.
    NewStyle,
    /// Make the Label's style look like this Label.
    UpdateStyle,
    /// Open the Label styles window.
    Manage,
}

/// The "Style" heading with the ⋯ button at its right end, whose menu holds New style from
/// this Label, Update style and Manage Label styles. A locked Label can't change its style, and
/// Update style needs overrides to write. Returns what was picked.
fn style_heading(ui: &mut egui::Ui, overrides: bool, locked: bool) -> Option<StyleAction> {
    let mut action = None;
    ui.horizontal(|ui| {
        ui.label(heading_text(ui, "Style"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let more = icons::icon_button(ui, Icon::More, "Style actions");
            egui::Popup::menu(&more).show(|ui| {
                let unlock = "Unlock the Label first to change its style";
                let new = ui
                    .add_enabled(!locked, egui::Button::new("New style from this Label"))
                    .on_disabled_hover_text(unlock);
                if new.clicked() {
                    action = Some(StyleAction::NewStyle);
                }
                let update = ui
                    .add_enabled(overrides && !locked, egui::Button::new("Update style"))
                    .on_hover_text("Make the Label style look like this Label");
                let update = if locked {
                    update.on_disabled_hover_text("Unlock the Label first to update its style")
                } else {
                    update.on_disabled_hover_text("The Label already looks like its style")
                };
                if update.clicked() {
                    action = Some(StyleAction::UpdateStyle);
                }
                if ui.button("Manage Label styles…").clicked() {
                    action = Some(StyleAction::Manage);
                }
            });
        });
    });
    action
}

/// Runs "New style from this Label" as one Undo step: a copy of the Label's style named "<style>
/// copy", which the Label then uses, with its overrides written into it.
fn new_style_from_label(editor: &mut Editor, id: Id) {
    let Some(label) = editor.label(id).cloned() else {
        return;
    };
    let styles = editor.map().label_styles();
    let current = styles
        .get(label.style)
        .unwrap_or_else(|| styles.default_style());
    let names: Vec<&str> = styles.iter().map(|style| style.name.as_str()).collect();
    let style = LabelStyle {
        id: Id::new(),
        name: crate::label_styles::free_name(&names, &current.name),
        ..current.clone()
    };
    let new_id = style.id;
    let overrides = label.has_overrides();
    let _ = editor.in_gesture("New Label Style", |gesture| {
        let steps = [
            Some(Command::CreateLabelStyle { style }),
            Some(Command::SetLabel {
                id,
                label: Box::new(Label {
                    style: new_id,
                    ..label
                }),
            }),
            overrides.then_some(Command::UpdateLabelStyle { id }),
        ];
        for command in steps.into_iter().flatten() {
            if !gesture.run(command) {
                return Err(());
            }
        }
        Ok(())
    });
}

/// Two equal halves with 8 pt between them. Inside each half the spacing is as before.
fn halves<A, B>(
    ui: &mut egui::Ui,
    left: impl FnOnce(&mut egui::Ui) -> A,
    right: impl FnOnce(&mut egui::Ui) -> B,
) -> (A, B) {
    let spacing = ui.spacing().item_spacing.x;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = ROW_GAP;
        prop_widgets::pair(
            ui,
            |ui| {
                ui.spacing_mut().item_spacing.x = spacing;
                left(ui)
            },
            |ui| {
                ui.spacing_mut().item_spacing.x = spacing;
                right(ui)
            },
        )
    })
    .inner
}

/// A style's "Aa" on map paper, filling a thumbnail's `image`.
fn paint_sample(ui: &egui::Ui, image: egui::Rect, preview: &Preview) {
    let palette = theme::palette(ui.ctx());
    ui.painter()
        .rect_filled(image, theme::RADIUS_FIELD, palette.thumb_bg_light_art);
    preview.paint_in(&ui.painter().with_clip_rect(image), image.shrink(8.0));
}

/// What a Font card says beside its thumbnail.
struct CardText<'a> {
    name: &'a str,
    subtitle: &'a str,
}

/// What a card did this frame.
struct CardResponse {
    /// The card itself.
    response: egui::Response,
    /// The trailing button clicked, if any.
    button: Option<usize>,
}

/// A Style or Font card, built like a selected Stamp's Asset card: full width, `bg_raised`
/// with a subtle border, the sample on map paper, the name and subtitle, and `buttons` (icon,
/// name) at the right, the first rightmost. The card reads as a button named `label` whose
/// value is the name; clicking it is reported in the response.
fn card(
    ui: &mut egui::Ui,
    label: &str,
    sample: &Preview,
    text: &CardText<'_>,
    pencil: bool,
    buttons: &[(Icon, &str)],
) -> CardResponse {
    let palette = theme::palette(ui.ctx());
    let size = egui::vec2(ui.available_width(), CARD_THUMB + 2.0 * CARD_PAD);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label);
        info.current_text_value = Some(text.name.to_owned());
        info
    });
    let border = if response.hovered() {
        palette.border_strong
    } else {
        palette.border_subtle
    };
    ui.painter().rect(
        rect,
        theme::RADIUS_BUTTON,
        palette.bg_raised,
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    let gap = theme::SPACING[1];
    let trailing = buttons.len() as f32 * (24.0 + gap);
    paint_card_body(ui, rect, sample, text, pencil, trailing);
    // Added after the card, so the buttons take their own clicks.
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink(CARD_PAD))
            .layout(egui::Layout::right_to_left(egui::Align::Center))
            .id_salt(("card buttons", label)),
    );
    row.spacing_mut().item_spacing.x = gap;
    let mut button = None;
    for (index, &(icon, name)) in buttons.iter().enumerate() {
        if icons::icon_button(&mut row, icon, name).clicked() {
            button = Some(index);
        }
    }
    CardResponse { response, button }
}

/// A card's thumbnail (the sample on map paper, with the pencil when `pencil`), name and
/// subtitle, in `rect`, leaving `trailing` points at the right.
fn paint_card_body(
    ui: &egui::Ui,
    rect: egui::Rect,
    sample: &Preview,
    text: &CardText<'_>,
    pencil: bool,
    trailing: f32,
) {
    let palette = theme::palette(ui.ctx());
    let inner = rect.shrink(CARD_PAD);
    let thumb = egui::Rect::from_min_size(
        egui::pos2(inner.left(), inner.center().y - CARD_THUMB / 2.0),
        egui::Vec2::splat(CARD_THUMB),
    );
    ui.painter()
        .rect_filled(thumb, theme::RADIUS_FIELD, palette.thumb_bg_light_art);
    sample.paint_in(&ui.painter().with_clip_rect(thumb), thumb.shrink(5.0));
    if pencil {
        prop_widgets::preset_pencil(ui, thumb);
    }
    let left = thumb.right() + theme::SPACING[3];
    let width = (inner.right() - trailing - left).max(0.0);
    let line = |text: &str, size: f32, color: egui::Color32| {
        let mut job = egui::text::LayoutJob::simple_singleline(
            text.to_owned(),
            egui::FontId::proportional(size),
            color,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(width);
        ui.painter().layout_job(job)
    };
    let name = line(text.name, theme::BODY, palette.text_primary);
    let subtitle_color = palette.text_tertiary;
    let subtitle = line(text.subtitle, theme::CAPTION, subtitle_color);
    let top = inner.center().y - (name.size().y + subtitle.size().y) / 2.0;
    let below = top + name.size().y;
    ui.painter()
        .galley(egui::pos2(left, top), name, palette.text_primary);
    ui.painter()
        .galley(egui::pos2(left, below), subtitle, subtitle_color);
}

/// The picker that opens under `card`, as wide as it, while `toggle` opens or closes it: the
/// `rows` in a list that scrolls past [`STYLE_LIST_HEIGHT`]. Returns what `rows` returned,
/// while it is open.
fn picker<R>(
    card: &egui::Response,
    toggle: bool,
    rows: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let width = card.rect.width();
    egui::Popup::from_response(card)
        .open_memory(toggle.then_some(egui::SetOpenCommand::Toggle))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(width)
        .show(|ui| {
            let margin = ui.style().spacing.menu_margin.sum().x;
            ui.set_width((width - margin).max(0.0));
            egui::ScrollArea::vertical()
                .max_height(STYLE_LIST_HEIGHT)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = theme::SPACING[1];
                    rows(ui)
                })
                .inner
        })
        .map(|shown| shown.inner)
}

/// One card in a picker: the current one filled `gold_subtle` with a gold tick at the right.
/// Picking it closes the picker. Returns whether it was picked.
fn picker_row(ui: &mut egui::Ui, sample: &Preview, text: &CardText<'_>, current: bool) -> bool {
    let palette = theme::palette(ui.ctx());
    let size = egui::vec2(ui.available_width(), CARD_THUMB + 2.0 * CARD_PAD);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), current, text.name)
    });
    if ui.is_rect_visible(rect) {
        let (fill, border) = if current {
            (palette.gold_subtle, palette.gold_ring)
        } else if response.hovered() {
            (palette.bg_raised, palette.border_strong)
        } else {
            (palette.bg_raised, palette.border_subtle)
        };
        ui.painter().rect(
            rect,
            theme::RADIUS_BUTTON,
            fill,
            egui::Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
        let tick = icons::GRID + CARD_PAD;
        paint_card_body(
            ui,
            rect,
            sample,
            text,
            false,
            if current { tick } else { 0.0 },
        );
        if current {
            let at = egui::Rect::from_center_size(
                egui::pos2(rect.right() - CARD_PAD - icons::GRID / 2.0, rect.center().y),
                egui::Vec2::splat(icons::GRID),
            );
            icons::paint(ui, at, Icon::Check, icons::GRID, palette.gold);
        }
    }
    if response.clicked() {
        ui.close();
    }
    response.clicked()
}

impl PropertiesPanel {
    /// A selected Label: the Selected Layer section, then Style (docs/design/design-system.md,
    /// Panels). `show_bounds` is the Layers panel's Show Bounds, which the Layer actions share.
    pub(super) fn label_properties(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        id: Id,
        label: &Label,
        show_bounds: &mut bool,
    ) {
        ui.scope(|ui| {
            // The sections pad themselves (prop_widgets::panel_section).
            ui.spacing_mut().item_spacing.y = 0.0;
            self.layer_section(ui, editor, Some(id), super::header::NO_LAYER, show_bounds);
            prop_widgets::panel_section(ui, false, |ui| {
                self.label_style_section(ui, editor, id, label);
            });
        });
    }

    /// Style: the heading and its ⋯ menu, the style thumbnails, "Customize <style>" with the
    /// Type and Color groups, then Layout.
    fn label_style_section(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        id: Id,
        label: &Label,
    ) {
        let overrides = label.has_overrides();
        let locked = editor.map().is_locked(id);
        let action = style_heading(ui, overrides, locked);
        let styles = editor.map().label_styles().clone();
        let current = styles
            .get(label.style)
            .unwrap_or_else(|| styles.default_style())
            .clone();
        let customize_id = label_customize();
        let picked = self.label_style_thumbnails(ui, label, &styles, customize_id);
        let customize = prop_widgets::customize_row(ui, customize_id, &current.name, overrides);
        let mut restyled = picked.map(|style| Label {
            style,
            ..label.clone()
        });
        if customize.reset {
            restyled = Some(without_overrides(label));
        }
        let ctx = LabelEdit {
            id,
            label,
            styles: &styles,
        };
        // Edits are made on the resolved settings; only what changed becomes an override.
        let mut next = label.resolve(&styles);
        if restyled.is_none() && action.is_none() {
            if customize.open {
                restyled = self.label_customize(ui, editor, &ctx, &current.name, &mut next);
            }
            if restyled.is_none() {
                prop_widgets::plain_section(ui, "Layout", |ui| {
                    self.label_layout(ui, editor, &ctx, &mut next);
                });
            }
        }
        match action {
            Some(StyleAction::NewStyle) => new_style_from_label(editor, id),
            Some(StyleAction::UpdateStyle) => {
                let _ = editor.run(Command::UpdateLabelStyle { id });
            }
            Some(StyleAction::Manage) => self.manage_label_styles = true,
            None => {}
        }
        if let Some(next) = restyled {
            let _ = editor.run(Command::SetLabel {
                id,
                label: Box::new(next),
            });
        }
    }

    /// Every Label style as a preset thumbnail, three to a row: "Aa" on map paper in the style,
    /// its name under it. The Label's style is ringed in gold, with the pencil while the Label
    /// overrides it. Clicking another returns it; clicking the ringed one opens or closes
    /// "Customize <style>" (docs/design/presets.md).
    fn label_style_thumbnails(
        &mut self,
        ui: &mut egui::Ui,
        label: &Label,
        styles: &LabelStyles,
        customize_id: egui::Id,
    ) -> Option<Id> {
        let size = thumbnail_size(ui, [4, 3]);
        let previews = &mut self.style_previews;
        previews.retain(|id| styles.get(id).is_some());
        let current = styles
            .get(label.style)
            .unwrap_or_else(|| styles.default_style())
            .id;
        let mut picked = None;
        let mut toggle = false;
        thumbnail_grid(ui, |ui| {
            for style in styles.iter() {
                let on = style.id == current;
                let preview = previews.sample(Sample::Style(style.id), &style_sample(style));
                let modified = on && label.has_overrides();
                let clicked =
                    thumbnail_button_with(ui, &style.name, size, on, modified, |ui, image| {
                        paint_sample(ui, image, preview);
                    });
                if clicked && on {
                    toggle = true;
                } else if clicked {
                    picked = Some(style.id);
                }
            }
        });
        if toggle {
            prop_widgets::toggle_disclosure(ui, customize_id);
        }
        picked
    }

    /// The fields inside "Customize <style>": the Type group (the Font card, Weight and Size,
    /// Line and Spacing, Italic and All caps) and the Color group (Fill and the Halo switch),
    /// each with a reset while the Label overrides it. Returns the Label a group's reset leaves.
    fn label_customize(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        ctx: &LabelEdit<'_>,
        style: &str,
        next: &mut ResolvedLabel,
    ) -> Option<Label> {
        let label = ctx.label;
        if super::group_caption_with_reset(ui, "Type", style, type_overridden(label)) {
            return Some(without_type(label));
        }
        self.label_font_card(ui, editor, ctx, next);
        self.label_weight_size(ui, editor, ctx, next);
        self.label_spacing(ui, editor, ctx, next);
        self.label_format(ui, editor, ctx, next);
        if super::group_caption_with_reset(ui, "Color", style, color_overridden(label)) {
            return Some(without_color(label));
        }
        self.label_fill(ui, editor, ctx, next);
        self.label_halo(ui, editor, ctx, next);
        None
    }

    /// The Font card and its picker. While the Label overrides its style's font, the card
    /// offers to reset the font.
    fn label_font_card(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        ctx: &LabelEdit<'_>,
        next: &mut ResolvedLabel,
    ) {
        let label = ctx.label;
        let overridden = label.font.is_some();
        let ink = ctx
            .styles
            .get(label.style)
            .unwrap_or_else(|| ctx.styles.default_style())
            .fill;
        let family = next.font.family.clone();
        let subtitle = font_subtitle(&family);
        let text = CardText {
            name: &family,
            subtitle: &subtitle,
        };
        let replace = (Icon::Replace, "Replace font");
        let buttons: &[(Icon, &str)] = if overridden {
            &[replace, (Icon::Reset, "Reset Font")]
        } else {
            &[replace]
        };
        let preview = self
            .style_previews
            .sample(Sample::Font(family.clone()), &font_sample(&family, ink));
        let shown = card(ui, "Font", preview, &text, false, buttons);
        let toggle = shown.response.clicked() || shown.button == Some(0);
        let previews = &mut self.style_previews;
        let picked = picker(&shown.response, toggle, |ui| {
            let mut picked = None;
            for &option in LABEL_FAMILIES {
                let subtitle = font_subtitle(option);
                let text = CardText {
                    name: option,
                    subtitle: &subtitle,
                };
                let preview =
                    previews.sample(Sample::Font(option.to_owned()), &font_sample(option, ink));
                if picker_row(ui, preview, &text, option == family) {
                    picked = Some(option);
                }
            }
            picked
        })
        .flatten();
        let mut edit = Edit::default();
        if let Some(option) = picked.filter(|&option| option != family) {
            next.font.family = option.to_owned();
            edit = Edit::instant();
        }
        edit.reset = shown.button == Some(1);
        self.label_apply(editor, ctx, edit, &*next, |l| l.font = None);
    }

    /// Weight and size on one row, each named inside its box.
    fn label_weight_size(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        ctx: &LabelEdit<'_>,
        next: &mut ResolvedLabel,
    ) {
        let label = ctx.label;
        let font = provenance(label.font.is_some());
        let mut weight = f64::from(next.font.weight);
        let (weight_edit, size_edit) = halves(
            ui,
            |ui| {
                prop_widgets::scrub_field(
                    ui,
                    &mut weight,
                    &ScrubSpec::new("Weight")
                        .prefix("Weight")
                        .range(100.0, 900.0)
                        .step(100.0)
                        .provenance(font),
                )
            },
            |ui| {
                prop_widgets::scrub_field(
                    ui,
                    &mut next.size,
                    &ScrubSpec::new("Size")
                        .prefix("Size")
                        .unit(" u")
                        .range(0.1, 100_000.0)
                        .step(0.5)
                        .decimals(1)
                        .provenance(provenance(label.size.is_some())),
                )
            },
        );
        if weight_edit.changed {
            next.font.weight = weight as u16;
        }
        self.label_apply_as(
            "Change Label Weight",
            editor,
            ctx,
            weight_edit,
            &*next,
            |l| l.font = None,
        );
        self.label_apply_as("Change Label Size", editor, ctx, size_edit, &*next, |l| {
            l.size = None
        });
    }

    /// Line height and letter spacing on one row.
    fn label_spacing(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        ctx: &LabelEdit<'_>,
        next: &mut ResolvedLabel,
    ) {
        let label = ctx.label;
        let (height_edit, spacing_edit) = halves(
            ui,
            |ui| {
                prop_widgets::scrub_field(
                    ui,
                    &mut next.line_height,
                    &ScrubSpec::new("Line height")
                        .prefix("Line")
                        .unit("×")
                        .range(0.1, 10.0)
                        .step(0.01)
                        .decimals(2)
                        .provenance(provenance(label.line_height.is_some())),
                )
            },
            |ui| {
                prop_widgets::scrub_field(
                    ui,
                    &mut next.letter_spacing,
                    &ScrubSpec::new("Letter spacing")
                        .prefix("Spacing")
                        .unit(" em")
                        .range(-1.0, 5.0)
                        .step(0.005)
                        .decimals(3)
                        .provenance(provenance(label.letter_spacing.is_some())),
                )
            },
        );
        self.label_apply_as(
            "Change Label Line Height",
            editor,
            ctx,
            height_edit,
            &*next,
            |l| l.line_height = None,
        );
        self.label_apply_as(
            "Change Label Letter Spacing",
            editor,
            ctx,
            spacing_edit,
            &*next,
            |l| l.letter_spacing = None,
        );
    }

    /// Italic and All caps, each on or off. Each click is one Undo step.
    fn label_format(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        ctx: &LabelEdit<'_>,
        next: &mut ResolvedLabel,
    ) {
        let options = [
            (Icon::Italic, "Italic", next.font.italic),
            (Icon::AllCaps, "All caps", next.all_caps),
        ];
        match prop_widgets::icon_group(ui, &options, egui::Role::CheckBox) {
            Some(0) => next.font.italic = !next.font.italic,
            Some(_) => next.all_caps = !next.all_caps,
            None => return,
        }
        self.label_apply(editor, ctx, Edit::instant(), &*next, |_| {});
    }

    /// Layout: Rotation and Arch on one row, then Align. Rotation and Align belong to the Label
    /// alone; Arch is a style setting, so it keeps the override marking and reset.
    fn label_layout(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        ctx: &LabelEdit<'_>,
        next: &mut ResolvedLabel,
    ) {
        let mut percent = next.arch * 100.0;
        let arch = provenance(ctx.label.arch.is_some());
        let (rotation_edit, arch_edit) = halves(
            ui,
            |ui| {
                prop_widgets::scrub_field(
                    ui,
                    &mut next.rotation,
                    &ScrubSpec::new("Rotation")
                        .prefix("Rotation")
                        .unit("°")
                        .step(0.5)
                        .decimals(1),
                )
            },
            |ui| {
                prop_widgets::scrub_field(
                    ui,
                    &mut percent,
                    &ScrubSpec::new("Arch")
                        .prefix("Arch")
                        .unit("%")
                        .range(-100.0, 100.0)
                        .decimals(0)
                        .provenance(arch),
                )
            },
        );
        self.label_apply(editor, ctx, rotation_edit, &*next, |_| {});
        if arch_edit.changed {
            next.arch = (percent / 100.0).clamp(-1.0, 1.0);
        }
        self.label_apply_as("Change Label Arch", editor, ctx, arch_edit, &*next, |l| {
            l.arch = None
        });
        let aligns = [Align::Left, Align::Center, Align::Right];
        let options = [
            (Icon::AlignLeft, "Align left", next.align == Align::Left),
            (
                Icon::AlignCenter,
                "Align center",
                next.align == Align::Center,
            ),
            (Icon::AlignRight, "Align right", next.align == Align::Right),
        ];
        if let Some(align) = prop_widgets::icon_group(ui, &options, egui::Role::RadioButton)
            .map(|index| aligns[index])
            && align != next.align
        {
            next.align = align;
            self.label_apply(editor, ctx, Edit::instant(), &*next, |_| {});
        }
    }

    /// The Label's fill color, full width, named inside its box.
    fn label_fill(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        ctx: &LabelEdit<'_>,
        next: &mut ResolvedLabel,
    ) {
        let mut color = Some(next.fill);
        let fill = provenance(ctx.label.fill.is_some());
        let response = prop_widgets::swatch_named(ui, "Fill", "Fill", &mut color, false, fill);
        if response.edit.changed {
            next.fill = color.unwrap_or(next.fill);
        }
        self.label_apply(editor, ctx, response.edit, &*next, |l| l.fill = None);
    }

    /// The Halo switch, on while the halo has a width, and while it is on the halo's size
    /// and color. Turning it on gives the style's width, or 2 u if the style has none;
    /// turning it off sets the width to 0. Each toggle is one Undo step.
    fn label_halo(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        ctx: &LabelEdit<'_>,
        next: &mut ResolvedLabel,
    ) {
        let was_on = next.halo.width > 0.0;
        if prop_widgets::switch_row(ui, "Halo", was_on) {
            let on = !was_on;
            let style = ctx
                .styles
                .get(ctx.label.style)
                .unwrap_or_else(|| ctx.styles.default_style());
            next.halo.width = match (on, style.halo.width) {
                (false, _) => 0.0,
                (true, width) if width > 0.0 => width,
                (true, _) => DEFAULT_HALO,
            };
            self.label_apply_as(
                "Change Label Halo",
                editor,
                ctx,
                Edit::instant(),
                &*next,
                |_| {},
            );
            return;
        }
        if !was_on {
            return;
        }
        let halo = provenance(ctx.label.halo.is_some());
        let mut color = Some(next.halo.color);
        let (size_edit, color_edit) = halves(
            ui,
            |ui| {
                prop_widgets::scrub_field(
                    ui,
                    &mut next.halo.width,
                    &ScrubSpec::new("Halo")
                        .prefix("Size")
                        .unit(" u")
                        .range(0.0, 100_000.0)
                        .step(0.1)
                        .decimals(1)
                        .provenance(halo),
                )
            },
            |ui| prop_widgets::swatch_field(ui, "Halo color", &mut color, false, halo).edit,
        );
        self.label_apply_as("Change Label Halo", editor, ctx, size_edit, &*next, |l| {
            l.halo = None
        });
        if color_edit.changed {
            next.halo.color = color.unwrap_or(next.halo.color);
        }
        self.label_apply(editor, ctx, color_edit, &*next, |l| l.halo = None);
    }

    /// Applies what a Label field did: a reset clears that one override with `clear`, anything
    /// else writes `next`, one Undo step per scrub.
    fn label_apply(
        &mut self,
        editor: &mut Editor,
        ctx: &LabelEdit<'_>,
        edit: Edit,
        next: &ResolvedLabel,
        clear: impl FnOnce(&mut Label),
    ) {
        self.label_apply_as("Edit Label", editor, ctx, edit, next, clear);
    }

    /// [`Self::label_apply`] with the name its Undo step gets.
    fn label_apply_as(
        &mut self,
        name: &str,
        editor: &mut Editor,
        ctx: &LabelEdit<'_>,
        edit: Edit,
        next: &ResolvedLabel,
        clear: impl FnOnce(&mut Label),
    ) {
        if edit.reset {
            let mut cleared = ctx.label.clone();
            clear(&mut cleared);
            let _ = editor.run(Command::SetLabel {
                id: ctx.id,
                label: Box::new(cleared),
            });
            return;
        }
        self.live.apply(editor, edit, name, || Command::SetLabel {
            id: ctx.id,
            label: Box::new(ctx.label.with_resolved(ctx.styles, next)),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use starscript_core::{Canvas, DistanceUnit, Map, Scale};

    fn editor_with_group() -> (Editor, Id) {
        let mut editor = Editor::new(Map::new(Canvas::new(
            100,
            100,
            Scale::new(1.0, DistanceUnit::Miles),
        )));
        let group = editor.new_empty_group().expect("a Layer");
        (editor, group)
    }

    fn add_label(editor: &mut Editor, group: Id, mut label: Label) -> Id {
        label.text = "Hello".into();
        let id = Id::new();
        assert!(
            editor
                .run(Command::CreateLabel {
                    id,
                    parent: Some(group),
                    index: None,
                    label: Box::new(label),
                })
                .is_ok()
        );
        id
    }

    #[test]
    fn provenance_is_overridden_only_where_the_label_sets_the_field() {
        assert_eq!(provenance(true), Provenance::Overridden);
        // A value from the style has no link glyph.
        assert_eq!(provenance(false), Provenance::Plain);
    }

    #[test]
    fn a_label_edit_writes_the_resolved_value_as_an_override() {
        let (mut editor, group) = editor_with_group();
        let id = add_label(&mut editor, group, Label::default());
        let styles = editor.map().label_styles().clone();
        let label = editor.label(id).expect("a Label").clone();
        let mut next = label.resolve(&styles);
        next.size += 10.0;
        let ctx = LabelEdit {
            id,
            label: &label,
            styles: &styles,
        };
        let mut panel = PropertiesPanel::default();
        panel.label_apply(&mut editor, &ctx, Edit::instant(), &next, |l| l.size = None);
        assert_eq!(editor.label(id).expect("a Label").size, Some(next.size));
        assert_eq!(editor.undo_label(), Some("Edit Label"));
    }

    #[test]
    fn a_label_reset_clears_the_override_in_one_undo_step() {
        let (mut editor, group) = editor_with_group();
        let label = Label {
            size: Some(40.0),
            ..Label::default()
        };
        let id = add_label(&mut editor, group, label);
        let label = editor.label(id).expect("a Label").clone();
        let styles = editor.map().label_styles().clone();
        let next = label.resolve(&styles);
        let ctx = LabelEdit {
            id,
            label: &label,
            styles: &styles,
        };
        let edit = Edit {
            reset: true,
            ..Edit::default()
        };
        let mut panel = PropertiesPanel::default();
        panel.label_apply(&mut editor, &ctx, edit, &next, |l| l.size = None);
        assert_eq!(editor.label(id).expect("a Label").size, None);
        assert_eq!(editor.undo_label(), Some("Edit Label"));
        editor.undo();
        assert_eq!(editor.label(id).expect("a Label").size, Some(40.0));
    }

    #[test]
    fn the_group_resets_drop_only_their_own_overrides() {
        let label = Label {
            size: Some(40.0),
            all_caps: Some(true),
            fill: Some(Color::rgb(1, 2, 3)),
            arch: Some(0.5),
            opacity: Some(0.5),
            ..Label::default()
        };
        assert!(type_overridden(&label) && color_overridden(&label));
        let typed = without_type(&label);
        assert!(!type_overridden(&typed) && color_overridden(&typed));
        assert_eq!(typed.arch, Some(0.5));
        let colored = without_color(&label);
        assert!(type_overridden(&colored) && !color_overridden(&colored));
        assert!(!without_overrides(&label).has_overrides());
    }

    #[test]
    fn a_font_card_says_its_kind_and_faces() {
        assert_eq!(font_subtitle("Cinzel"), "Capitals · Weights 400–900");
        assert_eq!(font_subtitle("MedievalSharp"), "Medieval · Regular");
    }
}
