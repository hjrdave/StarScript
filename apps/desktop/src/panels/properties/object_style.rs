//! The Fill style and Roughness sections, for Landmasses and Lakes and for the Map defaults.
//! The Shore style is in `shore`.

use eframe::egui;
use starscript_core::{
    Color, Command, FillStyle, Id, MAX_MOTTLE_SCALE, MIN_MOTTLE_SCALE, Mottle, Node, ObjectKind,
    Roughness,
};

use super::fill_thumbnails;
use super::roughness_presets::RoughnessRow;
use super::{Inherit, PropertiesPanel};
use crate::editor::{Editor, NewObject};
use crate::icons::{self, Icon};
use crate::prop_widgets::{self, Edit, Provenance, ScrubSpec, SectionHeader};

/// What the Fill style fields change: one Landmass's override, or the Map-wide default.
#[derive(Clone, Copy)]
pub(super) enum FillTarget {
    /// A Landmass's own Fill style, or the "new Landmass" settings' when `id` is their draft.
    Landmass(Id),
    /// The Fill style of every Landmass without its own.
    MapDefault,
}

impl FillTarget {
    /// The Command that sets `style` on this target.
    fn set(self, style: FillStyle) -> Command {
        match self {
            FillTarget::Landmass(id) => Command::SetFillStyle {
                ids: vec![id],
                style: Some(style),
            },
            FillTarget::MapDefault => Command::SetDefaultFillStyle { style },
        }
    }

    /// The fill color the thumbnails are drawn in: the Landmass's own (or the "new Landmass"
    /// settings'), or the Map default.
    fn land(self, editor: &Editor) -> Color {
        let default = editor.map().defaults().land_fill;
        match self {
            FillTarget::Landmass(id) => match editor.map().node(id) {
                Some(Node::Object(o)) => o.kind.fill().unwrap_or(default),
                _ => draft(editor, id).and_then(|d| d.fill).unwrap_or(default),
            },
            FillTarget::MapDefault => default,
        }
    }
}

/// The session's settings for a new Landmass, Lake or River when `id` is that draft's id,
/// which is never on the Map: what the Land and Water Brushes show while nothing of their kind
/// is selected.
pub(super) fn draft(editor: &Editor, id: Id) -> Option<&NewObject> {
    editor.draft(id)
}

/// How a group of settings is framed: as a section of its own, or on a tab of the Landmass
/// and Lake panels.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Frame {
    /// A section with its heading and the "overridden" badge (a multi-selection).
    Section,
    /// On the Shore tab: Roughness and Shore style as preset rows, each under a divider
    /// heading.
    Tab,
}

/// Where a Landmass's Fill tab remembers whether its "Customize <finish>" row is open: one
/// place for every Landmass, for the session.
pub(super) fn object_fill_customize() -> egui::Id {
    egui::Id::unique("object fill customize")
}

/// Where the Landmass and Lake panels remember whether their Roughness "Customize <preset>"
/// row is open: one place for every Landmass and Lake, for the session.
pub(super) fn object_roughness_customize() -> egui::Id {
    egui::Id::unique("object roughness customize")
}

impl PropertiesPanel {
    /// Applies what a field did. A reset goes back to the default; anything else is an edit of
    /// `value`, one Undo step per scrub.
    fn edit<T: Clone>(
        &mut self,
        editor: &mut Editor,
        edit: Edit,
        group: &Inherit<'_, T>,
        apply: impl Fn(&mut T),
    ) {
        if edit.reset {
            if let Some(reset) = group.reset.clone() {
                prop_widgets::run_or_draft(editor, reset);
            }
            return;
        }
        self.live
            .apply_all(editor, edit, group.label, || group.commands(apply));
    }

    /// How a Landmass's fill is drawn: a row of Flat and Aged thumbnails, then the
    /// "Customize <finish>" row and, while it is open (as the row remembered under `customize`
    /// says), the fill's Color when `color` gives one (the Landmass, its fill and where that
    /// comes from), then the mottle's settings when it is Aged. Picking a finish replaces the style with
    /// that finish at its defaults, clearing any texture from before issue 915, and clicking
    /// the finish already chosen opens or closes the settings. Once they no longer match the
    /// finish, its thumbnail has the pencil and the Customize row a reset that puts the finish
    /// back (docs/design/presets.md); the settings have no groups, so there are no section
    /// resets. Each scrub of a value is one Undo step. A Landmass with an override of its own
    /// also gets a button that returns it to the Map default.
    pub(super) fn fill_style(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        target: FillTarget,
        style: FillStyle,
        (customize, color): (egui::Id, Option<(Id, Color, Provenance)>),
    ) {
        if let FillTarget::Landmass(id) = target {
            let own = match draft(editor, id) {
                Some(draft) => draft.fill_style.is_some(),
                None => matches!(
                    editor.map().node(id),
                    Some(Node::Object(o)) if o.kind.fill_style().is_some()
                ),
            };
            if own && ui.button("Use Map default").clicked() {
                let clear = Command::SetFillStyle {
                    ids: vec![id],
                    style: None,
                };
                self.live
                    .apply(editor, Edit::instant(), "Change Fill Style", || clear);
            }
        }
        let land = target.land(editor);
        let current = fill_thumbnails::finish_of(&style);
        let modified = fill_thumbnails::fill_modified(&style);
        // A Landmass's Fill tab heads the row "Finish"; the Map panel's has only "Landmass".
        let captioned = !matches!(target, FillTarget::Landmass(_));
        match fill_thumbnails::finish_row(ui, current, land, modified, captioned) {
            Some(finish) if finish != current => {
                let next = fill_thumbnails::finish_sample(finish);
                self.live
                    .apply(editor, Edit::instant(), "Change Fill Style", || {
                        target.set(next)
                    });
            }
            Some(_) => prop_widgets::toggle_disclosure(ui, customize),
            None => {}
        }
        let row = prop_widgets::customize_row(
            ui,
            customize,
            fill_thumbnails::FINISHES[current],
            modified,
        );
        if row.reset {
            let next = fill_thumbnails::finish_sample(current);
            self.live
                .apply(editor, Edit::instant(), "Change Fill Style", || {
                    target.set(next)
                });
            return;
        }
        if !row.open {
            return;
        }
        if let Some((id, fill, provenance)) = color {
            self.fill(ui, editor, id, fill, provenance);
        }
        match style.mottle {
            Some(mottle) => self.mottle_fields(ui, editor, target, style, mottle),
            None if color.is_none() => super::caption(ui, "A flat fill has no settings."),
            None => {}
        }
    }

    /// Color, scale, contrast, seed and cloudiness of the mottle of `style`.
    fn mottle_fields(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        target: FillTarget,
        style: FillStyle,
        mottle: Mottle,
    ) {
        let with = |mottle: Mottle| {
            target.set(FillStyle {
                mottle: Some(mottle),
                ..style.clone()
            })
        };
        // The patch color; its popover changes it live, as the fill's does.
        let mut color = Some(mottle.color);
        let response =
            prop_widgets::swatch(ui, "Mottle color", &mut color, false, Provenance::Plain);
        let color = color.unwrap_or(mottle.color);
        self.live.apply(editor, response.edit, "Change Mottle", || {
            with(Mottle { color, ..mottle })
        });
        // Scale and contrast, the contrast as a percentage.
        let (mut scale, mut contrast) = (mottle.scale, mottle.contrast * 100.0);
        let (scale_edit, contrast_edit) = prop_widgets::pair(
            ui,
            |ui| {
                prop_widgets::scrub_field(
                    ui,
                    &mut scale,
                    &ScrubSpec::new("Mottle scale")
                        .prefix("Scale")
                        .unit(" u")
                        .range(MIN_MOTTLE_SCALE, MAX_MOTTLE_SCALE)
                        .logarithmic()
                        .step(5.0)
                        .decimals(0),
                )
            },
            |ui| {
                prop_widgets::scrub_field(
                    ui,
                    &mut contrast,
                    &ScrubSpec::new("Mottle contrast")
                        .prefix("Contrast")
                        .unit("%")
                        .range(0.0, 100.0)
                        .step(1.0)
                        .decimals(0),
                )
            },
        );
        self.live.apply(editor, scale_edit, "Change Mottle", || {
            with(Mottle { scale, ..mottle })
        });
        self.live.apply(editor, contrast_edit, "Change Mottle", || {
            with(Mottle {
                contrast: contrast / 100.0,
                ..mottle
            })
        });
        // The seed is the same kind of field, half the row wide, with the dice beside it.
        let mut seed = f64::from(mottle.seed);
        let (seed_edit, reroll) = prop_widgets::pair(
            ui,
            |ui| {
                prop_widgets::scrub_field(
                    ui,
                    &mut seed,
                    &ScrubSpec::new("Mottle seed")
                        .prefix("Seed")
                        .range(0.0, f64::from(u32::MAX)),
                )
            },
            |ui| {
                ui.horizontal(|ui| icons::icon_button(ui, Icon::ReRoll, "Re-roll mottle").clicked())
                    .inner
            },
        );
        let seed = seed as u32;
        self.live.apply(editor, seed_edit, "Change Mottle", || {
            with(Mottle { seed, ..mottle })
        });
        if reroll {
            let seed = Id::new().as_uuid().as_u128() as u32;
            self.live
                .apply(editor, Edit::instant(), "Change Mottle", || {
                    with(Mottle { seed, ..mottle })
                });
        }
        // Soft clouds instead of patches (issue 921).
        let mut cloudy = mottle.cloudy;
        if prop_widgets::checkbox_row(ui, "Cloudy", &mut cloudy) {
            self.live
                .apply(editor, Edit::instant(), "Change Mottle", || {
                    with(Mottle { cloudy, ..mottle })
                });
        }
    }

    /// The Roughness section of a Landmass or Lake (or the "new Landmass" settings): its own
    /// settings, or the Map default. On a tab it is the preset row, as in the Map panel.
    /// Rivers have none, so a selection with one shows none.
    pub(super) fn object_roughness(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        ids: &[Id],
        frame: Frame,
    ) {
        let river = |id: Id| {
            matches!(editor.map().node(id), Some(Node::Object(o)) if matches!(o.kind, ObjectKind::River(_)))
                || draft(editor, id).is_some_and(|d| d.kind() == crate::editor::DraftKind::River)
        };
        if ids.iter().any(|&id| river(id)) {
            return;
        }
        let ids: Vec<Id> = ids
            .iter()
            .copied()
            .filter(|&id| {
                matches!(editor.map().node(id), Some(Node::Object(o)) if o.kind.geometry().is_some())
                    || draft(editor, id).is_some()
            })
            .collect();
        if ids.is_empty() {
            return;
        }
        let default = editor.map().defaults().roughness.clone();
        let mut any_own = false;
        let members: Vec<Roughness> = ids
            .iter()
            .map(|&id| {
                let own = match editor.map().node(id) {
                    Some(Node::Object(o)) => o.kind.roughness().cloned(),
                    _ => draft(editor, id).and_then(|d| d.roughness.clone()),
                };
                own.map_or_else(
                    || default.clone(),
                    |own| {
                        any_own = true;
                        own
                    },
                )
            })
            .collect();
        let provenance = if any_own {
            Provenance::Overridden
        } else {
            Provenance::Inherited
        };
        let set = |i: usize, roughness| Command::SetRoughness {
            ids: vec![ids[i]],
            roughness: Some(roughness),
        };
        let group = Inherit {
            members: &members,
            provenance,
            label: "Change Roughness",
            set: &set,
            reset: any_own.then(|| Command::SetRoughness {
                ids: ids.clone(),
                roughness: None,
            }),
            defaults: None,
        };
        match frame {
            Frame::Section => {
                let header = SectionHeader {
                    kind: "roughness",
                    title: "Roughness",
                    badge: any_own.then_some("overridden"),
                    action: None,
                };
                prop_widgets::section(ui, header, |ui| {
                    ui.push_id(("roughness", &ids), |ui| {
                        self.roughness_fields(ui, editor, &group);
                    });
                });
            }
            Frame::Tab => {
                let apply = |roughness| Command::SetRoughness {
                    ids: ids.clone(),
                    roughness: Some(roughness),
                };
                let row = RoughnessRow {
                    group,
                    // Each Landmass, Lake and the "new Landmass" draft remembers its own preset.
                    base_id: egui::Id::unique(("object roughness base", &ids)),
                    customize: object_roughness_customize(),
                    apply: &apply,
                    heading: prop_widgets::Heading::Plain,
                };
                self.roughness_row(ui, editor, &row, ("roughness", &ids));
            }
        }
    }

    /// Amount, scale and seed, and a button that picks a new seed.
    pub(super) fn roughness_fields(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        group: &Inherit<'_, Roughness>,
    ) {
        let provenance = group.provenance;
        let mut next = group.current().clone();
        let spec = |label| ScrubSpec::new(label).provenance(provenance);
        let (amount_edit, scale_edit) = prop_widgets::pair(
            ui,
            |ui| {
                prop_widgets::scrub_field(
                    ui,
                    &mut next.amount,
                    &spec("Amount")
                        .prefix("Amount")
                        .unit(" u")
                        .range(0.0, 1000.0)
                        .step(0.5)
                        .decimals(1)
                        .mixed(group.mixed(|r| r.amount)),
                )
            },
            |ui| {
                prop_widgets::scrub_field(
                    ui,
                    &mut next.scale,
                    &spec("Scale")
                        .prefix("Scale")
                        .unit(" u")
                        .range(0.5, 10_000.0)
                        .step(1.0)
                        .decimals(1)
                        .mixed(group.mixed(|r| r.scale)),
                )
            },
        );
        let (amount, scale) = (next.amount, next.scale);
        self.edit(editor, amount_edit, group, |r| r.amount = amount);
        self.edit(editor, scale_edit, group, |r| r.scale = scale);
        // The seed is the same kind of field, half the row wide, with the dice beside it.
        let mut seed = f64::from(next.seed);
        let (edit, reroll) = prop_widgets::pair(
            ui,
            |ui| {
                prop_widgets::scrub_field(
                    ui,
                    &mut seed,
                    &spec("Seed").prefix("Seed").range(0.0, f64::from(u32::MAX)),
                )
            },
            |ui| {
                ui.horizontal(|ui| icons::icon_button(ui, Icon::ReRoll, "Re-roll").clicked())
                    .inner
            },
        );
        let seed = seed as u32;
        self.edit(editor, edit, group, |r| r.seed = seed);
        if reroll {
            let seed = Id::new().as_uuid().as_u128() as u32;
            self.edit(editor, Edit::instant(), group, |r| r.seed = seed);
        }
    }
}
