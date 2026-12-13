//! The Apply theme Command (ADR 0039): one Undo step that sets the Map's look from a theme.

use crate::label::{Label, LabelStyle, LabelStyles};
use crate::map::{Map, MapDefaults};
use crate::node::{Node, Object, ObjectKind};
use crate::op::{Op, Property};
use crate::theme::MapTheme;

use super::CommandError;
use super::check::{set, unlocked};

/// Sets every board's background (keeping its sheet's seed) and the Map-wide defaults from
/// `theme`, and gives the Objects that follow the old defaults the new ones. With
/// `reset_overrides`, unlocked Objects with their own look settings drop them too.
pub(super) fn apply_theme(
    map: &Map,
    theme: &MapTheme,
    reset_overrides: bool,
) -> Result<Vec<Op>, CommandError> {
    if let Some(problem) = theme.problem() {
        return Err(CommandError::InvalidTheme(problem));
    }
    let mut ops = Vec::new();
    for board in map.boards() {
        let mut background = theme.background.clone();
        background.texture.seed = board.canvas.background.texture.seed;
        if background == board.canvas.background {
            continue;
        }
        ops.push(if board.id == map.primary_board() {
            Op::SetBackground { background }
        } else {
            Op::SetBoardBackground {
                id: board.id,
                background,
            }
        });
    }
    let old = map.defaults();
    let defaults = MapDefaults {
        land_fill: theme.land_fill,
        fill_style: theme.fill_style.clone(),
        shore: theme.shore.clone(),
        lake_fill: theme.lake_fill,
        lake_shore: theme.lake_shore.clone(),
        river_fill: theme.river_fill,
        label_styles: merged_styles(&old.label_styles, &theme.label_styles),
        path_style: theme.path_style.clone(),
        ..old.clone()
    };
    if defaults != *old {
        ops.push(Op::SetDefaults {
            defaults: defaults.clone(),
        });
    }
    let mut ids: Vec<_> = map.ids().collect();
    // Sorted, so the same Command on the same Map always gives the same Ops.
    ids.sort();
    for id in ids {
        if let Some(Node::Object(object)) = map.node(id) {
            let reset = reset_overrides && unlocked(map, id).is_ok();
            ops.extend(
                restyled(object, old, &defaults, reset)
                    .into_iter()
                    .map(|property| set(id, property)),
            );
        }
    }
    Ok(ops)
}

/// The Map's Label styles with the theme's laid over them. A theme style gives its look to the
/// Map's style with its id, which keeps its own name (the user may have renamed it), or else
/// to the one with its name, which keeps its own id (so its Labels follow it). Each Map style
/// takes at most one theme style, and the theme styles that match none are added after the
/// Map's.
fn merged_styles(map: &LabelStyles, theme: &LabelStyles) -> LabelStyles {
    let mut styles = map.to_vec();
    let mut taken = vec![false; styles.len()];
    for style in theme.iter() {
        let free = |i: &usize| !taken[*i];
        let by_id = (0..styles.len())
            .filter(free)
            .find(|&i| styles[i].id == style.id);
        let by_name = || {
            (0..styles.len())
                .filter(free)
                .find(|&i| styles[i].name.trim() == style.name.trim())
        };
        match by_id.or_else(by_name) {
            Some(i) => {
                let own = &styles[i];
                styles[i] = LabelStyle {
                    id: own.id,
                    name: own.name.clone(),
                    ..style.clone()
                };
                taken[i] = true;
            }
            // A style the Map renamed may hold the name; the theme style then has no place.
            None if styles
                .iter()
                .any(|own| own.name.trim() == style.name.trim()) => {}
            None => {
                styles.push(style.clone());
                taken.push(true);
            }
        }
    }
    LabelStyles::new(styles)
}

/// The properties that give `object` the new look. An Object follows a default it has no
/// setting for, or a color or Path style equal to the old default (the one it was drawn
/// with); `reset` replaces its own settings too.
fn restyled(object: &Object, old: &MapDefaults, new: &MapDefaults, reset: bool) -> Vec<Property> {
    let mut properties = Vec::new();
    let mut fill = |fill, old_default, new_default| {
        if fill != new_default && (reset || fill == old_default) {
            properties.push(Property::Fill(new_default));
        }
    };
    match &object.kind {
        ObjectKind::Landmass(landmass) => {
            fill(landmass.fill, old.land_fill, new.land_fill);
            if reset && landmass.fill_style.is_some() {
                properties.push(Property::FillStyle(None));
            }
            if reset && landmass.shore.is_some() {
                properties.push(Property::Shore(None));
            }
        }
        ObjectKind::Lake(lake) => {
            fill(lake.fill, old.lake_fill, new.lake_fill);
            if reset && lake.shore.is_some() {
                properties.push(Property::Shore(None));
            }
        }
        ObjectKind::River(river) => {
            let follows = river.fill() == old.river_fill;
            let mut changed = (**river).clone();
            if river.fill() != new.river_fill && (reset || follows) {
                changed = changed.with_fill(new.river_fill);
            }
            if reset && river.shore().is_some() {
                changed = changed.with_shore(None);
            }
            if changed != **river {
                properties.push(Property::River(Box::new(changed)));
            }
        }
        ObjectKind::Path(path) => {
            let follows = path.style.same_look(&old.path_style);
            if (reset || follows) && path.style != new.path_style {
                let restyled = path.as_ref().clone().with_style(new.path_style.clone());
                properties.push(Property::Path(Box::new(restyled)));
            }
        }
        ObjectKind::Label(label) if reset => {
            let plain = without_look_overrides(label);
            if plain != **label {
                properties.push(Property::Label(Box::new(plain)));
            }
        }
        _ => {}
    }
    properties
}

/// `label` following its style's look again. Its arch and curve stay: they place the text.
fn without_look_overrides(label: &Label) -> Label {
    Label {
        font: None,
        size: None,
        letter_spacing: None,
        line_height: None,
        all_caps: None,
        fill: None,
        opacity: None,
        halo: None,
        label_box: None,
        ..label.clone()
    }
}
