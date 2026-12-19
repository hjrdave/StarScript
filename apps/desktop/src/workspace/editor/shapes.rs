use std::borrow::Cow;

use starscript_core::Polygon;

use super::*;

impl Editor {
    pub fn node_edit(&self) -> Option<&NodeEdit> {
        self.node_edit.as_ref()
    }

    /// The nodes of the Object in node-edit mode: the stored outline (not the roughened one)
    /// of a Landmass or Lake, or a River's or Path's points as one ring, which
    /// [`Self::edited_is_open`] says may be open.
    pub fn edited_outline(&self) -> Option<Cow<'_, MultiPolygon>> {
        match self.session.map().node(self.node_edit.as_ref()?.id)? {
            Node::Object(object) => match &object.kind {
                ObjectKind::River(river) => Some(Cow::Owned(MultiPolygon(vec![Polygon {
                    exterior: river.path().iter().map(|p| p.position).collect(),
                    holes: Vec::new(),
                }]))),
                ObjectKind::Path(path) => Some(Cow::Owned(MultiPolygon(vec![Polygon {
                    exterior: path.points.iter().map(|p| p.position).collect(),
                    holes: Vec::new(),
                }]))),
                kind => kind.geometry().map(Cow::Borrowed),
            },
            Node::Group(_) => None,
        }
    }

    /// Whether the nodes being edited are a River's path, whose point widths `[` and `]`
    /// scale.
    pub fn edited_is_river(&self) -> bool {
        self.node_edit.as_ref().is_some_and(|edit| {
            matches!(self.session.map().node(edit.id), Some(Node::Object(o)) if matches!(o.kind, ObjectKind::River(_)))
        })
    }

    /// Whether the nodes being edited are open, so no edge runs from the last point back to
    /// the first: a River's path, from source to mouth, or a Path that is not closed.
    pub fn edited_is_open(&self) -> bool {
        self.edited_is_river() || self.edited_path().is_some_and(|path| !path.closed)
    }

    /// The area of the Object in node-edit mode: its outline, which for a River is the one
    /// generated from its path. A click inside it keeps node-edit mode. A Path has none.
    pub fn edited_area(&self) -> Option<&MultiPolygon> {
        match self.session.map().node(self.node_edit.as_ref()?.id)? {
            Node::Object(object) => object.kind.geometry(),
            Node::Group(_) => None,
        }
    }

    /// Enters node-edit mode on a Lake, River or Path, selecting it, and says whether it did. A
    /// Landmass is refused: its painted Coastline has hundreds of nodes, and it is shaped with
    /// the Land Brush instead.
    pub fn enter_node_edit(&mut self, id: Id) -> bool {
        if matches!(
            self.session.map().node(id),
            Some(Node::Object(o)) if matches!(o.kind, ObjectKind::Landmass(_))
        ) {
            return false;
        }
        self.node_edit = None;
        self.select(vec![id]);
        self.node_edit = Some(NodeEdit {
            id,
            nodes: Vec::new(),
        });
        true
    }

    pub fn leave_node_edit(&mut self) {
        self.node_edit = None;
    }

    /// Selects nodes of the Object being edited.
    pub fn select_nodes(&mut self, nodes: Vec<NodeRef>) {
        if let Some(edit) = &mut self.node_edit {
            edit.nodes = nodes;
        }
    }

    /// The shape of the outline being edited: how many points each ring has. Node numbers
    /// stay meaningful while it does not change.
    pub fn edited_shape(&self) -> Vec<usize> {
        self.edited_outline()
            .map(|outline| {
                outline
                    .0
                    .iter()
                    .flat_map(|polygon| polygon.rings().map(<[Point]>::len))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Forgets the node selection unless the outline still has `shape`: a repair may have
    /// renumbered its nodes.
    pub fn keep_nodes_if_shape(&mut self, shape: &[usize]) {
        if self.edited_shape() != shape {
            self.select_nodes(Vec::new());
        }
    }

    /// Adds a node on an edge and selects it. One Undo step.
    pub fn insert_node(&mut self, edge: NodeRef, point: Point) {
        let Some(id) = self.node_edit.as_ref().map(|edit| edit.id) else {
            return;
        };
        if self.edited_path().is_some() {
            self.insert_path_point(id, edge, point);
            return;
        }
        if self.run(Command::InsertNode { id, edge, point }).is_ok() {
            let added = NodeRef {
                index: edge.index + 1,
                ..edge
            };
            let landed = self
                .edited_outline()
                .is_some_and(|outline| outline.node(added) == Some(point));
            self.select_nodes(if landed { vec![added] } else { Vec::new() });
        }
    }

    /// Deletes the selected nodes. One Undo step; refused if a ring would be left with fewer
    /// than three points (a River or open Path, two).
    pub fn delete_selected_nodes(&mut self) {
        let Some(edit) = self.node_edit.clone() else {
            return;
        };
        if edit.nodes.is_empty() {
            return;
        }
        if self.edited_path().is_some() {
            self.delete_path_points(edit.id, &edit.nodes);
            return;
        }
        let count = edit.nodes.len();
        let command = Command::DeleteNodes {
            id: edit.id,
            nodes: edit.nodes,
        };
        if self.run(command).is_ok() {
            self.select_nodes(Vec::new());
            self.info_with_undo(match count {
                1 => "Deleted 1 point".to_string(),
                n => format!("Deleted {n} points"),
            });
        }
    }

    /// Whether Union and Subtract have enough to work on: two or more selected Landmasses.
    pub fn can_combine(&self) -> bool {
        self.session.can_combine()
    }

    /// Whether a selected Landmass has more than one part.
    pub fn can_split(&self) -> bool {
        self.session.can_split()
    }

    /// Merges the selected Landmasses into the topmost one, which stays selected.
    pub fn union_selection(&mut self) {
        let result = self.session.union_selection();
        self.ran(result);
    }

    /// Cuts the topmost selected Landmass out of the others.
    pub fn subtract_selection(&mut self) {
        let result = self.session.subtract_selection();
        self.ran(result);
    }

    /// Makes each part of every selected Landmass a Landmass of its own, as one Undo step.
    pub fn split_selection(&mut self) {
        if !self.session.can_split() {
            return;
        }
        self.end_open_gesture();
        let result = self.session.split_selection();
        self.stepped(result, true, false);
    }
}
