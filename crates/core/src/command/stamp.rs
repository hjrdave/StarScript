//! Stamp Commands.

use crate::id::Id;
use crate::map::Map;
use crate::node::{Node, Object, ObjectKind, Stamp};
use crate::op::{Op, Property};

use super::check::{existing, set, unlocked};
use super::object::{default_name, insert_objects};
use super::{CommandError, PlacedStamp};
use crate::map::numbered_name;

pub(super) fn create_stamp(
    map: &Map,
    id: Id,
    parent: Option<Id>,
    index: Option<usize>,
    stamp: &Stamp,
) -> Result<Vec<Op>, CommandError> {
    let object = check_stamp(stamp).map(|()| {
        let mut object = Object::new(ObjectKind::Stamp(stamp.clone()));
        object.name = default_name(map, &object.kind);
        object
    });
    insert_objects(map, parent, index, [(id, object)])
}

pub(super) fn set_stamp(map: &Map, id: Id, stamp: &Stamp) -> Result<Vec<Op>, CommandError> {
    match existing(map, id)? {
        Node::Object(Object {
            kind: ObjectKind::Stamp(_),
            ..
        }) => {}
        _ => return Err(CommandError::NotAStamp(id)),
    }
    unlocked(map, id)?;
    check_stamp(stamp)?;
    Ok(vec![set(id, Property::Stamp(Box::new(stamp.clone())))])
}

pub(super) fn place_stamps(
    map: &Map,
    parent: Option<Id>,
    stamps: &[PlacedStamp],
) -> Result<Vec<Op>, CommandError> {
    // Those without a name are numbered one after another from the next free number.
    let mut next = map.next_number("Stamp");
    let objects = stamps.iter().map(|placed| {
        let object = check_stamp(&placed.stamp).map(|()| {
            let mut object = Object::new(ObjectKind::Stamp(placed.stamp.clone()));
            // Trimmed as a rename is; an empty name gets a number instead.
            let given = placed.name.as_deref().map(str::trim);
            object.name = Some(match given.filter(|name| !name.is_empty()) {
                Some(name) => name.to_owned(),
                None => {
                    next += 1;
                    numbered_name("Stamp", next - 1)
                }
            });
            object
        });
        (placed.id, object)
    });
    insert_objects(map, parent, None, objects)
}

/// Checks a Stamp's values are drawable.
fn check_stamp(stamp: &Stamp) -> Result<(), CommandError> {
    let invalid = |reason| Err(CommandError::InvalidStamp(reason));
    if !stamp.position.iter().all(|v| v.is_finite()) || !stamp.rotation.is_finite() {
        return invalid("the position and rotation must be finite");
    }
    if !(stamp.scale.is_finite() && stamp.scale > 0.0) {
        return invalid("the scale must be greater than 0");
    }
    if !(0.0..=1.0).contains(&stamp.opacity) {
        return Err(CommandError::InvalidOpacity(stamp.opacity));
    }
    Ok(())
}
