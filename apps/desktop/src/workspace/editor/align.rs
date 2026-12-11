//! Align and distribute the selection (issue 772), through the Session. The Editor measures
//! Labels and Stamps for it, from their shaped text and installed art, and shows the locked
//! and pinned Objects that stayed put.

use starscript_core::{Map, Rect};
use starscript_render::MapScene;
use starscript_session::{Aligned, EditError, Measure};

use super::*;

/// The icon of an alignment or distribution's button in the Properties panel.
pub trait ButtonIcon {
    /// Its button in the Properties panel.
    fn icon(self) -> crate::icons::Icon;
}

impl ButtonIcon for Alignment {
    fn icon(self) -> crate::icons::Icon {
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
}

impl ButtonIcon for Distribute {
    fn icon(self) -> crate::icons::Icon {
        match self {
            Distribute::Horizontally => crate::icons::Icon::DistributeHorizontally,
            Distribute::Vertically => crate::icons::Icon::DistributeVertically,
        }
    }
}

/// Measures Labels by their shaped text and Stamps by their installed art, as the selection
/// handles do ([`crate::handles::Bounds::of_ids`]).
pub(super) struct Measurer<'a> {
    pub(super) scene: &'a mut MapScene,
    pub(super) caches: &'a Caches,
}

impl Measure for Measurer<'_> {
    fn measure(&mut self, map: &Map, id: Id) -> Option<Rect> {
        if let Some(label) = map.resolved_label(id) {
            let corners = self.scene.label_layout(id, &label).corners(&label);
            let (&first, rest) = corners.split_first()?;
            return Some(rest.iter().fold(
                Rect {
                    min: first,
                    max: first,
                },
                |b, &[x, y]| Rect {
                    min: [b.min[0].min(x), b.min[1].min(y)],
                    max: [b.max[0].max(x), b.max[1].max(y)],
                },
            ));
        }
        let Some(Node::Object(object)) = map.node(id) else {
            return None;
        };
        let ObjectKind::Stamp(stamp) = &object.kind else {
            return None;
        };
        Some(stamp.bounds(&self.caches.sprites()?.shape(&stamp.asset)?))
    }
}

impl Editor {
    /// Whether anything selected can be aligned.
    pub fn can_align(&self) -> bool {
        self.session.can_align()
    }

    /// Whether the selection is at least three units, which distributing needs.
    pub fn can_distribute(&self) -> bool {
        self.session.can_distribute()
    }

    /// Lines the selection up on `align` ([`Session::align`]). One Undo step. Locked and
    /// pinned units stay put, and the status bar says so.
    pub fn align_selection(&mut self, align: Alignment) -> bool {
        // An edit still open, such as a field being typed in, is finished first.
        self.end_open_gesture();
        let mut measure = Measurer {
            scene: &mut self.scene,
            caches: &self.caches,
        };
        let result = self.session.align(align, &mut measure);
        self.aligned(result)
    }

    /// Spreads the selection out along `distribute` with equal gaps
    /// ([`Session::distribute`]). Needs three units or more. One Undo step. Locked and pinned
    /// units stay put, and the status bar says so.
    pub fn distribute_selection(&mut self, distribute: Distribute) -> bool {
        self.end_open_gesture();
        let mut measure = Measurer {
            scene: &mut self.scene,
            caches: &self.caches,
        };
        let result = self.session.distribute(distribute, &mut measure);
        self.aligned(result)
    }

    /// Says which locked or pinned Objects stayed where they were, and whether anything moved.
    fn aligned(&mut self, result: Result<Aligned, EditError>) -> bool {
        let Some(Aligned { moved, held }) = self.stepped(result, false, true) else {
            return false;
        };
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
        moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handles::Bounds;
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
    fn a_label_lines_up_by_its_shaped_text_as_the_handles_draw_it() {
        let (mut editor, group) = editor();
        let island = land(&mut editor, group, rect(50.0, 50.0, 40.0, 40.0));
        let name = Id::new();
        let label = Label {
            text: "Port Ash".into(),
            position: [200.0, 120.0],
            ..Label::default()
        };
        assert!(
            editor
                .run(Command::CreateLabel {
                    id: name,
                    parent: Some(group),
                    index: None,
                    label: Box::new(label),
                })
                .is_ok()
        );
        editor.select(vec![island, name]);
        assert!(editor.align_selection(Alignment::Top));
        let top = bounds(&mut editor, island).min[1];
        let label_top = bounds(&mut editor, name).min[1];
        assert!((top - label_top).abs() < 1e-9, "{top} {label_top}");
        assert_eq!(editor.undo_label(), Some("Align Top"));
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

    #[test]
    fn distributing_through_the_editor_is_one_undo_step() {
        let (mut editor, _) = three();
        assert!(editor.can_distribute());
        assert!(editor.distribute_selection(Distribute::Horizontally));
        assert_eq!(editor.undo_label(), Some("Distribute Horizontally"));
    }
}
