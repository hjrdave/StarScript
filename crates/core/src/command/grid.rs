//! Grid Commands: creating Grids and replacing their settings (ADR 0032). Delete removes
//! them as it does any Object.

use crate::grid::Grid;
use crate::id::Id;
use crate::map::{Map, Subtree};
use crate::node::{Node, Object, ObjectKind};
use crate::op::{Op, Property};

use super::CommandError;
use super::check::{container, existing, set, unlocked};
use super::object::default_name;

pub(super) fn create_grid(
    map: &Map,
    id: Id,
    parent: Option<Id>,
    index: Option<usize>,
    grid: &Grid,
) -> Result<Vec<Op>, CommandError> {
    if map.contains(id) {
        return Err(CommandError::IdInUse(id));
    }
    container(map, parent)?;
    check_grid(id, grid)?;
    Ok(vec![Op::Insert {
        parent,
        index: index.unwrap_or(map.children(parent).len()),
        subtree: Subtree {
            id,
            node: Node::Object({
                let mut object = Object::new(ObjectKind::Grid(Box::new(grid.clone())));
                object.name = default_name(map, &object.kind);
                object
            }),
            children: Vec::new(),
        },
    }])
}

pub(super) fn set_grid(map: &Map, id: Id, grid: &Grid) -> Result<Vec<Op>, CommandError> {
    let is_grid = matches!(
        existing(map, id)?,
        Node::Object(Object {
            kind: ObjectKind::Grid(_),
            ..
        })
    );
    if !is_grid {
        return Err(CommandError::NotAGrid(id));
    }
    unlocked(map, id)?;
    check_grid(id, grid)?;
    Ok(vec![set(id, Property::Grid(Box::new(grid.clone())))])
}

fn check_grid(id: Id, grid: &Grid) -> Result<(), CommandError> {
    match grid.problem() {
        Some(problem) => Err(CommandError::InvalidGrid { id, problem }),
        None => Ok(()),
    }
}
