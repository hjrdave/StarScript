//! Windrose Commands: creating Windroses and replacing their settings (ADR 0035). Delete
//! removes them as it does any Object.

use crate::id::Id;
use crate::map::{Map, Subtree};
use crate::node::{Node, Object, ObjectKind};
use crate::op::{Op, Property};
use crate::windrose::Windrose;

use super::CommandError;
use super::check::{container, existing, set, unlocked};
use super::object::default_name;

pub(super) fn create_windrose(
    map: &Map,
    id: Id,
    parent: Option<Id>,
    index: Option<usize>,
    windrose: &Windrose,
) -> Result<Vec<Op>, CommandError> {
    if map.contains(id) {
        return Err(CommandError::IdInUse(id));
    }
    container(map, parent)?;
    check_windrose(id, windrose)?;
    Ok(vec![Op::Insert {
        parent,
        index: index.unwrap_or(map.children(parent).len()),
        subtree: Subtree {
            id,
            node: Node::Object({
                let mut object = Object::new(ObjectKind::Windrose(Box::new(windrose.clone())));
                object.name = default_name(map, &object.kind);
                object
            }),
            children: Vec::new(),
        },
    }])
}

pub(super) fn set_windrose(
    map: &Map,
    id: Id,
    windrose: &Windrose,
) -> Result<Vec<Op>, CommandError> {
    let is_windrose = matches!(
        existing(map, id)?,
        Node::Object(Object {
            kind: ObjectKind::Windrose(_),
            ..
        })
    );
    if !is_windrose {
        return Err(CommandError::NotAWindrose(id));
    }
    unlocked(map, id)?;
    check_windrose(id, windrose)?;
    Ok(vec![set(
        id,
        Property::Windrose(Box::new(windrose.clone())),
    )])
}

fn check_windrose(id: Id, windrose: &Windrose) -> Result<(), CommandError> {
    match windrose.problem() {
        Some(problem) => Err(CommandError::InvalidWindrose { id, problem }),
        None => Ok(()),
    }
}
