//! The settings row above the list: Opacity, Hide, Lock, Pin and Show Bounds of what is
//! selected (or of the active Group when nothing is), Group or Object. A row that holds a mix
//! shows "Mixed" or the on state of all of them.
//! The same row is [`layer_actions`], which the Land Brush's Selected Layer section shares.

use starscript_core::{Command, Id, Node};

use super::*;
use crate::icons::Icon;
use crate::prop_widgets::{self, Handle, ScrubSpec, ToggleState};

/// What the row acts on: the selection, else the active Group.
fn targets(editor: &Editor) -> Vec<Id> {
    let map = editor.map();
    let picked: Vec<Id> = editor
        .selection()
        .iter()
        .copied()
        .filter(|&id| map.contains(id))
        .collect();
    if picked.is_empty() {
        editor
            .active_group()
            .filter(|&id| map.contains(id))
            .into_iter()
            .collect()
    } else {
        picked
    }
}

impl LayerTree {
    /// Draws the row and applies what the user did to it.
    pub(super) fn settings_row(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        show_bounds: &mut bool,
    ) {
        let palette = theme::palette(ui.ctx());
        let ids = targets(editor);
        let count = ids.len();
        ui.add_space(theme::SPACING[2]);
        layer_actions(ui, editor, &ids, show_bounds, &mut self.live, false, |ui| {
            if count > 1 {
                ui.label(
                    egui::RichText::new(format!("{count} selected")).color(palette.text_secondary),
                );
            }
        });
        ui.add_space(theme::SPACING[2]);
        theme::panel_rule(ui, ui.cursor().top());
    }
}

/// The width of the Opacity field in [`layer_actions`].
const OPACITY_WIDTH: f32 = 96.0;

/// The Layer actions of `ids`: Opacity, Hide, Lock, Pin and Show Bounds, 4 pt apart with no
/// divider (docs/design/design-system.md, Selected Layer). The Layers panel's settings row and
/// the Land Brush's Selected Layer section both draw it, so they act the same: every action
/// takes Groups and Objects, a lock from a Group above is left out, and a lock disables Pin. Each change is one Undo step; a drag on Opacity goes through `live`. With
/// `stretch` the four buttons share the row's width after Opacity; else they keep their size
/// and `trailing` follows them.
pub(crate) fn layer_actions(
    ui: &mut egui::Ui,
    editor: &mut Editor,
    ids: &[Id],
    show_bounds: &mut bool,
    live: &mut LiveEdit,
    stretch: bool,
    trailing: impl FnOnce(&mut egui::Ui),
) {
    let map = editor.map();
    let layers: Vec<Id> = ids.iter().copied().filter(|&id| map.contains(id)).collect();
    // A lock from a Group above cannot be changed on the node; it is left out.
    let writable: Vec<Id> = ids
        .iter()
        .copied()
        .filter(|&id| map.locked_ancestor(id).is_none())
        .collect();
    let opacities: Vec<f32> = layers.iter().filter_map(|&id| opacity(map, id)).collect();
    let hidden = ToggleState::of(
        layers.iter().filter(|&&id| !visible(map, id)).count(),
        layers.len(),
    );
    let locked = ToggleState::of(
        writable.iter().filter(|&&id| node_locked(map, id)).count(),
        writable.len(),
    );
    let pinned = ToggleState::of(
        writable.iter().filter(|&&id| pin_on(map, id)).count(),
        writable.len(),
    );
    let any_locked = writable.iter().any(|&id| node_locked(map, id));

    let mut percent = opacities.first().map_or(100.0, |&o| f64::from(o) * 100.0);
    let mixed = opacities
        .iter()
        .any(|&o| (o - opacities[0]).abs() > f32::EPSILON);
    let mut opacity_edit = Edit::default();
    let (mut hide_clicked, mut lock_clicked, mut pin_clicked) = (false, false, false);
    ui.horizontal(|ui| {
        let gap = theme::SPACING[1];
        ui.spacing_mut().item_spacing.x = gap;
        let button = if stretch {
            (ui.available_width() - OPACITY_WIDTH - 4.0 * gap) / 4.0
        } else {
            prop_widgets::ICON_BUTTON.x
        };
        ui.add_enabled_ui(!layers.is_empty(), |ui| {
            ui.allocate_ui(egui::vec2(OPACITY_WIDTH, metrics::FIELD[0]), |ui| {
                opacity_edit = prop_widgets::scrub_field(
                    ui,
                    &mut percent,
                    &ScrubSpec::new("Opacity")
                        .handle(Handle::Text("O"))
                        .unit("%")
                        .range(0.0, 100.0)
                        .mixed(mixed),
                );
            });
            // Mixed looks on but a click turns the state on for all, so it keeps the "on" name.
            hide_clicked = state_button(
                ui,
                hidden,
                [Icon::Visible, Icon::Hidden],
                ["Hide", "Show"],
                button,
            );
        });
        ui.add_enabled_ui(!writable.is_empty(), |ui| {
            lock_clicked = state_button(
                ui,
                locked,
                [Icon::Lock, Icon::LockFilled],
                ["Lock", "Unlock"],
                button,
            );
        });
        ui.add_enabled_ui(!writable.is_empty() && !any_locked, |ui| {
            pin_clicked = state_button(
                ui,
                pinned,
                [Icon::Pin, Icon::PinFilled],
                ["Pin to Canvas", "Unpin from Canvas"],
                button,
            );
        });
        ui.add_enabled_ui(!ids.is_empty(), |ui| {
            if prop_widgets::icon_toggle_wide(
                ui,
                Icon::ShowBounds,
                "Show bounds of the selected Layer",
                *show_bounds,
                button,
            ) {
                *show_bounds = !*show_bounds;
            }
        });
        trailing(ui);
    });

    // Opacity is a drag: live updates, one Undo step.
    let opacity = (percent / 100.0).clamp(0.0, 1.0) as f32;
    live.apply_all(editor, opacity_edit, "Change Opacity", || {
        layers
            .iter()
            .map(|&id| Command::SetOpacity { id, opacity })
            .collect()
    });
    // Unlike the menus' Hide, which takes Groups only, the row hides Objects too.
    if hide_clicked {
        let show = hidden == ToggleState::On;
        run_all(editor, Toggle::Hide.verb(show), &layers, |id| {
            Command::SetVisible { id, visible: show }
        });
    }
    if lock_clicked {
        apply_toggle(editor, ids, Toggle::Lock);
    }
    if pin_clicked {
        apply_toggle(editor, ids, Toggle::Pin);
    }
}

/// A flag the settings row and the right-click menu flip on several rows at once.
#[derive(Clone, Copy)]
pub(crate) enum Toggle {
    Hide,
    Lock,
    Pin,
}

/// Which of some rows a [`Toggle`] reaches, and whether they all have it on already.
pub(crate) struct ToggleTargets {
    /// The rows it changes: Hide takes Groups only; Lock and Pin skip a node locked from above.
    pub targets: Vec<Id>,
    /// Every target has it on (and there is at least one): the action turns it off.
    pub on: bool,
    /// Pin cannot change while any target is locked, as in the settings row.
    pub enabled: bool,
}

impl Toggle {
    /// The Undo label: "Hide", or "Show" when `on`; and so on.
    pub(crate) fn verb(self, on: bool) -> &'static str {
        match (self, on) {
            (Self::Hide, false) => "Hide",
            (Self::Hide, true) => "Show",
            (Self::Lock, false) => "Lock",
            (Self::Lock, true) => "Unlock",
            (Self::Pin, false) => "Pin to Canvas",
            (Self::Pin, true) => "Unpin from Canvas",
        }
    }

    /// A menu label: the verb, naming the count when there are several ("Hide 6 items",
    /// "Pin 6 items to Canvas").
    pub(super) fn menu_label(self, state: &ToggleTargets) -> String {
        let n = state.targets.len();
        if n < 2 {
            return self.verb(state.on).to_owned();
        }
        match (self, state.on) {
            (Self::Hide, false) => format!("Hide {n} items"),
            (Self::Hide, true) => format!("Show {n} items"),
            (Self::Lock, false) => format!("Lock {n} items"),
            (Self::Lock, true) => format!("Unlock {n} items"),
            (Self::Pin, false) => format!("Pin {n} items to Canvas"),
            (Self::Pin, true) => format!("Unpin {n} items from Canvas"),
        }
    }
}

/// What `toggle` would do to `ids`.
pub(crate) fn toggle_state(
    map: &starscript_core::Map,
    ids: &[Id],
    toggle: Toggle,
) -> ToggleTargets {
    let targets: Vec<Id> = match toggle {
        Toggle::Hide => ids
            .iter()
            .copied()
            .filter(|&id| map.node(id).is_some_and(Node::is_group))
            .collect(),
        Toggle::Lock | Toggle::Pin => ids
            .iter()
            .copied()
            .filter(|&id| map.locked_ancestor(id).is_none())
            .collect(),
    };
    let has = |id: Id| match toggle {
        Toggle::Hide => !visible(map, id),
        Toggle::Lock => node_locked(map, id),
        Toggle::Pin => pin_on(map, id),
    };
    let on = !targets.is_empty() && targets.iter().all(|&id| has(id));
    let enabled = !targets.is_empty()
        && (!matches!(toggle, Toggle::Pin) || !targets.iter().any(|&id| node_locked(map, id)));
    ToggleTargets {
        targets,
        on,
        enabled,
    }
}

/// Flips `toggle` on `ids` as one Undo step: off if they all have it on, else on.
pub(crate) fn apply_toggle(editor: &mut Editor, ids: &[Id], toggle: Toggle) {
    let state = toggle_state(editor.map(), ids, toggle);
    if !state.enabled {
        return;
    }
    let on = !state.on;
    run_all(
        editor,
        toggle.verb(state.on),
        &state.targets,
        |id| match toggle {
            Toggle::Hide => Command::SetVisible { id, visible: !on },
            Toggle::Lock => Command::SetLocked { id, locked: on },
            Toggle::Pin => Command::SetMoveLocked { id, locked: on },
        },
    );
}

/// One of Hide, Lock or Pin. `icons` and `names` are [off, on]; Mixed has the on look and is
/// named for the click that turns the state on for all.
fn state_button(
    ui: &mut egui::Ui,
    state: ToggleState,
    icons: [Icon; 2],
    names: [&str; 2],
    width: f32,
) -> bool {
    let icon = if state == ToggleState::Off {
        icons[0]
    } else {
        icons[1]
    };
    let name = if state == ToggleState::On {
        names[1]
    } else {
        names[0]
    };
    prop_widgets::icon_tristate_wide(ui, icon, name, state, width)
}

/// Whether the Group or Object itself is shown (its own eye, not one above it).
fn visible(map: &starscript_core::Map, id: Id) -> bool {
    match map.node(id) {
        Some(Node::Group(group)) => group.visible,
        Some(Node::Object(object)) => object.visible,
        None => false,
    }
}

/// A Group's or Object's own opacity (not multiplied by the Groups above).
fn opacity(map: &starscript_core::Map, id: Id) -> Option<f32> {
    match map.node(id) {
        Some(Node::Group(group)) => Some(group.opacity),
        Some(Node::Object(object)) => Some(object.opacity),
        None => None,
    }
}

fn node_locked(map: &starscript_core::Map, id: Id) -> bool {
    map.node(id).is_some_and(Node::locked)
}

/// A node's own pin (not one inherited from a Group above).
fn pin_on(map: &starscript_core::Map, id: Id) -> bool {
    match map.node(id) {
        Some(Node::Group(group)) => group.pinned,
        Some(Node::Object(object)) => object.move_locked,
        None => false,
    }
}

/// The Groups Show Only on Group `id` hides: the other visible Groups beside it, skipping any
/// that is locked (it would refuse the change).
pub(super) fn show_only_targets(map: &starscript_core::Map, id: Id) -> Vec<Id> {
    map.children(map.parent(id))
        .iter()
        .copied()
        .filter(|&other| map.node(other).is_some_and(Node::is_group))
        .filter(|&other| other != id && visible(map, other) && !map.is_locked(other))
        .collect()
}

/// Whether Show Only on Group `id` would change anything.
pub(super) fn can_show_only(map: &starscript_core::Map, id: Id) -> bool {
    map.node(id).is_some_and(Node::is_group)
        && (!show_only_targets(map, id).is_empty() || !visible(map, id))
        && !map.is_locked(id)
}

/// Shows Group `id` and hides the other Groups beside it, as one Undo step named "Show Only".
/// Returns the Groups it hid, or `None` if nothing changed.
pub(super) fn show_only(editor: &mut Editor, id: Id) -> Option<Vec<Id>> {
    if !can_show_only(editor.map(), id) {
        return None;
    }
    let hidden = show_only_targets(editor.map(), id);
    let show = !visible(editor.map(), id);
    let done = editor.in_gesture("Show Only", |gesture| {
        if show && !gesture.run(Command::SetVisible { id, visible: true }) {
            return Err(());
        }
        for &other in &hidden {
            if !gesture.run(Command::SetVisible {
                id: other,
                visible: false,
            }) {
                return Err(());
            }
        }
        Ok(())
    });
    matches!(done, Some(Ok(()))).then_some(hidden)
}

/// The Groups among `hidden` (as Show Only left them) that are still hidden and can be shown.
pub(super) fn others_to_show(map: &starscript_core::Map, hidden: &[Id]) -> Vec<Id> {
    hidden
        .iter()
        .copied()
        .filter(|&id| map.node(id).is_some_and(Node::is_group))
        .filter(|&id| !visible(map, id) && !map.is_locked(id))
        .collect()
}

/// Shows again the Groups a Show Only hid, as one Undo step named "Show Others".
pub(super) fn show_others(editor: &mut Editor, hidden: &[Id]) {
    let ids = others_to_show(editor.map(), hidden);
    run_all(editor, "Show Others", &ids, |id| Command::SetVisible {
        id,
        visible: true,
    });
}

/// Runs `command` for each of `ids` as one Undo step named `label`.
fn run_all(editor: &mut Editor, label: &str, ids: &[Id], command: impl Fn(Id) -> Command) {
    if ids.is_empty() {
        return;
    }
    let _ = editor.in_gesture(label, |gesture| {
        for &id in ids {
            if !gesture.run(command(id)) {
                return Err(());
            }
        }
        Ok(())
    });
}
