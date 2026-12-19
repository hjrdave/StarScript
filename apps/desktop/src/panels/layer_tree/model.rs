//! The tree's rows and the pure questions asked of the Map: which rows are visible, where a drop
//! lands, what a node is called.

use std::collections::HashSet;

use starscript_core::{Command, Id, Map, Node, Object, ObjectKind};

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

/// The rows a search for `query` shows (issue 771): every node whose name, or for a Label its
/// text, contains it, ignoring case, with the Groups above each one, expanded whatever their
/// collapse state. Top of the Stacking order first, as [`rows`].
pub(crate) fn filtered_rows(map: &Map, query: &str) -> Vec<Row> {
    fn walk(map: &Map, parent: Option<Id>, depth: usize, needle: &str, out: &mut Vec<Row>) -> bool {
        let children = match parent {
            Some(group) => map.ordered_children(group),
            None => map.children(None).to_vec(),
        };
        let mut found = false;
        for &id in children.iter().rev() {
            let at = out.len();
            out.push(Row { id, depth });
            let inside = map.node(id).is_some_and(Node::is_group)
                && walk(map, Some(id), depth + 1, needle, out);
            if inside || matches(map, id, needle) {
                found = true;
            } else {
                out.truncate(at);
            }
        }
        found
    }
    let needle = query.trim().to_lowercase();
    let mut out = Vec::new();
    walk(map, None, 0, &needle, &mut out);
    out
}

/// Whether `id`'s name, or a Label's text, contains `needle`, which is in lower case.
fn matches(map: &Map, id: Id, needle: &str) -> bool {
    let has = |text: &str| text.to_lowercase().contains(needle);
    has(&node_name(map, id))
        || matches!(
            map.node(id),
            Some(Node::Object(Object { kind: ObjectKind::Label(label), .. })) if has(&label.text)
        )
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
            ObjectKind::Path(_) => "Path".to_owned(),
            ObjectKind::Windrose(_) => "Windrose".to_owned(),
            ObjectKind::ScaleBar(_) => "Scale Bar".to_owned(),
            ObjectKind::Stamp(_) => "Stamp".to_owned(),
            // A Label goes by its first line.
            ObjectKind::Label(label) => label.text.lines().next().unwrap_or("Label").to_owned(),
        },
        None => String::new(),
    }
}

/// Whether `node` is attached to the Layer below it.
pub(super) fn attached(node: &Node) -> bool {
    match node {
        Node::Group(group) => group.attached,
        Node::Object(object) => object.attached,
    }
}

/// Whether the Layer just above `id` in its parent is attached to it.
fn is_attached_to(map: &Map, id: Id) -> bool {
    let siblings = map.children(map.parent(id));
    siblings
        .iter()
        .position(|&sibling| sibling == id)
        .and_then(|at| siblings.get(at + 1))
        .is_some_and(|&above| map.node(above).is_some_and(attached))
}

/// How a row looks, apart from selection and hover.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct RowState {
    /// A hidden Group or Object: slashed eye, name italic and dim.
    pub hidden: bool,
    /// Locked itself: filled padlock.
    pub locked: bool,
    /// Locked only through a Group above: dashed padlock, dim name, not toggleable here.
    pub locked_by_parent: bool,
    /// Pinned to the Canvas itself: filled pin.
    pub pinned: bool,
    /// Pinned only through a Group above: dashed pin, not toggleable here.
    pub pinned_by_parent: bool,
    /// An attached Layer: indented, with a clip arrow before its icon.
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
            hidden: match node {
                Node::Group(group) => !group.visible,
                Node::Object(object) => !object.visible,
            },
            locked,
            locked_by_parent: !locked && map.is_locked(id),
            pinned,
            pinned_by_parent: !pinned && map.pinned_ancestor(id).is_some(),
            attached: attached(node),
            attached_to: is_attached_to(map, id),
        }
    }

    /// Hidden names go italic, so the state is never color alone.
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
            ObjectKind::Path(_) => Icon::Path,
            ObjectKind::Windrose(_) => Icon::Windrose,
            ObjectKind::ScaleBar(_) => Icon::ScaleBar,
            ObjectKind::Stamp(_) => Icon::Stamp,
            ObjectKind::Label(_) => Icon::LabelKind,
        },
    }
}

#[cfg(test)]
mod tests {
    use starscript_core::{ScaleBar, Windrose};

    use super::*;

    fn object(kind: ObjectKind) -> Node {
        Node::Object(Object::new(kind))
    }

    #[test]
    fn a_windrose_row_shows_the_windrose_icon() {
        let node = object(ObjectKind::Windrose(Box::<Windrose>::default()));
        assert_eq!(kind_icon(&node), Icon::Windrose);
    }

    #[test]
    fn a_path_row_shows_the_path_icon() {
        let path = starscript_core::Path::new(Vec::new());
        assert_eq!(
            kind_icon(&object(ObjectKind::Path(Box::new(path)))),
            Icon::Path
        );
    }

    #[test]
    fn a_scale_bar_row_shows_the_scale_bar_icon() {
        let node = object(ObjectKind::ScaleBar(Box::<ScaleBar>::default()));
        assert_eq!(kind_icon(&node), Icon::ScaleBar);
    }
}
