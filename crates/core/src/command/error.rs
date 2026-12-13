use thiserror::Error;

use crate::geometry::Point;
use crate::id::Id;
use crate::map::MAX_CANVAS_SIDE;
use crate::op::OpError;

/// Why a Command was refused. The Map is left unchanged.
#[derive(Clone, PartialEq, Debug, Error)]
pub enum CommandError {
    /// No Group or Object has this id.
    #[error("nothing has id {0}")]
    NotFound(Id),
    /// The Group has no Layer below it to attach to.
    #[error("{0} has no Layer below it to attach to")]
    NothingBelow(Id),
    /// The node is an Object where a Group is needed.
    #[error("{0} is not a Group")]
    NotAGroup(Id),
    /// A new node was given an id that already exists.
    #[error("id {0} is already in use")]
    IdInUse(Id),
    /// The node is locked.
    #[error("{0} is locked")]
    Locked(Id),
    /// The Object is pinned to the Canvas, so it cannot move.
    #[error("{0} is pinned to the Canvas")]
    MoveLocked(Id),
    /// The node sits inside a locked Group.
    #[error("{target} is inside locked Group {group}")]
    InLockedGroup {
        /// The node the Command acts on.
        target: Id,
        /// The locked Group above it.
        group: Id,
    },
    /// The Group holds a locked node.
    #[error("{target} contains locked {locked}")]
    ContainsLocked {
        /// The Group the Command acts on.
        target: Id,
        /// The locked node inside it.
        locked: Id,
    },
    /// The node is linked to a locked node, so its Link set cannot move.
    #[error("{target} is linked to locked {locked}, so nothing linked to it can move")]
    LinkedLocked {
        /// The node the Command acts on.
        target: Id,
        /// The locked node in its Link set.
        locked: Id,
    },
    /// Fewer than two different nodes were given to link.
    #[error("linking needs at least two different Layers or Objects")]
    NothingToLink,
    /// The node does not share a parent with the others being grouped.
    #[error("{0} does not share a parent with the other nodes to group")]
    NotSiblings(Id),
    /// No nodes were given to group.
    #[error("nothing to group")]
    NothingToGroup,
    /// The same id was listed more than once.
    #[error("{0} is listed more than once")]
    DuplicateTarget(Id),
    /// The node is a Stamp in a Group with Depth sort on, which orders its Stamps.
    #[error("{0} is in a Group with Depth sort on, which orders its Stamps")]
    DepthSorted(Id),
    /// The opacity is outside 0 to 1.
    #[error("opacity must be from 0 to 1, not {0}")]
    InvalidOpacity(f32),
    /// The node is not a Landmass, Lake or River, so it has no outline.
    #[error("{0} is not a Landmass, Lake or River")]
    NoOutline(Id),
    /// The node is a River, whose outline follows its points: brushes, lassos and Roughness
    /// do not apply to it.
    #[error("{0} is a River: its outline follows its points, so edit those instead")]
    RiverOutline(Id),
    /// The node is not a River.
    #[error("{0} is not a River")]
    NotARiver(Id),
    /// The River has a value out of range.
    #[error("invalid River {id}: {problem}")]
    InvalidRiver {
        /// The River.
        id: Id,
        /// What is wrong with it.
        problem: String,
    },
    /// The node is not a Grid.
    #[error("{0} is not a Grid")]
    NotAGrid(Id),
    /// The Grid has a value out of range.
    #[error("invalid Grid {id}: {problem}")]
    InvalidGrid {
        /// The Grid.
        id: Id,
        /// What is wrong with it.
        problem: String,
    },
    /// The node is not a Path.
    #[error("{0} is not a Path")]
    NotAPath(Id),
    /// The Path has a value out of range.
    #[error("invalid Path {id}: {problem}")]
    InvalidPath {
        /// The Path.
        id: Id,
        /// What is wrong with it.
        problem: String,
    },
    /// The node is not a Frame.
    #[error("{0} is not a Frame")]
    NotAFrame(Id),
    /// The Frame has a value out of range.
    #[error("invalid Frame {id}: {problem}")]
    InvalidFrame {
        /// The Frame.
        id: Id,
        /// What is wrong with it.
        problem: String,
    },
    /// The node is not a Windrose.
    #[error("{0} is not a Windrose")]
    NotAWindrose(Id),
    /// The Windrose has a value out of range.
    #[error("invalid Windrose {id}: {problem}")]
    InvalidWindrose {
        /// The Windrose.
        id: Id,
        /// What is wrong with it.
        problem: String,
    },
    /// The node is not a Scale bar.
    #[error("{0} is not a Scale bar")]
    NotAScaleBar(Id),
    /// The Scale bar has a value out of range.
    #[error("invalid Scale bar {id}: {problem}")]
    InvalidScaleBar {
        /// The Scale bar.
        id: Id,
        /// What is wrong with it.
        problem: String,
    },
    /// The outline is not a valid shape.
    #[error("the outline of {id} is invalid: {problem}")]
    InvalidGeometry {
        /// The Landmass or Lake with the bad outline.
        id: Id,
        /// What is wrong with it.
        problem: String,
    },
    /// A node edit could not be made.
    #[error("cannot edit the points of {id}: {problem}")]
    NodeEdit {
        /// The Landmass or Lake being edited.
        id: Id,
        /// Why the edit failed.
        problem: String,
    },
    /// The node is not a Landmass.
    #[error("{0} is not a Landmass")]
    NotALandmass(Id),
    /// The Command needs at least two Landmasses.
    #[error("{command} needs at least two Landmasses")]
    NeedsTwoLandmasses {
        /// The name of the Command.
        command: &'static str,
    },
    /// Split Apart was given the wrong number of new ids.
    #[error("{id} has {parts} parts, so Split Apart needs {} new ids, not {got}", .parts - 1)]
    SplitIds {
        /// The Landmass being split.
        id: Id,
        /// How many parts it has.
        parts: usize,
        /// How many new ids were given.
        got: usize,
    },
    /// The Landmass is already a single part.
    #[error("{0} is already one part")]
    NothingToSplit(Id),
    /// The Fill style has a value out of range.
    #[error("the Fill style is invalid: {0}")]
    InvalidFillStyle(String),
    /// The Shore style has a value out of range.
    #[error("the Shore style is invalid: {0}")]
    InvalidShore(String),
    /// The transform is not finite, or collapses shapes to a line or a point.
    #[error("the transform {0:?} is not finite or collapses shapes")]
    InvalidTransform([f64; 6]),
    /// The Roughness amount or scale is out of range.
    #[error("Roughness needs an amount of 0 or more and a scale above 0, not {amount} and {scale}")]
    InvalidRoughness {
        /// The amount that was given.
        amount: f64,
        /// The scale that was given.
        scale: f64,
    },
    /// The node is not a Label.
    #[error("{0} is not a Label")]
    NotALabel(Id),
    /// The Label has a value out of range.
    #[error("invalid Label: {0}")]
    InvalidLabel(&'static str),
    /// The Label overrides nothing of its style, so there is nothing to write into it.
    #[error("{0} overrides nothing of its Label style")]
    NoLabelOverrides(Id),
    /// No Label style has this id.
    #[error("no Label style has id {0}")]
    NoLabelStyle(Id),
    /// The Label style has a value out of range.
    #[error("invalid Label style: {0}")]
    InvalidLabelStyle(&'static str),
    /// Another Label style already has this name.
    #[error("a Label style named \"{0}\" already exists")]
    LabelStyleNameInUse(String),
    /// A Label style already has this id.
    #[error("Label style id {0} is already in use")]
    LabelStyleIdInUse(Id),
    /// The default Label style cannot be deleted.
    #[error("the default Label style cannot be deleted")]
    DefaultLabelStyle,
    /// The node is not a Stamp.
    #[error("{0} is not a Stamp")]
    NotAStamp(Id),
    /// The node is a Group where an Object is needed.
    #[error("{0} is not an Object")]
    NotAnObject(Id),
    /// No board has this id.
    #[error("no board has id {0}")]
    NoSuchBoard(Id),
    /// A board with this id exists already.
    #[error("board id {0} is already in use")]
    BoardIdInUse(Id),
    /// The primary board, the Canvas, cannot be deleted.
    #[error("the Canvas cannot be deleted; make another board primary first")]
    DeletePrimaryBoard(Id),
    /// A side of the Canvas would be below 1 or above [`MAX_CANVAS_SIDE`].
    #[error(
        "the Canvas needs a width and height of 1 to {MAX_CANVAS_SIDE}, not {width} by {height}"
    )]
    InvalidCanvasSize {
        /// The width that was given.
        width: u32,
        /// The height that was given.
        height: u32,
    },
    /// The Canvas origin is not finite.
    #[error("the Canvas origin {0:?} is not finite")]
    InvalidCanvasOrigin(Point),
    /// A setting of the background's texture is out of range; see `BackgroundTexture::problem`.
    #[error("a setting of the background's texture is out of range")]
    InvalidBackground,
    /// The Map theme has a setting out of range; see `MapTheme::problem`.
    #[error("the theme is invalid: {0}")]
    InvalidTheme(String),
    /// The reference image is not a PNG or JPEG whose header can be read.
    #[error("the reference image must be a PNG or JPEG")]
    InvalidReferenceImage,
    /// A setting of the reference image is out of range; see `ReferencePlacement::problem`.
    #[error("a setting of the reference image is out of range: {0}")]
    InvalidReferencePlacement(String),
    /// The Map has no reference image to change.
    #[error("the Map has no reference image")]
    NoReferenceImage,
    /// The Assets or fonts to embed are not valid.
    #[error("cannot embed: {0}")]
    InvalidEmbed(String),
    /// The Stamp has a value out of range.
    #[error("invalid Stamp: {0}")]
    InvalidStamp(&'static str),
    /// Duplicate was given the wrong number of new ids.
    #[error("Duplicate copies {expected} nodes, so it needs {expected} new ids, not {got}")]
    DuplicateIds {
        /// How many new ids it needs.
        expected: usize,
        /// How many were given.
        got: usize,
    },
    /// An Op the Command compiled to did not apply.
    #[error(transparent)]
    Op(#[from] OpError),
}
