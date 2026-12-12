//! The Shore style fields, for Landmasses and Lakes and for the Map defaults (issue 651): the
//! preset row, then behind the "Customize <preset>" row the groups (docs/design/presets.md).
//! Fields sit two to a row with short names in their boxes,
//! and each color has its opacity beside it. A group that is off (its width, count, length or
//! density is 0) shrinks to one line with a box to turn it on. On a Landmass or Lake, only the
//! fields that override the Map default show it, with a reset arrow; the others show nothing.

mod group_fields;
mod specs;

use eframe::egui;
use starscript_core::{Command, Node, ObjectKind, ShoreKind, ShoreStyle};

use super::object_style::Frame;
use super::shore_presets::{self, PresetClick};
use super::{Defaults, Inherit, PropertiesPanel};
use crate::editor::Editor;
use crate::prop_widgets::{self, Edit, SectionHeader};
use specs::groups;
use starscript_render::ShoreSample;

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
