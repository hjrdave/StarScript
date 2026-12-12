//! Align and distribute the Selection (issue 772).
//!
//! What moves is a unit: a selected Object, or the Objects inside a selected Group, together
//! with everything Linked to them, so a Link set never comes apart. Its box is the one the
//! selection handles draw. Several units line up on the box around them all; a single unit lines
//! up on its board, the Canvas or its Artboard. A unit with a locked Object, or one pinned to
//! the Canvas, stays put.

use starscript_core::{Command, Id, Label, Map, Membership, Node, ObjectKind, Rect, Stamp};

use crate::step::run_step;
use crate::{EditError, Session};

/// Which edge or center line the Selection lines up on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Alignment {
    /// The left edges.
    Left,
    /// The vertical center lines.
    Center,
    /// The right edges.
    Right,
    /// The top edges.
    Top,
    /// The horizontal center lines.
    Middle,
    /// The bottom edges.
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

/// Which way the Selection is spread out with equal gaps.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Distribute {
    /// Along x.
    Horizontally,
    /// Along y.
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

    fn axis(self) -> usize {
        match self {
            Distribute::Horizontally => 0,
            Distribute::Vertically => 1,
        }
    }
}

/// Measures the Objects whose box the Map alone can't give: a Label's box needs its shaped
/// text and a Stamp's its installed art, which only a front end with fonts and packs has.
pub trait Measure {
    /// The box around the Label or Stamp `id` on `map`, in Canvas units. `None` for any
    /// other Object, or one this can't measure: a Landmass, Lake or River is measured by its
    /// outline, and anything else with no box is left out.
    fn measure(&mut self, map: &Map, id: Id) -> Option<Rect>;
}

/// What aligning or distributing did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Aligned {
    /// Whether anything moved, as one Undo step.
    pub moved: bool,
    /// The locked or pinned Objects that had to move and stayed where they were.
    pub held: Vec<Id>,
}

/// Objects that move as one, and the box around them.
struct Unit {
    objects: Vec<Id>,
    bounds: Rect,
    /// Some Object in it is locked or pinned to the Canvas, so the unit can't move.
    stuck: bool,
}

/// The smallest box holding every point.
fn around(points: &[[f64; 2]]) -> Option<Rect> {
    let (&first, rest) = points.split_first()?;
    Some(rest.iter().fold(
        Rect {
            min: first,
            max: first,
        },
        |b, &[x, y]| Rect {
            min: [b.min[0].min(x), b.min[1].min(y)],
            max: [b.max[0].max(x), b.max[1].max(y)],
        },
    ))
}

/// The box around the Objects `ids`, as the selection handles draw it: Labels and Stamps as
/// `measure` gives them, other Objects by their outline.
fn bounds_of(map: &Map, measure: &mut impl Measure, ids: &[Id]) -> Option<Rect> {
    let mut points: Vec<[f64; 2]> = Vec::new();
    for &id in ids {
        if let Some(bounds) = measure.measure(map, id) {
            points.extend([bounds.min, bounds.max]);
            continue;
        }
        let Some(Node::Object(object)) = map.node(id) else {
            continue;
        };
        let Some(geometry) = object.kind.geometry() else {
            continue;
        };
        for polygon in &geometry.0 {
            points.extend(&polygon.exterior);
        }
    }
    around(&points)
}

/// Whether `id` can't move: it is locked, or pinned to the Canvas.
fn is_stuck(map: &Map, id: Id) -> bool {
    map.is_locked(id) || map.is_pinned(id)
}

/// The Objects `id` is or holds.
pub(crate) fn objects_under(map: &Map, id: Id) -> Vec<Id> {
    let mut objects = Vec::new();
    let mut pending = vec![id];
    while let Some(at) = pending.pop() {
        match map.node(at) {
            Some(Node::Group(_)) => pending.extend(map.children(Some(at))),
            Some(Node::Object(_)) => objects.push(at),
            None => {}
        }
    }
    objects
}

/// `label` moved by `offset`.
pub(crate) fn moved_label(label: &Label, offset: [f64; 2]) -> Label {
    Label {
        position: [label.position[0] + offset[0], label.position[1] + offset[1]],
        ..label.clone()
    }
}

/// `stamp` moved by `offset`.
pub(crate) fn moved_stamp(stamp: &Stamp, offset: [f64; 2]) -> Stamp {
    Stamp {
        position: [stamp.position[0] + offset[0], stamp.position[1] + offset[1]],
        ..stamp.clone()
    }
}

/// The Label `id`, if it is one.
pub(crate) fn label_of(map: &Map, id: Id) -> Option<&Label> {
    match map.node(id) {
        Some(Node::Object(object)) => match &object.kind {
            ObjectKind::Label(label) => Some(label),
            _ => None,
        },
        _ => None,
    }
}

/// The Stamp `id`, if it is one.
pub(crate) fn stamp_of(map: &Map, id: Id) -> Option<&Stamp> {
    match map.node(id) {
        Some(Node::Object(object)) => match &object.kind {
            ObjectKind::Stamp(stamp) => Some(stamp),
            _ => None,
        },
        _ => None,
    }
}

impl Session {
    /// The Objects of each unit the Selection makes, in selection order.
    fn unit_sets(&self) -> Vec<Vec<Id>> {
        let map = self.map();
        let mut sets: Vec<Vec<Id>> = Vec::new();
        for &id in self.selection() {
            let mut set = objects_under(map, id);
            for member in map.linked_with(id) {
                set.extend(objects_under(map, member));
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

    /// The Selection as units with their boxes. Objects with no box (nothing to line up) are
    /// left out.
    fn align_units(&self, measure: &mut impl Measure) -> Vec<Unit> {
        let map = self.map();
        self.unit_sets()
            .into_iter()
            .filter_map(|objects| {
                let bounds = bounds_of(map, measure, &objects)?;
                let stuck = objects.iter().any(|&id| is_stuck(map, id));
                Some(Unit {
                    objects,
                    bounds,
                    stuck,
                })
            })
            .collect()
    }

    /// The box of the board a lone unit lines up on: its Artboard, or else the Canvas.
    fn board_bounds(&self, unit: &Unit) -> Rect {
        let map = self.map();
        let membership = unit.objects.iter().find_map(|&id| match map.node(id) {
            Some(Node::Object(object)) => Some(object.membership),
            _ => None,
        });
        let canvas = match membership {
            Some(Membership::Board(board)) => map
                .board(board)
                .map_or_else(|| map.canvas(), |board| &board.canvas),
            _ => map.canvas(),
        };
        canvas.rect()
    }

    /// Whether anything selected can be aligned.
    pub fn can_align(&self) -> bool {
        !self.unit_sets().is_empty()
    }

    /// Whether the Selection is at least three units, which distributing needs.
    pub fn can_distribute(&self) -> bool {
        self.unit_sets().len() >= 3
    }

    /// Lines the Selection up on `align`: several units on the box around them, a single one
    /// on its board. One Undo step. Locked and pinned units stay put and are listed in what
    /// it returns.
    pub fn align(
        &mut self,
        align: Alignment,
        measure: &mut impl Measure,
    ) -> Result<Aligned, EditError> {
        let units = self.align_units(measure);
        let reference = match units.as_slice() {
            [] => return Ok(Aligned::default()),
            [unit] => self.board_bounds(unit),
            many => {
                let corners: Vec<[f64; 2]> = many
                    .iter()
                    .flat_map(|unit| [unit.bounds.min, unit.bounds.max])
                    .collect();
                let Some(around) = around(&corners) else {
                    return Ok(Aligned::default());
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

    /// Spreads the Selection out along `distribute` so the gaps between neighbouring units are
    /// equal, within the span from the outermost edges. Needs three units or more. One Undo
    /// step. Locked and pinned units stay put and are listed in what it returns.
    pub fn distribute(
        &mut self,
        distribute: Distribute,
        measure: &mut impl Measure,
    ) -> Result<Aligned, EditError> {
        let mut units = self.align_units(measure);
        if units.len() < 3 {
            return Ok(Aligned::default());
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
    /// they are, as are pinned ones.
    fn move_units(
        &mut self,
        label: &str,
        moves: &[(&Unit, [f64; 2])],
    ) -> Result<Aligned, EditError> {
        // Below this, in Canvas units, a unit is already in place.
        const STILL: f64 = 1e-9;
        let map = self.map();
        let mut commands = Vec::new();
        let mut held: Vec<Id> = Vec::new();
        for &(unit, offset) in moves {
            if offset[0].abs() < STILL && offset[1].abs() < STILL {
                continue;
            }
            if unit.stuck {
                held.extend(unit.objects.iter().copied().filter(|&id| is_stuck(map, id)));
                continue;
            }
            let mut outlines = Vec::new();
            for &id in &unit.objects {
                if let Some(label) = label_of(map, id) {
                    commands.push(Command::SetLabel {
                        id,
                        label: Box::new(moved_label(label, offset)),
                    });
                } else if let Some(stamp) = stamp_of(map, id) {
                    commands.push(Command::SetStamp {
                        id,
                        stamp: Box::new(moved_stamp(stamp, offset)),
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
        if commands.is_empty() {
            return Ok(Aligned { moved: false, held });
        }
        run_step(self, label, commands, None)?;
        Ok(Aligned { moved: true, held })
    }
}
