//! The tree's rows and the pure questions asked of the Map: which rows are visible, where a drop
//! lands, what a node is called.

use std::collections::HashSet;

use ssmap_core::{Command, Id, Map, Node, Object, ObjectKind};

use crate::icons::Icon;

/// One visible row: a node and how deep it sits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Row {
    pub id: Id,
    pub depth: usize,
}

/// Where a dragged row would land, relative to the row under the pointer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DropTarget {
    /// Just above the row in the list, which is just above it in the Stacking order.
    Above(Id),
    Below(Id),
    /// On top of everything inside a Group.
    Into(Id),
}

/// The visible rows, top of the Stacking order first, skipping collapsed Groups' contents.
pub(crate) fn rows(map: &Map, collapsed: &HashSet<Id>) -> Vec<Row> {
    fn walk(
        map: &Map,
        parent: Option<Id>,
        depth: usize,
        collapsed: &HashSet<Id>,
        out: &mut Vec<Row>,
    ) {
        let children = match parent {
            Some(group) => map.ordered_children(group),
            None => map.children(None).to_vec(),
        };
        for &id in children.iter().rev() {
            out.push(Row { id, depth });
            if map.node(id).is_some_and(Node::is_group) && !collapsed.contains(&id) {
                walk(map, Some(id), depth + 1, collapsed, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(map, None, 0, collapsed, &mut out);
    out
}

/// The Move Command for dropping `dragged` on `target`, or `None` if it would do nothing
/// or move a Group into itself.
pub(crate) fn move_command(map: &Map, dragged: Id, target: DropTarget) -> Option<Command> {
    let position = |id: Id| {
        map.children(map.parent(id))
            .iter()
            .position(|&sibling| sibling == id)
    };
    let (parent, mut index) = match target {
        DropTarget::Above(row) => (map.parent(row), position(row)? + 1),
        DropTarget::Below(row) => (map.parent(row), position(row)?),
        DropTarget::Into(group) => (Some(group), map.children(Some(group)).len()),
    };
    if let Some(parent) = parent
        && (map.is_ancestor_or_self(dragged, parent) || !map.accepts_children(parent))
    {
        // Into itself, or onto a locked Group (itself or through one above it).
        return None;
    }
    // Move counts the index after the dragged node leaves its old place.
    let old_parent = map.parent(dragged);
    let old_index = position(dragged)?;
    if old_parent == parent && is_depth_sorted_stamp(map, dragged) {
        return None;
    }
    if old_parent == parent && old_index < index {
        index -= 1;
    }
    if old_parent == parent && old_index == index {
        return None;
    }
    Some(Command::Move {
        id: dragged,
        parent,
        index,
    })
}

/// A Stamp inside a Group with Depth sort on, whose place among its siblings is not its to pick.
pub(crate) fn is_depth_sorted_stamp(map: &Map, id: Id) -> bool {
    matches!(
        map.node(id),
        Some(Node::Object(Object {
            kind: ObjectKind::Stamp(_),
            ..
        }))
    ) && matches!(
        map.parent(id).and_then(|p| map.node(p)),
        Some(Node::Group(group)) if group.depth_sort
    )
}

pub(crate) fn node_name(map: &Map, id: Id) -> String {
    match map.node(id) {
        Some(Node::Group(group)) if group.name.trim().is_empty() => "Group".to_owned(),
        Some(Node::Group(group)) => group.name.clone(),
        Some(Node::Object(Object {
            name: Some(name), ..
        })) => name.clone(),
        Some(Node::Object(object)) => match &object.kind {
            ObjectKind::Landmass(_) => "Landmass".to_owned(),
            ObjectKind::Lake(_) => "Lake".to_owned(),
            ObjectKind::River(_) => "River".to_owned(),
            ObjectKind::Stamp(_) => "Stamp".to_owned(),
            // A Label goes by its first line.
            ObjectKind::Label(label) => label.text.lines().next().unwrap_or("Label").to_owned(),
        },
        None => String::new(),
    }
}

/// Whether the Group just above `id` in its parent is attached to it.
fn is_attached_to(map: &Map, id: Id) -> bool {
    if !map.node(id).is_some_and(Node::is_group) {
        return false;
    }
    let siblings = map.children(map.parent(id));
    siblings
        .iter()
        .position(|&sibling| sibling == id)
        .and_then(|at| {
            siblings[at + 1..]
                .iter()
                .find(|&&s| map.node(s).is_some_and(Node::is_group))
        })
        .is_some_and(|&above| matches!(map.node(above), Some(Node::Group(group)) if group.attached))
}

/// How a row looks, apart from selection and hover.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct RowState {
    /// A hidden Group: slashed eye, name italic and dim.
    pub hidden: bool,
    /// Locked itself: filled padlock.
    pub locked: bool,
    /// Locked only through a Group above: dashed padlock, dim name, not toggleable here.
    pub locked_by_parent: bool,
    /// Pinned to the Canvas itself: filled pin.
    pub pinned: bool,
    /// Pinned only through a Group above: dashed pin, not toggleable here.
    pub pinned_by_parent: bool,
    /// An attached Group: indented, with a clip arrow before its icon.
    pub attached: bool,
    /// The Layer below one that is attached to it: its name is underlined.
    pub attached_to: bool,
}

impl RowState {
    pub(crate) fn of(map: &Map, id: Id) -> Self {
        let Some(node) = map.node(id) else {
            return Self {
                hidden: false,
                locked: false,
                locked_by_parent: false,
                pinned: false,
                pinned_by_parent: false,
                attached: false,
                attached_to: false,
            };
        };
        let locked = node.locked();
        let pinned = match node {
            Node::Group(group) => group.pinned,
            Node::Object(object) => object.move_locked,
        };
        Self {
            hidden: matches!(node, Node::Group(group) if !group.visible),
            locked,
            locked_by_parent: !locked && map.is_locked(id),
            pinned,
            pinned_by_parent: !pinned && map.pinned_ancestor(id).is_some(),
            attached: matches!(node, Node::Group(group) if group.attached),
            attached_to: is_attached_to(map, id),
        }
    }

    /// Hidden names go italic, so the state is never colour alone.
    pub(crate) fn italic(self) -> bool {
        self.hidden
    }

    pub(super) fn dim(self) -> bool {
        self.hidden || self.locked_by_parent
    }
}

/// How many Objects and Groups the Map holds.
pub(crate) fn counts(map: &Map) -> (usize, usize) {
    let groups = map
        .ids()
        .filter(|&id| map.node(id).is_some_and(Node::is_group))
        .count();
    (map.ids().count() - groups, groups)
}

/// "3 Objects · 2 Groups".
pub(crate) fn footer_text(objects: usize, groups: usize) -> String {
    let plural =
        |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    format!(
        "{} · {}",
        plural(objects, "Object", "Objects"),
        plural(groups, "Group", "Groups")
    )
}

pub(crate) fn kind_icon(node: &Node) -> Icon {
    match node {
        Node::Group(_) => Icon::Layer,
        Node::Object(object) => match object.kind {
            ObjectKind::Landmass(_) => Icon::Landmass,
            ObjectKind::Lake(_) => Icon::Lake,
            ObjectKind::River(_) => Icon::River,
            ObjectKind::Stamp(_) => Icon::Stamp,
            ObjectKind::Label(_) => Icon::LabelKind,
        },
    }
}
