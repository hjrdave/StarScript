//! Tree queries on a Map: branches, draw order, Layers and the Landmasses they clip to.

use super::{Map, Subtree};
use crate::id::Id;
use crate::node::{Node, Object, ObjectKind};

impl Map {
    /// The node and all its descendants. Panics if `id` is unknown.
    pub fn subtree(&self, id: Id) -> Subtree {
        let entry = &self.entries[&id];
        Subtree {
            id,
            node: entry.node.clone(),
            children: entry.children.iter().map(|&c| self.subtree(c)).collect(),
        }
    }

    /// `ancestor` itself, or any Group above `id`.
    pub fn is_ancestor_or_self(&self, ancestor: Id, id: Id) -> bool {
        let mut current = Some(id);
        while let Some(node) = current {
            if node == ancestor {
                return true;
            }
            current = self.parent(node);
        }
        false
    }

    /// The children of `group` in the order they draw, first lowest. Normally the tree order.
    /// With Depth sort on, the Stamps take the places the Stamps held, ordered by Anchor
    /// height with lower in front (ties keep tree order); Groups and other Objects stay put.
    pub fn ordered_children(&self, group: Id) -> Vec<Id> {
        let mut children = self.children(Some(group)).to_vec();
        if !matches!(self.node(group), Some(Node::Group(l)) if l.depth_sort) {
            return children;
        }
        let anchor_y = |id: Id| match self.node(id) {
            Some(Node::Object(Object {
                kind: ObjectKind::Stamp(stamp),
                ..
            })) => Some(stamp.position[1]),
            _ => None,
        };
        let slots: Vec<usize> = (0..children.len())
            .filter(|&i| anchor_y(children[i]).is_some())
            .collect();
        let mut stamps: Vec<Id> = slots.iter().map(|&i| children[i]).collect();
        stamps.sort_by(|&a, &b| {
            let (a, b) = (anchor_y(a).unwrap_or(0.0), anchor_y(b).unwrap_or(0.0));
            a.total_cmp(&b)
        });
        for (slot, id) in slots.into_iter().zip(stamps) {
            children[slot] = id;
        }
        children
    }

    /// The Objects that draw, first lowest: the tree in Stacking order, skipping hidden
    /// Groups and Objects, except that a Group's Lakes and Rivers draw above all its other content, so
    /// water always lies over the land around it. At the top level, water draws above the other
    /// Objects of its run: the Objects with no Group between them (ADR 0018).
    pub fn draw_order(&self) -> Vec<Id> {
        let mut out = Vec::new();
        let mut lakes = Vec::new();
        for &id in &self.root {
            match self.node(id) {
                Some(Node::Group(_)) => {
                    out.append(&mut lakes);
                    self.collect_draw_order(id, &mut out);
                }
                Some(Node::Object(object)) if !object.visible => {}
                Some(Node::Object(object)) if object.kind.is_water() => lakes.push(id),
                Some(Node::Object(_)) => out.push(id),
                None => {}
            }
        }
        out.extend(lakes);
        out
    }

    fn collect_draw_order(&self, group: Id, out: &mut Vec<Id>) {
        if !matches!(self.node(group), Some(Node::Group(l)) if l.visible) {
            return;
        }
        let mut lakes = Vec::new();
        for child in self.ordered_children(group) {
            match self.node(child) {
                Some(Node::Group(_)) => self.collect_draw_order(child, out),
                Some(Node::Object(object)) if !object.visible => {}
                Some(Node::Object(object)) if object.kind.is_water() => {
                    lakes.push(child);
                }
                Some(Node::Object(_)) => out.push(child),
                None => {}
            }
        }
        out.extend(lakes);
    }

    /// The Landmasses directly in `parent` (`None` for the top level), oldest first. Put the
    /// ones you keep in Stacking order with [`Map::stacked`].
    pub fn landmasses_in(&self, parent: Option<Id>) -> Vec<Id> {
        let mut found: Vec<Id> = self
            .landmasses
            .iter()
            .copied()
            .filter(|id| self.entries.get(id).is_some_and(|e| e.parent == parent))
            .collect();
        found.sort_unstable();
        found
    }

    /// `ids`, all children of `parent`, in Stacking order from the bottom as
    /// [`Map::children`] lists them. Reads every child of `parent` unless there are fewer than
    /// two, so keep `ids` short.
    pub fn stacked(&self, parent: Option<Id>, ids: Vec<Id>) -> Vec<Id> {
        if ids.len() < 2 {
            return ids;
        }
        self.children(parent)
            .iter()
            .copied()
            .filter(|id| ids.contains(id))
            .collect()
    }

    /// The Layer just below `id` in its parent's Stacking order, a Group or an Object: the one
    /// `id` attaches to (ADR 0018).
    pub fn layer_below(&self, id: Id) -> Option<Id> {
        let siblings = self.children(self.parent(id));
        let at = siblings.iter().position(|&sibling| sibling == id)?;
        at.checked_sub(1).map(|below| siblings[below])
    }

    /// The Landmasses `id` is clipped to: from `id` itself or the nearest Group above it that
    /// is attached (every Landmass in the Layer below it, at any depth) or, for a Group, has a
    /// Clip (that one Landmass). A nearer setting replaces those of the Groups around it.
    /// Empty when none.
    pub fn clip_targets(&self, id: Id) -> Vec<Id> {
        for at in std::iter::successors(Some(id), |&at| self.parent(at)) {
            match self.node(at) {
                Some(Node::Object(object)) if object.attached => {
                    return self.landmasses_of(self.layer_below(at));
                }
                Some(Node::Group(group)) if group.attached => {
                    return self.landmasses_of(self.layer_below(at));
                }
                Some(Node::Group(group)) => {
                    if let Some(clip) = group.clip {
                        return vec![clip];
                    }
                }
                _ => {}
            }
        }
        Vec::new()
    }

    /// The Landmasses in the Layer `layer`: itself if it is a Landmass, or every Landmass inside
    /// it, at any depth, if it is a Group.
    fn landmasses_of(&self, layer: Option<Id>) -> Vec<Id> {
        let mut found = Vec::new();
        let mut pending: Vec<Id> = layer.into_iter().collect();
        while let Some(at) = pending.pop() {
            match self.node(at) {
                Some(Node::Object(o)) if matches!(o.kind, ObjectKind::Landmass(_)) => {
                    found.push(at);
                }
                Some(Node::Group(_)) => pending.extend(self.children(Some(at)).iter().rev()),
                _ => {}
            }
        }
        found
    }

    /// `id` is hidden itself or through a Group above it, so it does not draw.
    pub fn is_hidden(&self, id: Id) -> bool {
        std::iter::successors(Some(id), |&n| self.parent(n)).any(|n| match self.node(n) {
            Some(Node::Group(group)) => !group.visible,
            Some(Node::Object(object)) => !object.visible,
            None => false,
        })
    }

    /// Whether Groups and Objects can be dragged into `id`: it must be a Group that is not
    /// locked, itself or through a Group above it. A locked Group refuses new content as well
    /// as edits to what it holds.
    pub fn accepts_children(&self, id: Id) -> bool {
        matches!(self.node(id), Some(Node::Group(_))) && !self.is_locked(id)
    }
}
