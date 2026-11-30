//! Bring Forward, Send Backward, Bring to Front and Send to Back (issue 770): the selection
//! moves up or down the Stacking order, each Group or Object within its own parent, as one
//! Undo step of `Move`s.

use std::collections::{BTreeMap, HashSet};

use super::*;
use crate::layer_tree::is_depth_sorted_stamp;

/// Which way an arrange action moves the selection in the Stacking order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrange {
    /// One place up, past the next sibling that isn't moving.
    Forward,
    /// One place down.
    Backward,
    /// To the top of its parent.
    Front,
    /// To the bottom of its parent.
    Back,
}

impl Arrange {
    /// The menu command that runs it.
    pub fn command(self) -> crate::menu::Command {
        use crate::menu::Command as C;
        match self {
            Arrange::Forward => C::BringForward,
            Arrange::Backward => C::SendBackward,
            Arrange::Front => C::BringToFront,
            Arrange::Back => C::SendToBack,
        }
    }

    /// The four, in menu order.
    pub const ALL: [Arrange; 4] = [
        Arrange::Forward,
        Arrange::Backward,
        Arrange::Front,
        Arrange::Back,
    ];

    /// The name of the action, and of its Undo step.
    pub fn label(self) -> &'static str {
        match self {
            Arrange::Forward => "Bring Forward",
            Arrange::Backward => "Send Backward",
            Arrange::Front => "Bring to Front",
            Arrange::Back => "Send to Back",
        }
    }
}

/// The `Move`s that arrange `ids` (Groups or Objects, none inside another) `way`, each within
/// its own parent, keeping their order among themselves. A locked one, or one in a locked
/// Group, stays where it is, as does a Stamp in a Depth sort Group, which is drawn by its
/// Anchor and not by its place. Empty when nothing would move.
pub(super) fn plan(map: &Map, ids: &[Id], way: Arrange) -> Vec<Command> {
    let movable: HashSet<Id> = ids
        .iter()
        .copied()
        .filter(|&id| map.contains(id) && !map.is_locked(id) && !is_depth_sorted_stamp(map, id))
        .collect();
    // By parent, in a fixed order, so the same selection always plans the same Moves.
    let mut parents: BTreeMap<Vec<usize>, Option<Id>> = BTreeMap::new();
    for &id in &movable {
        let parent = map.parent(id);
        let path = parent.map_or_else(Vec::new, |p| tree_path(map, p));
        parents.insert(path, parent);
    }
    let mut commands = Vec::new();
    for parent in parents.into_values() {
        let before = map.children(parent).to_vec();
        let after = arranged(&before, &movable, way);
        commands.extend(moves(parent, before, &after));
    }
    commands
}

/// Where `id` is in the tree: its index under each ancestor, from the top level down.
fn tree_path(map: &Map, id: Id) -> Vec<usize> {
    let mut path: Vec<usize> = std::iter::successors(Some(id), |&n| map.parent(n))
        .map(|n| {
            map.children(map.parent(n))
                .iter()
                .position(|&c| c == n)
                .unwrap_or(0)
        })
        .collect();
    path.reverse();
    path
}

/// `order` (bottom first) with the members of `moving` arranged `way`.
fn arranged(order: &[Id], moving: &HashSet<Id>, way: Arrange) -> Vec<Id> {
    let (picked, rest): (Vec<Id>, Vec<Id>) = order.iter().partition(|id| moving.contains(id));
    match way {
        Arrange::Front => [rest, picked].concat(),
        Arrange::Back => [picked, rest].concat(),
        Arrange::Forward => {
            let mut next = order.to_vec();
            // From the top down, so a run of moving ones at the top stays put and the rest
            // each step over the one above.
            for i in (0..next.len().saturating_sub(1)).rev() {
                if moving.contains(&next[i]) && !moving.contains(&next[i + 1]) {
                    next.swap(i, i + 1);
                }
            }
            next
        }
        Arrange::Backward => {
            let mut next = order.to_vec();
            for i in 1..next.len() {
                if moving.contains(&next[i]) && !moving.contains(&next[i - 1]) {
                    next.swap(i, i - 1);
                }
            }
            next
        }
    }
}

/// The `Move`s within `parent` that turn `order` into `target`, the same children reordered.
fn moves(parent: Option<Id>, mut order: Vec<Id>, target: &[Id]) -> Vec<Command> {
    let mut commands = Vec::new();
    for (index, &id) in target.iter().enumerate() {
        if order.get(index) == Some(&id) {
            continue;
        }
        let Some(from) = order.iter().position(|&n| n == id) else {
            continue;
        };
        order.remove(from);
        order.insert(index, id);
        // Move counts the index after the node leaves its old place, as `order` does here.
        commands.push(Command::Move { id, parent, index });
    }
    commands
}

impl Editor {
    /// Whether arranging the selection `way` would move anything.
    pub fn can_arrange(&self, way: Arrange) -> bool {
        !plan(&self.map, &self.selected_roots(), way).is_empty()
    }

    /// Whether arranging `ids` (none inside another) `way` would move anything.
    pub fn can_arrange_ids(&self, ids: &[Id], way: Arrange) -> bool {
        !plan(&self.map, ids, way).is_empty()
    }

    /// Arranges the selection `way` as one Undo step named for it, keeping the Selection.
    /// Returns whether anything moved.
    pub fn arrange_selection(&mut self, way: Arrange) -> bool {
        let commands = plan(&self.map, &self.selected_roots(), way);
        if commands.is_empty() {
            return false;
        }
        self.in_gesture(way.label(), |gesture| {
            for command in commands {
                if !gesture.run(command) {
                    return Err(());
                }
            }
            Ok(())
        })
        .is_some_and(|result| result.is_ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ssmap_core::{Canvas, DistanceUnit, MultiPolygon, Polygon, Scale};

    fn square(min: f64) -> MultiPolygon {
        MultiPolygon(vec![Polygon {
            exterior: vec![
                [min, min],
                [min + 10.0, min],
                [min + 10.0, min + 10.0],
                [min, min + 10.0],
            ],
            holes: vec![],
        }])
    }

    /// An Editor with `n` Landmasses in one Group, bottom first, and the Group.
    fn stack(n: usize) -> (Editor, Id, Vec<Id>) {
        let mut editor = Editor::new(Map::new(Canvas::new(
            100,
            100,
            Scale::new(1.0, DistanceUnit::Miles),
        )));
        let group = editor.new_empty_group().unwrap();
        let ids = (0..n)
            .map(|i| {
                let id = Id::new();
                editor
                    .run(Command::CreateLandmass {
                        id,
                        parent: Some(group),
                        index: None,
                        geometry: square(i as f64 * 10.0),
                        fill: None,
                    })
                    .unwrap();
                id
            })
            .collect();
        (editor, group, ids)
    }

    fn order(editor: &Editor, group: Id) -> Vec<Id> {
        editor.map.children(Some(group)).to_vec()
    }

    #[test]
    fn one_object_moves_one_place_or_to_the_end() {
        let (mut editor, group, ids) = stack(4);
        let [a, b, c, d] = ids[..] else { panic!() };
        editor.select(vec![b]);
        assert!(editor.arrange_selection(Arrange::Forward));
        assert_eq!(order(&editor, group), [a, c, b, d]);
        assert_eq!(editor.undo_label(), Some("Bring Forward"));
        assert!(editor.arrange_selection(Arrange::Front));
        assert_eq!(order(&editor, group), [a, c, d, b]);
        assert_eq!(editor.undo_label(), Some("Bring to Front"));
        assert!(editor.arrange_selection(Arrange::Backward));
        assert_eq!(order(&editor, group), [a, c, b, d]);
        assert_eq!(editor.undo_label(), Some("Send Backward"));
        assert!(editor.arrange_selection(Arrange::Back));
        assert_eq!(order(&editor, group), [b, a, c, d]);
        assert_eq!(editor.undo_label(), Some("Send to Back"));
        // Still selected, and one Undo step each.
        assert_eq!(editor.selection(), [b]);
        editor.undo();
        assert_eq!(order(&editor, group), [a, c, b, d]);
    }

    #[test]
    fn at_the_top_or_bottom_there_is_nothing_to_do() {
        let (mut editor, group, ids) = stack(3);
        editor.select(vec![ids[2]]);
        assert!(!editor.can_arrange(Arrange::Forward));
        assert!(!editor.can_arrange(Arrange::Front));
        assert!(editor.can_arrange(Arrange::Backward));
        assert!(editor.can_arrange(Arrange::Back));
        let label = editor.undo_label().map(str::to_owned);
        assert!(!editor.arrange_selection(Arrange::Front));
        assert_eq!(editor.undo_label().map(str::to_owned), label);
        assert_eq!(order(&editor, group), ids);
        editor.select(vec![ids[0]]);
        assert!(!editor.can_arrange(Arrange::Backward));
        assert!(!editor.can_arrange(Arrange::Back));
        editor.select(Vec::new());
        assert!(Arrange::ALL.iter().all(|&way| !editor.can_arrange(way)));
    }

    #[test]
    fn several_keep_their_order_among_themselves() {
        let (mut editor, group, ids) = stack(5);
        let [a, b, c, d, e] = ids[..] else { panic!() };
        editor.select(vec![d, a, c]);
        assert!(editor.arrange_selection(Arrange::Forward));
        // c and d step past e together; a steps past b.
        assert_eq!(order(&editor, group), [b, a, e, c, d]);
        assert!(editor.arrange_selection(Arrange::Front));
        assert_eq!(order(&editor, group), [b, e, a, c, d]);
        assert!(editor.arrange_selection(Arrange::Back));
        assert_eq!(order(&editor, group), [a, c, d, b, e]);
        // A run already at the bottom stays, and so does nothing else.
        assert!(!editor.can_arrange(Arrange::Backward));
        assert!(editor.arrange_selection(Arrange::Forward));
        assert_eq!(order(&editor, group), [b, a, c, d, e]);
    }

    #[test]
    fn each_moves_within_its_own_group() {
        let (mut editor, first, ids) = stack(2);
        let second = editor.new_empty_group().unwrap();
        let others: Vec<Id> = (0..2)
            .map(|i| {
                let id = Id::new();
                editor
                    .run(Command::CreateLandmass {
                        id,
                        parent: Some(second),
                        index: None,
                        geometry: square(50.0 + i as f64 * 10.0),
                        fill: None,
                    })
                    .unwrap();
                id
            })
            .collect();
        let groups = editor.map.children(None).to_vec();
        editor.select(vec![ids[0], others[0]]);
        assert!(editor.arrange_selection(Arrange::Front));
        assert_eq!(order(&editor, first), [ids[1], ids[0]]);
        assert_eq!(order(&editor, second), [others[1], others[0]]);
        assert_eq!(editor.map.children(None), groups);
        // One Undo step for both Groups.
        editor.undo();
        assert_eq!(order(&editor, first), ids);
        assert_eq!(order(&editor, second), others);
    }

    #[test]
    fn a_group_moves_among_its_siblings() {
        let (mut editor, first, _) = stack(1);
        let second = editor.new_empty_group().unwrap();
        let top = editor.map.children(None).to_vec();
        assert_eq!(top, [first, second]);
        editor.select(vec![second]);
        assert!(editor.arrange_selection(Arrange::Back));
        assert_eq!(editor.map.children(None), [second, first]);
    }

    #[test]
    fn a_locked_object_or_one_in_a_locked_group_stays() {
        let (mut editor, group, ids) = stack(3);
        editor
            .run(Command::SetLocked {
                id: ids[0],
                locked: true,
            })
            .unwrap();
        editor.select(vec![ids[0]]);
        assert!(!editor.can_arrange(Arrange::Front));
        // With another selected, only that one moves.
        editor.select(vec![ids[0], ids[1]]);
        assert!(editor.arrange_selection(Arrange::Front));
        assert_eq!(order(&editor, group), [ids[0], ids[2], ids[1]]);

        editor
            .run(Command::SetLocked {
                id: group,
                locked: true,
            })
            .unwrap();
        editor.select(vec![ids[2]]);
        assert!(Arrange::ALL.iter().all(|&way| !editor.can_arrange(way)));
    }
}
