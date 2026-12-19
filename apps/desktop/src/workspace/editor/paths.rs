//! Paths in the Editor: reading them, picking them by their line, the Path tool's modes, and
//! adding the Path it draws (#1205).

use starscript_core::{Path, PathPoint};

use super::*;

/// [`Editor::pick_reach`] until a tool sets it from the zoom, in Canvas units.
pub(super) const DEFAULT_PICK_REACH: f64 = 6.0;

impl Editor {
    /// The Path with id `id`, if it is one.
    pub(crate) fn path(&self, id: Id) -> Option<&Path> {
        match self.session.map().node(id) {
            Some(Node::Object(object)) => match &object.kind {
                ObjectKind::Path(path) => Some(path),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether the Canvas point `point` is on the drawn line of the Path `id`: within half
    /// its width and [`Self::pick_reach`] of it.
    fn path_contains(&self, id: Id, point: Point) -> bool {
        self.path(id).is_some_and(|path| {
            let reach = path.style.width / 2.0 + self.pick_reach;
            distance_to_line(&path.line(), point) <= reach
        })
    }

    /// The topmost unlocked Path whose line is under `point`.
    pub(crate) fn pick_path(&self, point: Point) -> Option<Id> {
        let map = self.session.map();
        map.draw_order()
            .into_iter()
            .rev()
            .find(|&id| !map.is_locked(id) && self.path_contains(id, point))
    }

    /// Whether `id` is picked at `point` as a Path, for [`Editor::pick`].
    pub(super) fn picks_path(&self, id: Id, point: Point) -> bool {
        !self.session.map().is_locked(id) && self.path_contains(id, point)
    }

    /// Whether the active tool is the Path tool in `mode`.
    fn path_tool_in(&self, mode: PathMode) -> bool {
        self.active_tool == ToolId::Path && self.path_mode == mode
    }

    /// Whether the active tool is the Path tool in its Select mode.
    pub(crate) fn path_selecting(&self) -> bool {
        self.path_tool_in(PathMode::Select)
    }

    /// Whether the active tool is the Path tool in its Draw mode.
    pub(crate) fn drawing_path(&self) -> bool {
        self.path_tool_in(PathMode::Draw)
    }

    /// Whether the active tool is the Path tool in its Edit Points mode, which edits the
    /// selected Path's points through node-edit mode.
    pub(crate) fn path_editing_points(&self) -> bool {
        self.path_tool_in(PathMode::EditPoints)
    }

    /// Whether the Path tool's Edit Points mode is editing a Path's points: the Select tool's
    /// node editing, lent to it. Node editing on anything else ends outside the Select tool.
    pub(crate) fn editing_path_points(&self) -> bool {
        self.path_editing_points()
            && self
                .node_edit
                .as_ref()
                .is_some_and(|edit| self.path(edit.id).is_some())
    }

    /// Narrows the Selection to its Paths, so in the Path tool's Select mode only those have
    /// a box. Does nothing when the Selection is already that.
    pub(crate) fn scope_path_selection(&mut self) {
        let scoped: Vec<Id> = self
            .session
            .selection()
            .iter()
            .copied()
            .filter(|&id| self.path(id).is_some())
            .collect();
        if self.session.selection() != scoped {
            self.select(scoped);
        }
    }

    /// The Path the Path tool's Selected Layer section shows: the one selected. `None` when
    /// the Selection is not exactly one Path.
    pub(crate) fn path_target(&self) -> Option<Id> {
        match self.session.selection() {
            &[id] if self.path(id).is_some() => Some(id),
            _ => None,
        }
    }

    /// Sets the Path tool's mode. Edit Points puts the selected Path into node-edit mode;
    /// leaving it ends node editing.
    pub(crate) fn set_path_mode(&mut self, mode: PathMode) {
        self.path_mode = mode;
        if mode == PathMode::EditPoints {
            if let Some(id) = self.path_target()
                && self.node_edit.as_ref().is_none_or(|edit| edit.id != id)
            {
                self.enter_node_edit(id);
            }
        } else {
            self.leave_node_edit();
        }
    }

    /// Switches to the Path tool in Edit Points mode on the Path `id`, as a double-click on a
    /// Path or the Properties panel's Edit Points button does.
    pub(crate) fn edit_path_points(&mut self, id: Id) {
        if self.path(id).is_none() {
            return;
        }
        self.select(vec![id]);
        self.choose_tool(ToolId::Path);
        self.set_path_mode(PathMode::EditPoints);
    }

    /// Adds a Path through `points`, closed or open, in the tool's Path style for the next
    /// Path, where new Objects go as the Stamp tool does ([`Self::placement_parent`]), as one
    /// Undo step, and selects it. A Path that can't be made says why in the status bar.
    pub(crate) fn finish_path(&mut self, points: &[PathPoint], closed: bool) -> Option<Id> {
        let path = Path::new(points.to_vec())
            .with_closed(closed)
            .with_style(self.path_style.clone());
        if let Some(problem) = path.problem() {
            self.info(format!("Can't add the Path: {problem}"));
            return None;
        }
        let id = Id::new();
        self.end_open_gesture();
        self.in_gesture("Add Path", |g| {
            let parent = g.editor.placement_parent(Placing::Stamp);
            if !g.run(Command::CreatePath {
                id,
                parent,
                index: None,
                path: Box::new(path),
            }) {
                return Err(());
            }
            g.editor.select(vec![id]);
            Ok(())
        })?
        .ok()?;
        Some(id)
    }
}

/// How far `point` is from the nearest point of the polyline `line`; infinite for an empty
/// line.
pub(crate) fn distance_to_line(line: &[Point], point: Point) -> f64 {
    match line {
        [] => f64::INFINITY,
        [only] => (point[0] - only[0]).hypot(point[1] - only[1]),
        _ => line
            .windows(2)
            .map(|pair| distance_to_segment(pair[0], pair[1], point))
            .fold(f64::INFINITY, f64::min),
    }
}

/// How far `p` is from the segment from `a` to `b`.
fn distance_to_segment(a: Point, b: Point, p: Point) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length_squared = dx * dx + dy * dy;
    let t = if length_squared == 0.0 {
        0.0
    } else {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length_squared).clamp(0.0, 1.0)
    };
    (p[0] - (a[0] + t * dx)).hypot(p[1] - (a[1] + t * dy))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_distance_to_a_line_is_to_its_nearest_segment() {
        let line = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]];
        assert_eq!(distance_to_line(&line, [5.0, 3.0]), 3.0);
        assert_eq!(distance_to_line(&line, [14.0, 5.0]), 4.0);
        assert_eq!(distance_to_line(&line, [-3.0, -4.0]), 5.0);
        assert!(distance_to_line(&[], [0.0, 0.0]).is_infinite());
    }
}
