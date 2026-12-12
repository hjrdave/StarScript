//! Creating, deleting and transforming Objects and the Groups that hold them.

use std::collections::HashSet;

use crate::color::Color;
use crate::geometry::{Affine, MultiPolygon};
use crate::id::Id;
use crate::map::{Map, Subtree, numbered_name};
use crate::node::{Lake, Landmass, Membership, Node, Object, ObjectKind};
use crate::op::{Op, Property};

use super::check::{collect_branch, container, existing, set, unlocked, unlocked_branch};
use super::land::{outline, outlined};
use super::{CommandError, NewLandmass};

pub(super) fn delete(map: &Map, ids: &[Id]) -> Result<Vec<Op>, CommandError> {
    for &id in ids {
        unlocked_branch(map, id)?;
    }
    // Deleting a Group deletes what it holds, so drop ids already inside another one.
    let requested: HashSet<Id> = ids.iter().copied().collect();
    let mut roots: Vec<Id> = Vec::new();
    for &id in ids {
        let inside_another = std::iter::successors(map.parent(id), |&p| map.parent(p))
            .any(|ancestor| requested.contains(&ancestor));
        if !inside_another && !roots.contains(&id) {
            roots.push(id);
        }
    }
    let mut removed = HashSet::new();
    for &root in &roots {
        collect_branch(map, root, &mut removed);
    }

    // Clips pointing into the deleted branches are cleared in the same Undo step.
    let mut ops = Vec::new();
    let mut clipped: Vec<Id> = map
        .ids()
        .filter(|id| !removed.contains(id))
        .filter(|&id| matches!(map.node(id), Some(Node::Group(l)) if l.clip.is_some_and(|c| removed.contains(&c))))
        .collect();
    clipped.sort();
    for id in clipped {
        unlocked(map, id)?;
        ops.push(set(id, Property::Clip(None)));
    }
    ops.extend(roots.into_iter().map(|id| Op::Remove { id }));
    Ok(ops)
}

pub(super) fn create_object(
    map: &Map,
    id: Id,
    parent: Option<Id>,
    index: Option<usize>,
    kind: ObjectKind,
) -> Result<Vec<Op>, CommandError> {
    if map.contains(id) {
        return Err(CommandError::IdInUse(id));
    }
    container(map, parent)?;
    let geometry = kind.geometry().ok_or(CommandError::NoOutline(id))?;
    if let Some(problem) = geometry.problem() {
        return Err(CommandError::InvalidGeometry { id, problem });
    }
    Ok(vec![Op::Insert {
        parent,
        index: index.unwrap_or(map.children(parent).len()),
        subtree: Subtree {
            id,
            node: Node::Object({
                let mut object = Object::new(kind);
                object.name = default_name(map, &object.kind);
                object
            }),
            children: Vec::new(),
        },
    }])
}

/// The name a new Object gets: its kind and the next free number, "Landmass 001". A Label goes
/// by its text, so it gets none.
pub(super) fn default_name(map: &Map, kind: &ObjectKind) -> Option<String> {
    let prefix = match kind {
        ObjectKind::Landmass(_) => "Landmass",
        ObjectKind::Lake(_) => "Lake",
        ObjectKind::River(_) => "River",
        ObjectKind::Grid(_) => "Grid",
        ObjectKind::Path(_) => "Path",
        ObjectKind::Stamp(_) => "Stamp",
        ObjectKind::Label(_) => return None,
    };
    Some(map.next_name(prefix))
}

pub(super) fn transform(
    map: &Map,
    ids: &[Id],
    transform: &Affine,
) -> Result<Vec<Op>, CommandError> {
    if !transform.is_invertible() {
        return Err(CommandError::InvalidTransform(transform.0));
    }
    let mut ids = outlined(map, ids)?;
    // Linked nodes take the same transform; a locked one blocks it for them all.
    let along = map.linked_movers(&ids)?;
    ids.extend(along.into_iter().filter(
        |&id| matches!(map.node(id), Some(Node::Object(o)) if o.kind.geometry().is_some()),
    ));
    if let Some(&id) = ids.iter().find(|&&id| map.is_pinned(id)) {
        return Err(CommandError::MoveLocked(id));
    }
    let mut ops = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(river) = super::river::river(map, id) {
            let moved = river.transformed(transform);
            if let Some(problem) = moved.problem() {
                return Err(CommandError::InvalidRiver { id, problem });
            }
            ops.push(set(id, Property::River(Box::new(moved))));
            continue;
        }
        let geometry = outline(map, id).transformed(transform);
        // Huge factors can overflow to infinity even when the transform itself is finite.
        if let Some(problem) = geometry.problem() {
            return Err(CommandError::InvalidGeometry { id, problem });
        }
        // A kept origin moves with the outline; without one, the first vertex does.
        if let Some(origin) = super::land::kept_origin(map, id) {
            ops.push(set(
                id,
                Property::RoughnessOrigin(Some(transform.apply(origin))),
            ));
        }
        ops.push(Op::ReplaceGeometry { id, geometry });
    }
    Ok(ops)
}

/// Creates a Landmass in Group `parent`, or at the top level when `None`. Without a `fill` it takes the Map's land color.
pub(super) fn create_landmass(
    map: &Map,
    id: Id,
    parent: Option<Id>,
    index: Option<usize>,
    geometry: &MultiPolygon,
    fill: Option<Color>,
) -> Result<Vec<Op>, CommandError> {
    let landmass = Landmass {
        fill: fill.unwrap_or(map.defaults.land_fill),
        ..Landmass::new(geometry.clone())
    };
    create_object(map, id, parent, index, ObjectKind::Landmass(landmass))
}

/// Creates `landmasses` on top of Group `parent`, or of the top level when `None`, in order,
/// numbered on from the next free "Landmass" number.
pub(super) fn create_landmasses(
    map: &Map,
    parent: Option<Id>,
    landmasses: &[NewLandmass],
) -> Result<Vec<Op>, CommandError> {
    container(map, parent)?;
    let start = map.children(parent).len();
    let next = map.next_number("Landmass");
    let mut seen = HashSet::new();
    let mut ops = Vec::with_capacity(landmasses.len());
    for (offset, new) in landmasses.iter().enumerate() {
        let id = new.id;
        if map.contains(id) || !seen.insert(id) {
            return Err(CommandError::IdInUse(id));
        }
        if let Some(problem) = new.geometry.problem() {
            return Err(CommandError::InvalidGeometry { id, problem });
        }
        let landmass = Landmass {
            fill: map.defaults.land_fill,
            ..Landmass::new(new.geometry.clone())
        };
        let mut object = Object::new(ObjectKind::Landmass(landmass));
        let number = u32::try_from(offset).map_or(u32::MAX, |offset| next.saturating_add(offset));
        object.name = Some(numbered_name("Landmass", number));
        ops.push(Op::Insert {
            parent,
            index: start + offset,
            subtree: Subtree {
                id,
                node: Node::Object(object),
                children: Vec::new(),
            },
        });
    }
    Ok(ops)
}

/// Creates a Lake in Group `parent`, or at the top level when `None`. Without a `fill` it takes the Map's Lake color.
pub(super) fn create_lake(
    map: &Map,
    id: Id,
    parent: Option<Id>,
    index: Option<usize>,
    geometry: &MultiPolygon,
    fill: Option<Color>,
) -> Result<Vec<Op>, CommandError> {
    let lake = Lake {
        fill: fill.unwrap_or(map.defaults.lake_fill),
        ..Lake::new(geometry.clone())
    };
    create_object(map, id, parent, index, ObjectKind::Lake(lake))
}

/// Sets whether Objects belong to the Canvas or sit off it. Groups are refused, and so are
/// locked Objects.
pub(super) fn set_membership(
    map: &Map,
    ids: &[Id],
    membership: Membership,
) -> Result<Vec<Op>, CommandError> {
    let membership = match membership {
        Membership::Board(board) if board == map.primary_board() => Membership::Canvas,
        Membership::Board(board) if map.board(board).is_none() => {
            return Err(CommandError::NoSuchBoard(board));
        }
        other => other,
    };
    let mut seen = HashSet::new();
    let mut ops = Vec::with_capacity(ids.len());
    for &id in ids {
        if !matches!(existing(map, id)?, Node::Object(_)) {
            return Err(CommandError::NotAnObject(id));
        }
        unlocked(map, id)?;
        if seen.insert(id) {
            ops.push(set(id, Property::Membership(membership)));
        }
    }
    Ok(ops)
}
