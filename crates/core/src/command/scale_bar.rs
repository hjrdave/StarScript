//! Scale bar Commands: creating Scale bars and replacing their settings (ADR 0036). Delete
//! removes them as it does any Object.

use crate::id::Id;
use crate::map::{Map, Subtree};
use crate::node::{Node, Object, ObjectKind};
use crate::op::{Op, Property};
use crate::scale_bar::ScaleBar;

use super::CommandError;
use super::check::{container, existing, set, unlocked};
use super::object::default_name;

pub(super) fn create_scale_bar(
    map: &Map,
    id: Id,
    parent: Option<Id>,
    index: Option<usize>,
    bar: &ScaleBar,
) -> Result<Vec<Op>, CommandError> {
    if map.contains(id) {
        return Err(CommandError::IdInUse(id));
    }
    container(map, parent)?;
    check_scale_bar(id, bar)?;
    Ok(vec![Op::Insert {
        parent,
        index: index.unwrap_or(map.children(parent).len()),
        subtree: Subtree {
            id,
            node: Node::Object({
                let mut object = Object::new(ObjectKind::ScaleBar(Box::new(bar.clone())));
                object.name = default_name(map, &object.kind);
                object
            }),
            children: Vec::new(),
        },
    }])
}

pub(super) fn set_scale_bar(map: &Map, id: Id, bar: &ScaleBar) -> Result<Vec<Op>, CommandError> {
    let is_scale_bar = matches!(
        existing(map, id)?,
        Node::Object(Object {
            kind: ObjectKind::ScaleBar(_),
            ..
        })
    );
    if !is_scale_bar {
        return Err(CommandError::NotAScaleBar(id));
    }
    unlocked(map, id)?;
    check_scale_bar(id, bar)?;
    Ok(vec![set(id, Property::ScaleBar(Box::new(bar.clone())))])
}

fn check_scale_bar(id: Id, bar: &ScaleBar) -> Result<(), CommandError> {
    match bar.problem() {
        Some(problem) => Err(CommandError::InvalidScaleBar { id, problem }),
        None => Ok(()),
    }
}
