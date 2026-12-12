//! Path Commands: creating and replacing Paths, and changing their Path style (ADR 0033).

use crate::id::Id;
use crate::map::{Map, Subtree};
use crate::node::{Node, Object, ObjectKind};
use crate::op::{Op, Property};
use crate::path::{Path, PathStyle};

use super::CommandError;
use super::check::{container, existing, set, unlocked};
use super::object::default_name;

pub(super) fn create_path(
    map: &Map,
    id: Id,
    parent: Option<Id>,
    index: Option<usize>,
    path: &Path,
) -> Result<Vec<Op>, CommandError> {
    if map.contains(id) {
        return Err(CommandError::IdInUse(id));
    }
    container(map, parent)?;
    check_path(id, path)?;
    Ok(vec![Op::Insert {
        parent,
        index: index.unwrap_or(map.children(parent).len()),
        subtree: Subtree {
            id,
            node: Node::Object({
                let mut object = Object::new(ObjectKind::Path(Box::new(path.clone())));
                object.name = default_name(map, &object.kind);
                object
            }),
            children: Vec::new(),
        },
    }])
}

pub(super) fn set_path(map: &Map, id: Id, path: &Path) -> Result<Vec<Op>, CommandError> {
    existing_path(map, id)?;
    unlocked(map, id)?;
    check_path(id, path)?;
    Ok(vec![set(id, Property::Path(Box::new(path.clone())))])
}

/// Gives every Path in `ids` the same style. Any id that is not an unlocked Path refuses the
/// whole Command.
pub(super) fn set_path_style(
    map: &Map,
    ids: &[Id],
    style: &PathStyle,
) -> Result<Vec<Op>, CommandError> {
    let mut ops = Vec::with_capacity(ids.len());
    for &id in ids {
        let path = existing_path(map, id)?;
        unlocked(map, id)?;
        let restyled = path.clone().with_style(style.clone());
        check_path(id, &restyled)?;
        ops.push(set(id, Property::Path(Box::new(restyled))));
    }
    Ok(ops)
}

fn existing_path(map: &Map, id: Id) -> Result<&Path, CommandError> {
    match existing(map, id)? {
        Node::Object(Object {
            kind: ObjectKind::Path(path),
            ..
        }) => Ok(path),
        _ => Err(CommandError::NotAPath(id)),
    }
}

fn check_path(id: Id, path: &Path) -> Result<(), CommandError> {
    match path.problem() {
        Some(problem) => Err(CommandError::InvalidPath { id, problem }),
        None => Ok(()),
    }
}
