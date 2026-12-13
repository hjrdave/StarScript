//! Map model, Commands, geometry and persistence.
//!
//! This crate must never depend on egui or wgpu (ADR 0001); CI enforces it.
#![warn(missing_docs)]

pub mod asset;
mod background;
mod baseline;
mod brush_settings;
mod changes;
mod color;
mod command;
mod embedded;
mod export;
mod extra;
pub mod file;
mod fill;
mod frame;
mod geometry;
mod grid;
mod history;
mod id;
mod label;
mod label_box;
mod label_pick;
pub mod land;
mod map;
mod node;
mod op;
mod paste_gaps;
mod path;
mod pick;
mod reference;
mod river;
mod roughness;
mod scale_bar;
pub mod scatter;
mod shore;
mod stamp_pick;
mod template;
mod theme;
mod windrose;

pub use asset::{AssetRef, Texture};
pub use background::{Background, BackgroundStyle, BackgroundTexture, WaveMarks};
pub use baseline::{Baseline, GlyphPlacement};
pub use brush_settings::{
    BrushSettings, DEFAULT_BRUSH_IRREGULARITY, DEFAULT_BRUSH_SIZE, DEFAULT_LAKE_DETAIL,
    DEFAULT_LAKE_IRREGULARITY, DEFAULT_LAKE_SEED, DEFAULT_SCULPT_IRREGULARITY, DEFAULT_SCULPT_SIZE,
    DEFAULT_SCULPT_STRENGTH, LandBrushSettings, MIN_SCULPT_STRENGTH, SculptBrushSettings,
};
pub use changes::Changes;
pub use color::{Color, ParseColorError};
pub use command::{Command, CommandError, NewLandmass, PlacedStamp};
pub use embedded::{
    Blob, ContentHash, EmbedAsset, EmbedFont, Embedded, EmbeddedAsset, EmbeddedFont, ParseHexError,
};
pub use export::{
    CREDITS_CHUNK_KEYWORD, CreditsOptions, CreditsOutput, ExportRegion, ExportSettings, ExportSize,
    ExportSizeError, MAX_EXPORT_SIDE, SizeMode, WARN_EXPORT_SIDE, credits_file_path, export_view,
    is_plain_file_name,
};
pub use extra::Extra;
pub use fill::{
    FillStyle, FillTexture, Grain, MAX_GRAIN_AMOUNT, MAX_GRAIN_SIZE, MAX_MOTTLE_SCALE,
    MAX_TEXTURE_SCALE, MIN_GRAIN_SIZE, MIN_MOTTLE_SCALE, MIN_TEXTURE_SCALE, Mottle,
};
pub use frame::{
    Frame, FrameCorners, FrameGeometry, FrameQuarterCircle, FrameRect, FrameStyle, MAX_FRAME_WIDTH,
    MIN_FRAME_BLOCK_LENGTH, Quadrant,
};
pub use geometry::{Affine, MultiPolygon, NodeRef, Point, Polygon, Rect};
pub use grid::{
    Cell, Grid, GridShape, MAX_GRID_CELL_SIZE, MAX_GRID_CELLS, MAX_GRID_THICKNESS,
    MIN_GRID_CELL_SIZE,
};
pub use history::{DEFAULT_BUDGET_BYTES, ExecuteError, History, HistoryError, Selection, UndoStep};
pub use id::Id;
pub use label::{Label, LabelStyle, LabelStyles, ResolvedLabel};
pub use label_box::{BannerEnd, LabelBox, LabelBoxGeometry, LabelBoxShape};
pub use label_pick::{LabelShape, TextLine};
pub use map::{
    Board, Canvas, Counted, DistanceUnit, InvariantError, MAX_CANVAS_SIDE, MAX_NESTING, Map,
    MapDefaults, MapView, Scale, Subtree, counted_name,
};
pub use node::{
    Align, FontFace, Group, Halo, Lake, Landmass, Membership, Node, Object, ObjectKind, Stamp,
};
pub use op::{Op, OpError, Property};
pub use paste_gaps::PasteGaps;
pub use path::{
    MAX_PATH_POINTS, MAX_PATH_WIDTH, MIN_PATH_WIDTH, Path, PathPattern, PathPoint, PathStroke,
    PathStyle, paths_in_box, snap_angle,
};
pub use pick::PickIndex;
pub use reference::{ImageHeader, ReferenceImage, ReferenceImageFormat, ReferencePlacement};
pub use river::{
    MAX_MEANDER, MAX_RIVER_POINTS, MAX_RIVER_WIDTH, MIN_RIVER_WIDTH, River, RiverPoint,
    ending_at_shore, starting_at_shore,
};
pub use roughness::{Rebuild, Roughness, RoughnessCache, roughen, roughen_from};
pub use scale_bar::{
    MAX_SCALE_BAR_DIVISIONS, MAX_SCALE_BAR_SIZE, MAX_SCALE_BAR_SUBDIVISIONS, ScaleBar,
    ScaleBarBlock, ScaleBarGeometry, ScaleBarLabel, ScaleBarLabels, ScaleBarStyle, nice_length,
};
pub use shore::{
    CLASSIC_GLOW_FALLOFF, MAX_REACH, MAX_RIPPLES, MAX_SHADING_BANDS, MAX_WAVE_DENSITY,
    MAX_WAVE_SIZE, MIN_LINE_SPACING, ShoreGlow, ShoreKind, ShoreLines, ShoreOutline, ShoreRipples,
    ShoreShading, ShoreStyle, ShoreWaves, falloff_strength,
};
pub use stamp_pick::{SpriteShape, StampIndex};
pub use template::{DefaultGroups, MapTemplate, TemplateError};
pub use theme::{MapTheme, ThemeError};
pub use windrose::{
    MAX_RHUMB_LENGTH, MAX_RHUMB_LINES, MAX_WINDROSE_SIZE, MIN_WINDROSE_SIZE, RhumbLines, RoseStyle,
    StarPoint, WINDROSE_POINTS, Windrose,
};
