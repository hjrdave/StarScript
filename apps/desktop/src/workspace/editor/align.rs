//! Align and distribute the selection (issue 772).
//!
//! What moves is a unit: a selected Object, or the Objects inside a selected Group, together
//! with everything Linked to them, so a Link set never comes apart. Its box is the one the
//! selection handles draw. Several units line up on the box around them all; a single unit lines
//! up on its board, the Canvas or its Artboard. A unit with a locked Object, or one pinned to
//! the Canvas, stays put.

use super::*;
use starscript_core::Membership;

/// Which edge or center line the selection lines up on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Alignment {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
}

impl Alignment {
    /// Every alignment, in the order the menus and the Properties panel list them.
    pub const ALL: [Alignment; 6] = [
        Alignment::Left,
        Alignment::Center,
        Alignment::Right,
        Alignment::Top,
        Alignment::Middle,
        Alignment::Bottom,
    ];

    /// The Undo step's name, as the menus show it.
    pub fn label(self) -> &'static str {
        match self {
            Alignment::Left => "Align Left",
            Alignment::Center => "Align Center",
            Alignment::Right => "Align Right",
            Alignment::Top => "Align Top",
            Alignment::Middle => "Align Middle",
            Alignment::Bottom => "Align Bottom",
        }
    }

    /// Its button in the Properties panel.
    pub fn icon(self) -> crate::icons::Icon {
        use crate::icons::Icon;
        match self {
            Alignment::Left => Icon::ObjectsAlignLeft,
            Alignment::Center => Icon::ObjectsAlignCenter,
            Alignment::Right => Icon::ObjectsAlignRight,
            Alignment::Top => Icon::ObjectsAlignTop,
            Alignment::Middle => Icon::ObjectsAlignMiddle,
            Alignment::Bottom => Icon::ObjectsAlignBottom,
        }
    }

    /// The axis it moves along (0 for x, 1 for y) and where on a box it lines up, from 0 (the
    /// left or top edge) to 1 (the right or bottom edge).
    fn axis_and_anchor(self) -> (usize, f64) {
        match self {
            Alignment::Left => (0, 0.0),
            Alignment::Center => (0, 0.5),
            Alignment::Right => (0, 1.0),
            Alignment::Top => (1, 0.0),
            Alignment::Middle => (1, 0.5),
            Alignment::Bottom => (1, 1.0),
        }
    }
}

/// Which way the selection is spread out with equal gaps.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Distribute {
    Horizontally,
    Vertically,
}

impl Distribute {
    /// Both, in menu order.
    pub const ALL: [Distribute; 2] = [Distribute::Horizontally, Distribute::Vertically];

    /// The Undo step's name, as the menus show it.
    pub fn label(self) -> &'static str {
        match self {
            Distribute::Horizontally => "Distribute Horizontally",
            Distribute::Vertically => "Distribute Vertically",
        }
    }

    /// Its button in the Properties panel.
    pub fn icon(self) -> crate::icons::Icon {
        match self {
            Distribute::Horizontally => crate::icons::Icon::DistributeHorizontally,
            Distribute::Vertically => crate::icons::Icon::DistributeVertically,
        }
    }

    fn axis(self) -> usize {
        match self {
            Distribute::Horizontally => 0,
            Distribute::Vertically => 1,
        }
    }
}

/// Objects that move as one, and the box around them.
struct Unit {
    objects: Vec<Id>,
    bounds: Bounds,
    /// Some Object in it is locked or pinned to the Canvas, so the unit can't move.
    stuck: bool,
}

impl Editor {
    /// The Objects of each unit the selection makes, in selection order.
    fn unit_sets(&self) -> Vec<Vec<Id>> {
        let mut sets: Vec<Vec<Id>> = Vec::new();
        for &id in self.session.selection() {
            let mut set = self.objects_under(id);
            for member in self.session.map().linked_with(id) {
                set.extend(self.objects_under(member));
            }
            set.sort();
            set.dedup();
            // Units that share an Object are one unit.
            let (joined, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut sets)
                .into_iter()
                .partition(|other| other.iter().any(|o| set.binary_search(o).is_ok()));
            sets = rest;
            for other in joined {
                set.extend(other);
            }
            set.sort();
            set.dedup();
            if !set.is_empty() {
                sets.push(set);
            }
        }
        sets
    }

    /// The selection as units with their boxes. Objects with no box (nothing to line up) are
    /// left out.
    fn align_units(&mut self) -> Vec<Unit> {
        self.unit_sets()
            .into_iter()
            .filter_map(|objects| {
                let bounds = Bounds::of_ids(self, &objects)?;
                let stuck = objects.iter().any(|&id| self.is_stuck(id));
                Some(Unit {
                    objects,
                    bounds,
                    stuck,
                })
            })
            .collect()
    }

    /// Whether `id` can't move: it is locked, or pinned to the Canvas.
    fn is_stuck(&self, id: Id) -> bool {
        self.session.map().is_locked(id) || self.session.map().is_pinned(id)
    }

    /// The Objects `id` is or holds.
    fn objects_under(&self, id: Id) -> Vec<Id> {
        let mut objects = Vec::new();
        let mut pending = vec![id];
        while let Some(at) = pending.pop() {
            match self.session.map().node(at) {
                Some(Node::Group(_)) => pending.extend(self.session.map().children(Some(at))),
                Some(Node::Object(_)) => objects.push(at),
                None => {}
            }
        }
        objects
    }

    /// The box of the board a lone unit lines up on: its Artboard, or else the Canvas.
    fn board_bounds(&self, unit: &Unit) -> Bounds {
        let membership = unit
            .objects
            .iter()
            .find_map(|&id| match self.session.map().node(id) {
                Some(Node::Object(object)) => Some(object.membership),
                _ => None,
            });
        let canvas = match membership {
            Some(Membership::Board(board)) => self
                .session
                .map()
                .board(board)
                .map_or_else(|| self.session.map().canvas(), |board| &board.canvas),
            _ => self.session.map().canvas(),
        };
        let rect = canvas.rect();
        Bounds {
            min: rect.min,
            max: rect.max,
        }
    }

    /// Whether anything selected can be aligned.
    pub fn can_align(&self) -> bool {
        !self.unit_sets().is_empty()
    }

    /// Whether the selection is at least three units, which distributing needs.
    pub fn can_distribute(&self) -> bool {
        self.unit_sets().len() >= 3
    }

    /// Lines the selection up on `align`: several units on the box around them, a single one
    /// on its board. One Undo step. Locked and pinned units stay put, and the status bar says so.
    pub fn align_selection(&mut self, align: Alignment) -> bool {
        // An edit still open, such as a field being typed in, is finished first.
        self.end_open_gesture();
        let units = self.align_units();
        let reference = match units.as_slice() {
            [] => return false,
            [unit] => self.board_bounds(unit),
            many => {
                let corners: Vec<[f64; 2]> = many
                    .iter()
                    .flat_map(|unit| [unit.bounds.min, unit.bounds.max])
                    .collect();
                let Some(around) = Bounds::around(&corners) else {
                    return false;
                };
                around
            }
        };
        let (axis, anchor) = align.axis_and_anchor();
        let line = reference.min[axis] + (reference.max[axis] - reference.min[axis]) * anchor;
        let moves = units
            .iter()
            .map(|unit| {
                let at = unit.bounds.min[axis]
                    + (unit.bounds.max[axis] - unit.bounds.min[axis]) * anchor;
                let mut offset = [0.0, 0.0];
                offset[axis] = line - at;
                (unit, offset)
            })
            .collect::<Vec<_>>();
        self.move_units(align.label(), &moves)
    }

    /// Spreads the selection out along `distribute` so the gaps between neighbouring units are
    /// equal, within the span from the outermost edges. Needs three units or more. One Undo
    /// step. Locked and pinned units stay put, and the status bar says so.
    pub fn distribute_selection(&mut self, distribute: Distribute) -> bool {
        self.end_open_gesture();
        let mut units = self.align_units();
        if units.len() < 3 {
            return false;
        }
        let axis = distribute.axis();
        let center = |unit: &Unit| unit.bounds.min[axis] + unit.bounds.max[axis];
        units.sort_by(|a, b| center(a).total_cmp(&center(b)));
        let size = |unit: &Unit| unit.bounds.max[axis] - unit.bounds.min[axis];
        // The span runs between the outermost edges: a wide unit whose center is not last can
        // still reach furthest.
        let start = units
            .iter()
            .map(|unit| unit.bounds.min[axis])
            .fold(f64::INFINITY, f64::min);
        let end = units
            .iter()
            .map(|unit| unit.bounds.max[axis])
            .fold(f64::NEG_INFINITY, f64::max);
        let filled: f64 = units.iter().map(size).sum();
        let gap = (end - start - filled) / (units.len() - 1) as f64;
        let mut at = start;
        let mut moves = Vec::with_capacity(units.len());
        for unit in &units {
            let mut offset = [0.0, 0.0];
            offset[axis] = at - unit.bounds.min[axis];
            moves.push((unit, offset));
            at += size(unit) + gap;
        }
        self.move_units(distribute.label(), &moves)
    }

    /// Moves each unit by its offset as one Undo step called `label`, leaving locked ones where
    /// they are, as are pinned ones. Returns whether anything moved.
    fn move_units(&mut self, label: &str, moves: &[(&Unit, [f64; 2])]) -> bool {
        // Below this, in Canvas units, a unit is already in place.
        const STILL: f64 = 1e-9;
        let mut commands = Vec::new();
        let mut held: Vec<Id> = Vec::new();
        for &(unit, offset) in moves {
            if offset[0].abs() < STILL && offset[1].abs() < STILL {
                continue;
            }
            if unit.stuck {
                held.extend(unit.objects.iter().copied().filter(|&id| self.is_stuck(id)));
                continue;
            }
            let mut outlines = Vec::new();
            for &id in &unit.objects {
                if let Some(label) = self.label(id) {
                    commands.push(Command::SetLabel {
                        id,
                        label: Box::new(crate::handles::moved(label, offset)),
                    });
                } else if let Some(stamp) = self.stamp(id) {
                    commands.push(Command::SetStamp {
                        id,
                        stamp: Box::new(crate::handles::moved_stamp(stamp, offset)),
                    });
                } else {
                    outlines.push(id);
                }
            }
            if !outlines.is_empty() {
                commands.push(Command::Translate {
                    ids: outlines,
                    offset,
                });
            }
        }
        match held.as_slice() {
            [] => {}
            [id] => {
                let name = node_name(self.session.map(), *id);
                let why = if self.session.map().is_locked(*id) {
                    "locked"
                } else {
                    "pinned to the Canvas"
                };
                self.info(format!("“{name}” is {why}, so it stayed where it was"));
            }
            many => self.info(format!(
                "{} locked or pinned Objects stayed where they were",
                many.len()
            )),
        }
        if commands.is_empty() {
            return false;
        }
        let moved = self.in_gesture(label, |gesture| {
            for command in commands {
                if !gesture.run(command) {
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
    use starscript_core::{Canvas, DistanceUnit, Polygon, Scale};

    fn rect(x: f64, y: f64, w: f64, h: f64) -> MultiPolygon {
        MultiPolygon(vec![Polygon {
            exterior: vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]],
            holes: Vec::new(),
        }])
    }

    fn editor() -> (Editor, Id) {
        let mut editor = Editor::new(Map::new(Canvas::new(
            400,
            300,
            Scale::new(1.0, DistanceUnit::Miles),
        )));
        let group = Id::new();
        assert!(
            editor
                .run(Command::CreateEmptyGroup {
                    id: group,
                    parent: None,
                    index: None,
                    name: "Land".into(),
                })
                .is_ok()
        );
        (editor, group)
    }

    /// A Landmass at `geometry`, not pinned, so it can move.
    fn land(editor: &mut Editor, group: Id, geometry: MultiPolygon) -> Id {
        let id = Id::new();
        assert!(
            editor
                .run(Command::CreateLandmass {
                    id,
                    parent: Some(group),
                    index: None,
                    geometry,
                    fill: None,
                })
                .is_ok()
        );
        assert!(
            editor
                .run(Command::SetMoveLocked { id, locked: false })
                .is_ok()
        );
        id
    }

    fn label(editor: &mut Editor, group: Id, at: [f64; 2]) -> Id {
        let id = Id::new();
        let label = Label {
            text: "Port Ash".into(),
            position: at,
            ..Label::default()
        };
        assert!(
            editor
                .run(Command::CreateLabel {
                    id,
                    parent: Some(group),
                    index: None,
                    label: Box::new(label),
                })
                .is_ok()
        );
        id
    }

    fn bounds(editor: &mut Editor, id: Id) -> Bounds {
        Bounds::of_ids(editor, &[id]).expect("a box")
    }

    /// Three Landmasses of different sizes, all selected.
    fn three() -> (Editor, [Id; 3]) {
        let (mut editor, group) = editor();
        let ids = [
            land(&mut editor, group, rect(10.0, 20.0, 30.0, 10.0)),
            land(&mut editor, group, rect(100.0, 60.0, 10.0, 40.0)),
            land(&mut editor, group, rect(200.0, 5.0, 50.0, 20.0)),
        ];
        editor.select(ids.to_vec());
        (editor, ids)
    }

    #[test]
    fn each_alignment_lines_the_selection_up_on_the_box_around_it_in_one_undo_step() {
        // Left 10, right 250, top 5, bottom 100.
        for (align, axis, edge, want) in [
            (Alignment::Left, 0, 0.0, 10.0),
            (Alignment::Right, 0, 1.0, 250.0),
            (Alignment::Center, 0, 0.5, 130.0),
            (Alignment::Top, 1, 0.0, 5.0),
            (Alignment::Bottom, 1, 1.0, 100.0),
            (Alignment::Middle, 1, 0.5, 52.5),
        ] {
            let (mut editor, ids) = three();
            let before: Vec<Bounds> = ids.iter().map(|&id| bounds(&mut editor, id)).collect();
            assert!(editor.align_selection(align), "{align:?}");
            for (n, &id) in ids.iter().enumerate() {
                let b = bounds(&mut editor, id);
                let at = b.min[axis] + (b.max[axis] - b.min[axis]) * edge;
                assert!((at - want).abs() < 1e-9, "{align:?} {n}: {at}");
                // The other axis doesn't move.
                let other = 1 - axis;
                assert_eq!(b.min[other], before[n].min[other], "{align:?} {n}");
            }
            assert_eq!(editor.undo_label(), Some(align.label()));
            editor.undo();
            for (n, &id) in ids.iter().enumerate() {
                assert_eq!(bounds(&mut editor, id), before[n], "{align:?} undo {n}");
            }
        }
    }

    #[test]
    fn distributing_makes_the_gaps_equal_and_keeps_the_ends() {
        let (mut editor, ids) = three();
        assert!(editor.distribute_selection(Distribute::Horizontally));
        let boxes: Vec<Bounds> = ids.iter().map(|&id| bounds(&mut editor, id)).collect();
        assert_eq!(boxes[0].min[0], 10.0);
        assert_eq!(boxes[2].max[0], 250.0);
        let gap_a = boxes[1].min[0] - boxes[0].max[0];
        let gap_b = boxes[2].min[0] - boxes[1].max[0];
        assert!((gap_a - gap_b).abs() < 1e-9, "{gap_a} {gap_b}");
        assert!((gap_a - 75.0).abs() < 1e-9, "{gap_a}");
        assert_eq!(editor.undo_label(), Some("Distribute Horizontally"));

        // Vertically, they go in order of where they are, not of the selection.
        assert!(editor.distribute_selection(Distribute::Vertically));
        let boxes: Vec<Bounds> = ids.iter().map(|&id| bounds(&mut editor, id)).collect();
        // Top to bottom: the third (5..25), the first (..), the second (..100).
        assert_eq!(boxes[2].min[1], 5.0);
        assert_eq!(boxes[1].max[1], 100.0);
        let gap_a = boxes[0].min[1] - boxes[2].max[1];
        let gap_b = boxes[1].min[1] - boxes[0].max[1];
        assert!((gap_a - gap_b).abs() < 1e-9, "{gap_a} {gap_b}");
    }

    #[test]
    fn distributing_needs_three() {
        let (mut editor, ids) = three();
        editor.select(ids[..2].to_vec());
        assert!(!editor.can_distribute());
        assert!(!editor.distribute_selection(Distribute::Horizontally));
        assert!(editor.can_align());
    }

    #[test]
    fn a_lone_object_lines_up_on_the_canvas() {
        let (mut editor, ids) = three();
        editor.select(vec![ids[1]]);
        assert!(editor.align_selection(Alignment::Right));
        assert_eq!(bounds(&mut editor, ids[1]).max[0], 400.0);
        assert!(editor.align_selection(Alignment::Middle));
        let b = bounds(&mut editor, ids[1]);
        assert_eq!((b.min[1] + b.max[1]) / 2.0, 150.0);
    }

    #[test]
    fn a_lone_object_on_an_art_board_lines_up_on_that_board() {
        let (mut editor, ids) = three();
        let board = Id::new();
        assert!(
            editor
                .run(Command::CreateBoard {
                    id: board,
                    name: None,
                    origin: [1000.0, 0.0],
                    width: 100,
                    height: 100,
                    index: None,
                })
                .is_ok()
        );
        assert!(
            editor
                .run(Command::SetMembership {
                    ids: vec![ids[0]],
                    membership: Membership::Board(board),
                })
                .is_ok()
        );
        editor.select(vec![ids[0]]);
        assert!(editor.align_selection(Alignment::Left));
        assert_eq!(bounds(&mut editor, ids[0]).min[0], 1000.0);
    }

    #[test]
    fn mixed_kinds_line_up_together() {
        let (mut editor, group) = editor();
        let island = land(&mut editor, group, rect(50.0, 50.0, 40.0, 40.0));
        let name = label(&mut editor, group, [200.0, 120.0]);
        editor.select(vec![island, name]);
        assert!(editor.align_selection(Alignment::Top));
        let top = bounds(&mut editor, island).min[1];
        let label_top = bounds(&mut editor, name).min[1];
        assert!((top - label_top).abs() < 1e-9, "{top} {label_top}");
        assert_eq!(editor.undo_label(), Some("Align Top"));
    }

    #[test]
    fn a_link_set_moves_as_one_unit() {
        let (mut editor, [a, b, c]) = three();
        // The first two are linked: they align as one box, 10..110 across.
        editor.select(vec![a, b]);
        assert!(editor.link_selection());
        editor.select(vec![a, c]);
        let before_gap = bounds(&mut editor, b).min[0] - bounds(&mut editor, a).min[0];
        assert!(editor.align_selection(Alignment::Right));
        assert_eq!(bounds(&mut editor, b).max[0], 250.0);
        assert_eq!(bounds(&mut editor, c).max[0], 250.0);
        let after_gap = bounds(&mut editor, b).min[0] - bounds(&mut editor, a).min[0];
        assert_eq!(before_gap, after_gap, "the Link set kept its shape");
    }

    #[test]
    fn locked_and_pinned_objects_stay_put_and_the_status_says_so() {
        let (mut editor, [a, b, c]) = three();
        assert!(
            editor
                .run(Command::SetLocked {
                    id: b,
                    locked: true
                })
                .is_ok()
        );
        assert!(
            editor
                .run(Command::SetMoveLocked {
                    id: c,
                    locked: true
                })
                .is_ok()
        );
        editor.select(vec![a, b, c]);
        let (b_before, c_before) = (bounds(&mut editor, b), bounds(&mut editor, c));
        // Every one is off the center line, 130.
        assert!(editor.align_selection(Alignment::Center));
        let moved = bounds(&mut editor, a);
        assert_eq!((moved.min[0] + moved.max[0]) / 2.0, 130.0);
        assert_eq!(bounds(&mut editor, b), b_before);
        assert_eq!(bounds(&mut editor, c), c_before);
        let text = &editor.notice().expect("a toast").text;
        assert!(text.contains("locked or pinned"), "{text}");
    }

    #[test]
    fn the_span_runs_between_the_outermost_edges_not_the_end_units_own() {
        let (mut editor, group) = editor();
        // Centers at 25, 60 and 100, but the middle one is wide and reaches 160, past the
        // far edge of the one whose center is last.
        let ids = [
            land(&mut editor, group, rect(10.0, 0.0, 30.0, 10.0)),
            land(&mut editor, group, rect(-40.0, 20.0, 200.0, 10.0)),
            land(&mut editor, group, rect(90.0, 40.0, 20.0, 10.0)),
        ];
        editor.select(ids.to_vec());
        assert!(editor.distribute_selection(Distribute::Horizontally));
        let boxes: Vec<Bounds> = ids.iter().map(|&id| bounds(&mut editor, id)).collect();
        // The span is the outermost edges, -40 to 160, not the first and last units' own
        // (10 to 110): the first in center order starts at one end and the last ends at the
        // other.
        assert_eq!(boxes[0].min[0], -40.0);
        assert_eq!(boxes[2].max[0], 160.0);
        // In center order the gaps are equal: here they are negative, as the units are wider
        // together than the span.
        let gap_a = boxes[1].min[0] - boxes[0].max[0];
        let gap_b = boxes[2].min[0] - boxes[1].max[0];
        assert!((gap_a - gap_b).abs() < 1e-9, "{gap_a} {gap_b}");
    }

    #[test]
    fn an_open_edit_is_finished_first_so_the_buttons_still_work() {
        let (mut editor, ids) = three();
        let id = editor.begin_gesture("Rename");
        assert!(editor.gesture_open());
        assert!(editor.align_selection(Alignment::Left));
        assert!(!editor.end_gesture(id), "the align ended it");
        for &id in &ids {
            assert_eq!(bounds(&mut editor, id).min[0], 10.0);
        }
        assert_eq!(editor.undo_label(), Some("Align Left"));
    }
}
