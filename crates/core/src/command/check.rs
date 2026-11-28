//! Lookups and lock checks shared by every Command's compile step.

use std::collections::HashSet;

use crate::id::Id;
use crate::map::Map;
use crate::node::{Group, Node};
use crate::op::{Op, Property};

use super::CommandError;

pub(super) fn set(id: Id, property: Property) -> Op {
    Op::SetProperty { id, property }
}

pub(super) fn existing(map: &Map, id: Id) -> Result<&Node, CommandError> {
    map.node(id).ok_or(CommandError::NotFound(id))
}

pub(super) fn group(map: &Map, id: Id) -> Result<&Group, CommandError> {
    match existing(map, id)? {
        Node::Group(group) => Ok(group),
        Node::Object(_) => Err(CommandError::NotAGroup(id)),
    }
}

/// Fails unless new nodes can go into `parent`: an unlocked Group, or the top level (`None`).
pub(super) fn container(map: &Map, parent: Option<Id>) -> Result<(), CommandError> {
    let Some(parent) = parent else {
        return Ok(());
    };
    group(map, parent)?;
    unlocked(map, parent)
}

/// The nearest locked Group above `id`.
pub(super) fn locked_ancestor(map: &Map, id: Id) -> Option<Id> {
    map.locked_ancestor(id)
}

/// Fails if `id` or any Group above it is locked.
pub(super) fn unlocked(map: &Map, id: Id) -> Result<(), CommandError> {
    if existing(map, id)?.locked() {
        return Err(CommandError::Locked(id));
    }
    match locked_ancestor(map, id) {
        Some(group) => Err(CommandError::InLockedGroup { target: id, group }),
        None => Ok(()),
    }
}

/// Fails if `id`, a Group above it, or anything inside it is locked.
pub(super) fn unlocked_branch(map: &Map, id: Id) -> Result<(), CommandError> {
    unlocked(map, id)?;
    let mut stack = map.children(Some(id)).to_vec();
    while let Some(child) = stack.pop() {
        if map.node(child).is_some_and(Node::locked) {
            return Err(CommandError::ContainsLocked {
                target: id,
                locked: child,
            });
        }
        stack.extend_from_slice(map.children(Some(child)));
    }
    Ok(())
}

pub(super) fn collect_branch(map: &Map, id: Id, out: &mut HashSet<Id>) {
    out.insert(id);
    for &child in map.children(Some(id)) {
        collect_branch(map, child, out);
    }
}
