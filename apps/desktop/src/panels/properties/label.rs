//! The Label section of the properties panel: Text, Typography (the Style and Font cards and
//! the type settings), Colour and Appearance. Every number and colour field carries its name
//! inside its box.

use eframe::egui;
use starscript_core::{Align, Color, Command, FontFace, Id, Label, LabelStyles, ResolvedLabel};
use starscript_fonts::LABEL_FAMILIES;

use super::PropertiesPanel;
use crate::editor::Editor;
use crate::icons::{self, Icon};
use crate::label_styles::{Preview, Sample, style_sample};
use crate::prop_widgets::{self, Edit, Provenance, ScrubSpec};
use crate::theme;

/// The height the Style and Font pickers scroll at.
const STYLE_LIST_HEIGHT: f32 = 320.0;
/// The side of a card's thumbnail.
const CARD_THUMB: f32 = 40.0;
/// The padding inside a card.
const CARD_PAD: f32 = 6.0;
/// The space between rows, and between the two halves of a row.
const ROW_GAP: f32 = 8.0;
/// The space above each section heading.
const SECTION_GAP: f32 = 10.0;
/// The halo width that turning Halo on gives, when the style has none.
const DEFAULT_HALO: f64 = 2.0;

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

/// How many of its style's settings the Label overrides.
pub(super) fn override_count(label: &Label) -> usize {
    [
        label.font.is_some(),
        label.size.is_some(),
        label.letter_spacing.is_some(),
        label.line_height.is_some(),
        label.arch.is_some(),
        label.all_caps.is_some(),
        label.fill.is_some(),
        label.opacity.is_some(),
        label.halo.is_some(),
    ]
    .into_iter()
    .filter(|&set| set)
    .count()
}

/// The Style card's subtitle while the Label overrides `count` settings: "2 overrides".
fn overrides_text(count: usize) -> String {
    if count == 1 {
        "1 override".to_owned()
    } else {
        format!("{count} overrides")
    }
}

/// The subtitle of a style's card: its font and size, "Cinzel · 48 u".
fn style_subtitle(style: &starscript_core::LabelStyle) -> String {
    format!("{} · {} u", style.font.family, style.size)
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

/// A section of the Label panel: 10 pt above its heading, and 8 pt between its rows.
fn section(
    ui: &mut egui::Ui,
    title: &str,
    trailing: impl FnOnce(&mut egui::Ui),
    body: impl FnOnce(&mut egui::Ui),
) {
    ui.add_space(SECTION_GAP - theme::SPACING[2]);
    prop_widgets::divider_section(ui, title, trailing, |ui| {
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = ROW_GAP;
            body(ui);
        });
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

/// What a Style or Font card says beside its thumbnail.
struct CardText<'a> {
    name: &'a str,
    subtitle: &'a str,
    /// The subtitle counts the Label's overrides, so it is gold.
    gold: bool,
}

/// What a card did this frame.
struct CardResponse {
    /// The card itself.
    response: egui::Response,
    /// The trailing button clicked, if any.
    button: Option<usize>,
}

/// The caption above a card ("Style", "Font"): `text_secondary`, or while `overridden`
/// `gold_text` with the pencil after it. Painted, so the card under it keeps the name.
fn card_caption(ui: &mut egui::Ui, name: &str, overridden: bool) {
    let palette = theme::palette(ui.ctx());
    let colour = if overridden {
        palette.gold_text
    } else {
        palette.text_secondary
    };
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), theme::CAPTION + 4.0),
        egui::Sense::hover(),
    );
    let text = ui.painter().text(
        rect.left_center(),
        egui::Align2::LEFT_CENTER,
        name,
        egui::FontId::proportional(theme::CAPTION),
        colour,
    );
    if overridden {
        let pencil = egui::Rect::from_min_size(
            egui::pos2(text.right() + theme::SPACING[1], rect.center().y - 7.0),
            egui::Vec2::splat(14.0),
        );
        icons::paint(ui, pencil, Icon::Pencil, 14.0, palette.gold);
    }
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
    let line = |text: &str, size: f32, colour: egui::Color32| {
        let mut job = egui::text::LayoutJob::simple_singleline(
            text.to_owned(),
            egui::FontId::proportional(size),
            colour,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(width);
        ui.painter().layout_job(job)
    };
    let name = line(text.name, theme::BODY, palette.text_primary);
    let subtitle_colour = if text.gold {
        palette.gold_text
    } else {
        palette.text_tertiary
    };
    let subtitle = line(text.subtitle, theme::CAPTION, subtitle_colour);
    let top = inner.center().y - (name.size().y + subtitle.size().y) / 2.0;
    let below = top + name.size().y;
    ui.painter()
        .galley(egui::pos2(left, top), name, palette.text_primary);
    ui.painter()
        .galley(egui::pos2(left, below), subtitle, subtitle_colour);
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
    pub(super) fn label_properties(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        id: Id,
        label: &Label,
    ) {
        let overrides = label.has_overrides();
        let locked = editor.map().is_locked(id);
        let mut restyled = None;
        let mut reset = false;
        let mut update_style = false;
        section(
            ui,
            "Text",
            |_| {},
            |ui| self.label_text_field(ui, editor, id, label),
        );
        let styles = editor.map().label_styles().clone();
        // Edits are made on the resolved settings; only what changed becomes an override.
        let mut next = label.resolve(&styles);
        let ctx = LabelEdit {
            id,
            label,
            styles: &styles,
        };
        section(
            ui,
            "Typography",
            |ui| {
                if overrides {
                    reset = icons::icon_button(ui, Icon::Reset, "Reset overrides").clicked();
                    // Writes the overrides into the style, so it looks like this Label.
                    ui.add_enabled_ui(!locked, |ui| {
                        update_style = icons::icon_button(ui, Icon::UpdateStyle, "Update style")
                            .on_hover_text("Make the Label style look like this Label")
                            .on_disabled_hover_text("Unlock the Label first to update its style")
                            .clicked();
                    });
                }
            },
            |ui| {
                if self.label_style_card(ui, label, &styles, &mut restyled) {
                    return;
                }
                self.label_typography(ui, editor, &ctx, &mut next);
            },
        );
        if restyled.is_none() && !reset && !update_style {
            section(
                ui,
                "Colour",
                |_| {},
                |ui| {
                    self.label_fill(ui, editor, &ctx, &mut next);
                    self.label_halo(ui, editor, &ctx, &mut next);
                },
            );
            section(
                ui,
                "Appearance",
                |_| {},
                |ui| self.label_appearance(ui, editor, &ctx, &mut next),
            );
        }
        if reset {
            restyled = Some(Label {
                font: None,
                size: None,
                letter_spacing: None,
                line_height: None,
                arch: None,
                all_caps: None,
                fill: None,
                opacity: None,
                halo: None,
                ..label.clone()
            });
        }
        if update_style {
            let _ = editor.run(Command::UpdateLabelStyle { id });
        } else if let Some(next) = restyled {
            let _ = editor.run(Command::SetLabel {
                id,
                label: Box::new(next),
            });
        }
    }

    /// The Label's text box. Edits to it are one Undo step when it loses focus.
    fn label_text_field(&mut self, ui: &mut egui::Ui, editor: &mut Editor, id: Id, label: &Label) {
        if self
            .text_edit
            .as_ref()
            .is_none_or(|(editing, _)| *editing != id)
        {
            self.text_edit = Some((id, label.text.clone()));
        }
        let text = &mut self
            .text_edit
            .get_or_insert_with(|| (id, label.text.clone()))
            .1;
        let field = ui
            .add(
                egui::TextEdit::multiline(text)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            )
            .accessible_name("Text");
        if field.lost_focus() && *text != label.text {
            let next = Label {
                text: text.clone(),
                ..label.clone()
            };
            if editor
                .run(Command::SetLabel {
                    id,
                    label: Box::new(next),
                })
                .is_err()
            {
                self.text_edit = None;
            }
        } else if !field.has_focus() && *text != label.text {
            // Changed elsewhere (undo, the text box on the Canvas): show the Map's value.
            *text = label.text.clone();
        }
    }

    /// The Style card and its picker, and the way to Manage Label styles. While the Label
    /// overrides its style, the thumbnail draws the Label as it is, with the pencil, and the
    /// subtitle counts the overrides. Returns whether it restyled the Label, in which case the
    /// fields below are stale this frame.
    fn label_style_card(
        &mut self,
        ui: &mut egui::Ui,
        label: &Label,
        styles: &LabelStyles,
        restyled: &mut Option<Label>,
    ) -> bool {
        let current = styles
            .get(label.style)
            .unwrap_or_else(|| styles.default_style());
        let count = override_count(label);
        let (sample, look, subtitle) = if count > 0 {
            (Sample::Label, label.resolve(styles), overrides_text(count))
        } else {
            (
                Sample::Style(current.id),
                style_sample(current),
                style_subtitle(current),
            )
        };
        let text = CardText {
            name: &current.name,
            subtitle: &subtitle,
            gold: count > 0,
        };
        let shown = ui
            .scope(|ui| {
                ui.spacing_mut().item_spacing.y = theme::SPACING[1];
                card_caption(ui, "Style", false);
                let preview = self.style_previews.sample(sample, &look);
                card(
                    ui,
                    "Style",
                    preview,
                    &text,
                    count > 0,
                    &[
                        (Icon::More, "Manage Label styles…"),
                        (Icon::Replace, "Change style"),
                    ],
                )
            })
            .inner;
        if shown.button == Some(0) {
            self.manage_label_styles = true;
        }
        let toggle = shown.response.clicked() || shown.button == Some(1);
        let previews = &mut self.style_previews;
        let picked = picker(&shown.response, toggle, |ui| {
            previews.retain(|id| styles.get(id).is_some());
            let mut picked = None;
            for style in styles.iter() {
                let subtitle = style_subtitle(style);
                let text = CardText {
                    name: &style.name,
                    subtitle: &subtitle,
                    gold: false,
                };
                let preview = previews.sample(Sample::Style(style.id), &style_sample(style));
                if picker_row(ui, preview, &text, style.id == current.id) {
                    picked = Some(style.id);
                }
            }
            picked
        })
        .flatten();
        if let Some(style) = picked {
            *restyled = Some(Label {
                style,
                ..label.clone()
            });
        }
        restyled.is_some()
    }

    /// The Font card, the type settings, and Align and Format.
    fn label_typography(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        ctx: &LabelEdit<'_>,
        next: &mut ResolvedLabel,
    ) {
        self.label_font_card(ui, editor, ctx, next);
        self.label_weight_size(ui, editor, ctx, next);
        self.label_spacing(ui, editor, ctx, next);
        self.label_arch(ui, editor, ctx, next);
        self.label_align_format(ui, editor, ctx, next);
    }

    /// The Font card and its picker. While the Label overrides its style's font, the caption
    /// is gold with the pencil, and the card offers to reset the font.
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
            gold: false,
        };
        let replace = (Icon::Replace, "Replace font");
        let buttons: &[(Icon, &str)] = if overridden {
            &[replace, (Icon::Reset, "Reset Font")]
        } else {
            &[replace]
        };
        let shown = ui
            .scope(|ui| {
                ui.spacing_mut().item_spacing.y = theme::SPACING[1];
                card_caption(ui, "Font", overridden);
                let preview = self
                    .style_previews
                    .sample(Sample::Font(family.clone()), &font_sample(&family, ink));
                card(ui, "Font", preview, &text, false, buttons)
            })
            .inner;
        let toggle = shown.response.clicked() || shown.button == Some(0);
        let previews = &mut self.style_previews;
        let picked = picker(&shown.response, toggle, |ui| {
            let mut picked = None;
            for &option in LABEL_FAMILIES {
                let subtitle = font_subtitle(option);
                let text = CardText {
                    name: option,
                    subtitle: &subtitle,
                    gold: false,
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

    /// Arch, in the left half of its row.
    fn label_arch(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        ctx: &LabelEdit<'_>,
        next: &mut ResolvedLabel,
    ) {
        let mut percent = next.arch * 100.0;
        let arch = provenance(ctx.label.arch.is_some());
        let arch_edit = halves(
            ui,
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
            |_| {},
        )
        .0;
        if arch_edit.changed {
            next.arch = (percent / 100.0).clamp(-1.0, 1.0);
        }
        self.label_apply_as("Change Label Arch", editor, ctx, arch_edit, &*next, |l| {
            l.arch = None
        });
    }

    /// Align (one choice of three) at the left and Format (Italic and All caps, each on or off)
    /// at the right, as two groups on one row. Each click is one Undo step.
    fn label_align_format(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        ctx: &LabelEdit<'_>,
        next: &mut ResolvedLabel,
    ) {
        let aligns = [Align::Left, Align::Centre, Align::Right];
        let align_options = [
            (Icon::AlignLeft, "Align left", next.align == Align::Left),
            (
                Icon::AlignCentre,
                "Align centre",
                next.align == Align::Centre,
            ),
            (Icon::AlignRight, "Align right", next.align == Align::Right),
        ];
        let format_options = [
            (Icon::Italic, "Italic", next.font.italic),
            (Icon::AllCaps, "All caps", next.all_caps),
        ];
        let (aligned, formatted) = ui
            .horizontal(|ui| {
                let aligned = prop_widgets::icon_group(ui, &align_options, egui::Role::RadioButton);
                let formatted = ui
                    .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        prop_widgets::icon_group(ui, &format_options, egui::Role::CheckBox)
                    })
                    .inner;
                (aligned, formatted)
            })
            .inner;
        let mut changed = false;
        if let Some(align) = aligned.map(|index| aligns[index])
            && align != next.align
        {
            next.align = align;
            changed = true;
        }
        match formatted {
            Some(0) => next.font.italic = !next.font.italic,
            Some(_) => next.all_caps = !next.all_caps,
            None => {}
        }
        if changed || formatted.is_some() {
            self.label_apply(editor, ctx, Edit::instant(), &*next, |_| {});
        }
    }

    /// The Label's fill colour, full width, named inside its box.
    fn label_fill(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        ctx: &LabelEdit<'_>,
        next: &mut ResolvedLabel,
    ) {
        let mut colour = Some(next.fill);
        let fill = provenance(ctx.label.fill.is_some());
        let response = prop_widgets::swatch_named(ui, "Fill", "Fill", &mut colour, false, fill);
        if response.edit.changed {
            next.fill = colour.unwrap_or(next.fill);
        }
        self.label_apply(editor, ctx, response.edit, &*next, |l| l.fill = None);
    }

    /// The Halo checkbox, on while the halo has a width, and while it is on the halo's size
    /// and colour. Turning it on gives the style's width, or 2 u if the style has none;
    /// turning it off sets the width to 0. Each toggle is one Undo step.
    fn label_halo(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        ctx: &LabelEdit<'_>,
        next: &mut ResolvedLabel,
    ) {
        let was_on = next.halo.width > 0.0;
        let mut on = was_on;
        let palette = theme::palette(ui.ctx());
        let name = egui::RichText::new("Halo")
            .size(theme::CAPTION)
            .color(palette.text_secondary);
        if ui.checkbox(&mut on, name).changed() {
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
        let mut colour = Some(next.halo.color);
        let (size_edit, colour_edit) = halves(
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
            |ui| prop_widgets::swatch_field(ui, "Halo colour", &mut colour, false, halo).edit,
        );
        self.label_apply_as("Change Label Halo", editor, ctx, size_edit, &*next, |l| {
            l.halo = None
        });
        if colour_edit.changed {
            next.halo.color = colour.unwrap_or(next.halo.color);
        }
        self.label_apply(editor, ctx, colour_edit, &*next, |l| l.halo = None);
    }

    /// Opacity and rotation.
    fn label_appearance(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        ctx: &LabelEdit<'_>,
        next: &mut ResolvedLabel,
    ) {
        let mut percent = f64::from(next.opacity) * 100.0;
        let (opacity_edit, rotation_edit) = halves(
            ui,
            |ui| {
                prop_widgets::scrub_field(
                    ui,
                    &mut percent,
                    &ScrubSpec::new("Opacity")
                        .prefix("Opacity")
                        .unit("%")
                        .range(0.0, 100.0)
                        .provenance(provenance(ctx.label.opacity.is_some())),
                )
            },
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
        );
        if opacity_edit.changed {
            next.opacity = (percent / 100.0).clamp(0.0, 1.0) as f32;
        }
        self.label_apply_as(
            "Change Label Opacity",
            editor,
            ctx,
            opacity_edit,
            &*next,
            |l| l.opacity = None,
        );
        self.label_apply(editor, ctx, rotation_edit, &*next, |_| {});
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
    fn the_style_card_counts_overrides() {
        assert_eq!(override_count(&Label::default()), 0);
        let label = Label {
            size: Some(40.0),
            halo: Some(starscript_core::Halo::default()),
            ..Label::default()
        };
        assert_eq!(override_count(&label), 2);
        assert_eq!(overrides_text(1), "1 override");
        assert_eq!(overrides_text(2), "2 overrides");
    }

    #[test]
    fn a_font_card_says_its_kind_and_faces() {
        assert_eq!(font_subtitle("Cinzel"), "Capitals · Weights 400–900");
        assert_eq!(font_subtitle("MedievalSharp"), "Medieval · Regular");
        let style = starscript_core::LabelStyle::new(Id::new(), "Town");
        assert_eq!(
            style_subtitle(&style),
            format!("{} · {} u", style.font.family, style.size)
        );
    }
}
