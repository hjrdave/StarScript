//! The Map: a Canvas and one ordered tree of Groups and Objects.

mod canvas;
mod defaults;
mod links;
mod naming;
mod tree;

use std::collections::{BTreeMap, HashMap, HashSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::brush_settings::BrushSettings;
use crate::changes::{ChangeLog, Changes};
use crate::embedded::{ContentHash, Embedded};
use crate::export::ExportSettings;
use crate::frame::Frame;
use crate::geometry::Point;
use crate::grid::Grid;
use crate::id::Id;
use crate::label::LabelStyles;
use crate::node::{Node, ObjectKind};
use crate::reference::ReferenceImage;

pub(crate) use canvas::is_valid_board_rect;
pub use canvas::{Board, Canvas, DistanceUnit, MAX_CANVAS_SIDE, Scale};
pub use defaults::MapDefaults;
pub use naming::{Counted, counted_name};
pub(crate) use naming::{node_name, numbered_name};

/// The deepest a node can sit in the Layer tree: a top-level node is at level 1 and its
/// children at level 2. Building and freeing the tree recurse once per level, so a Map file
/// nested deeper could overflow the stack on open.
pub const MAX_NESTING: usize = 32;

/// A node and all its descendants, in Stacking order (first child draws lowest).
///
/// This is both the shape of the read view and the payload Ops use to insert and restore
/// whole branches of the tree.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Subtree {
    /// The id of the node at the top of the branch.
    pub id: Id,
    /// The node itself.
    #[serde(flatten)]
    pub node: Node,
    /// Its children, lowest in the Stacking order first, each with their own children.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Subtree>,
}

impl Subtree {
    /// How many levels the branch spans: 1 for an Object or an empty Group.
    pub fn height(&self) -> usize {
        let mut height = 0;
        let mut stack = vec![(self, 1)];
        while let Some((tree, level)) = stack.pop() {
            height = height.max(level);
            stack.extend(tree.children.iter().map(|child| (child, level + 1)));
        }
        height
    }
}

/// A serialisable snapshot of a whole Map, for agents, tests and debugging.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct MapView {
    /// The Canvas: the primary board.
    pub canvas: Canvas,
    /// Every board in order, the primary included. Empty means one board, `canvas`; when it is
    /// not empty it replaces `canvas`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boards: Vec<Board>,
    /// The id of the primary board; `None` means [`Board::FIRST_ID`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary: Option<Id>,
    /// The Map-wide defaults.
    #[serde(default)]
    pub defaults: MapDefaults,
    /// The top-level Groups and Objects, first drawn lowest.
    pub layers: Vec<Subtree>,
    /// The Assets and fonts embedded in the Map.
    #[serde(default, skip_serializing_if = "Embedded::is_empty")]
    pub embedded: Embedded,
    /// The last PNG export settings. Files saved before they existed get the defaults.
    #[serde(default, skip_serializing_if = "ExportSettings::is_default")]
    pub export_settings: ExportSettings,
    /// The settings of each brush mode. Files saved before they existed get the defaults.
    #[serde(default, skip_serializing_if = "BrushSettings::is_default")]
    pub brush_settings: BrushSettings,
    /// The picture under the Map for tracing, if there is one (ADR 0030).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_image: Option<ReferenceImage>,
    /// The border around the Canvas, if there is one (ADR 0041).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<Frame>,
    /// The Grid over the Map, if there is one (ADR 0042).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<Grid>,
}

#[derive(Clone, Debug)]
pub(crate) struct Entry {
    pub(crate) node: Node,
    pub(crate) parent: Option<Id>,
    pub(crate) children: Vec<Id>,
    pub(crate) version: u64,
}

/// One Map document. It is changed only by applying [`Op`](crate::Op)s.
#[derive(Clone, Debug)]
pub struct Map {
    /// The boards in order, the primary included. Never empty. Changed only by the board Ops.
    pub(crate) boards: Vec<Board>,
    /// The id of the primary board, which is the Canvas. Always one of `boards`.
    pub(crate) primary: Id,
    /// Changed only by [`Op::SetDefaults`](crate::Op::SetDefaults).
    pub(crate) defaults: MapDefaults,
    /// Changed only by the embed Ops.
    pub(crate) embedded: Embedded,
    /// Changed only by the reference image Ops (ADR 0030).
    pub(crate) reference_image: Option<ReferenceImage>,
    /// Changed only by [`Op::SetFrame`](crate::Op::SetFrame).
    pub(crate) frame: Option<Frame>,
    /// Changed only by [`Op::SetGrid`](crate::Op::SetGrid).
    pub(crate) grid: Option<Grid>,
    /// The last PNG export settings. Not an Op: it is a preference, not map content.
    pub export_settings: ExportSettings,
    /// The settings of each brush mode. Not an Op either: a preference, like the export
    /// settings (ADR 0020).
    pub brush_settings: BrushSettings,
    pub(crate) root: Vec<Id>,
    pub(crate) entries: HashMap<Id, Entry>,
    /// The members of each Link set, kept in step with the nodes' `link` fields.
    links: HashMap<Id, HashSet<Id>>,
    /// For each prefix, how many nodes are named `<prefix> <number>` with each number, kept in
    /// step with the names so [`Map::next_number`] needn't read every node.
    numbers: HashMap<String, BTreeMap<u32, usize>>,
    /// For each base name, how many Groups (`[0]`) and Objects (`[1]`) are named
    /// `<base>-<number>` with each number, kept in step with the names so [`Map::next_count`]
    /// needn't read every node.
    counts: [HashMap<String, BTreeMap<u32, usize>>; 2],
    /// Every Landmass, kept in step with the nodes so [`Map::landmasses_in`] needn't read a
    /// Group's other children, which can be tens of thousands of Stamps (#696).
    landmasses: HashSet<Id>,
    /// Increases with every applied Op; touched nodes take its new value as their version.
    pub(crate) revision: u64,
    /// The last Ops applied, for [`Map::changes_since`].
    pub(crate) changes: ChangeLog,
}

impl Map {
    /// An empty Map on `canvas`, with the default settings.
    pub fn new(canvas: Canvas) -> Self {
        Self {
            boards: vec![Board {
                id: Board::FIRST_ID,
                name: None,
                canvas,
            }],
            primary: Board::FIRST_ID,
            defaults: MapDefaults::default(),
            embedded: Embedded::default(),
            reference_image: None,
            frame: None,
            grid: None,
            export_settings: ExportSettings::default(),
            brush_settings: BrushSettings::default(),
            root: Vec::new(),
            entries: HashMap::new(),
            links: HashMap::new(),
            numbers: HashMap::new(),
            counts: [HashMap::new(), HashMap::new()],
            landmasses: HashSet::new(),
            revision: 0,
            changes: ChangeLog::default(),
        }
    }

    /// The Map with `styles` as its Label styles, for a new Map that starts from a template.
    pub fn with_label_styles(mut self, styles: LabelStyles) -> Self {
        self.defaults.label_styles = styles;
        self
    }

    /// Builds a Map from a read view, as when loading.
    pub fn from_view(view: MapView) -> Result<Self, InvariantError> {
        for canvas in std::iter::once(&view.canvas).chain(view.boards.iter().map(|b| &b.canvas)) {
            if !is_valid_board_rect(canvas.origin, canvas.width, canvas.height) {
                return Err(InvariantError::InvalidBoard {
                    width: canvas.width,
                    height: canvas.height,
                    origin: canvas.origin,
                });
            }
        }
        // A file states each embedded file's hash; one that lies would let an Asset's art
        // pass for another's.
        if let Some(hash) = view
            .embedded
            .blobs
            .iter()
            .find_map(|(hash, blob)| (blob.hash() != *hash).then_some(*hash))
        {
            return Err(InvariantError::BlobHashMismatch(hash));
        }
        let mut map = Self::new(view.canvas);
        let primary = view.primary.unwrap_or(Board::FIRST_ID);
        if view.boards.is_empty() {
            map.boards[0].id = primary;
        } else {
            let mut seen = HashSet::new();
            if let Some(dup) = view.boards.iter().find(|board| !seen.insert(board.id)) {
                return Err(InvariantError::DuplicateBoard(dup.id));
            }
            if !seen.contains(&primary) {
                return Err(InvariantError::NoPrimaryBoard(primary));
            }
            map.boards = view.boards;
        }
        map.primary = primary;
        map.defaults = view.defaults;
        map.embedded = view.embedded;
        map.reference_image = view.reference_image;
        map.frame = view.frame;
        map.grid = view.grid;
        map.export_settings = view.export_settings;
        // A file name with a directory in it would let Re-export write outside the folder.
        map.export_settings.file_name = map
            .export_settings
            .file_name
            .take()
            .filter(|name| crate::export::is_plain_file_name(name));
        map.brush_settings = view.brush_settings;
        for subtree in view.layers {
            map.check_nesting(None, subtree.id, subtree.height())?;
            map.root.push(subtree.id);
            map.insert_subtree(None, subtree)?;
        }
        Ok(map)
    }

    /// A snapshot of the whole Map, for agents, tests and debugging.
    pub fn view(&self) -> MapView {
        MapView {
            canvas: self.canvas().clone(),
            boards: self.boards.clone(),
            primary: Some(self.primary),
            defaults: self.defaults.clone(),
            layers: self.root.iter().map(|&id| self.subtree(id)).collect(),
            embedded: self.embedded.clone(),
            export_settings: self.export_settings.clone(),
            brush_settings: self.brush_settings.clone(),
            reference_image: self.reference_image.clone(),
            frame: self.frame.clone(),
            grid: self.grid.clone(),
        }
    }

    /// The picture under the Map for tracing, if there is one (ADR 0030).
    pub fn reference_image(&self) -> Option<&ReferenceImage> {
        self.reference_image.as_ref()
    }

    /// The Assets and fonts embedded in the Map.
    pub fn embedded(&self) -> &Embedded {
        &self.embedded
    }

    /// Whether a node with id `id` exists.
    pub fn contains(&self, id: Id) -> bool {
        self.entries.contains_key(&id)
    }

    /// The node with id `id`, if it exists.
    pub fn node(&self, id: Id) -> Option<&Node> {
        self.entries.get(&id).map(|entry| &entry.node)
    }

    /// The parent Group of `id`, or `None` for a top-level node or an unknown id.
    pub fn parent(&self, id: Id) -> Option<Id> {
        self.entries.get(&id).and_then(|entry| entry.parent)
    }

    /// The children of a Group in Stacking order, or the top-level nodes for `None`.
    pub fn children(&self, parent: Option<Id>) -> &[Id] {
        match parent {
            None => &self.root,
            Some(id) => self.entries.get(&id).map_or(&[], |entry| &entry.children),
        }
    }

    /// Every Group and Object id, in no particular order.
    pub fn ids(&self) -> impl Iterator<Item = Id> + '_ {
        self.entries.keys().copied()
    }

    /// Changes whenever an Op touches the node; derived caches key on it.
    pub fn version(&self, id: Id) -> Option<u64> {
        self.entries.get(&id).map(|entry| entry.version)
    }

    /// The number of Ops applied so far.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// What changed since the Map was at `revision`, or `None` if that is too long ago (or not
    /// a revision of this Map) to say. Lets data derived from the Map patch itself after a
    /// small edit.
    pub fn changes_since(&self, revision: u64) -> Option<Changes> {
        self.changes.since(revision, self.revision)
    }

    /// Checks the tree's structural rules. A Map built only through Ops always passes.
    pub fn validate(&self) -> Result<(), InvariantError> {
        let mut seen = HashSet::new();
        let mut stack: Vec<(Option<Id>, Id)> = self.root.iter().map(|&id| (None, id)).collect();
        while let Some((parent, id)) = stack.pop() {
            if !seen.insert(id) {
                return Err(InvariantError::DuplicateId(id));
            }
            let entry = self.entries.get(&id).ok_or(InvariantError::Missing(id))?;
            if entry.parent != parent {
                return Err(InvariantError::WrongParent(id));
            }
            if !entry.node.is_group() && !entry.children.is_empty() {
                return Err(InvariantError::ObjectWithChildren(id));
            }
            stack.extend(entry.children.iter().map(|&child| (Some(id), child)));
        }
        if seen.len() != self.entries.len()
            && let Some(&orphan) = self.entries.keys().find(|id| !seen.contains(id))
        {
            return Err(InvariantError::Orphan(orphan));
        }
        Ok(())
    }

    /// The level `parent`'s children sit at: 1 at the top level.
    fn level_below(&self, parent: Option<Id>) -> usize {
        std::iter::successors(parent, |&p| self.parent(p)).count() + 1
    }

    /// How many levels `id` and its descendants span: 1 for an Object or an empty Group.
    pub(crate) fn height(&self, id: Id) -> usize {
        let mut height = 0;
        let mut stack = vec![(id, 1)];
        while let Some((id, level)) = stack.pop() {
            height = height.max(level);
            stack.extend(
                self.children(Some(id))
                    .iter()
                    .map(|&child| (child, level + 1)),
            );
        }
        height
    }

    /// A branch `height` levels tall, topped by `id`, fits under `parent` within
    /// [`MAX_NESTING`].
    pub(crate) fn check_nesting(
        &self,
        parent: Option<Id>,
        id: Id,
        height: usize,
    ) -> Result<(), InvariantError> {
        if self.level_below(parent) + height - 1 > MAX_NESTING {
            return Err(InvariantError::TooDeep(id));
        }
        Ok(())
    }

    /// Checks that `subtree` could be inserted: fresh, unique ids and no Object with children.
    pub(crate) fn check_insertable(&self, subtree: &Subtree) -> Result<(), InvariantError> {
        let mut ids = HashSet::new();
        let mut stack = vec![subtree];
        while let Some(tree) = stack.pop() {
            if self.contains(tree.id) || !ids.insert(tree.id) {
                return Err(InvariantError::DuplicateId(tree.id));
            }
            if !tree.node.is_group() && !tree.children.is_empty() {
                return Err(InvariantError::ObjectWithChildren(tree.id));
            }
            stack.extend(&tree.children);
        }
        Ok(())
    }

    /// Adds entries for `subtree` under `parent` without touching the parent's child list.
    fn insert_subtree(
        &mut self,
        parent: Option<Id>,
        subtree: Subtree,
    ) -> Result<(), InvariantError> {
        self.check_insertable(&subtree)?;
        self.insert_entries(parent, subtree);
        Ok(())
    }

    /// Adds entries for an already-checked subtree and stamps them with the current revision.
    pub(crate) fn insert_entries(&mut self, parent: Option<Id>, subtree: Subtree) {
        let Subtree { id, node, children } = subtree;
        let child_ids = children.iter().map(|child| child.id).collect();
        if let Some(set) = node.link() {
            self.links.entry(set).or_default().insert(id);
        }
        self.renumber(Counted::of(&node), None, node_name(&node));
        if is_landmass(&node) {
            self.landmasses.insert(id);
        }
        self.entries.insert(
            id,
            Entry {
                node,
                parent,
                children: child_ids,
                version: self.revision,
            },
        );
        for child in children {
            self.insert_entries(Some(id), child);
        }
    }

    /// Removes the entries of `id` and its descendants, returning them as a Subtree.
    #[allow(clippy::expect_used, reason = "a known id")]
    pub(crate) fn remove_entries(&mut self, id: Id) -> Subtree {
        let entry = self.entries.remove(&id).expect("a known id");
        self.relink(id, entry.node.link(), None);
        self.renumber(Counted::of(&entry.node), node_name(&entry.node), None);
        self.landmasses.remove(&id);
        Subtree {
            id,
            node: entry.node,
            children: entry
                .children
                .into_iter()
                .map(|child| self.remove_entries(child))
                .collect(),
        }
    }

    #[allow(clippy::expect_used, reason = "a known id")]
    pub(crate) fn children_mut(&mut self, parent: Option<Id>) -> &mut Vec<Id> {
        match parent {
            None => &mut self.root,
            Some(id) => &mut self.entries.get_mut(&id).expect("a known id").children,
        }
    }

    pub(crate) fn touch(&mut self, id: Option<Id>) {
        if let Some(entry) = id.and_then(|id| self.entries.get_mut(&id)) {
            entry.version = self.revision;
        }
    }
}

fn is_landmass(node: &Node) -> bool {
    matches!(node, Node::Object(object) if matches!(object.kind, ObjectKind::Landmass(_)))
}

/// A broken structural rule of the Map tree.
#[derive(Clone, PartialEq, Debug, Error)]
pub enum InvariantError {
    /// The id belongs to more than one node.
    #[error("id {0} appears more than once")]
    DuplicateId(Id),
    /// The Object has children, which only Groups can.
    #[error("Object {0} has children; only Groups can")]
    ObjectWithChildren(Id),
    /// The node is listed as a child but does not exist.
    #[error("node {0} is listed as a child but missing")]
    Missing(Id),
    /// The node records a different parent from the one that lists it.
    #[error("node {0} records the wrong parent")]
    WrongParent(Id),
    /// The node cannot be reached from the top level.
    #[error("node {0} is not reachable from the top level")]
    Orphan(Id),
    /// Two boards share an id.
    #[error("board id {0} appears more than once")]
    DuplicateBoard(Id),
    /// The primary board is not one of the boards.
    #[error("the primary board {0} does not exist")]
    NoPrimaryBoard(Id),
    /// A board's sides are outside 1 to [`MAX_CANVAS_SIDE`], or its origin is not finite.
    #[error(
        "a board {width} by {height} at {origin:?} is not valid: each side must be 1 to \
         {MAX_CANVAS_SIDE} and the origin finite"
    )]
    InvalidBoard {
        /// The board's width.
        width: u32,
        /// The board's height.
        height: u32,
        /// The board's origin.
        origin: Point,
    },
    /// An embedded file's bytes do not match the content hash it is stored under.
    #[error("the embedded file stored as {0} does not match its content hash")]
    BlobHashMismatch(ContentHash),
    /// The node, or one inside it, would sit deeper than [`MAX_NESTING`] levels.
    #[error("{0} would put a node more than {MAX_NESTING} levels deep")]
    TooDeep(Id),
}
