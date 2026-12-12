//! Links, pinning and locking on a Map.

use std::collections::HashSet;

use super::Map;
use crate::id::Id;
use crate::node::Node;

impl Map {
    /// The members of the Link set `id` belongs to, `id` included, sorted. Empty when `id`
    /// is not linked, or is the only member of its set (a set of one links nothing).
    pub fn linked_with(&self, id: Id) -> Vec<Id> {
        let Some(members) = self
            .node(id)
            .and_then(Node::link)
            .and_then(|set| self.links.get(&set))
        else {
            return Vec::new();
        };
        if members.len() < 2 {
            return Vec::new();
        }
        let mut members: Vec<Id> = members.iter().copied().collect();
        members.sort();
        members
    }

    /// The members of the Link set of `id`, `id` included, when it shares the set with at
    /// least one other node.
    pub(crate) fn link_members(&self, id: Id) -> Option<&HashSet<Id>> {
        let set = self.node(id).and_then(Node::link)?;
        self.links.get(&set).filter(|members| members.len() > 1)
    }

    /// Whether `id` is linked to at least one other node.
    pub fn is_linked(&self, id: Id) -> bool {
        let Some(set) = self.node(id).and_then(Node::link) else {
            return false;
        };
        self.links
            .get(&set)
            .is_some_and(|members| members.len() > 1)
    }

    /// The Objects that move or transform along with `ids` because of Links: the Objects
    /// of every linked node (Objects inside a linked Group, at any depth), except those in
    /// `ids` themselves, sorted. Fails if anything in a touched set is locked, itself or
    /// through a Group above it, or a linked Group holds something locked: then nothing
    /// moves, so linked nodes never drift apart.
    pub fn linked_movers(&self, ids: &[Id]) -> Result<Vec<Id>, crate::CommandError> {
        let listed: HashSet<Id> = ids.iter().copied().collect();
        let mut seen: HashSet<Id> = HashSet::new();
        let mut movers = Vec::new();
        for &id in ids {
            let members = self.linked_with(id);
            if members.is_empty() {
                continue;
            }
            for member in members {
                if let Some(locked) = self.locked_in_branch(member) {
                    return Err(crate::CommandError::LinkedLocked { target: id, locked });
                }
                let mut pending = vec![member];
                while let Some(at) = pending.pop() {
                    match self.node(at) {
                        Some(Node::Group(_)) => pending.extend(self.children(Some(at))),
                        Some(Node::Object(_)) if !listed.contains(&at) && seen.insert(at) => {
                            movers.push(at);
                        }
                        _ => {}
                    }
                }
            }
        }
        movers.sort();
        Ok(movers)
    }

    /// The first locked node among `id`, the Groups above it and everything inside it.
    fn locked_in_branch(&self, id: Id) -> Option<Id> {
        if self.node(id).is_some_and(Node::locked) {
            return Some(id);
        }
        if let Some(group) = self.locked_ancestor(id) {
            return Some(group);
        }
        let mut pending = self.children(Some(id)).to_vec();
        while let Some(at) = pending.pop() {
            if self.node(at).is_some_and(Node::locked) {
                return Some(at);
            }
            pending.extend(self.children(Some(at)));
        }
        None
    }

    /// `id` is pinned to the Canvas: an Object that is itself, or a node inside a pinned Group.
    pub fn is_pinned(&self, id: Id) -> bool {
        std::iter::successors(Some(id), |&n| self.parent(n)).any(|n| match self.node(n) {
            Some(Node::Object(object)) => object.move_locked,
            Some(Node::Group(group)) => group.pinned,
            None => false,
        })
    }

    /// The nearest pinned Group above `id`, the one that makes `id` "pinned by parent".
    pub fn pinned_ancestor(&self, id: Id) -> Option<Id> {
        std::iter::successors(self.parent(id), |&p| self.parent(p))
            .find(|&ancestor| matches!(self.node(ancestor), Some(Node::Group(l)) if l.pinned))
    }

    /// `id` is locked itself or through a Group above it.
    pub fn is_locked(&self, id: Id) -> bool {
        std::iter::successors(Some(id), |&n| self.parent(n))
            .any(|n| self.node(n).is_some_and(Node::locked))
    }

    /// The nearest locked Group above `id`, the one that makes `id` "locked by parent".
    pub fn locked_ancestor(&self, id: Id) -> Option<Id> {
        std::iter::successors(self.parent(id), |&p| self.parent(p))
            .find(|&ancestor| self.node(ancestor).is_some_and(Node::locked))
    }

    /// `id` is locked only through a Group above it, not by its own Lock.
    pub fn locked_by_parent(&self, id: Id) -> bool {
        self.node(id).is_some_and(|node| !node.locked()) && self.locked_ancestor(id).is_some()
    }

    /// Moves `id` in the Link index from set `was` to set `now`.
    pub(crate) fn relink(&mut self, id: Id, was: Option<Id>, now: Option<Id>) {
        if let Some(set) = was
            && let Some(members) = self.links.get_mut(&set)
        {
            members.remove(&id);
            if members.is_empty() {
                self.links.remove(&set);
            }
        }
        if let Some(set) = now {
            self.links.entry(set).or_default().insert(id);
        }
    }
}
