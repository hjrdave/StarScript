//! The Shore style fields, for Landmasses and Lakes and for the Map defaults (issue 651): the
//! preset row, then behind the "Customize <preset>" row the groups (docs/design/presets.md).
//! Fields sit two to a row with short names in their boxes,
//! and each color has its opacity beside it. A group that is off (its width, count, length or
//! density is 0) shrinks to one line with a box to turn it on. On a Landmass or Lake, only the
//! fields that override the Map default show it, with a reset arrow; the others show nothing.

use eframe::egui;
use starscript_core::{
    Color, Command, MAX_REACH, MAX_RIPPLES, MAX_SHADING_BANDS, MAX_WAVE_DENSITY, MAX_WAVE_SIZE,
    MIN_LINE_SPACING, Node, ObjectKind, ShoreKind, ShoreStyle,
};

use super::object_style::Frame;
use super::shore_presets::{self, PresetClick};
use super::{Defaults, Inherit, PropertiesPanel};
use crate::editor::Editor;
use crate::prop_widgets::{self, Edit, ScrubSpec, SectionHeader};
use crate::theme;
use starscript_render::ShoreSample;

/// A number in a Shore style: its accessible name, the short name painted in its box, how it
/// is read and written, and how it is shown.
struct Number {
    label: &'static str,
    short: &'static str,
    get: fn(&ShoreStyle) -> f64,
    set: fn(&mut ShoreStyle, f64),
    /// The shown value is the stored one times this (100 for a fraction shown as a percentage).
    scale: f64,
    unit: &'static str,
    /// The least stored value.
    min: f64,
    /// The most shown value.
    max: f64,
    step: f64,
    decimals: usize,
}

impl Number {
    /// A length in Canvas units, from 0 to `max`.
    fn length(
        label: &'static str,
        short: &'static str,
        get: fn(&ShoreStyle) -> f64,
        set: fn(&mut ShoreStyle, f64),
        max: f64,
    ) -> Self {
        Self {
            label,
            short,
            get,
            set,
            scale: 1.0,
            unit: " u",
            min: 0.0,
            max,
            step: 0.1,
            decimals: 1,
        }
    }

    /// A whole number from 0 to `max`: a count or a seed.
    fn whole(
        label: &'static str,
        short: &'static str,
        get: fn(&ShoreStyle) -> f64,
        set: fn(&mut ShoreStyle, f64),
        max: f64,
    ) -> Self {
        Self {
            unit: "",
            step: 1.0,
            decimals: 0,
            ..Self::length(label, short, get, set, max)
        }
    }

    /// A fraction from 0 to 1, shown as a percentage.
    fn percent(
        label: &'static str,
        short: &'static str,
        get: fn(&ShoreStyle) -> f64,
        set: fn(&mut ShoreStyle, f64),
    ) -> Self {
        Self {
            scale: 100.0,
            unit: "%",
            max: 100.0,
            step: 1.0,
            decimals: 0,
            ..Self::length(label, short, get, set, 1.0)
        }
    }

    /// The alpha of a color (0 to 255), shown as an opacity percentage.
    fn opacity(
        label: &'static str,
        get: fn(&ShoreStyle) -> f64,
        set: fn(&mut ShoreStyle, f64),
    ) -> Self {
        Self {
            scale: 100.0 / 255.0,
            ..Self::percent(label, "Opacity", get, set)
        }
    }

    fn min(self, min: f64) -> Self {
        Self { min, ..self }
    }
}

/// An alpha from a value the opacity field gave.
fn alpha(value: f64) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

/// A color in a Shore style: its accessible name and how it is read and written.
struct ColorField {
    label: &'static str,
    get: fn(&ShoreStyle) -> Color,
    set: fn(&mut ShoreStyle, Color),
}

/// One group of the Shore fields, a section with a reset of its own: its rows of numbers, then its color with the opacity. The first
/// number is the one that turns the group off at 0.
struct Group {
    name: &'static str,
    rows: Vec<(Number, Option<Number>)>,
    color: ColorField,
    opacity: Number,
    /// What the first number becomes when the group is turned on with nothing better to take
    /// it from.
    on: f64,
    /// Whether two styles have the same values in this group.
    same: fn(&ShoreStyle, &ShoreStyle) -> bool,
    /// Copies this group's values from the second style into the first.
    restore: fn(&mut ShoreStyle, &ShoreStyle),
}

/// The groups of the Shore fields that `kind` draws, in order. Lakes draw no water lines or wave
/// marks (ADR 0016), so their Details leave those out (#700); they do draw an outer glow, the
/// shadow on the land around them (#947). Rivers share the Lakes' Shore kind but draw no glow,
/// so `glow` is false when every style edited is a River's.
fn groups(kind: ShoreKind, glow: bool) -> Vec<Group> {
    let mut groups = vec![outline(), ripples(), inner_shade()];
    if glow || kind == ShoreKind::Landmass {
        groups.push(outer_glow());
    }
    if kind == ShoreKind::Landmass {
        groups.extend([water_lines(), wave_marks()]);
    }
    groups
}

fn outline() -> Group {
    Group {
        name: "Outline",
        rows: vec![(
            Number::length(
                "Outline width",
                "W",
                |s| s.outline.width,
                |s, v| s.outline.width = v,
                100.0,
            ),
            None,
        )],
        color: ColorField {
            label: "Outline color",
            get: |s| s.outline.color,
            set: |s, c| s.outline.color = c,
        },
        opacity: Number::opacity(
            "Outline opacity",
            |s| f64::from(s.outline.color.a),
            |s, v| s.outline.color.a = alpha(v),
        ),
        on: 1.5,
        same: |a, b| a.outline == b.outline,
        restore: |s, p| s.outline = p.outline.clone(),
    }
}

fn ripples() -> Group {
    Group {
        name: "Ripples",
        rows: vec![
            (
                Number::whole(
                    "Ripple count",
                    "Count",
                    |s| f64::from(s.ripples.count),
                    |s, v| s.ripples.count = v as u32,
                    f64::from(MAX_RIPPLES),
                ),
                Some(Number::length(
                    "Ripple spacing",
                    "Gap",
                    |s| s.ripples.spacing,
                    |s, v| s.ripples.spacing = v,
                    500.0,
                )),
            ),
            (
                Number::length(
                    "Ripple line width",
                    "W",
                    |s| s.ripples.width,
                    |s, v| s.ripples.width = v,
                    50.0,
                ),
                Some(Number {
                    unit: "",
                    step: 0.01,
                    decimals: 2,
                    ..Number::length(
                        "Ripple fade",
                        "Fade",
                        |s| s.ripples.fade,
                        |s, v| s.ripples.fade = v,
                        1.0,
                    )
                }),
            ),
        ],
        color: ColorField {
            label: "Ripple line color",
            get: |s| s.ripples.color,
            set: |s, c| s.ripples.color = c,
        },
        opacity: Number::opacity(
            "Ripple line opacity",
            |s| f64::from(s.ripples.color.a),
            |s, v| s.ripples.color.a = alpha(v),
        ),
        on: 3.0,
        same: |a, b| a.ripples == b.ripples,
        restore: |s, p| s.ripples = p.ripples.clone(),
    }
}

fn inner_shade() -> Group {
    Group {
        name: "Inner shade",
        rows: vec![
            (
                Number::length(
                    "Shade width",
                    "W",
                    |s| s.shading.width,
                    |s, v| s.shading.width = v,
                    500.0,
                ),
                Some(Number::percent(
                    "Shade falloff",
                    "Falloff",
                    |s| s.shading.falloff,
                    |s, v| s.shading.falloff = v,
                )),
            ),
            (
                Number::whole(
                    "Shade bands",
                    "Bands",
                    |s| f64::from(s.shading.bands),
                    |s, v| s.shading.bands = v as u32,
                    f64::from(MAX_SHADING_BANDS),
                ),
                None,
            ),
        ],
        color: ColorField {
            label: "Shade color",
            get: |s| s.shading.color,
            set: |s, c| s.shading.color = c,
        },
        opacity: Number::opacity(
            "Shade opacity",
            |s| f64::from(s.shading.color.a),
            |s, v| s.shading.color.a = alpha(v),
        ),
        on: 18.0,
        same: |a, b| a.shading == b.shading,
        restore: |s, p| s.shading = p.shading.clone(),
    }
}

fn outer_glow() -> Group {
    Group {
        name: "Outer glow",
        rows: vec![(
            Number::length(
                "Glow width",
                "W",
                |s| s.glow.width,
                |s, v| s.glow.width = v,
                MAX_REACH,
            ),
            Some(Number::percent(
                "Glow falloff",
                "Falloff",
                |s| s.glow.falloff,
                |s, v| s.glow.falloff = v,
            )),
        )],
        color: ColorField {
            label: "Glow color",
            get: |s| s.glow.color,
            set: |s, c| s.glow.color = c,
        },
        opacity: Number::opacity(
            "Glow opacity",
            |s| f64::from(s.glow.color.a),
            |s, v| s.glow.color.a = alpha(v),
        ),
        on: 26.0,
        same: |a, b| a.glow == b.glow,
        restore: |s, p| s.glow = p.glow,
    }
}

fn water_lines() -> Group {
    Group {
        name: "Water lines",
        rows: vec![
            (
                Number::length(
                    "Water line length",
                    "Length",
                    |s| s.lines.length,
                    |s, v| s.lines.length = v,
                    MAX_REACH,
                ),
                Some(
                    Number::length(
                        "Water line spacing",
                        "Gap",
                        |s| s.lines.spacing,
                        |s, v| s.lines.spacing = v,
                        MAX_REACH,
                    )
                    .min(MIN_LINE_SPACING),
                ),
            ),
            (
                Number::length(
                    "Water line width",
                    "W",
                    |s| s.lines.width,
                    |s, v| s.lines.width = v,
                    50.0,
                ),
                Some(Number::percent(
                    "Water line taper",
                    "Taper",
                    |s| s.lines.taper,
                    |s, v| s.lines.taper = v,
                )),
            ),
            (
                Number::percent(
                    "Water line variation",
                    "Vary",
                    |s| s.lines.variation,
                    |s, v| s.lines.variation = v,
                ),
                Some(Number::percent(
                    "Water line length spread",
                    "Spread",
                    |s| s.lines.length_spread,
                    |s, v| s.lines.length_spread = v,
                )),
            ),
            (
                Number::length(
                    "Water line hug",
                    "Hug",
                    |s| s.lines.hug,
                    |s, v| s.lines.hug = v,
                    MAX_REACH,
                ),
                Some(Number::percent(
                    "Water line wobble",
                    "Wobble",
                    |s| s.lines.wobble,
                    |s, v| s.lines.wobble = v,
                )),
            ),
            (
                Number::whole(
                    "Water line seed",
                    "Seed",
                    |s| f64::from(s.lines.seed),
                    |s, v| s.lines.seed = v as u32,
                    f64::from(u32::MAX),
                ),
                None,
            ),
        ],
        color: ColorField {
            label: "Water line color",
            get: |s| s.lines.color,
            set: |s, c| s.lines.color = c,
        },
        opacity: Number::opacity(
            "Water line opacity",
            |s| f64::from(s.lines.color.a),
            |s, v| s.lines.color.a = alpha(v),
        ),
        on: 36.0,
        same: |a, b| a.lines == b.lines,
        restore: |s, p| s.lines = p.lines,
    }
}

fn wave_marks() -> Group {
    Group {
        name: "Wave marks",
        rows: vec![
            (
                Number {
                    unit: "",
                    ..Number::length(
                        "Wave mark density",
                        "Density",
                        |s| s.waves.density,
                        |s, v| s.waves.density = v,
                        MAX_WAVE_DENSITY,
                    )
                },
                Some(
                    Number::length(
                        "Wave mark size",
                        "Size",
                        |s| s.waves.size,
                        |s, v| s.waves.size = v,
                        MAX_WAVE_SIZE,
                    )
                    .min(1.0),
                ),
            ),
            (
                Number::whole(
                    "Wave mark seed",
                    "Seed",
                    |s| f64::from(s.waves.seed),
                    |s, v| s.waves.seed = v as u32,
                    f64::from(u32::MAX),
                ),
                None,
            ),
        ],
        color: ColorField {
            label: "Wave mark color",
            get: |s| s.waves.color,
            set: |s, c| s.waves.color = c,
        },
        opacity: Number::opacity(
            "Wave mark opacity",
            |s| f64::from(s.waves.color.a),
            |s, v| s.waves.color.a = alpha(v),
        ),
        on: 2.0,
        same: |a, b| a.waves == b.waves,
        restore: |s, p| s.waves = p.waves,
    }
}

impl PropertiesPanel {
    /// The Shore style section of a Landmass or Lake (or the "new Landmass" settings): its own
    /// settings, or the Map default. On the Shore tab it sits under a plain "Style" heading: the
    /// tab already says it is the shore (docs/design/design-system.md, A tab's page).
    pub(super) fn object_shore(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        ids: &[starscript_core::Id],
        frame: Frame,
    ) {
        let mut shored = Vec::new();
        let mut shore_kind = ShoreKind::Landmass;
        let mut members = Vec::new();
        let mut defaults = Vec::new();
        let mut any_own = false;
        let mut glow = false;
        for &id in ids {
            let (kind, own, river) = match editor.map().node(id) {
                Some(Node::Object(object)) => {
                    let Some(kind) = object.kind.shore_kind() else {
                        continue;
                    };
                    let river = matches!(object.kind, ObjectKind::River(_));
                    (kind, object.kind.shore().cloned(), river)
                }
                _ => match super::object_style::draft(editor, id) {
                    Some(draft) => (
                        draft.kind().shore_kind(),
                        draft.shore.clone(),
                        draft.kind() == crate::editor::DraftKind::River,
                    ),
                    None => continue,
                },
            };
            if shored.is_empty() {
                shore_kind = kind;
            }
            shored.push(id);
            glow |= !river;
            let default = editor.map().defaults().shore_for(kind).clone();
            members.push(match own {
                Some(own) => {
                    any_own = true;
                    own
                }
                None => default.clone(),
            });
            defaults.push(default);
        }
        if shored.is_empty() {
            return;
        }
        let set = |i: usize, shore| Command::SetShore {
            ids: vec![shored[i]],
            shore: Some(shore),
        };
        let clear = |i: usize| Command::SetShore {
            ids: vec![shored[i]],
            shore: None,
        };
        let group = Inherit {
            members: &members,
            provenance: prop_widgets::Provenance::Plain,
            label: "Change Shore Style",
            set: &set,
            reset: None,
            defaults: Some(Defaults {
                values: &defaults,
                clear: &clear,
            }),
        };
        let header = SectionHeader {
            kind: "shore",
            title: "Shore style",
            badge: any_own.then_some("overridden"),
            action: None,
        };
        let mut body = |ui: &mut egui::Ui| {
            ui.push_id(("shore", &shored), |ui| {
                let customize = object_shore_customize();
                let title = (frame == Frame::Tab).then_some("Style");
                self.shore_fields(ui, editor, shore_kind, glow, &group, (customize, title));
            });
        };
        match frame {
            Frame::Section => {
                prop_widgets::section(ui, header, body);
            }
            Frame::Tab => body(ui),
        }
    }

    /// The preset row, then the "Customize <preset>" row and, while it is open, the groups
    /// (docs/design/presets.md). The pencil marks the preset the styles came from while any of
    /// them differs from it; the Customize row's reset puts every member back to it, and each
    /// group's reset only that group. On the Map panel (issues 927 and 940) and the Shore tab
    /// of a Landmass or Lake the rows sit under the plain heading `title`; a multi-selection
    /// has a "Preset" caption above them instead. The Customize row names the preset, or with
    /// none matched the first one offered for `kind` (issue 1004).
    /// The row remembered under `id` says whether the groups show, and clicking the preset
    /// already chosen opens or closes them too. `glow` says whether the styles draw an outer
    /// glow (see [`groups`]).
    pub(super) fn shore_fields(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        kind: ShoreKind,
        glow: bool,
        group: &Inherit<'_, ShoreStyle>,
        (id, title): (egui::Id, Option<&str>),
    ) {
        let bases: Vec<Option<&'static str>> =
            group.members.iter().map(|s| came_from(kind, s)).collect();
        let presets: Vec<Option<ShoreStyle>> = bases
            .iter()
            .map(|name| name.and_then(|name| ShoreStyle::picked(kind, name)))
            .collect();
        let mixed = bases.windows(2).any(|pair| pair[0] != pair[1]);
        let name = if mixed { None } else { bases[0] };
        let modified = name.is_some()
            && group
                .members
                .iter()
                .zip(&presets)
                .any(|(s, p)| p.as_ref().is_some_and(|p| !p.same_look(s)));
        let sample = ShoreSample::of(editor.map());
        let marked = shore_presets::Marked {
            name,
            modified,
            caption: title.is_none(),
            mixed,
        };
        let mut clicked = None;
        let mut body = |ui: &mut egui::Ui| {
            clicked = shore_presets::preset_row(ui, kind, &sample, &marked);
            let row =
                prop_widgets::customize_row(ui, id, customize_name(kind, name, mixed), modified);
            if row.reset {
                clicked = Some(PresetClick::Reset);
            }
            if row.open {
                let preset = name.unwrap_or("its preset");
                for each in groups(kind, glow) {
                    self.shore_group(ui, editor, kind, group, &each, (&presets, preset));
                }
            }
        };
        match title {
            Some(title) => prop_widgets::plain_section(ui, title, body),
            None => body(ui),
        }
        match clicked {
            Some(PresetClick::Picked(picked)) if Some(picked) == name => {
                prop_widgets::toggle_disclosure(ui, id);
            }
            Some(PresetClick::Picked(picked)) => {
                if let Some(style) = ShoreStyle::picked(kind, picked) {
                    self.live
                        .apply_all(editor, Edit::instant(), group.label, || {
                            group.commands(|s| *s = style.clone())
                        });
                }
            }
            Some(PresetClick::Reset) => {
                self.back_to_presets(editor, group, &presets, |s, p| *s = p.clone());
            }
            None => {}
        }
    }

    /// Gives each member that differs from its preset (`presets`, one per member) the
    /// preset's values as `restore` copies them, as one Undo step.
    fn back_to_presets(
        &mut self,
        editor: &mut Editor,
        group: &Inherit<'_, ShoreStyle>,
        presets: &[Option<ShoreStyle>],
        restore: impl Fn(&mut ShoreStyle, &ShoreStyle),
    ) {
        let commands = group
            .members
            .iter()
            .zip(presets)
            .enumerate()
            .filter_map(|(i, (member, preset))| {
                let mut next = member.clone();
                restore(&mut next, preset.as_ref()?);
                (next != *member).then(|| (group.set)(i, next))
            })
            .collect();
        self.live
            .apply_all(editor, Edit::instant(), group.label, || commands);
    }

    /// One group: the box that turns it on or off and, while on, its fields.
    fn shore_group(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        kind: ShoreKind,
        group: &Inherit<'_, ShoreStyle>,
        each: &Group,
        (presets, preset): (&[Option<ShoreStyle>], &str),
    ) {
        let switch = &each.rows[0].0;
        let was_on = (switch.get)(group.current()) > 0.0;
        let mut on = was_on;
        ui.add_space(theme::SPACING[2]);
        let palette = theme::palette(ui.ctx());
        let name = egui::RichText::new(each.name)
            .size(theme::CAPTION)
            .color(palette.text_secondary);
        let differs = group
            .members
            .iter()
            .zip(presets)
            .any(|(s, p)| p.as_ref().is_some_and(|p| !(each.same)(s, p)));
        let (toggled, reset) =
            prop_widgets::section_heading(ui, each.name, preset, differs, |ui| {
                ui.checkbox(&mut on, name).changed()
            });
        if reset {
            self.back_to_presets(editor, group, presets, each.restore);
            return;
        }
        if toggled {
            let value = if on {
                on_value(kind, group, switch, each.on)
            } else {
                0.0
            };
            self.live
                .apply_all(editor, Edit::instant(), group.label, || {
                    group.commands(|s| (switch.set)(s, value))
                });
        }
        if !was_on {
            return;
        }
        ui.add_space(theme::SPACING[1]);
        for (left, right) in &each.rows {
            let (a, b) = prop_widgets::pair(
                ui,
                |ui| number_field(ui, group, left),
                |ui| right.as_ref().map(|n| number_field(ui, group, n)),
            );
            self.apply_number(editor, group, left, a);
            if let (Some(n), Some(b)) = (right, b) {
                self.apply_number(editor, group, n, b);
            }
        }
        let ((color_edit, color), opacity) = prop_widgets::pair(
            ui,
            |ui| {
                let shown = (each.color.get)(group.current());
                let mut value = Some(shown);
                let provenance = group.provenance_of(each.color.get);
                let edit = prop_widgets::swatch_beside_opacity(
                    ui,
                    each.color.label,
                    &mut value,
                    provenance,
                )
                .edit;
                (edit, value.unwrap_or(shown))
            },
            |ui| number_field(ui, group, &each.opacity),
        );
        let field = &each.color;
        if color_edit.reset {
            self.reset_shore(editor, group, |s, d| (field.set)(s, (field.get)(d)));
        } else {
            self.live.apply_all(editor, color_edit, group.label, || {
                group.commands(|s| (field.set)(s, color))
            });
        }
        self.apply_number(editor, group, &each.opacity, opacity);
    }

    /// Writes what a number field did: its value on every member, or with its reset arrow,
    /// the default's value.
    fn apply_number(
        &mut self,
        editor: &mut Editor,
        group: &Inherit<'_, ShoreStyle>,
        number: &Number,
        (edit, shown): (Edit, f64),
    ) {
        if edit.reset {
            self.reset_shore(editor, group, |s, d| (number.set)(s, (number.get)(d)));
            return;
        }
        let value = shown / number.scale;
        self.live.apply_all(editor, edit, group.label, || {
            group.commands(|s| (number.set)(s, value))
        });
    }

    /// Gives one field of each member its default's value, as one Undo step. A member left
    /// drawing the same as its default follows the default again.
    fn reset_shore(
        &mut self,
        editor: &mut Editor,
        group: &Inherit<'_, ShoreStyle>,
        copy: impl Fn(&mut ShoreStyle, &ShoreStyle),
    ) {
        let Some(defaults) = &group.defaults else {
            return;
        };
        let commands = group
            .members
            .iter()
            .zip(defaults.values)
            .enumerate()
            .filter_map(|(i, (member, default))| {
                let mut next = member.clone();
                copy(&mut next, default);
                if next == *member {
                    None
                } else if next.same_look(default) {
                    Some((defaults.clear)(i))
                } else {
                    Some((group.set)(i, next))
                }
            })
            .collect();
        self.live
            .apply_all(editor, Edit::instant(), group.label, || commands);
    }
}

/// A number's field in a half-width column, with its short name in the box. Returns what it
/// did and the value it shows.
fn number_field(
    ui: &mut egui::Ui,
    group: &Inherit<'_, ShoreStyle>,
    number: &Number,
) -> (Edit, f64) {
    let mut shown = (number.get)(group.current()) * number.scale;
    let spec = ScrubSpec::new(number.label)
        .prefix(number.short)
        .unit(number.unit)
        .range(number.min * number.scale, number.max)
        .step(number.step)
        .decimals(number.decimals)
        .provenance(group.provenance_of(number.get))
        .mixed(group.mixed(number.get));
    (prop_widgets::scrub_field(ui, &mut shown, &spec), shown)
}

/// What a group's first number becomes when it is turned on: the value in the preset last
/// picked, else the default's, else the first preset's that has it on, else `fallback`.
fn on_value(
    kind: ShoreKind,
    group: &Inherit<'_, ShoreStyle>,
    number: &Number,
    fallback: f64,
) -> f64 {
    let picked = group
        .current()
        .preset
        .as_deref()
        .and_then(|name| ShoreStyle::picked(kind, name));
    let default = group
        .defaults
        .as_ref()
        .and_then(|d| d.values.first())
        .cloned();
    let presets = ShoreStyle::presets(kind)
        .into_iter()
        .chain(ShoreStyle::presets(ShoreKind::Landmass))
        .map(|(_, style)| style);
    picked
        .into_iter()
        .chain(default)
        .chain(presets)
        .map(|style| (number.get)(&style))
        .find(|&value| value > 0.0)
        .unwrap_or(fallback)
}

/// Where the Landmass and Lake panels remember whether their Shore "Customize <preset>" row
/// is open: one place for every Landmass and Lake, for the session.
pub(super) fn object_shore_customize() -> egui::Id {
    egui::Id::unique("object shore customize")
}

/// The preset `style` came from, if it is one still offered for `kind`: the preset last
/// picked, or for a style that never had one, the preset it looks like, as a new Map's Lake
/// shore does.
/// The preset the "Customize <preset>" row names: the one the styles came from, else, when
/// they match none (a template's own Lake shore), the first offered for `kind`, so the row
/// still names a preset (issue 1004). Members from different presets give "shore".
fn customize_name(kind: ShoreKind, name: Option<&'static str>, mixed: bool) -> &'static str {
    let first = || ShoreStyle::presets(kind).first().map(|(name, _)| *name);
    name.or_else(|| (!mixed).then(first).flatten())
        .unwrap_or("shore")
}

fn came_from(kind: ShoreKind, style: &ShoreStyle) -> Option<&'static str> {
    let mut offered = ShoreStyle::presets(kind).into_iter().map(|(name, _)| name);
    match style.last_preset(kind) {
        Some(last) => offered.find(|&name| name == last),
        None => style.preset_name(kind),
    }
}
