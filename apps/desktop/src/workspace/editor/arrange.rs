use starscript_core::Object;

use super::*;

/// How the arrange commands restack the selection among its siblings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrange {
    /// One place up the Stacking order.
    Forward,
    /// One place down.
    Backward,
    /// To the top of its parent.
    Front,
    /// To the bottom of its parent.
    Back,
}

impl Arrange {
    /// The name of the Undo step.
    pub fn label(self) -> &'static str {
        match self {
            Arrange::Forward => "Bring Forward",
            Arrange::Backward => "Send Backward",
            Arrange::Front => "Bring to Front",
            Arrange::Back => "Send to Back",
        }
    }

    /// `order` (bottom first) with the `moving` nodes restacked.
    fn restack(self, order: &[Id], moving: &HashSet<Id>) -> Vec<Id> {
        let mut out = order.to_vec();
        match self {
            Arrange::Front | Arrange::Back => {
                let (picked, rest): (Vec<Id>, Vec<Id>) =
                    order.iter().partition(|id| moving.contains(id));
                out = if self == Arrange::Front {
                    rest.into_iter().chain(picked).collect()
                } else {
                    picked.into_iter().chain(rest).collect()
                };
            }
            Arrange::Forward => {
                for i in (0..out.len().saturating_sub(1)).rev() {
                    if moving.contains(&out[i]) && !moving.contains(&out[i + 1]) {
                        out.swap(i, i + 1);
                    }
                }
            }
            Arrange::Backward => {
                for i in 1..out.len() {
                    if moving.contains(&out[i]) && !moving.contains(&out[i - 1]) {
                        out.swap(i, i - 1);
                    }
                }
            }
        }
        out
    }
}

impl Editor {
    /// The `Move`s that restack the selection, each node within its own parent. Locked nodes
    /// and Stamps of a Depth sort Layer stay where they are.
    fn arrange_commands(&self, how: Arrange) -> Vec<Command> {
        let map = &self.session.map();
        let mut parents: Vec<Option<Id>> = Vec::new();
        for &id in self.session.selection() {
            if map.node(id).is_some() && !parents.contains(&map.parent(id)) {
                parents.push(map.parent(id));
            }
        }
        let mut commands = Vec::new();
        for parent in parents {
            let depth_sorted =
                parent.is_some_and(|p| matches!(map.node(p), Some(Node::Group(g)) if g.depth_sort));
            let moving: HashSet<Id> = self
                .session
                .selection()
                .iter()
                .copied()
                .filter(|&id| map.parent(id) == parent && map.node(id).is_some())
                .filter(|&id| !map.is_locked(id))
                .filter(|&id| {
                    !(depth_sorted
                        && matches!(
                            map.node(id),
                            Some(Node::Object(Object {
                                kind: ObjectKind::Stamp(_),
                                ..
                            }))
                        ))
                })
                .collect();
            if moving.is_empty() || parent.is_some_and(|p| map.is_locked(p)) {
                continue;
            }
            let mut order = map.children(parent).to_vec();
            let target = how.restack(&order, &moving);
            for (index, &id) in target.iter().enumerate() {
                if order[index] != id {
                    commands.push(Command::Move { id, parent, index });
                    order.retain(|&o| o != id);
                    order.insert(index, id);
                }
            }
        }
        commands
    }

    /// Whether `how` would change the Stacking order of the selection.
    pub fn can_arrange(&self, how: Arrange) -> bool {
        !self.arrange_commands(how).is_empty()
    }

    /// Restacks the selection, as one Undo step named for what it did.
    pub fn arrange_selection(&mut self, how: Arrange) -> bool {
        let commands = self.arrange_commands(how);
        if commands.is_empty() {
            return false;
        }
        self.end_open_gesture();
        let done = self.in_gesture(how.label(), |g| {
            for command in commands {
                if !g.run(command) {
                    return Err(());
                }
            }
            Ok(())
        });
        matches!(done, Some(Ok(())))
    }
}
