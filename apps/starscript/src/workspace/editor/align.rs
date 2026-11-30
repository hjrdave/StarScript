//! Alignment and distribute: line up the selected Objects, or put one on its Canvas or Art board.

use super::*;
use ssmap_core::Membership;

use crate::handles;

/// Which edge or centre line the selection is lined up on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Alignment {
    /// The left edges.
    Left,
    /// The centres, left to right.
    Centre,
    /// The right edges.
    Right,
    /// The top edges.
    Top,
    /// The centres, top to bottom.
    Middle,
    /// The bottom edges.
    Bottom,
}

impl Alignment {
    /// What the action is called in the menu, the Undo list and the Properties panel.
    pub fn label(self) -> &'static str {
        match self {
            Alignment::Left => "Align Left",
            Alignment::Centre => "Align Centre",
            Alignment::Right => "Align Right",
            Alignment::Top => "Align Top",
            Alignment::Middle => "Align Middle",
            Alignment::Bottom => "Align Bottom",
        }
    }

    /// The axis (0 across, 1 down) the alignment moves along, and where on the box it lines
    /// up: 0 at the near edge, 0.5 at the centre, 1 at the far edge.
    fn axis_and_anchor(self) -> (usize, f64) {
        match self {
            Alignment::Left => (0, 0.0),
            Alignment::Centre => (0, 0.5),
            Alignment::Right => (0, 1.0),
            Alignment::Top => (1, 0.0),
            Alignment::Middle => (1, 0.5),
            Alignment::Bottom => (1, 1.0),
        }
    }
}

/// The direction the selection is spread out in.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Distribution {
    /// Equal gaps from left to right.
    Horizontally,
    /// Equal gaps from top to bottom.
    Vertically,
}

impl Distribution {
    /// What the action is called in the menu, the Undo list and the Properties panel.
    pub fn label(self) -> &'static str {
        match self {
            Distribution::Horizontally => "Distribute Horizontally",
            Distribution::Vertically => "Distribute Vertically",
        }
    }

    fn axis(self) -> usize {
        match self {
            Distribution::Horizontally => 0,
            Distribution::Vertically => 1,
        }
    }
}

/// Objects that move as one: a Link set, or an Object on its own.
struct Unit {
    members: Vec<Id>,
    bounds: Bounds,
    /// Some member is locked or pinned, so the unit stays where it is.
    fixed: bool,
}

impl Editor {
    /// Whether the selection holds an Object to align to its board.
    pub fn can_align(&self) -> bool {
        self.selection
            .iter()
            .any(|&id| matches!(self.map.node(id), Some(Node::Object(_))))
    }

    /// Whether the selection holds two or more Objects to distribute. Linked ones count
    /// as one.
    pub fn can_distribute(&self) -> bool {
        self.unit_sets().len() > 2
    }

    /// Lines the selected Objects up on `how`, or the one selected Object (with what it is
    /// Linked to) up on its Canvas or Art board, as one Undo step. Locked and pinned Objects
    /// stay where they are, and the status says so. Returns whether anything moved.
    pub fn align_selection(&mut self, how: Alignment) -> bool {
        let units = self.units();
        let Some(target) = self.align_target(&units) else {
            return false;
        };
        let (axis, anchor) = how.axis_and_anchor();
        let line = target.min[axis] + (target.max[axis] - target.min[axis]) * anchor;
        let moves = units
            .iter()
            .map(|unit| {
                let at = unit.bounds.min[axis]
                    + (unit.bounds.max[axis] - unit.bounds.min[axis]) * anchor;
                line - at
            })
            .collect();
        self.apply_shifts(how.label(), &units, axis, moves)
    }

    /// Spreads the selected Objects out so the gaps between them are equal, the outermost
    /// two staying put, as one Undo step. Needs three or more (a Link set counts as one).
    pub fn distribute_selection(&mut self, how: Distribution) -> bool {
        let axis = how.axis();
        let units = self.units();
        if units.len() < 3 {
            return false;
        }
        let mut order: Vec<usize> = (0..units.len()).collect();
        order.sort_by(|&a, &b| units[a].bounds.min[axis].total_cmp(&units[b].bounds.min[axis]));
        let first = units[order[0]].bounds.min[axis];
        let last = units
            .iter()
            .map(|unit| unit.bounds.max[axis])
            .fold(f64::MIN, f64::max);
        let sizes: f64 = units
            .iter()
            .map(|unit| unit.bounds.max[axis] - unit.bounds.min[axis])
            .sum();
        let gap = (last - first - sizes) / (units.len() - 1) as f64;
        let mut moves = vec![0.0; units.len()];
        let mut at = first;
        for &index in &order {
            let unit = &units[index];
            moves[index] = at - unit.bounds.min[axis];
            at += unit.bounds.max[axis] - unit.bounds.min[axis] + gap;
        }
        self.apply_shifts(how.label(), &units, axis, moves)
    }

    /// The box to line up on: all the units' combined box for two or more, or the board the
    /// lone unit is on.
    fn align_target(&self, units: &[Unit]) -> Option<Rect> {
        let [only] = units else {
            let all: Vec<[f64; 2]> = units
                .iter()
                .flat_map(|unit| [unit.bounds.min, unit.bounds.max])
                .collect();
            let bounds = Bounds::around(&all)?;
            return Some(Rect {
                min: bounds.min,
                max: bounds.max,
            });
        };
        let board = match self.map.node(*only.members.first()?) {
            Some(Node::Object(object)) => match object.membership {
                Membership::Board(id) => self.map.board(id),
                Membership::Canvas | Membership::OffCanvas => None,
            },
            _ => None,
        };
        let centre = only.bounds.centre();
        let board = match board {
            Some(board) => Some(board),
            None => match self.map.membership_at(centre) {
                Membership::Board(id) => self.map.board(id),
                _ => None,
            },
        };
        Some(match board {
            Some(board) => board.canvas.rect(),
            None => self.map.canvas().rect(),
        })
    }

    /// The selected Objects grouped into units. A Link set is one unit, whether one or all of
    /// its members are selected. Groups in the selection stand for their Objects only
    /// through Links.
    fn unit_sets(&self) -> Vec<Vec<Id>> {
        let mut sets: Vec<Vec<Id>> = Vec::new();
        for &id in &self.selection {
            if !matches!(self.map.node(id), Some(Node::Object(_))) {
                continue;
            }
            let linked = self.map.linked_with(id);
            let mut members = Vec::new();
            for node in if linked.is_empty() { vec![id] } else { linked } {
                self.collect_objects(node, &mut members);
            }
            sets.push(members);
        }
        // A node in two sets (an Object linked inside a linked Group) joins them.
        let mut merged: Vec<Vec<Id>> = Vec::new();
        for set in sets {
            let (touching, rest): (Vec<_>, Vec<_>) = merged
                .into_iter()
                .partition(|other| other.iter().any(|id| set.contains(id)));
            merged = rest;
            let mut joined = set;
            for other in touching {
                for id in other {
                    if !joined.contains(&id) {
                        joined.push(id);
                    }
                }
            }
            merged.push(joined);
        }
        merged
    }

    /// The selected units with each one's box.
    fn units(&mut self) -> Vec<Unit> {
        self.unit_sets()
            .into_iter()
            .filter_map(|members| {
                let bounds = Bounds::of_ids(self, &members)?;
                let fixed = members.iter().any(|&id| {
                    self.map.is_locked(id)
                        || matches!(self.map.node(id), Some(Node::Object(o)) if o.move_locked)
                });
                Some(Unit {
                    members,
                    bounds,
                    fixed,
                })
            })
            .collect()
    }

    /// Pushes the Objects at `node` (the node itself, or those inside a Group) onto `out`.
    fn collect_objects(&self, node: Id, out: &mut Vec<Id>) {
        let mut pending = vec![node];
        while let Some(at) = pending.pop() {
            match self.map.node(at) {
                Some(Node::Group(_)) => pending.extend(self.map.children(Some(at))),
                Some(Node::Object(_)) if !out.contains(&at) => out.push(at),
                _ => {}
            }
        }
    }

    /// Moves each unit by its shift along `axis` (the same moves the Select drag makes),
    /// all as one Undo step. Fixed units don't move, and the status names them.
    fn apply_shifts(&mut self, label: &str, units: &[Unit], axis: usize, shifts: Vec<f64>) -> bool {
        let mut commands = Vec::new();
        let mut stayed = Vec::new();
        for (unit, shift) in units.iter().zip(shifts) {
            if shift.abs() < 1e-9 {
                continue;
            }
            if unit.fixed {
                stayed.extend(unit.members.iter().copied());
                continue;
            }
            let mut delta = [0.0, 0.0];
            delta[axis] = shift;
            let mut outlines = Vec::new();
            for &id in &unit.members {
                if let Some(label) = self.label(id) {
                    commands.push(Command::SetLabel {
                        id,
                        label: Box::new(handles::moved(label, delta)),
                    });
                } else if let Some(stamp) = self.stamp(id) {
                    commands.push(Command::SetStamp {
                        id,
                        stamp: Box::new(handles::moved_stamp(stamp, delta)),
                    });
                } else {
                    outlines.push(id);
                }
            }
            if !outlines.is_empty() {
                commands.push(Command::Translate {
                    ids: outlines,
                    offset: delta,
                });
            }
        }
        if let Some(&id) = stayed.first() {
            let name = node_name(&self.map, id);
            self.info(format!(
                "“{name}” is locked, so it stayed where it is{}",
                if stayed.len() > 1 {
                    " (with the others)"
                } else {
                    ""
                }
            ));
        }
        if commands.is_empty() {
            return false;
        }
        self.end_open_gesture();
        let moved = self.in_gesture(label, |g| {
            for command in commands {
                if !g.run(command) {
                    return Err(());
                }
            }
            Ok(())
        });
        matches!(moved, Some(Ok(())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ssmap_core::asset::{PackLibrary, PackRoots};
    use ssmap_core::{DistanceUnit, Polygon, Scale};

    fn editor() -> Editor {
        let roots = PackRoots {
            built_in: std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../crates/core/tests/packs"),
            user: None,
        };
        let (library, _) = PackLibrary::load(&roots);
        let mut editor = Editor::new(Map::new(ssmap_core::Canvas::new(
            400,
            300,
            Scale::new(1.0, DistanceUnit::Miles),
        )));
        editor.set_sprites(crate::editor::SpriteStore::new(Arc::new(library)));
        editor
    }

    fn square(x: f64, y: f64, size: f64) -> MultiPolygon {
        MultiPolygon(vec![Polygon {
            exterior: vec![[x, y], [x + size, y], [x + size, y + size], [x, y + size]],
            holes: Vec::new(),
        }])
    }

    fn group(editor: &mut Editor) -> Id {
        editor.new_empty_group().unwrap()
    }

    /// A Landmass of `size` with its top-left corner at (x, y), free to move.
    fn landmass(editor: &mut Editor, group: Id, x: f64, y: f64, size: f64) -> Id {
        let id = Id::new();
        let create = Command::CreateLandmass {
            id,
            parent: Some(group),
            index: None,
            geometry: square(x, y, size),
            fill: None,
        };
        assert!(editor.run(create).is_ok());
        let unpin = Command::SetMoveLocked { id, locked: false };
        assert!(editor.run(unpin).is_ok());
        id
    }

    fn stamp(editor: &mut Editor, group: Id, x: f64, y: f64) -> Id {
        let id = Id::new();
        let create = Command::CreateStamp {
            id,
            parent: Some(group),
            index: None,
            stamp: Box::new(Stamp::new("test-pack/tree".parse().unwrap(), [x, y])),
        };
        assert!(editor.run(create).is_ok());
        id
    }

    fn label(editor: &mut Editor, group: Id, x: f64, y: f64) -> Id {
        let id = Id::new();
        let label = Label {
            text: "Hills".into(),
            position: [x, y],
            ..Label::default()
        };
        let create = Command::CreateLabel {
            id,
            parent: Some(group),
            index: None,
            label: Box::new(label),
        };
        assert!(editor.run(create).is_ok());
        id
    }

    fn bounds(editor: &mut Editor, id: Id) -> Bounds {
        Bounds::of_ids(editor, &[id]).unwrap()
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} != {b}");
    }

    #[test]
    fn each_alignment_lines_the_boxes_up_on_the_chosen_edge_or_centre() {
        for how in [
            Alignment::Left,
            Alignment::Centre,
            Alignment::Right,
            Alignment::Top,
            Alignment::Middle,
            Alignment::Bottom,
        ] {
            let mut editor = editor();
            let g = group(&mut editor);
            let ids = [
                landmass(&mut editor, g, 10.0, 20.0, 30.0),
                landmass(&mut editor, g, 100.0, 70.0, 10.0),
                landmass(&mut editor, g, 200.0, 5.0, 50.0),
            ];
            editor.select(ids.to_vec());
            assert!(editor.align_selection(how), "{how:?}");
            assert_eq!(editor.undo_label(), Some(how.label()));
            let (axis, anchor) = how.axis_and_anchor();
            let lines: Vec<f64> = ids
                .iter()
                .map(|&id| {
                    let b = bounds(&mut editor, id);
                    b.min[axis] + (b.max[axis] - b.min[axis]) * anchor
                })
                .collect();
            near(lines[0], lines[1]);
            near(lines[1], lines[2]);
            // One Undo step puts all of them back.
            editor.undo();
            assert_eq!(bounds(&mut editor, ids[1]).min, [100.0, 70.0]);
            assert_eq!(bounds(&mut editor, ids[2]).min, [200.0, 5.0]);
        }
    }

    #[test]
    fn align_left_moves_to_the_leftmost_edge_and_leaves_the_other_axis() {
        let mut editor = editor();
        let g = group(&mut editor);
        let a = landmass(&mut editor, g, 10.0, 20.0, 30.0);
        let b = landmass(&mut editor, g, 100.0, 70.0, 10.0);
        editor.select(vec![a, b]);
        assert!(editor.align_selection(Alignment::Left));
        assert_eq!(bounds(&mut editor, b).min, [10.0, 70.0]);
        assert_eq!(bounds(&mut editor, a).min, [10.0, 20.0]);
    }

    #[test]
    fn mixed_kinds_align_together() {
        let mut editor = editor();
        let g = group(&mut editor);
        let land = landmass(&mut editor, g, 50.0, 50.0, 20.0);
        let tree = stamp(&mut editor, g, 150.0, 120.0);
        let title = label(&mut editor, g, 250.0, 200.0);
        editor.select(vec![land, tree, title]);
        let left = [land, tree, title]
            .map(|id| bounds(&mut editor, id).min[0])
            .into_iter()
            .fold(f64::MAX, f64::min);
        assert!(editor.align_selection(Alignment::Left));
        for id in [land, tree, title] {
            near(bounds(&mut editor, id).min[0], left);
        }
        assert_eq!(editor.undo_label(), Some("Align Left"));
        editor.undo();
        assert_eq!(editor.stamp(tree).unwrap().position, [150.0, 120.0]);
        assert_eq!(editor.label(title).unwrap().position, [250.0, 200.0]);
    }

    #[test]
    fn distributing_makes_the_gaps_equal_and_keeps_the_outer_two() {
        for how in [Distribution::Horizontally, Distribution::Vertically] {
            let mut editor = editor();
            let g = group(&mut editor);
            let (a, b, c, d) = if how == Distribution::Horizontally {
                (
                    landmass(&mut editor, g, 0.0, 0.0, 10.0),
                    landmass(&mut editor, g, 20.0, 0.0, 20.0),
                    landmass(&mut editor, g, 50.0, 0.0, 10.0),
                    landmass(&mut editor, g, 200.0, 0.0, 10.0),
                )
            } else {
                (
                    landmass(&mut editor, g, 0.0, 0.0, 10.0),
                    landmass(&mut editor, g, 0.0, 20.0, 20.0),
                    landmass(&mut editor, g, 0.0, 50.0, 10.0),
                    landmass(&mut editor, g, 0.0, 200.0, 10.0),
                )
            };
            editor.select(vec![a, b, c, d]);
            assert!(editor.can_distribute());
            assert!(editor.distribute_selection(how));
            assert_eq!(editor.undo_label(), Some(how.label()));
            let axis = how.axis();
            let boxes: Vec<Bounds> = [a, b, c, d].map(|id| bounds(&mut editor, id)).to_vec();
            near(boxes[0].min[axis], 0.0);
            near(boxes[3].min[axis], 200.0);
            let gap = boxes[1].min[axis] - boxes[0].max[axis];
            near(gap, boxes[2].min[axis] - boxes[1].max[axis]);
            near(gap, boxes[3].min[axis] - boxes[2].max[axis]);
            editor.undo();
            assert_eq!(bounds(&mut editor, b).min[axis], 20.0);
        }
    }

    #[test]
    fn distributing_needs_three_and_counts_a_link_set_once() {
        let mut editor = editor();
        let g = group(&mut editor);
        let a = landmass(&mut editor, g, 0.0, 0.0, 10.0);
        let b = landmass(&mut editor, g, 100.0, 0.0, 10.0);
        editor.select(vec![a, b]);
        assert!(!editor.can_distribute());
        assert!(!editor.distribute_selection(Distribution::Horizontally));
        let c = landmass(&mut editor, g, 300.0, 0.0, 10.0);
        editor.select(vec![b, c]);
        assert!(editor.link_selection());
        editor.select(vec![a, b, c]);
        assert!(!editor.can_distribute());
    }

    #[test]
    fn one_object_aligns_to_the_canvas() {
        let mut editor = editor();
        let g = group(&mut editor);
        let land = landmass(&mut editor, g, 50.0, 60.0, 20.0);
        editor.select(vec![land]);
        assert!(editor.align_selection(Alignment::Centre));
        assert!(editor.align_selection(Alignment::Bottom));
        let b = bounds(&mut editor, land);
        near((b.min[0] + b.max[0]) / 2.0, 200.0);
        near(b.max[1], 300.0);
        assert!(editor.align_selection(Alignment::Left));
        near(bounds(&mut editor, land).min[0], 0.0);
    }

    #[test]
    fn one_object_on_an_art_board_aligns_to_that_board() {
        let mut editor = editor();
        let board = Id::new();
        let create = Command::CreateBoard {
            id: board,
            name: None,
            origin: [1000.0, 0.0],
            width: 200,
            height: 100,
            index: None,
        };
        assert!(editor.run(create).is_ok());
        let g = group(&mut editor);
        let land = landmass(&mut editor, g, 1050.0, 10.0, 20.0);
        let member = Command::SetMembership {
            ids: vec![land],
            membership: Membership::Board(board),
        };
        assert!(editor.run(member).is_ok());
        editor.select(vec![land]);
        assert!(editor.align_selection(Alignment::Right));
        near(bounds(&mut editor, land).max[0], 1200.0);
        assert!(editor.align_selection(Alignment::Middle));
        let b = bounds(&mut editor, land);
        near((b.min[1] + b.max[1]) / 2.0, 50.0);
    }

    #[test]
    fn a_link_set_moves_as_one_unit() {
        let mut editor = editor();
        let g = group(&mut editor);
        let a = landmass(&mut editor, g, 100.0, 0.0, 10.0);
        let b = landmass(&mut editor, g, 140.0, 0.0, 10.0);
        let c = landmass(&mut editor, g, 0.0, 0.0, 10.0);
        editor.select(vec![a, b]);
        assert!(editor.link_selection());
        // Only one of the pair is selected, yet the other goes with it.
        editor.select(vec![a, c]);
        assert!(editor.align_selection(Alignment::Left));
        assert_eq!(bounds(&mut editor, a).min[0], 0.0);
        assert_eq!(bounds(&mut editor, b).min[0], 40.0);
        editor.undo();
        assert_eq!(bounds(&mut editor, b).min[0], 140.0);
    }

    #[test]
    fn a_locked_object_stays_and_the_status_says_so() {
        let mut editor = editor();
        let g = group(&mut editor);
        let a = landmass(&mut editor, g, 100.0, 0.0, 10.0);
        let b = landmass(&mut editor, g, 0.0, 0.0, 10.0);
        let c = landmass(&mut editor, g, 50.0, 40.0, 10.0);
        assert!(
            editor
                .run(Command::SetLocked {
                    id: a,
                    locked: true
                })
                .is_ok()
        );
        editor.select(vec![a, b, c]);
        // Aligning left would move the locked one, which stays and is named.
        assert!(editor.align_selection(Alignment::Left));
        assert_eq!(bounds(&mut editor, a).min[0], 100.0);
        assert_eq!(bounds(&mut editor, c).min[0], 0.0);
        let notice = editor.notice().map(|toast| toast.text.clone());
        assert!(
            notice.as_ref().is_some_and(|text| text.contains("locked")),
            "{notice:?}"
        );
    }

    #[test]
    fn nothing_selected_aligns_nothing() {
        let mut editor = editor();
        assert!(!editor.can_align());
        assert!(!editor.align_selection(Alignment::Left));
    }
}
