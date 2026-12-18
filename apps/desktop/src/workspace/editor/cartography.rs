//! Windroses and Scale bars in the Editor: reading them, their boxes, picking them, the
//! Cartography tool's Select mode (#1194), and placing them (#1198).

use starscript_core::{ScaleBar, ScaleBarLabels, Windrose};

use super::*;

/// How far a Scale bar's numbers reach above it, as a multiple of their text size: the text
/// and the gap under it.
const NUMBER_BAND: f64 = 1.25;

impl Editor {
    /// The Windrose with id `id`, if it is one.
    pub(crate) fn windrose(&self, id: Id) -> Option<&Windrose> {
        match self.session.map().node(id) {
            Some(Node::Object(object)) => match &object.kind {
                ObjectKind::Windrose(windrose) => Some(windrose),
                _ => None,
            },
            _ => None,
        }
    }

    /// The Scale bar with id `id`, if it is one.
    pub(crate) fn scale_bar(&self, id: Id) -> Option<&ScaleBar> {
        match self.session.map().node(id) {
            Some(Node::Object(object)) => match &object.kind {
                ObjectKind::ScaleBar(bar) => Some(bar),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether `id` is a Windrose or a Scale bar, the Objects the Cartography tool edits.
    pub(crate) fn is_cartography(&self, id: Id) -> bool {
        self.windrose(id).is_some() || self.scale_bar(id).is_some()
    }

    /// Whether `id` turns with the rotate knob: a Label, Stamp, Windrose or Scale bar.
    pub(crate) fn rotates(&self, id: Id) -> bool {
        self.label(id).is_some() || self.stamp(id).is_some() || self.is_cartography(id)
    }

    /// The corners of a Windrose's or Scale bar's box, in Canvas units: the square around a
    /// Windrose's star, or a Scale bar turned with it, its numbers included. `None` for other
    /// Objects, and for a Scale bar with no length at the Map's scale.
    pub(crate) fn cartography_corners(&self, id: Id) -> Option<[Point; 4]> {
        if let Some(windrose) = self.windrose(id) {
            let ([x, y], size) = (windrose.center, windrose.size);
            return Some([
                [x - size, y - size],
                [x + size, y - size],
                [x + size, y + size],
                [x - size, y + size],
            ]);
        }
        let bar = self.scale_bar(id)?;
        let length = bar.canvas_length(&self.session.map().canvas().scale)?;
        let half = bar.height / 2.0;
        let numbers = if bar.labels == ScaleBarLabels::None {
            0.0
        } else {
            bar.text_size * NUMBER_BAND
        };
        let (sin, cos) = bar.rotation.to_radians().sin_cos();
        let place = |[x, y]: Point| {
            [
                bar.position[0] + x * cos - y * sin,
                bar.position[1] + x * sin + y * cos,
            ]
        };
        let top = -half - numbers;
        Some([
            place([0.0, top]),
            place([length, top]),
            place([length, half]),
            place([0.0, half]),
        ])
    }

    /// Whether the Canvas point `point` is on the Windrose or Scale bar `id`: within a
    /// Windrose's size of its center, or inside a Scale bar's box.
    fn cartography_contains(&self, id: Id, point: Point) -> bool {
        if let Some(windrose) = self.windrose(id) {
            let [dx, dy] = [point[0] - windrose.center[0], point[1] - windrose.center[1]];
            return dx.hypot(dy) <= windrose.size;
        }
        self.cartography_corners(id)
            .is_some_and(|corners| inside_convex(&corners, point))
    }

    /// The topmost visible, unlocked Windrose or Scale bar under `point`.
    pub(crate) fn pick_cartography(&self, point: Point) -> Option<Id> {
        let map = self.session.map();
        map.draw_order()
            .into_iter()
            .rev()
            .find(|&id| !map.is_locked(id) && self.cartography_contains(id, point))
    }

    /// Whether `id` is picked at `point` as a Windrose or Scale bar, for [`Editor::pick`].
    pub(super) fn picks_cartography(&self, id: Id, point: Point) -> bool {
        !self.session.map().is_locked(id) && self.cartography_contains(id, point)
    }

    /// Whether the active tool is the Cartography tool in its Select mode.
    pub(crate) fn cartography_selecting(&self) -> bool {
        self.active_tool == ToolId::Cartography && self.cartography_mode == CartographyMode::Select
    }

    /// Narrows the Selection to its Windroses and Scale bars, so in the Cartography tool's
    /// Select mode only those have a box. Does nothing when the Selection is already that.
    pub(crate) fn scope_cartography_selection(&mut self) {
        let scoped: Vec<Id> = self
            .session
            .selection()
            .iter()
            .copied()
            .filter(|&id| self.is_cartography(id))
            .collect();
        if self.session.selection() != scoped {
            self.select(scoped);
        }
    }

    /// The Windrose or Scale bar the Cartography tool's Selected Layer section shows: the one
    /// selected, of the kind the mode places (either in Select mode). `None` when the
    /// Selection is not exactly one of them.
    pub(crate) fn cartography_target(&self) -> Option<Id> {
        let &[id] = self.session.selection() else {
            return None;
        };
        let fits = match self.cartography_mode {
            CartographyMode::Select => self.is_cartography(id),
            CartographyMode::Windrose => self.windrose(id).is_some(),
            CartographyMode::ScaleBar => self.scale_bar(id).is_some(),
        };
        fits.then_some(id)
    }
}

impl Editor {
    /// The Windrose the Cartography tool would place at `center`: its settings for the next
    /// one, there.
    pub(crate) fn next_windrose(&self, center: Point) -> Windrose {
        Windrose {
            center,
            ..self.cartography_windrose.clone()
        }
    }

    /// The Scale bar the Cartography tool would place at `point`: its settings for the next
    /// one, centered there at the Map's scale. With no length at that scale, its `0` end is
    /// at `point`.
    pub(crate) fn next_scale_bar(&self, point: Point) -> ScaleBar {
        let bar = &self.cartography_scale_bar;
        let half = bar
            .canvas_length(&self.session.map().canvas().scale)
            .map_or(0.0, |length| length / 2.0);
        let (sin, cos) = bar.rotation.to_radians().sin_cos();
        ScaleBar {
            position: [point[0] - half * cos, point[1] - half * sin],
            ..bar.clone()
        }
    }

    /// Places [`Self::next_windrose`] at `center` where new Objects go, as the Stamp tool
    /// does ([`Self::placement_parent`]), as one Undo step, and selects it.
    pub(crate) fn place_windrose(&mut self, center: Point) -> Option<Id> {
        let windrose = Box::new(self.next_windrose(center));
        self.place_cartography("Add Windrose", |id, parent| Command::CreateWindrose {
            id,
            parent,
            index: None,
            windrose,
        })
    }

    /// Places [`Self::next_scale_bar`] centered on `point` where new Objects go, as one Undo
    /// step, and selects it.
    pub(crate) fn place_scale_bar(&mut self, point: Point) -> Option<Id> {
        let scale_bar = Box::new(self.next_scale_bar(point));
        self.place_cartography("Add Scale Bar", |id, parent| Command::CreateScaleBar {
            id,
            parent,
            index: None,
            scale_bar,
        })
    }

    /// Runs the Command `create` makes for a new id and the Group new Objects go into, as
    /// the one Undo step `label`, and selects what it made.
    fn place_cartography(
        &mut self,
        label: &str,
        create: impl FnOnce(Id, Option<Id>) -> Command,
    ) -> Option<Id> {
        let id = Id::new();
        self.end_open_gesture();
        self.in_gesture(label, |g| {
            let parent = g.editor.placement_parent(Placing::Stamp);
            if !g.run(create(id, parent)) {
                return Err(());
            }
            g.editor.select(vec![id]);
            Ok(())
        })?
        .ok()?;
        Some(id)
    }
}

/// Whether `point` is inside the convex polygon `corners`, edges included, whichever way
/// round the corners go.
fn inside_convex(corners: &[Point], point: Point) -> bool {
    let mut sign = 0.0_f64;
    for (i, a) in corners.iter().enumerate() {
        let b = corners[(i + 1) % corners.len()];
        let cross = (b[0] - a[0]) * (point[1] - a[1]) - (b[1] - a[1]) * (point[0] - a[0]);
        if cross == 0.0 {
            continue;
        }
        if sign != 0.0 && cross.signum() != sign {
            return false;
        }
        sign = cross.signum();
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_is_inside_a_turned_box_whichever_way_round_it_goes() {
        let square = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        assert!(inside_convex(&square, [5.0, 5.0]));
        assert!(inside_convex(&square, [10.0, 5.0]));
        assert!(!inside_convex(&square, [11.0, 5.0]));
        let mut reversed = square;
        reversed.reverse();
        assert!(inside_convex(&reversed, [5.0, 5.0]));
        assert!(!inside_convex(&reversed, [-1.0, 5.0]));
    }
}
