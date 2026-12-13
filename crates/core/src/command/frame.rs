//! Frame Commands: creating Frames and replacing their settings (ADR 0034). Delete removes
//! them as it does any Object, and `SetMembership` moves one to another board.

use crate::frame::Frame;
use crate::id::Id;
use crate::map::{Map, Subtree};
use crate::node::{Membership, Node, Object, ObjectKind};
use crate::op::{Op, Property};

use super::CommandError;
use super::check::{container, existing, set, unlocked};
use super::object::default_name;

pub(super) fn create_frame(
    map: &Map,
    id: Id,
    parent: Option<Id>,
    index: Option<usize>,
    board: Option<Id>,
    frame: &Frame,
) -> Result<Vec<Op>, CommandError> {
    if map.contains(id) {
        return Err(CommandError::IdInUse(id));
    }
    container(map, parent)?;
    check_frame(id, frame)?;
    let membership = match board {
        None => Membership::Canvas,
        Some(board) if board == map.primary_board() => Membership::Canvas,
        Some(board) if map.board(board).is_some() => Membership::Board(board),
        Some(board) => return Err(CommandError::NoSuchBoard(board)),
    };
    let mut object = Object::new(ObjectKind::Frame(Box::new(frame.clone())));
    object.name = default_name(map, &object.kind);
    object.membership = membership;
    Ok(vec![Op::Insert {
        parent,
        index: index.unwrap_or(map.children(parent).len()),
        subtree: Subtree {
            id,
            node: Node::Object(object),
            children: Vec::new(),
        },
    }])
}

pub(super) fn set_frame(map: &Map, id: Id, frame: &Frame) -> Result<Vec<Op>, CommandError> {
    let is_frame = matches!(
        existing(map, id)?,
        Node::Object(Object {
            kind: ObjectKind::Frame(_),
            ..
        })
    );
    if !is_frame {
        return Err(CommandError::NotAFrame(id));
    }
    unlocked(map, id)?;
    check_frame(id, frame)?;
    Ok(vec![set(id, Property::Frame(Box::new(frame.clone())))])
}

fn check_frame(id: Id, frame: &Frame) -> Result<(), CommandError> {
    match frame.problem() {
        Some(problem) => Err(CommandError::InvalidFrame { id, problem }),
        None => Ok(()),
    }
}
