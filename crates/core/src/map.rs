//! The Map: a Canvas and one ordered tree of Groups and Objects.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::LazyLock;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::background::Background;
use crate::brush_settings::BrushSettings;
use crate::changes::{ChangeLog, Changes};
use crate::color::Color;
use crate::embedded::{ContentHash, Embedded};
use crate::export::ExportSettings;
use crate::extra::Extra;
use crate::fill::FillStyle;
use crate::geometry::{Point, Rect};
use crate::id::Id;
use crate::label::{LabelStyles, ResolvedLabel};
use crate::node::{Lake, Landmass, Membership, Node, Object, ObjectKind};
use crate::paint::{MAX_PAINT_STROKES, PaintStroke, StrokeError};
use crate::roughness::Roughness;
use crate::shore::{ShoreKind, ShoreStyle};

/// The longest side a Canvas or Art board can have, in Canvas units.
pub const MAX_CANVAS_SIDE: u32 = 1_000_000;

/// Whether a board `width` by `height` at `origin` is one Commands could make: each side 1 to
/// [`MAX_CANVAS_SIDE`] and the origin finite.
pub(crate) fn is_valid_board_rect(origin: Point, width: u32, height: u32) -> bool {
    (1..=MAX_CANVAS_SIDE).contains(&width)
        && (1..=MAX_CANVAS_SIDE).contains(&height)
        && origin.iter().all(|c| c.is_finite())
}

/// The bounded drawing area of a Map.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Canvas {
    /// Width in nominal pixels (Canvas units).
    pub width: u32,
    /// Height in nominal pixels (Canvas units).
    pub height: u32,
    /// The workspace position of the Canvas's top-left corner. Object positions are in
    /// workspace coordinates, so moving the origin (as when resizing from the left or top
    /// edge) never shifts an Object. Files saved before it existed have it at the workspace
    /// origin.
    #[serde(default, skip_serializing_if = "is_workspace_origin")]
    pub origin: Point,
    /// What one Canvas unit stands for in the real world.
    pub scale: Scale,
    /// The water colour and texture behind the Objects. Files saved before it existed get
    /// the default.
    #[serde(default, skip_serializing_if = "Background::is_default")]
    pub background: Background,
    /// The name of the template the Map was made from, kept as it was then. Changing the
    /// background later does not change it. Maps not made from a template have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    /// Fields from a newer file format that this version keeps without reading.
    #[serde(flatten)]
    pub extra: Extra,
}

fn is_workspace_origin(origin: &Point) -> bool {
    *origin == [0.0, 0.0]
}

impl Canvas {
    /// The Canvas rectangle in workspace coordinates.
    pub fn rect(&self) -> Rect {
        Rect {
            min: self.origin,
            max: [
                self.origin[0] + f64::from(self.width),
                self.origin[1] + f64::from(self.height),
            ],
        }
    }

    /// A Canvas `width` by `height` units at `scale`, at the workspace origin, with the default background and no template.
    pub fn new(width: u32, height: u32, scale: Scale) -> Self {
        Self {
            width,
            height,
            origin: [0.0, 0.0],
            scale,
            background: Background::default(),
            template: None,
            extra: Extra::new(),
        }
    }
}

/// One drawing area of a Map: the Canvas, or an Art board. It has its own size, origin and
/// background. The real-world scale is one Map-wide setting, so the `scale` inside a board's
/// [`Canvas`] only mirrors the primary board's and is never read for an Art board.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Board {
    /// The board's identity. Duplicate names are allowed, so this is what Objects refer to.
    pub id: Id,
    /// The name the user gave it. `None` shows as "Art board N"; the primary board always
    /// shows as "Canvas" (see [`Map::board_label`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its size, origin and background.
    #[serde(flatten)]
    pub canvas: Canvas,
}

impl Board {
    /// The id of the primary board of a Map made with [`Map::new`] and of one migrated from a
    /// file saved before Art boards existed, so those load the same every time.
    pub const FIRST_ID: Id = Id::from_uuid(uuid::Uuid::from_u128(1));
}

/// How much real-world distance one Canvas unit stands for.
///
/// A scale in leagues is saved as the same distance in miles plus the optional `leagues`
/// (format 1.27), so an app from before leagues still opens the Map and reads it in miles.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(into = "ScaleWire", from = "ScaleWire")]
#[schemars(with = "ScaleWire")]
pub struct Scale {
    /// How many `unit`s one Canvas unit stands for.
    pub distance_per_unit: f64,
    /// The unit of distance.
    pub unit: DistanceUnit,
    /// Fields from a newer file format that this version keeps without reading.
    #[serde(flatten)]
    pub extra: Extra,
}

impl Scale {
    /// A scale where one Canvas unit is `distance_per_unit` of `unit`.
    pub fn new(distance_per_unit: f64, unit: DistanceUnit) -> Self {
        Self {
            distance_per_unit,
            unit,
            extra: Extra::new(),
        }
    }
}

/// A unit of real-world distance.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DistanceUnit {
    /// Miles.
    Miles,
    /// Kilometres.
    Kilometres,
    /// Leagues: one league is 3 miles.
    Leagues,
}

/// How many miles make a league.
pub(crate) const MILES_PER_LEAGUE: f64 = 3.0;

/// How a [`Scale`] is written. A scale in leagues is written as miles with the `leagues`
/// beside it, so apps from before format 1.27 read it as miles. Reading takes `leagues` back
/// unless an older app has since changed the unit; if it changed only the distance in miles,
/// the leagues follow it. `unit: "leagues"` is read too, for Commands written by hand.
#[derive(Clone, Serialize, Deserialize, JsonSchema)]
struct ScaleWire {
    /// How many `unit`s one Canvas unit stands for.
    distance_per_unit: f64,
    /// The unit of distance.
    unit: DistanceUnit,
    /// For a scale in leagues: how many leagues one Canvas unit stands for. `unit` is then
    /// miles and `distance_per_unit` the same distance in miles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    leagues: Option<f64>,
    /// Fields from a newer file format that this version keeps without reading.
    #[serde(flatten)]
    extra: Extra,
}

impl From<Scale> for ScaleWire {
    fn from(scale: Scale) -> Self {
        let Scale {
            distance_per_unit,
            unit,
            extra,
        } = scale;
        match unit {
            DistanceUnit::Leagues => Self {
                distance_per_unit: distance_per_unit * MILES_PER_LEAGUE,
                unit: DistanceUnit::Miles,
                leagues: Some(distance_per_unit),
                extra,
            },
            _ => Self {
                distance_per_unit,
                unit,
                leagues: None,
                extra,
            },
        }
    }
}

impl From<ScaleWire> for Scale {
    fn from(wire: ScaleWire) -> Self {
        let ScaleWire {
            distance_per_unit,
            unit,
            leagues,
            extra,
        } = wire;
        let (distance_per_unit, unit) = match (unit, leagues) {
            (DistanceUnit::Miles, Some(leagues)) => {
                let miles = leagues * MILES_PER_LEAGUE;
                // Kept as written unless the miles were changed without it.
                let same = (miles - distance_per_unit).abs() <= 1e-9 * distance_per_unit.abs();
                let leagues = if same {
                    leagues
                } else {
                    distance_per_unit / MILES_PER_LEAGUE
                };
                (leagues, DistanceUnit::Leagues)
            }
            // Another unit was chosen since: `leagues` is stale.
            (unit, _) => (distance_per_unit, unit),
        };
        Self {
            distance_per_unit,
            unit,
            extra,
        }
    }
}

/// Map-wide defaults for Objects that don't override them.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct MapDefaults {
    /// The fill of a Landmass created without one of its own.
    #[serde(
        default = "default_land_fill",
        skip_serializing_if = "is_default_land_fill"
    )]
    pub land_fill: Color,
    /// The fill of a Lake created without one of its own. New Maps start with
    /// [`Lake::DEFAULT_FILL`]; a file saved without one reads with [`Lake::DEEP_FILL`], the
    /// colour its Lakes were made with, so a Lake painted in it matches them.
    #[serde(
        default = "default_old_lake_fill",
        skip_serializing_if = "is_old_lake_fill"
    )]
    pub lake_fill: Color,
    /// The Roughness of every Landmass and Lake without its own.
    #[serde(default)]
    pub roughness: Roughness,
    /// The Fill style of every Landmass without its own. New Maps start with
    /// [`FillStyle::LANDMASS_DEFAULT`]; a file saved without one, from before it existed or
    /// with the Fill style flat, reads as flat.
    #[serde(default, skip_serializing_if = "FillStyle::is_flat")]
    pub fill_style: FillStyle,
    /// The Shore style of every Landmass without its own. New Maps start with
    /// [`ShoreStyle::landmass_default`]; a file saved without one reads with
    /// [`ShoreStyle::landmass_gradient`], the default it was drawn with.
    #[serde(default = "ShoreStyle::landmass_gradient")]
    pub shore: ShoreStyle,
    /// The Shore style of every Lake without its own. New Maps start with
    /// [`ShoreStyle::lake_default`]; a file saved without one reads with
    /// [`ShoreStyle::lake_deep`], the default it was drawn with.
    #[serde(default = "ShoreStyle::lake_deep")]
    pub lake_shore: ShoreStyle,
    /// The Label styles Labels refer to. Files saved before they existed get the default one.
    #[serde(default)]
    pub label_styles: LabelStyles,
    /// Fields from a newer file format that this version keeps without reading.
    #[serde(flatten)]
    pub extra: Extra,
}

fn default_land_fill() -> Color {
    Landmass::DEFAULT_FILL
}

fn is_default_land_fill(fill: &Color) -> bool {
    *fill == Landmass::DEFAULT_FILL
}

fn default_old_lake_fill() -> Color {
    Lake::DEEP_FILL
}

fn is_old_lake_fill(fill: &Color) -> bool {
    *fill == Lake::DEEP_FILL
}

impl Default for MapDefaults {
    fn default() -> Self {
        Self {
            land_fill: default_land_fill(),
            lake_fill: Lake::DEFAULT_FILL,
            roughness: Roughness::default(),
            fill_style: FillStyle::LANDMASS_DEFAULT,
            shore: ShoreStyle::landmass_default(),
            lake_shore: ShoreStyle::lake_default(),
            label_styles: LabelStyles::default(),
            extra: Extra::new(),
        }
    }
}

impl MapDefaults {
    /// The Shore style default for a kind of Object.
    pub fn shore_for(&self, kind: ShoreKind) -> &ShoreStyle {
        match kind {
            ShoreKind::Landmass => &self.shore,
            ShoreKind::Lake => &self.lake_shore,
        }
    }
}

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
    /// The paint strokes, first drawn lowest. Left out when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub strokes: Vec<PaintStroke>,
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
    /// The paint strokes, first drawn lowest. Changed only by the stroke Ops.
    pub(crate) strokes: Vec<PaintStroke>,
    /// Changed only by the embed Ops.
    pub(crate) embedded: Embedded,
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
            strokes: Vec::new(),
            embedded: Embedded::default(),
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
        check_strokes(&view.strokes)?;
        map.strokes = view.strokes;
        map.embedded = view.embedded;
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
            strokes: self.strokes.clone(),
            layers: self.root.iter().map(|&id| self.subtree(id)).collect(),
            embedded: self.embedded.clone(),
            export_settings: self.export_settings.clone(),
            brush_settings: self.brush_settings.clone(),
        }
    }

    /// The paint strokes in drawing order, the first drawn lowest.
    pub fn paint_strokes(&self) -> &[PaintStroke] {
        &self.strokes
    }

    /// The paint stroke with id `id`, if it exists.
    pub fn paint_stroke(&self, id: Id) -> Option<&PaintStroke> {
        self.strokes.iter().find(|stroke| stroke.id == id)
    }

    /// The Assets and fonts embedded in the Map.
    pub fn embedded(&self) -> &Embedded {
        &self.embedded
    }

    /// The Canvas: the primary board's size, scale and background.
    #[allow(
        clippy::expect_used,
        reason = "the primary id is always one of the boards"
    )]
    pub fn canvas(&self) -> &Canvas {
        &self
            .board(self.primary)
            .expect("the primary board exists")
            .canvas
    }

    #[allow(
        clippy::expect_used,
        reason = "the primary id is always one of the boards"
    )]
    pub(crate) fn canvas_mut(&mut self) -> &mut Canvas {
        let primary = self.primary;
        &mut self
            .board_mut(primary)
            .expect("the primary board exists")
            .canvas
    }

    /// Every board in order, the primary (the Canvas) included.
    pub fn boards(&self) -> &[Board] {
        &self.boards
    }

    /// The id of the primary board, which is the Canvas.
    pub fn primary_board(&self) -> Id {
        self.primary
    }

    /// The board with id `id`, if it exists.
    pub fn board(&self, id: Id) -> Option<&Board> {
        self.boards.iter().find(|board| board.id == id)
    }

    pub(crate) fn board_mut(&mut self, id: Id) -> Option<&mut Board> {
        self.boards.iter_mut().find(|board| board.id == id)
    }

    /// The membership an Object has when it is dropped with its centre at `point`: the topmost
    /// board that contains the point (a later board in the Map's order draws over an earlier
    /// one), the Canvas if that is the primary board, or none when no board does.
    pub fn membership_at(&self, point: Point) -> Membership {
        let inside = |rect: Rect| {
            (rect.min[0]..=rect.max[0]).contains(&point[0])
                && (rect.min[1]..=rect.max[1]).contains(&point[1])
        };
        match self
            .boards
            .iter()
            .rev()
            .find(|board| inside(board.canvas.rect()))
        {
            Some(board) if board.id == self.primary => Membership::Canvas,
            Some(board) => Membership::Board(board.id),
            None => Membership::OffCanvas,
        }
    }

    /// The name a board shows under: "Canvas" for the primary, otherwise its own name or
    /// "Art board N", N counting the Art boards in order from 1. `None` for an unknown id.
    pub fn board_label(&self, id: Id) -> Option<String> {
        let board = self.board(id)?;
        if id == self.primary {
            return Some("Canvas".to_owned());
        }
        if let Some(name) = &board.name {
            return Some(name.clone());
        }
        let n = self
            .boards
            .iter()
            .filter(|b| b.id != self.primary)
            .position(|b| b.id == id)?;
        Some(format!("Art board {}", n + 1))
    }

    /// Replaces the Canvas without a Command, so a test can set one up. Not for production code
    /// (ADR 0004).
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_canvas(&mut self, canvas: Canvas) {
        *self.canvas_mut() = canvas;
    }

    /// The Map-wide defaults.
    pub fn defaults(&self) -> &MapDefaults {
        &self.defaults
    }

    /// The Roughness a Landmass or Lake is drawn with: its own, or the Map-wide default. A
    /// River is always smooth: its bends and banks are its detail. `None` for anything without
    /// an outline.
    pub fn roughness(&self, id: Id) -> Option<&Roughness> {
        let Node::Object(Object { kind, .. }) = self.node(id)? else {
            return None;
        };
        self.roughness_of(kind)
    }

    /// [`Map::roughness`] for an Object of this `kind`, for a caller that already has it.
    pub(crate) fn roughness_of<'a>(&'a self, kind: &'a ObjectKind) -> Option<&'a Roughness> {
        static SMOOTH: LazyLock<Roughness> = LazyLock::new(|| Roughness::new(0.0, 32.0, 0));
        kind.geometry()?;
        if matches!(kind, ObjectKind::River(_)) {
            return Some(&SMOOTH);
        }
        Some(kind.roughness().unwrap_or(&self.defaults.roughness))
    }

    /// The Fill style an Object is drawn with: a Landmass's own, or the Map-wide default.
    /// Flat for anything that is not a Landmass.
    pub fn fill_style(&self, id: Id) -> FillStyle {
        match self.node(id) {
            Some(Node::Object(Object {
                kind: ObjectKind::Landmass(landmass),
                ..
            })) => landmass
                .fill_style
                .clone()
                .unwrap_or_else(|| self.defaults.fill_style.clone()),
            _ => FillStyle::FLAT,
        }
    }

    /// The Shore style a Landmass or Lake is drawn with: its own, or the Map-wide default for
    /// its kind. `None` for anything without an outline.
    pub fn shore(&self, id: Id) -> Option<&ShoreStyle> {
        let Node::Object(Object { kind, .. }) = self.node(id)? else {
            return None;
        };
        let default = self.defaults.shore_for(kind.shore_kind()?);
        Some(kind.shore().unwrap_or(default))
    }

    /// The Label styles of the Map.
    pub fn label_styles(&self) -> &LabelStyles {
        &self.defaults.label_styles
    }

    /// A Label with its style applied. `None` for anything that is not a Label.
    pub fn resolved_label(&self, id: Id) -> Option<ResolvedLabel> {
        match self.node(id)? {
            Node::Object(Object {
                kind: ObjectKind::Label(label),
                ..
            }) => Some(label.resolve(&self.defaults.label_styles)),
            _ => None,
        }
    }

    /// The Labels that follow the style `style`, in no particular order.
    pub fn labels_using(&self, style: Id) -> Vec<Id> {
        self.entries
            .iter()
            .filter(|(_, entry)| {
                matches!(
                    &entry.node,
                    Node::Object(Object { kind: ObjectKind::Label(label), .. }) if label.style == style
                )
            })
            .map(|(&id, _)| id)
            .collect()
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

    /// The node and all its descendants. Panics if `id` is unknown.
    pub fn subtree(&self, id: Id) -> Subtree {
        let entry = &self.entries[&id];
        Subtree {
            id,
            node: entry.node.clone(),
            children: entry.children.iter().map(|&c| self.subtree(c)).collect(),
        }
    }

    /// `ancestor` itself, or any Group above `id`.
    pub fn is_ancestor_or_self(&self, ancestor: Id, id: Id) -> bool {
        let mut current = Some(id);
        while let Some(node) = current {
            if node == ancestor {
                return true;
            }
            current = self.parent(node);
        }
        false
    }

    /// The children of `group` in the order they draw, first lowest. Normally the tree order.
    /// With Depth sort on, the Stamps take the places the Stamps held, ordered by Anchor
    /// height with lower in front (ties keep tree order); Groups and other Objects stay put.
    pub fn ordered_children(&self, group: Id) -> Vec<Id> {
        let mut children = self.children(Some(group)).to_vec();
        if !matches!(self.node(group), Some(Node::Group(l)) if l.depth_sort) {
            return children;
        }
        let anchor_y = |id: Id| match self.node(id) {
            Some(Node::Object(Object {
                kind: ObjectKind::Stamp(stamp),
                ..
            })) => Some(stamp.position[1]),
            _ => None,
        };
        let slots: Vec<usize> = (0..children.len())
            .filter(|&i| anchor_y(children[i]).is_some())
            .collect();
        let mut stamps: Vec<Id> = slots.iter().map(|&i| children[i]).collect();
        stamps.sort_by(|&a, &b| {
            let (a, b) = (anchor_y(a).unwrap_or(0.0), anchor_y(b).unwrap_or(0.0));
            a.total_cmp(&b)
        });
        for (slot, id) in slots.into_iter().zip(stamps) {
            children[slot] = id;
        }
        children
    }

    /// The Objects that draw, first lowest: the tree in Stacking order, skipping hidden
    /// Groups and Objects, except that a Group's Lakes and Rivers draw above all its other content, so
    /// water always lies over the land around it. At the top level, water draws above the other
    /// Objects of its run: the Objects with no Group between them (ADR 0018).
    pub fn draw_order(&self) -> Vec<Id> {
        let mut out = Vec::new();
        let mut lakes = Vec::new();
        for &id in &self.root {
            match self.node(id) {
                Some(Node::Group(_)) => {
                    out.append(&mut lakes);
                    self.collect_draw_order(id, &mut out);
                }
                Some(Node::Object(object)) if !object.visible => {}
                Some(Node::Object(object)) if object.kind.is_water() => lakes.push(id),
                Some(Node::Object(_)) => out.push(id),
                None => {}
            }
        }
        out.extend(lakes);
        out
    }

    fn collect_draw_order(&self, group: Id, out: &mut Vec<Id>) {
        if !matches!(self.node(group), Some(Node::Group(l)) if l.visible) {
            return;
        }
        let mut lakes = Vec::new();
        for child in self.ordered_children(group) {
            match self.node(child) {
                Some(Node::Group(_)) => self.collect_draw_order(child, out),
                Some(Node::Object(object)) if !object.visible => {}
                Some(Node::Object(object)) if object.kind.is_water() => {
                    lakes.push(child);
                }
                Some(Node::Object(_)) => out.push(child),
                None => {}
            }
        }
        out.extend(lakes);
    }

    /// The members of the Link set `id` belongs to, `id` included, sorted. Empty when `id`
    /// is not linked, or is the only member of its set (a set of one links nothing).
    pub fn linked_with(&self, id: Id) -> Vec<Id> {
        let Some(members) = self
            .node(id)
            .and_then(Node::link)
            .and_then(|set| self.links.get(&set))
        else {
            return Vec::new();
        };
        if members.len() < 2 {
            return Vec::new();
        }
        let mut members: Vec<Id> = members.iter().copied().collect();
        members.sort();
        members
    }

    /// The members of the Link set of `id`, `id` included, when it shares the set with at
    /// least one other node.
    pub(crate) fn link_members(&self, id: Id) -> Option<&HashSet<Id>> {
        let set = self.node(id).and_then(Node::link)?;
        self.links.get(&set).filter(|members| members.len() > 1)
    }

    /// Whether `id` is linked to at least one other node.
    pub fn is_linked(&self, id: Id) -> bool {
        let Some(set) = self.node(id).and_then(Node::link) else {
            return false;
        };
        self.links
            .get(&set)
            .is_some_and(|members| members.len() > 1)
    }

    /// The Objects that move or transform along with `ids` because of Links: the Objects
    /// of every linked node (Objects inside a linked Group, at any depth), except those in
    /// `ids` themselves, sorted. Fails if anything in a touched set is locked, itself or
    /// through a Group above it, or a linked Group holds something locked: then nothing
    /// moves, so linked nodes never drift apart.
    pub fn linked_movers(&self, ids: &[Id]) -> Result<Vec<Id>, crate::CommandError> {
        let listed: HashSet<Id> = ids.iter().copied().collect();
        let mut seen: HashSet<Id> = HashSet::new();
        let mut movers = Vec::new();
        for &id in ids {
            let members = self.linked_with(id);
            if members.is_empty() {
                continue;
            }
            for member in members {
                if let Some(locked) = self.locked_in_branch(member) {
                    return Err(crate::CommandError::LinkedLocked { target: id, locked });
                }
                let mut pending = vec![member];
                while let Some(at) = pending.pop() {
                    match self.node(at) {
                        Some(Node::Group(_)) => pending.extend(self.children(Some(at))),
                        Some(Node::Object(_)) if !listed.contains(&at) && seen.insert(at) => {
                            movers.push(at);
                        }
                        _ => {}
                    }
                }
            }
        }
        movers.sort();
        Ok(movers)
    }

    /// The first locked node among `id`, the Groups above it and everything inside it.
    fn locked_in_branch(&self, id: Id) -> Option<Id> {
        if self.node(id).is_some_and(Node::locked) {
            return Some(id);
        }
        if let Some(group) = self.locked_ancestor(id) {
            return Some(group);
        }
        let mut pending = self.children(Some(id)).to_vec();
        while let Some(at) = pending.pop() {
            if self.node(at).is_some_and(Node::locked) {
                return Some(at);
            }
            pending.extend(self.children(Some(at)));
        }
        None
    }

    /// The next free number for names that read `<prefix> 001`, `<prefix> 002`: one above the
    /// highest in the Map now, or 1. Groups and Objects are counted together, so a number is not
    /// reused while the Map holds it.
    pub fn next_number(&self, prefix: &str) -> u32 {
        self.numbers
            .get(prefix)
            .and_then(|numbers| numbers.last_key_value())
            .map_or(1, |(&highest, _)| highest + 1)
    }

    /// The next free count for names that read `<name>-1`, `<name>-2`, such as the Stamps and
    /// Groups named after an Asset: one above the highest count of `name` among the nodes of
    /// kind `counted` in the Map now, or 1. Groups and Objects count apart, so a Group and a
    /// Stamp can both be "Pine Tree-1".
    pub fn next_count(&self, name: &str, counted: Counted) -> u32 {
        self.counts[counted as usize]
            .get(name)
            .and_then(|numbers| numbers.last_key_value())
            .map_or(1, |(&highest, _)| highest + 1)
    }

    /// The Landmasses directly in `parent` (`None` for the top level), oldest first. Put the
    /// ones you keep in Stacking order with [`Map::stacked`].
    pub fn landmasses_in(&self, parent: Option<Id>) -> Vec<Id> {
        let mut found: Vec<Id> = self
            .landmasses
            .iter()
            .copied()
            .filter(|id| self.entries.get(id).is_some_and(|e| e.parent == parent))
            .collect();
        found.sort_unstable();
        found
    }

    /// `ids`, all children of `parent`, in Stacking order from the bottom as
    /// [`Map::children`] lists them. Reads every child of `parent` unless there are fewer than
    /// two, so keep `ids` short.
    pub fn stacked(&self, parent: Option<Id>, ids: Vec<Id>) -> Vec<Id> {
        if ids.len() < 2 {
            return ids;
        }
        self.children(parent)
            .iter()
            .copied()
            .filter(|id| ids.contains(id))
            .collect()
    }

    /// `<prefix> NNN` with the next free number, such as "Stamp 004".
    pub fn next_name(&self, prefix: &str) -> String {
        numbered_name(prefix, self.next_number(prefix))
    }

    /// The Layer just below `id` in its parent's Stacking order, a Group or an Object: the one
    /// `id` attaches to (ADR 0018).
    pub fn layer_below(&self, id: Id) -> Option<Id> {
        let siblings = self.children(self.parent(id));
        let at = siblings.iter().position(|&sibling| sibling == id)?;
        at.checked_sub(1).map(|below| siblings[below])
    }

    /// The Landmasses `id` is clipped to: from `id` itself or the nearest Group above it that
    /// is attached (every Landmass in the Layer below it, at any depth) or, for a Group, has a
    /// Clip (that one Landmass). A nearer setting replaces those of the Groups around it.
    /// Empty when none.
    pub fn clip_targets(&self, id: Id) -> Vec<Id> {
        for at in std::iter::successors(Some(id), |&at| self.parent(at)) {
            match self.node(at) {
                Some(Node::Object(object)) if object.attached => {
                    return self.landmasses_of(self.layer_below(at));
                }
                Some(Node::Group(group)) if group.attached => {
                    return self.landmasses_of(self.layer_below(at));
                }
                Some(Node::Group(group)) => {
                    if let Some(clip) = group.clip {
                        return vec![clip];
                    }
                }
                _ => {}
            }
        }
        Vec::new()
    }

    /// The Landmasses in the Layer `layer`: itself if it is a Landmass, or every Landmass inside
    /// it, at any depth, if it is a Group.
    fn landmasses_of(&self, layer: Option<Id>) -> Vec<Id> {
        let mut found = Vec::new();
        let mut pending: Vec<Id> = layer.into_iter().collect();
        while let Some(at) = pending.pop() {
            match self.node(at) {
                Some(Node::Object(o)) if matches!(o.kind, ObjectKind::Landmass(_)) => {
                    found.push(at);
                }
                Some(Node::Group(_)) => pending.extend(self.children(Some(at)).iter().rev()),
                _ => {}
            }
        }
        found
    }

    /// `id` is pinned to the Canvas: an Object that is itself, or a node inside a pinned Group.
    pub fn is_pinned(&self, id: Id) -> bool {
        std::iter::successors(Some(id), |&n| self.parent(n)).any(|n| match self.node(n) {
            Some(Node::Object(object)) => object.move_locked,
            Some(Node::Group(group)) => group.pinned,
            None => false,
        })
    }

    /// The nearest pinned Group above `id`, the one that makes `id` "pinned by parent".
    pub fn pinned_ancestor(&self, id: Id) -> Option<Id> {
        std::iter::successors(self.parent(id), |&p| self.parent(p))
            .find(|&ancestor| matches!(self.node(ancestor), Some(Node::Group(l)) if l.pinned))
    }

    /// `id` is locked itself or through a Group above it.
    pub fn is_locked(&self, id: Id) -> bool {
        std::iter::successors(Some(id), |&n| self.parent(n))
            .any(|n| self.node(n).is_some_and(Node::locked))
    }

    /// The nearest locked Group above `id`, the one that makes `id` "locked by parent".
    pub fn locked_ancestor(&self, id: Id) -> Option<Id> {
        std::iter::successors(self.parent(id), |&p| self.parent(p))
            .find(|&ancestor| self.node(ancestor).is_some_and(Node::locked))
    }

    /// `id` is locked only through a Group above it, not by its own Lock.
    pub fn locked_by_parent(&self, id: Id) -> bool {
        self.node(id).is_some_and(|node| !node.locked()) && self.locked_ancestor(id).is_some()
    }

    /// `id` is hidden itself or through a Group above it, so it does not draw.
    pub fn is_hidden(&self, id: Id) -> bool {
        std::iter::successors(Some(id), |&n| self.parent(n)).any(|n| match self.node(n) {
            Some(Node::Group(group)) => !group.visible,
            Some(Node::Object(object)) => !object.visible,
            None => false,
        })
    }

    /// Whether Groups and Objects can be dragged into `id`: it must be a Group that is not
    /// locked, itself or through a Group above it. A locked Group refuses new content as well
    /// as edits to what it holds.
    pub fn accepts_children(&self, id: Id) -> bool {
        matches!(self.node(id), Some(Node::Group(_))) && !self.is_locked(id)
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

    /// Moves `id` in the Link index from set `was` to set `now`.
    pub(crate) fn relink(&mut self, id: Id, was: Option<Id>, now: Option<Id>) {
        if let Some(set) = was
            && let Some(members) = self.links.get_mut(&set)
        {
            members.remove(&id);
            if members.is_empty() {
                self.links.remove(&set);
            }
        }
        if let Some(set) = now {
            self.links.entry(set).or_default().insert(id);
        }
    }

    /// Moves a node of kind `counted` in the number and count indexes from name `was` to
    /// name `now`.
    pub(crate) fn renumber(&mut self, counted: Counted, was: Option<&str>, now: Option<&str>) {
        if let Some((prefix, number)) = was.and_then(split_number) {
            unindex(&mut self.numbers, prefix, number);
        }
        if let Some((name, number)) = was.and_then(split_count) {
            unindex(&mut self.counts[counted as usize], name, number);
        }
        if let Some((prefix, number)) = now.and_then(split_number) {
            index(&mut self.numbers, prefix, number);
        }
        if let Some((name, number)) = now.and_then(split_count) {
            index(&mut self.counts[counted as usize], name, number);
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

/// Checks the paint strokes of a Map being built: their count, their ids and each stroke.
fn check_strokes(strokes: &[PaintStroke]) -> Result<(), InvariantError> {
    if strokes.len() > MAX_PAINT_STROKES {
        return Err(InvariantError::TooManyStrokes(strokes.len()));
    }
    let mut seen = HashSet::new();
    for stroke in strokes {
        if !seen.insert(stroke.id) {
            return Err(InvariantError::DuplicateStroke(stroke.id));
        }
        stroke
            .validate()
            .map_err(|err| InvariantError::InvalidStroke(stroke.id, err))?;
    }
    Ok(())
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
    /// Two paint strokes share an id.
    #[error("paint stroke id {0} appears more than once")]
    DuplicateStroke(Id),
    /// The Map has more paint strokes than allowed.
    #[error("the Map has {0} paint strokes; the most is {MAX_PAINT_STROKES}")]
    TooManyStrokes(usize),
    /// A paint stroke is not valid.
    #[error("paint stroke {0} is not valid: {1}")]
    InvalidStroke(Id, StrokeError),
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

/// Which nodes [`Map::next_count`] counts: Groups and Objects keep separate counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Counted {
    /// Groups.
    Groups = 0,
    /// Objects.
    Objects = 1,
}

impl Counted {
    /// The kind `node` is counted with.
    pub(crate) fn of(node: &Node) -> Self {
        if node.is_group() {
            Self::Groups
        } else {
            Self::Objects
        }
    }
}

/// `<name>-<count>`, such as "Pine Tree-3": the name a Stamp or Group gets from its Asset's
/// name and the count [`Map::next_count`] gives.
pub fn counted_name(name: &str, count: u32) -> String {
    format!("{name}-{count}")
}

/// Adds one node named `<key> <number>` (or `<key>-<number>`) to `index`.
fn index(index: &mut HashMap<String, BTreeMap<u32, usize>>, key: &str, number: u32) {
    // Looked up first, so a key already indexed costs no allocation.
    let numbers = match index.get_mut(key) {
        Some(numbers) => numbers,
        None => index.entry(key.to_owned()).or_default(),
    };
    *numbers.entry(number).or_default() += 1;
}

/// Takes one node named `<key> <number>` (or `<key>-<number>`) out of `index`.
fn unindex(index: &mut HashMap<String, BTreeMap<u32, usize>>, key: &str, number: u32) {
    if let Some(numbers) = index.get_mut(key)
        && let Some(count) = numbers.get_mut(&number)
    {
        *count -= 1;
        if *count == 0 {
            numbers.remove(&number);
            if numbers.is_empty() {
                index.remove(key);
            }
        }
    }
}

/// A name that reads `<name>-<digits>`, split at its last hyphen into the name and the count.
/// The name must not be empty, and the digits not start with 0, so "Tree-007" is not a count.
fn split_count(name: &str) -> Option<(&str, u32)> {
    let (base, digits) = name.rsplit_once('-')?;
    if base.is_empty()
        || digits.is_empty()
        || digits.starts_with('0')
        || !digits.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some((base, digits.parse().ok()?))
}

/// `<prefix> NNN`: the prefix, a space and the number at least three digits wide.
pub(crate) fn numbered_name(prefix: &str, number: u32) -> String {
    format!("{prefix} {number:03}")
}

/// A node's name, if it has one.
pub(crate) fn node_name(node: &Node) -> Option<&str> {
    match node {
        Node::Group(group) => Some(&group.name),
        Node::Object(object) => object.name.as_deref(),
    }
}

/// A name that reads `<prefix> <digits>`, split into the prefix and the number: the one
/// prefix for which [`numbered_suffix`] gives a number.
fn split_number(name: &str) -> Option<(&str, u32)> {
    let (prefix, _) = name.rsplit_once(' ')?;
    Some((prefix, numbered_suffix(name, prefix)?))
}

/// The number in a name that reads `<prefix> <digits>`, if it does.
fn numbered_suffix(name: &str, prefix: &str) -> Option<u32> {
    let digits = name.strip_prefix(prefix)?.strip_prefix(' ')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}
