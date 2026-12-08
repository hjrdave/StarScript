//! The Map section: the Canvas, its background and the Map-wide defaults.

use eframe::egui;
use starscript_core::{
    BackgroundStyle, Canvas, Color, Command, Id, MapTemplate, ShoreKind, WaveMarks,
};

use starscript_render::BACKGROUND_THUMBNAIL_PIXELS;

use crate::icons::{self, Icon};

use super::background_thumbnails;
use super::object_style::FillTarget;
use super::shore_presets::{thumbnail_button_labelled, thumbnail_grid, thumbnail_size};
use super::{
    Inherit, PropertiesPanel, caption, group_caption, group_caption_with_reset, roughness_presets,
};
use crate::editor::Editor;
use crate::prop_widgets::{self, Edit, Handle, Provenance, ScrubSpec};

impl PropertiesPanel {
    /// Width, height and the anchor they grow or shrink from, of the board `id` whose box is
    /// `canvas`: the Canvas, or an Art board. Each change is one Command; Objects are never
    /// touched.
    pub(super) fn canvas_fields(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        id: Id,
        canvas: &Canvas,
        scale: Option<&str>,
    ) {
        let primary = id == editor.map().primary_board();
        let (width_label, height_label) = if primary {
            ("Canvas width", "Canvas height")
        } else {
            ("Board width", "Board height")
        };
        // A drag is one gesture. Each frame's size is worked out from the Canvas as it was
        // when the drag began, so the anchor holds still while the gesture is replaced.
        let base = match &self.resize_base {
            Some((board, base)) if *board == id => base.clone(),
            _ => canvas.clone(),
        };
        let spec = |label, handle| {
            ScrubSpec::new(label)
                .handle(Handle::Text(handle))
                .range(1.0, 100_000.0)
                .step(10.0)
        };
        let mut width = f64::from(canvas.width);
        let mut height = f64::from(canvas.height);
        let chain_id = egui::Id::unique("canvas aspect chain");
        let mut linked = ui.ctx().data(|d| d.get_temp::<bool>(chain_id)) == Some(true);
        let field_height = crate::theme::metrics::FIELD[0];
        let mut edits = (Edit::default(), Edit::default());
        prop_widgets::field_row(ui, "Size", Provenance::Plain, |ui| {
            const CHAIN: f32 = 24.0;
            ui.spacing_mut().item_spacing.x = 2.0;
            let each = ((ui.available_width() - CHAIN - 4.0) / 2.0).max(40.0);
            let size = egui::vec2(each, field_height);
            edits = ui
                .horizontal(|ui| {
                    let w = ui
                        .allocate_ui(size, |ui| {
                            prop_widgets::scrub_field(ui, &mut width, &spec(width_label, "W"))
                        })
                        .inner;
                    if prop_widgets::chain_button(ui, &mut linked) {
                        ui.ctx().data_mut(|d| d.insert_temp(chain_id, linked));
                        // The ratio is the one at the moment the chain is turned on.
                        self.chain_ratio = linked.then(|| {
                            (
                                id,
                                f64::from(canvas.width) / f64::from(canvas.height.max(1)),
                            )
                        });
                    }
                    let h = ui
                        .allocate_ui(size, |ui| {
                            prop_widgets::scrub_field(ui, &mut height, &spec(height_label, "H"))
                        })
                        .inner;
                    (w, h)
                })
                .inner;
        });
        let (width_edit, height_edit) = edits;
        if linked && self.chain_ratio.is_none_or(|(board, _)| board != id) {
            self.chain_ratio = Some((
                id,
                f64::from(canvas.width) / f64::from(canvas.height.max(1)),
            ));
        }
        if let (true, Some((_, ratio))) = (linked, self.chain_ratio) {
            let (w, h) = (width.round(), height.round());
            let (changed_w, changed_h) =
                (w != f64::from(canvas.width), h != f64::from(canvas.height));
            let limit = |v: f64| v.round().clamp(1.0, 100_000.0);
            if changed_w && !changed_h {
                height = limit(w / ratio);
            } else if changed_h && !changed_w {
                width = limit(h * ratio);
            }
        }
        if let Some(scale) = scale {
            prop_widgets::field_row(ui, "Scale", Provenance::Plain, |ui| {
                ui.label(scale);
            });
        }
        self.anchor_grid(ui);
        let edit = merge_edits(width_edit, height_edit);
        if edit.began {
            self.resize_base = Some((id, canvas.clone()));
        }
        let (width, height) = (width.round() as u32, height.round() as u32);
        if width > 0 && height > 0 {
            let origin = anchored_origin(&base, width, height, self.canvas_anchor);
            let command = resize(editor, id, origin, width, height);
            let name = if primary {
                "Resize Canvas"
            } else {
                "Resize Board"
            };
            self.live.apply(editor, edit, name, || command);
        }
        if edit.finished {
            self.resize_base = None;
        }
    }

    /// The 3×3 grid of 22 × 22 buttons that says which point of the board stays put when it is
    /// resized, with a line naming that point.
    fn anchor_grid(&mut self, ui: &mut egui::Ui) {
        prop_widgets::field_row(ui, "Resize from", Provenance::Plain, |ui| {
            egui::Grid::new("canvas anchor")
                .spacing([2.0, 2.0])
                .show(ui, |ui| {
                    for y in 0..3u8 {
                        for x in 0..3u8 {
                            let name = anchor_name(x, y);
                            let selected = self.canvas_anchor == (x, y);
                            let button = ui
                                .add_sized(
                                    [22.0, 22.0],
                                    egui::Button::new(if selected { "●" } else { "" })
                                        .selected(selected),
                                )
                                .on_hover_text(&name);
                            button.widget_info(|| {
                                egui::WidgetInfo::labeled(egui::Role::RadioButton, true, &name)
                            });
                            if button.clicked() {
                                self.canvas_anchor = (x, y);
                            }
                        }
                        ui.end_row();
                    }
                });
        });
        let (x, y) = self.canvas_anchor;
        caption(ui, &format!("The {} stays put.", stays_put(x, y)));
    }

    /// The Fills tab's Background section: the template looks as cards, then the
    /// "Customise <template>" row and, while it is open, the Water colour, the Texture, the
    /// Paper (grain and stains), the Vignette and the Wave marks, each group under a quiet
    /// caption. Picking a card or editing a field changes the background. The card of the
    /// template the background came from has the gold ring, and once a field was edited the
    /// pencil; the Customise row then resets it all, and each group's caption that group
    /// (docs/design/presets.md).
    fn background_section(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        board: Id,
        canvas: &Canvas,
    ) {
        let primary = board == editor.map().primary_board();
        let set = move |background: starscript_core::Background| {
            if primary {
                Command::SetBackground { background }
            } else {
                Command::SetBoardBackground {
                    id: board,
                    background,
                }
            }
        };
        let templates = self
            .templates
            .get_or_insert_with(|| MapTemplate::load_all().0);
        // A template's look, on this Map's own sheet: the seed is the Map's, so the card
        // matches whatever the seed, and picking it keeps the Map's sheet.
        let look = |template: &MapTemplate| {
            let mut look = template.background().clone();
            look.texture.seed = canvas.background.texture.seed;
            look
        };
        let looks: Vec<(String, starscript_core::Background)> = templates
            .iter()
            .map(|t| (t.name().to_owned(), look(t)))
            .collect();
        let base_id = egui::Id::unique(("map panel background base", board));
        let base = background_base(ui, base_id, &looks, canvas);
        let modified = base.is_some_and(|i| looks[i].1 != canvas.background);
        if let (Some(index), false) = (base, modified) {
            // The template the background matches is the one it came from once it is edited.
            let name = looks[index].0.clone();
            ui.ctx().data_mut(|d| d.insert_temp(base_id, name));
        }
        let base_name = base.map_or("background", |i| looks[i].0.as_str());
        let customise = egui::Id::unique(("map panel customise background", board));
        let mut picked = None;
        let mut reset = false;
        prop_widgets::divider_section(
            ui,
            "Background",
            |_| {},
            |ui| {
                group_caption(ui, "Template");
                let size = thumbnail_size(ui, BACKGROUND_THUMBNAIL_PIXELS);
                thumbnail_grid(ui, |ui| {
                    for (index, (name, look)) in looks.iter().enumerate() {
                        let on = base == Some(index);
                        let clicked = template_look(ui, name, look, size, on, on && modified);
                        if clicked {
                            if on && !modified {
                                prop_widgets::toggle_disclosure(ui, customise);
                            } else {
                                picked = Some(index);
                            }
                        }
                    }
                });
                let row = prop_widgets::customise_row(ui, customise, base_name, modified);
                reset = row.reset;
                if row.open {
                    let preset = base.map(|i| (base_name, &looks[i].1));
                    self.background_fields(ui, editor, canvas, preset, &set);
                }
            },
        );
        if let Some(index) = picked.or(base.filter(|_| reset)) {
            let (name, look) = looks[index].clone();
            ui.ctx().data_mut(|d| d.insert_temp(base_id, name));
            let _ = editor.run(set(look));
        }
    }

    /// The Background's fields, each change made with `set`. Each group's caption has the
    /// reset icon while the group differs from `preset`, the template look it came from.
    fn background_fields(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        canvas: &Canvas,
        preset: Option<(&str, &starscript_core::Background)>,
        set: &dyn Fn(starscript_core::Background) -> Command,
    ) {
        let mut restored = None;
        let mut caption = |ui: &mut egui::Ui, section: BackgroundSection| {
            let Some((name, look)) = preset else {
                group_caption(ui, section.name());
                return;
            };
            let current = &canvas.background;
            let mut back = current.clone();
            section.restore(&mut back, look);
            if group_caption_with_reset(ui, section.name(), name, back != *current) {
                restored = Some(back);
            }
        };
        let mut next = canvas.background.clone();
        let mut edit = Edit::default();
        let mut merge = |next_edit: Edit| {
            edit.began |= next_edit.began;
            edit.changed |= next_edit.changed;
            edit.finished |= next_edit.finished;
        };
        caption(ui, BackgroundSection::Water);
        merge(colour_row(ui, "Water colour", "Colour", &mut next.water));
        caption(ui, BackgroundSection::Texture);
        merge(style_row(ui, &mut next.texture.style));
        let mut strength = f64::from(next.texture.strength);
        let mut scale = f64::from(next.texture.scale);
        let (strength_edit, scale_edit) = prop_widgets::pair(
            ui,
            |ui| {
                prop_widgets::scrub_field(
                    ui,
                    &mut strength,
                    &ScrubSpec::new("Texture strength")
                        .prefix("Strength")
                        .range(0.0, 1.0)
                        .step(0.05)
                        .decimals(2),
                )
            },
            |ui| {
                prop_widgets::scrub_field(
                    ui,
                    &mut scale,
                    &ScrubSpec::new("Texture scale")
                        .prefix("Scale")
                        .range(0.1, 20.0)
                        .step(0.1)
                        .decimals(1),
                )
            },
        );
        merge(strength_edit);
        merge(scale_edit);
        next.texture.strength = strength as f32;
        next.texture.scale = scale as f32;
        merge(colour_row(
            ui,
            "Texture light",
            "Light",
            &mut next.texture.light,
        ));
        merge(colour_row(
            ui,
            "Texture dark",
            "Dark",
            &mut next.texture.dark,
        ));
        if next.texture.style == BackgroundStyle::Clouds {
            merge(cloud_fields(ui, &mut next.texture));
        }
        merge(paper_fields(ui, &mut next.texture, &mut caption));
        merge(wave_fields(ui, &mut next.waves, &mut caption));
        self.live
            .apply(editor, edit, "Change Background", || set(next.clone()));
        if let Some(background) = restored {
            self.live
                .apply(editor, Edit::instant(), "Change Background", || {
                    set(background)
                });
        }
    }

    /// The Map section of the sidebar: Canvas, Scale, background and the Map-wide defaults.
    pub(crate) fn map_panel(&mut self, ui: &mut egui::Ui, editor: &mut Editor) {
        // A change ends when the pointer is released, or when Escape cancelled it.
        self.live.apply(editor, Edit::default(), "", || {
            unreachable!("nothing changed")
        });
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| self.map_fields(ui, editor));
    }

    /// Two tabs: Fills (the Background and the Landmass fill), and Shores (the Roughness and the
    /// shore styles that Landmasses and Lakes inherit). The Canvas is in the Art boards section.
    /// The tab is remembered for the session.
    fn map_fields(&mut self, ui: &mut egui::Ui, editor: &mut Editor) {
        let canvas = editor.map().canvas().clone();
        let primary = editor.map().primary_board();
        let tab_id = egui::Id::unique("map panel tab");
        let mut tab = ui.ctx().data(|d| d.get_temp::<usize>(tab_id)).unwrap_or(0);
        let tabs = [(Icon::PaintBucket, "Fills"), (Icon::Waves, "Shores")];
        if prop_widgets::segmented_tabs(ui, &tabs, &mut tab) {
            ui.ctx().data_mut(|d| d.insert_temp(tab_id, tab));
        }
        match tab {
            0 => {
                self.background_section(ui, editor, primary, &canvas);
                ui.add_space(crate::theme::SPACING[3]);
                self.default_fill(ui, editor);
            }
            _ => self.shores_tab(ui, editor),
        }
    }

    /// The Roughness that Landmasses and Lakes take unless they set their own: the Smooth,
    /// Gentle and Rugged thumbnails, then the "Customise <preset>" row and, while it is open,
    /// the fields. The preset the values came from is the one they match, else the one they
    /// last matched or was last picked this session, else the nearest; once they no longer
    /// match it, its thumbnail has the pencil and the Customise row a reset
    /// (docs/design/presets.md). Its fields have no groups, so there are no section resets.
    fn default_roughness(&mut self, ui: &mut egui::Ui, editor: &mut Editor) {
        let roughness = editor.map().defaults().roughness.clone();
        let base_id = egui::Id::unique("map panel roughness base");
        let matched = roughness_presets::preset_of(&roughness);
        if let Some(index) = matched {
            // The preset the values match is the one they came from once they are edited.
            ui.ctx().data_mut(|d| d.insert_temp(base_id, index));
        }
        let base = matched
            .or_else(|| ui.ctx().data(|d| d.get_temp::<usize>(base_id)))
            .filter(|&i| i < roughness_presets::PRESETS.len())
            .unwrap_or_else(|| roughness_presets::closest(&roughness));
        let modified = matched.is_none();
        let name = roughness_presets::PRESETS[base].name;
        let customise = egui::Id::unique("map panel customise roughness");
        let water = editor.map().canvas().background.water;
        let land = editor.map().defaults().land_fill;
        let mut picked = None;
        let mut reset = false;
        prop_widgets::divider_section(
            ui,
            "Roughness",
            |_| {},
            |ui| {
                match roughness_presets::preset_row(ui, base, modified, &roughness, water, land) {
                    Some(index) if index == base && !modified => {
                        prop_widgets::toggle_disclosure(ui, customise);
                    }
                    Some(index) => picked = Some(index),
                    None => {}
                }
                let row = prop_widgets::customise_row(ui, customise, name, modified);
                reset = row.reset;
                if row.open {
                    let current = [roughness.clone()];
                    let set = |_, roughness| Command::SetDefaultRoughness { roughness };
                    let group = Inherit {
                        members: &current,
                        provenance: Provenance::Plain,
                        label: "Change Default Roughness",
                        set: &set,
                        reset: None,
                        defaults: None,
                    };
                    ui.push_id("default roughness", |ui| {
                        self.roughness_fields(ui, editor, &group);
                    });
                }
            },
        );
        if let Some(index) = picked.or(reset.then_some(base)) {
            ui.ctx().data_mut(|d| d.insert_temp(base_id, index));
            let roughness = roughness_presets::PRESETS[index].applied_to(&roughness);
            self.live
                .apply(editor, Edit::instant(), "Change Default Roughness", || {
                    Command::SetDefaultRoughness { roughness }
                });
        }
    }

    /// The Fill style that Landmasses take unless they set their own: the Flat and Aged
    /// thumbnails, then the "Customise <finish>" row and, while it is open, the settings. Once
    /// they no longer match the finish, the thumbnail has the pencil and the Customise row a
    /// reset (docs/design/presets.md).
    fn default_fill(&mut self, ui: &mut egui::Ui, editor: &mut Editor) {
        let style = editor.map().defaults().fill_style.clone();
        prop_widgets::divider_section(
            ui,
            "Landmass fill",
            |_| {},
            |ui| {
                ui.push_id("default fill style", |ui| {
                    let customise = egui::Id::unique("map panel customise fill");
                    let target = FillTarget::MapDefault;
                    self.fill_style(ui, editor, target, style, customise);
                });
            },
        );
    }

    /// The Map's default Roughness, which applies to Landmasses and Lakes alike, then the
    /// Landmass shore and the Lake shore as sections of their own, both shown at once. Each
    /// keeps its own values and remembers for the session whether its "Customise <preset>" row
    /// is open (issues 927, 940).
    fn shores_tab(&mut self, ui: &mut egui::Ui, editor: &mut Editor) {
        self.default_roughness(ui, editor);
        for (kind, title, label) in [
            (
                ShoreKind::Landmass,
                "Landmass shore",
                "Change Default Shore Style",
            ),
            (
                ShoreKind::Lake,
                "Lake shore",
                "Change Default Lake Shore Style",
            ),
        ] {
            ui.add_space(crate::theme::SPACING[3]);
            let current = [editor.map().defaults().shore_for(kind).clone()];
            let set = move |_, shore| Command::SetDefaultShore { kind, shore };
            let group = Inherit {
                members: &current,
                provenance: Provenance::Plain,
                label,
                set: &set,
                reset: None,
                defaults: None,
            };
            let customise = egui::Id::unique(("map panel customise shore", title));
            // The Lake default is also the Rivers', but Lakes draw its glow.
            ui.push_id(title, |ui| {
                self.shore_fields(ui, editor, kind, true, &group, (customise, Some(title)));
            });
        }
    }
}

/// The template the background of `canvas` came from, by its index in `looks`: the one it
/// matches, else the one it last matched or was last picked this session (remembered under
/// `id`), else the one the Map was made from, else the nearest. `None` without templates.
fn background_base(
    ui: &egui::Ui,
    id: egui::Id,
    looks: &[(String, starscript_core::Background)],
    canvas: &Canvas,
) -> Option<usize> {
    let background = &canvas.background;
    let named = |name: &str| looks.iter().position(|(n, _)| n == name);
    let last = ui
        .ctx()
        .data(|d| d.get_temp::<String>(id))
        .and_then(|name| named(&name));
    let matches = |i: &usize| looks[*i].1 == *background;
    last.filter(matches)
        .or_else(|| (0..looks.len()).find(matches))
        .or(last)
        .or_else(|| canvas.template.as_deref().and_then(named))
        .or_else(|| (0..looks.len()).min_by_key(|&i| background_distance(&looks[i].1, background)))
}

/// How many of a background's main settings differ between `a` and `b`: a rough measure of
/// how near a background is to a template's.
fn background_distance(a: &starscript_core::Background, b: &starscript_core::Background) -> usize {
    let (x, y) = (&a.texture, &b.texture);
    [
        a.water != b.water,
        x.style != y.style,
        x.light != y.light,
        x.dark != y.dark,
        x.vignette_color != y.vignette_color,
        x.strength != y.strength,
        x.scale != y.scale,
        x.grain != y.grain,
        x.stains != y.stains,
        x.vignette != y.vignette,
        a.waves.is_some() != b.waves.is_some(),
    ]
    .into_iter()
    .filter(|&differs| differs)
    .count()
}

/// The button for a template's look in the template row: a thumbnail of it (issue 929), with
/// its name under it, ringed when `same` and with the pencil when `modified`. Without a
/// thumbnail (no GPU) it is a [`look_card`]. Named "<name> look" for assistive tools. Returns
/// whether it was clicked.
fn template_look(
    ui: &mut egui::Ui,
    name: &str,
    look: &starscript_core::Background,
    size: egui::Vec2,
    same: bool,
    modified: bool,
) -> bool {
    let Some(texture) = background_thumbnails::thumbnail(ui.ctx(), look) else {
        return look_card(ui, name, look, same, modified).clicked();
    };
    let label = format!("{name} look");
    thumbnail_button_labelled(ui, name, &label, size, same, modified, |ui, image| {
        egui::Image::new((texture.id(), size))
            .corner_radius(crate::theme::RADIUS_FIELD)
            .paint_at(ui, image);
    })
}

/// A swatch card for a template's look, where there is no thumbnail of it (no GPU): its water
/// colour with its name on it, ringed when `same`, with the pencil when `modified`. Named
/// "<name> look" for assistive tools.
fn look_card(
    ui: &mut egui::Ui,
    name: &str,
    look: &starscript_core::Background,
    same: bool,
    modified: bool,
) -> egui::Response {
    let palette = crate::theme::palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(egui::vec2(84.0, 48.0), egui::Sense::click());
    let label = format!("{name} look");
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), same, &label)
    });
    let water = look.water;
    let fill = egui::Color32::from_rgb(water.r, water.g, water.b);
    ui.painter()
        .rect_filled(rect, crate::theme::RADIUS_BUTTON, fill);
    let stroke = if same {
        egui::Stroke::new(2.0, palette.gold)
    } else if response.hovered() {
        egui::Stroke::new(1.0, palette.border_strong)
    } else {
        egui::Stroke::new(1.0, palette.border_subtle)
    };
    ui.painter().rect_stroke(
        rect,
        crate::theme::RADIUS_BUTTON,
        stroke,
        egui::StrokeKind::Inside,
    );
    if modified {
        prop_widgets::preset_pencil(ui, rect);
    }
    let luma = 0.299 * f32::from(water.r) + 0.587 * f32::from(water.g) + 0.114 * f32::from(water.b);
    let text = if luma > 140.0 {
        egui::Color32::from_rgb(20, 22, 26)
    } else {
        egui::Color32::WHITE
    };
    ui.painter().text(
        rect.left_bottom() + egui::vec2(6.0, -6.0),
        egui::Align2::LEFT_BOTTOM,
        name,
        egui::FontId::proportional(crate::theme::CAPTION),
        text,
    );
    response.on_hover_text(label)
}

/// A colour row under a group caption. The caption says "Water" or "Texture", so the row only
/// shows what it is (`shown`); the accessible name (`label`) keeps the whole of it.
fn colour_row(ui: &mut egui::Ui, label: &str, shown: &str, colour: &mut Color) -> Edit {
    let mut value = Some(*colour);
    let edit =
        prop_widgets::swatch_shown_as(ui, label, shown, &mut value, false, Provenance::Plain).edit;
    *colour = value.unwrap_or(*colour);
    edit
}

/// The texture's style: Mottled water, or aged Paper or cloudy paper (Clouds) drawn from the
/// same settings.
fn style_row(ui: &mut egui::Ui, style: &mut BackgroundStyle) -> Edit {
    const STYLES: [BackgroundStyle; 3] = [
        BackgroundStyle::Mottled,
        BackgroundStyle::Paper,
        BackgroundStyle::Clouds,
    ];
    let mut chosen = STYLES.iter().position(|s| s == style).unwrap_or(0);
    if prop_widgets::segmented(ui, &["Mottled", "Paper", "Clouds"], &mut chosen) {
        *style = STYLES[chosen];
        Edit::instant()
    } else {
        Edit::default()
    }
}

/// A 0 to 1 setting shown as a percentage in a scrub field.
fn percent_field(ui: &mut egui::Ui, value: &mut f32, spec: ScrubSpec<'_>) -> Edit {
    let mut shown = f64::from(*value) * 100.0;
    let edit = prop_widgets::scrub_field(
        ui,
        &mut shown,
        &spec.range(0.0, 100.0).step(1.0).decimals(0).unit("%"),
    );
    *value = (shown / 100.0) as f32;
    edit
}

/// The background's Paper (a fine grain and faint stain lines) and Vignette (a tint towards
/// the edges), each under a quiet caption. All of them are off at 0%.
fn paper_fields(
    ui: &mut egui::Ui,
    texture: &mut starscript_core::BackgroundTexture,
    caption: &mut impl FnMut(&mut egui::Ui, BackgroundSection),
) -> Edit {
    caption(ui, BackgroundSection::Paper);
    let mut grain_size = f64::from(texture.grain_size);
    let (grain, size) = prop_widgets::pair(
        ui,
        |ui| {
            percent_field(
                ui,
                &mut texture.grain,
                ScrubSpec::new("Paper grain").prefix("Grain"),
            )
        },
        |ui| {
            prop_widgets::scrub_field(
                ui,
                &mut grain_size,
                &ScrubSpec::new("Paper grain size")
                    .prefix("Size")
                    .range(0.5, 50.0)
                    .step(0.1)
                    .decimals(1),
            )
        },
    );
    texture.grain_size = grain_size as f32;
    let stains = percent_field(ui, &mut texture.stains, ScrubSpec::new("Stains"));
    let seed = seed_row(ui, &mut texture.seed);

    caption(ui, BackgroundSection::Vignette);
    let (strength, reach) = prop_widgets::pair(
        ui,
        |ui| {
            percent_field(
                ui,
                &mut texture.vignette,
                ScrubSpec::new("Vignette strength").prefix("Strength"),
            )
        },
        |ui| {
            percent_field(
                ui,
                &mut texture.vignette_width,
                ScrubSpec::new("Vignette reach").prefix("Reach"),
            )
        },
    );
    let shape = if texture.style == BackgroundStyle::Clouds {
        let (corners, mottle) = prop_widgets::pair(
            ui,
            |ui| {
                percent_field(
                    ui,
                    &mut texture.vignette_corners,
                    ScrubSpec::new("Vignette corners").prefix("Corners"),
                )
            },
            |ui| {
                percent_field(
                    ui,
                    &mut texture.vignette_mottle,
                    ScrubSpec::new("Vignette mottle").prefix("Mottle"),
                )
            },
        );
        merge_edits(corners, mottle)
    } else {
        Edit::default()
    };
    let colour = colour_row(ui, "Vignette colour", "Colour", &mut texture.vignette_color);
    [grain, size, stains, seed, strength, reach, shape, colour]
        .into_iter()
        .fold(Edit::default(), merge_edits)
}

/// The clouds style's Detail (small blotches over the large washes) and Coverage (how much of
/// the sheet the clouds fill), under the Texture caption.
fn cloud_fields(ui: &mut egui::Ui, texture: &mut starscript_core::BackgroundTexture) -> Edit {
    let mut coverage = f64::from(texture.cloud_coverage);
    let (detail, coverage_edit) = prop_widgets::pair(
        ui,
        |ui| {
            percent_field(
                ui,
                &mut texture.cloud_detail,
                ScrubSpec::new("Cloud detail").prefix("Detail"),
            )
        },
        |ui| {
            prop_widgets::scrub_field(
                ui,
                &mut coverage,
                &ScrubSpec::new("Cloud coverage")
                    .prefix("Coverage")
                    .range(0.05, 10.0)
                    .step(0.05)
                    .decimals(2),
            )
        },
    );
    texture.cloud_coverage = coverage as f32;
    merge_edits(detail, coverage_edit)
}

/// A scrub field for a size in Canvas units, from `min` to `max`.
fn size_field(ui: &mut egui::Ui, value: &mut f32, spec: ScrubSpec<'_>, min: f64, max: f64) -> Edit {
    let mut shown = f64::from(*value);
    let edit =
        prop_widgets::scrub_field(ui, &mut shown, &spec.range(min, max).step(0.5).decimals(1));
    *value = shown as f32;
    edit
}

/// The background's Wave marks: a checkbox that adds or removes them, then their colour,
/// opacity, spacing, size, shape and scatter.
fn wave_fields(
    ui: &mut egui::Ui,
    waves: &mut Option<WaveMarks>,
    caption: &mut impl FnMut(&mut egui::Ui, BackgroundSection),
) -> Edit {
    caption(ui, BackgroundSection::WaveMarks);
    let mut on = waves.is_some();
    if prop_widgets::checkbox_row(ui, "Wave marks", &mut on) {
        *waves = on.then(WaveMarks::default);
        return Edit::instant();
    }
    let Some(marks) = waves.as_mut() else {
        return Edit::default();
    };
    let colour = colour_row(ui, "Wave colour", "Colour", &mut marks.color);
    let opacity = percent_field(
        ui,
        &mut marks.opacity,
        ScrubSpec::new("Wave opacity").prefix("Opacity"),
    );
    let [mut across, mut rows] = marks.spacing;
    let (across_edit, rows_edit) = prop_widgets::pair(
        ui,
        |ui| {
            size_field(
                ui,
                &mut across,
                ScrubSpec::new("Wave spacing").prefix("Across"),
                1.0,
                5000.0,
            )
        },
        |ui| {
            size_field(
                ui,
                &mut rows,
                ScrubSpec::new("Wave row spacing").prefix("Rows"),
                1.0,
                5000.0,
            )
        },
    );
    marks.spacing = [across, rows];
    let (length, height) = prop_widgets::pair(
        ui,
        |ui| {
            size_field(
                ui,
                &mut marks.length,
                ScrubSpec::new("Wave length").prefix("Length"),
                1.0,
                1000.0,
            )
        },
        |ui| {
            size_field(
                ui,
                &mut marks.height,
                ScrubSpec::new("Wave height").prefix("Height"),
                0.0,
                200.0,
            )
        },
    );
    let (humps, width) = prop_widgets::pair(
        ui,
        |ui| {
            size_field(
                ui,
                &mut marks.humps,
                ScrubSpec::new("Wave humps").prefix("Humps"),
                0.5,
                8.0,
            )
        },
        |ui| {
            size_field(
                ui,
                &mut marks.line_width,
                ScrubSpec::new("Wave line width").prefix("Width"),
                0.1,
                100.0,
            )
        },
    );
    let (jitter, stagger) = prop_widgets::pair(
        ui,
        |ui| {
            percent_field(
                ui,
                &mut marks.jitter,
                ScrubSpec::new("Wave jitter").prefix("Jitter"),
            )
        },
        |ui| {
            percent_field(
                ui,
                &mut marks.stagger,
                ScrubSpec::new("Wave stagger").prefix("Stagger"),
            )
        },
    );
    let pairs = percent_field(
        ui,
        &mut marks.pairs,
        ScrubSpec::new("Wave pairs").prefix("Pairs"),
    );
    [
        colour,
        opacity,
        across_edit,
        rows_edit,
        length,
        height,
        humps,
        width,
        jitter,
        stagger,
        pairs,
    ]
    .into_iter()
    .fold(Edit::default(), merge_edits)
}

/// The sheet the texture is drawn from: a seed field with the dice beside it, which rolls a
/// new sheet, as the Mottle seed of a Landmass does.
fn seed_row(ui: &mut egui::Ui, seed: &mut u32) -> Edit {
    let mut shown = f64::from(*seed);
    let (edit, reroll) = prop_widgets::pair(
        ui,
        |ui| {
            prop_widgets::scrub_field(
                ui,
                &mut shown,
                &ScrubSpec::new("Background seed")
                    .prefix("Seed")
                    .range(0.0, f64::from(u32::MAX)),
            )
        },
        |ui| {
            ui.horizontal(|ui| icons::icon_button(ui, Icon::ReRoll, "Re-roll background").clicked())
                .inner
        },
    );
    if reroll {
        *seed = starscript_core::BackgroundTexture::random_seed();
        return Edit::instant();
    }
    *seed = shown as u32;
    edit
}

/// Two edits made in one frame as one: began or changed or finished if either did.
pub(super) fn merge_edits(a: Edit, b: Edit) -> Edit {
    Edit {
        began: a.began || b.began,
        changed: a.changed || b.changed,
        finished: a.finished || b.finished,
        reset: false,
    }
}

/// The Command that sets a board's origin and size: for the Canvas the one older Maps and
/// journals already use, for an Art board the board's own.
pub(super) fn resize(
    editor: &Editor,
    id: Id,
    origin: [f64; 2],
    width: u32,
    height: u32,
) -> Command {
    if id == editor.map().primary_board() {
        Command::ResizeCanvas {
            origin,
            width,
            height,
        }
    } else {
        Command::ResizeBoard {
            id,
            origin,
            width,
            height,
        }
    }
}

/// The Command that sets a board's background: the Canvas's own, or an Art board's.
pub(super) fn background_command(
    editor: &Editor,
    id: Id,
    background: starscript_core::Background,
) -> Command {
    if id == editor.map().primary_board() {
        Command::SetBackground { background }
    } else {
        Command::SetBoardBackground { id, background }
    }
}

/// What the anchor at (`x`, `y`) of the grid is called in the line under it.
fn stays_put(x: u8, y: u8) -> &'static str {
    match (x, y) {
        (0, 0) => "top left corner",
        (1, 0) => "top edge",
        (2, 0) => "top right corner",
        (0, 1) => "left edge",
        (1, 1) => "centre",
        (2, 1) => "right edge",
        (0, 2) => "bottom left corner",
        (1, 2) => "bottom edge",
        _ => "bottom right corner",
    }
}

/// Where the Canvas's top-left corner goes so that the `anchor` point of the grid stays fixed
/// in the workspace while the Canvas becomes `width` by `height`.
fn anchored_origin(canvas: &Canvas, width: u32, height: u32, anchor: (u8, u8)) -> [f64; 2] {
    let shift = |old: u32, new: u32, a: u8| (f64::from(old) - f64::from(new)) * f64::from(a) / 2.0;
    [
        canvas.origin[0] + shift(canvas.width, width, anchor.0),
        canvas.origin[1] + shift(canvas.height, height, anchor.1),
    ]
}

pub(super) fn anchor_name(x: u8, y: u8) -> String {
    let v = ["top", "middle", "bottom"][usize::from(y)];
    let h = ["left", "center", "right"][usize::from(x)];
    match (x, y) {
        (1, 1) => "Anchor center".to_owned(),
        (1, _) => format!("Anchor {v}"),
        (_, 1) => format!("Anchor {h}"),
        _ => format!("Anchor {v} {h}"),
    }
}

/// A group of the Background's fields with a caption of its own: a section that its reset
/// icon puts back on its own (docs/design/presets.md).
#[derive(Clone, Copy)]
enum BackgroundSection {
    Water,
    Texture,
    Paper,
    Vignette,
    WaveMarks,
}

impl BackgroundSection {
    fn name(self) -> &'static str {
        match self {
            BackgroundSection::Water => "Water",
            BackgroundSection::Texture => "Texture",
            BackgroundSection::Paper => "Paper",
            BackgroundSection::Vignette => "Vignette",
            BackgroundSection::WaveMarks => "Wave marks",
        }
    }

    /// Copies this section's values from `preset` into `background`.
    fn restore(
        self,
        background: &mut starscript_core::Background,
        preset: &starscript_core::Background,
    ) {
        let (to, from) = (&mut background.texture, &preset.texture);
        match self {
            BackgroundSection::Water => background.water = preset.water,
            BackgroundSection::Texture => {
                to.style = from.style;
                to.strength = from.strength;
                to.scale = from.scale;
                to.light = from.light;
                to.dark = from.dark;
                to.cloud_detail = from.cloud_detail;
                to.cloud_coverage = from.cloud_coverage;
            }
            BackgroundSection::Paper => {
                to.grain = from.grain;
                to.grain_size = from.grain_size;
                to.stains = from.stains;
                to.seed = from.seed;
            }
            BackgroundSection::Vignette => {
                to.vignette = from.vignette;
                to.vignette_width = from.vignette_width;
                to.vignette_corners = from.vignette_corners;
                to.vignette_mottle = from.vignette_mottle;
                to.vignette_color = from.vignette_color;
            }
            BackgroundSection::WaveMarks => background.waves = preset.waves.clone(),
        }
    }
}
