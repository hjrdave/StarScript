//! Editor state around one Map: its Session (History, Selection, active Group), the active
//! tool, and the message bar. Every change to the Map goes through a Command here.

mod align;
mod arrange;
mod assets;
mod boards;
mod caches;
mod cartography;
mod clipboard;
mod gesture;
mod history;
mod new_object;
mod nudge;
mod outcome;
mod paste;
mod path_points;
mod paths;
mod placement;
mod rivers;
mod scene;
mod selection;
mod shapes;
mod strokes;
mod structure;
#[cfg(test)]
mod tests;
mod toasts;
mod tool_modes;
mod wizard;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use starscript_core::asset::{AssetRef, credit_lines};
use starscript_core::file::Recovered;
use starscript_core::land::{self, BrushStroke};
use starscript_core::scatter::{self, ScatterBrush, ScatterStroke, Terrain, VariantMode};
use starscript_core::{
    Blob, BrushSettings, Command, CommandError, DefaultGroups, EmbedAsset, EmbedFont, ExecuteError,
    ExportSettings, Id, Label, Map, MultiPolygon, Node, NodeRef, ObjectKind, Op, OpError,
    PasteGaps, Point, Rect, ResolvedLabel, Selection, Stamp,
};
use starscript_fonts::FALLBACK_FAMILY;
use starscript_render::wgpu;
use starscript_render::{
    CanvasRenderer, Content, ExportContext, ExportError, ExportJob, ExportStep, Fonts, LabelLayout,
    MapScene, SpriteState, SpriteStore,
};
pub use starscript_session::{Alignment, Arrange, Distribute, DraftKind, NewObject};
use starscript_session::{Clipboard, PasteError, Placing, Session};

use crate::handles::Bounds;
use crate::layer_tree::node_name;
use crate::toast::Toasts;
use crate::tools::ToolId;
pub use align::ButtonIcon;
use caches::Caches;
use clipboard::ClipboardSlot;
use gesture::OpenGesture;
pub use gesture::{Gesture, GestureId};
pub use path_points::{PointDrag, moved_points};
pub use rivers::DEFAULT_RIVER_WIDTH;
pub use wizard::{WIZARD_LAND, WizardSettings, WizardSummary, random_wizard_seed};

pub use starscript_core::{DEFAULT_BRUSH_IRREGULARITY, DEFAULT_BRUSH_SIZE};

/// The scale the Stamp tool places new Stamps at until it is changed: 100%.
pub const DEFAULT_STAMP_SCALE: f64 = 1.0;

/// What one Land Brush stroke mode keeps. Saved with the Map (ADR 0020).
pub type LandSettings = starscript_core::LandBrushSettings;

/// What Raise or Lower keeps. Saved with the Map (ADR 0020).
pub type SculptSettings = starscript_core::SculptBrushSettings;

/// How the Land Brush draws: a stroke, or a closed shape that fills with land.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DrawMode {
    /// Paints a stroke.
    #[default]
    Brush,
    /// Draws a closed shape.
    Lasso,
    /// Builds land up or wears it down a little with each pass (Raise and Lower, ADR 0024).
    Sculpt,
    /// Doesn't draw: moves and resizes the Landmass being painted, as the Select tool would.
    Select,
}

/// What the Land Brush does, as the Properties mode control names it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LandMode {
    /// Moves and resizes the Landmass the brush paints into, and nothing else.
    Select,
    /// Paints a stroke that adds land.
    Paint,
    /// Draws a closed shape that fills with land.
    PaintLasso,
    /// Removes land with a stroke.
    Erase,
    /// Builds land up a little with each pass.
    Raise,
    /// Wears land down a little with each pass.
    Lower,
}

/// What the Water Brush does, as the Properties mode control names it (#1005).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WaterMode {
    /// Paints Lakes.
    Lake,
    /// Removes Lake and River water with a stroke.
    Erase,
    /// Places a River point by point, from source to mouth.
    River,
}

/// What the Stamp tool does, as the Properties mode control names it (#1007).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StampMode {
    /// Places Stamps: a click places one, a drag scatters them.
    Stamp,
    /// Removes the Stamps a drag passes over.
    Erase,
}

/// What the Cartography tool does, as its mode buttons name it (#1194).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CartographyMode {
    /// Selects, moves, resizes and turns Windroses and Scale bars.
    #[default]
    Select,
    /// Places Windroses.
    Windrose,
    /// Places Scale bars.
    ScaleBar,
}

/// What the Path tool does, as its mode buttons name it (#1205).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PathMode {
    /// Selects Paths and moves them.
    Select,
    /// Draws a new Path point by point: the mode the tool opens in.
    #[default]
    Draw,
    /// Edits the selected Path's points, through node-edit mode.
    EditPoints,
}

pub struct Editor {
    /// The Map with its History, Selection and active Group (ADR 0029). Only Commands change
    /// the Map, through the Session's History (ADR 0004).
    session: Session,
    /// What the Canvas draws, derived from the Map, and the Label layouts that picking and
    /// handles share with it.
    pub scene: MapScene,
    /// Asks the window to draw again, once there is one: set when the background workers are
    /// started.
    repaint: Option<Arc<dyn Fn() + Send + Sync>>,
    /// The Map revision [`Editor::rebuild_outlines_for_defaults`] last looked at.
    outlines_checked: u64,
    pub active_tool: ToolId,
    /// Set when a pick switched to the Land Brush, until the next press on the Canvas: the
    /// second click of the double-click that made the pick must not paint.
    picked_land_brush: bool,
    /// The Stamp and Stamp Eraser's brush diameter, in Canvas units (the scatter brush uses
    /// half of it as its radius). The Land and Lake brushes keep their own per mode.
    pub brush_size: f64,
    /// Whether the Land Brush draws strokes or closed shapes.
    pub draw_mode: DrawMode,
    /// Whether the land brush erases by default; holding the erase modifier gives the other.
    pub erase_default: bool,
    /// Whether strokes erased the last time the Land Brush was in a stroke mode, which `B`
    /// goes back to after the lasso.
    stroke_erase: bool,
    /// Whether the Water Brush draws Rivers rather than painting or erasing (with
    /// `erase_default`) Lake water.
    water_river: bool,
    /// Whether the Stamp tool erases by default; holding the erase modifier gives the other.
    stamp_erase: bool,
    /// What the Stamp tool last placed into: the Group a scatter stroke made, or a Stamp
    /// placed at the top level. Its layer row falls back to it with no Group to place into.
    last_stamp_layer: Option<Id>,
    /// The Cartography tool's mode.
    pub cartography_mode: CartographyMode,
    /// The settings the Cartography tool's next Windrose is placed with; its center is
    /// where the click is.
    pub(crate) cartography_windrose: starscript_core::Windrose,
    /// The settings the Cartography tool's next Scale bar is placed with; it is centered
    /// on the click.
    pub(crate) cartography_scale_bar: starscript_core::ScaleBar,
    /// The Path tool's mode.
    pub path_mode: PathMode,
    /// The Path style the Path tool draws the next Path in.
    pub(crate) path_style: starscript_core::PathStyle,
    /// How far from a Path's line, beyond half its width, a click still picks it, in Canvas
    /// units: a few points on screen, which the tools set each frame from the zoom.
    pub(crate) pick_reach: f64,
    /// The width the Water Brush gives the next River point it places, in Canvas units.
    pub river_width: f64,
    /// How much the Water Brush's new Rivers bend, from 0 to 1.
    pub river_meander: f64,
    node_edit: Option<NodeEdit>,
    /// Whether the Canvas is what's selected, rather than groups or Objects.
    /// The board selected with the Artboard tool: the Canvas or an Artboard.
    selected_board: Option<Id>,
    /// Set by a tool while it holds something Escape should drop (a lasso half drawn).
    pub tool_busy: bool,
    /// Set by Escape for the busy tool to act on.
    pub cancel_tool: bool,
    toasts: Toasts,
    /// The open gesture. Set and cleared only with the Session's open Undo step, in
    /// `open_gesture` and `close_gesture`.
    gesture: Option<OpenGesture>,
    /// The last arrow-key nudge, which the next one soon after joins in one Undo step.
    last_nudge: Option<nudge::LastNudge>,
    /// The pick indexes, Roughness cache and Stamp art.
    caches: Caches,
    /// The Asset the Stamp tool places, chosen in the Asset browser.
    pub selected_asset: Option<AssetRef>,
    /// The scatter brush's settings. Its radius is half `brush_size`.
    pub scatter: ScatterBrush,
    /// The scale every Stamp the Stamp tool places starts at, as a share (1 is 100%). A
    /// scatter stroke's Size jitter varies around it.
    pub stamp_scale: f64,
    /// What Copy or Cut last took. Paste reads it back.
    clipboard: ClipboardSlot,
    /// A node the Canvas menu asked the Layers panel to start renaming.
    rename_request: Option<Id>,
    /// The Landmass Wizard's land, drawn in place of the Map's while its panel is open.
    wizard_preview: Option<wizard::WizardPreview>,
}

/// Whether the app bundles a font family.
fn bundled_family(family: &str) -> bool {
    starscript_fonts::FAMILIES.iter().any(|f| f.name == family)
}

/// A pseudo-random number below `n` (which must be above 0), unseeded: Stamp variants are
/// chosen when placed and then stored, so nothing needs to replay them.
fn random_below(n: usize) -> usize {
    use std::hash::{BuildHasher as _, Hasher as _};
    (std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish() as usize)
        % n
}

/// A pseudo-random seed for a scatter stroke. The Command it produces names every Stamp, so
/// the seed itself never needs to be stored.
fn random_seed() -> u64 {
    use std::hash::{BuildHasher as _, Hasher as _};
    std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish()
}

/// The Assets in the Variant group `asset` belongs to; empty when it has none.
fn group_of(library: &starscript_core::asset::PackLibrary, asset: &AssetRef) -> Vec<AssetRef> {
    let Some((pack, found)) = library.asset(asset) else {
        return Vec::new();
    };
    let Some(group) = &found.variant_group else {
        return Vec::new();
    };
    pack.variant_group(group)
        .filter_map(|member| AssetRef::new(pack.id.clone(), member.id.clone()).ok())
        .collect()
}

/// Node-edit mode: one Lake whose stored vertices show as nodes, or one River or Path whose
/// points do, and the nodes selected among them.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeEdit {
    pub id: Id,
    pub nodes: Vec<NodeRef>,
}

impl Editor {
    pub fn new(map: Map) -> Self {
        Self {
            session: Session::new(map),
            scene: MapScene::new(Fonts::bundled()),
            selected_board: None,
            repaint: None,
            outlines_checked: 0,
            active_tool: ToolId::Select,
            picked_land_brush: false,
            scatter: ScatterBrush::default(),
            stamp_scale: DEFAULT_STAMP_SCALE,
            clipboard: ClipboardSlot::default(),
            rename_request: None,
            wizard_preview: None,
            brush_size: DEFAULT_BRUSH_SIZE,
            draw_mode: DrawMode::default(),
            erase_default: false,
            stroke_erase: false,
            water_river: false,
            stamp_erase: false,
            cartography_mode: CartographyMode::default(),
            cartography_windrose: starscript_core::Windrose::default(),
            cartography_scale_bar: starscript_core::ScaleBar::default(),
            last_stamp_layer: None,
            path_mode: PathMode::default(),
            path_style: starscript_core::PathStyle::default(),
            pick_reach: paths::DEFAULT_PICK_REACH,
            river_width: DEFAULT_RIVER_WIDTH,
            river_meander: starscript_core::River::DEFAULT_MEANDER,
            node_edit: None,
            tool_busy: false,
            cancel_tool: false,
            toasts: Toasts::default(),
            gesture: None,
            last_nudge: None,
            caches: Caches::new(),
            selected_asset: None,
        }
    }

    /// Asks the Layers panel to reveal `id` and open its rename box.
    pub fn request_rename(&mut self, id: Id) {
        self.rename_request = Some(id);
    }

    /// The node waiting to be renamed, taken by the Layers panel.
    pub fn take_rename_request(&mut self) -> Option<Id> {
        self.rename_request.take()
    }

    /// The Map. Read-only: edits go through Commands.
    pub fn map(&self) -> &Map {
        self.session.map()
    }

    /// The Session: the Map with its History, Selection and active Group.
    pub fn session(&self) -> &Session {
        &self.session
    }

    /// The Map for a test to build up with raw Ops. Not for production code (ADR 0004).
    #[cfg(test)]
    pub(crate) fn map_mut(&mut self) -> &mut Map {
        self.session.map_mut()
    }

    /// The Session, for a test to set up state that only Commands or picks reach otherwise.
    #[cfg(test)]
    pub(crate) fn session_mut(&mut self) -> &mut Session {
        &mut self.session
    }

    /// The Map's export settings, which the export dialog and the export-region tool write
    /// outside Commands (ADR 0011).
    pub fn export_settings_mut(&mut self) -> &mut ExportSettings {
        self.session.export_settings_mut()
    }

    /// Applies a Recovery journal's Ops to the Map, all or nothing.
    pub fn replay(&mut self, recovered: Recovered) -> Result<(), OpError> {
        self.session.replay(recovered)
    }

    /// Where new Objects go while no Group is active, as the Map's template names them.
    pub fn default_groups(&self) -> DefaultGroups {
        self.session.default_groups
    }

    /// Sets where new Objects go while no Group is active.
    pub fn set_default_groups(&mut self, groups: DefaultGroups) {
        self.session.default_groups = groups;
    }

    /// Points the sprite store at the Assets the Map embeds, which win over the installed
    /// packs'. Run before anything reads sprites, since an Op, Undo or Redo can change them.
    fn sync_embedded(&mut self) {
        self.caches.sync_embedded(self.session.map());
    }

    /// What replacing the Selection does to the editor's own state: node editing ends unless
    /// its Lake, River or Path is still the Selection, no board is selected, and a Land Brush pick
    /// is forgotten.
    fn selection_replaced(&mut self) {
        let selection = self.session.selection();
        if self
            .node_edit
            .as_ref()
            .is_some_and(|edit| selection != [edit.id])
        {
            self.node_edit = None;
        }
        self.selected_board = None;
        self.picked_land_brush = false;
    }

    /// The topmost unlocked Landmass or Lake drawn at `point`, in Canvas units.
    fn pick_outline(&mut self, point: [f64; 2]) -> Option<Id> {
        self.sync_background_outlines();
        self.caches.pick_outline(self.session.map(), point)
    }

    /// The topmost unlocked Stamp whose Silhouette is under `point`, in Canvas units.
    fn pick_stamp(&mut self, point: [f64; 2]) -> Option<Id> {
        self.sync_embedded();
        self.caches.pick_stamp(self.session.map(), point)
    }

    /// Drops the pick index once the background outlines have landed.
    fn sync_background_outlines(&mut self) {
        // The scene notices the outlines that landed, and redraws only their Objects.
        self.caches.sync_background_outlines();
    }

    /// Runs one Command as its own Undo step. A refusal shows in the status bar and is
    /// returned too.
    pub fn run(&mut self, command: Command) -> Result<(), ExecuteError> {
        let selection = self.session.selection().to_vec();
        self.run_selecting(command, selection)
    }

    /// Runs one Command as its own Undo step and selects `selection` afterwards. A refusal
    /// shows in the status bar and is returned too.
    pub fn run_selecting(
        &mut self,
        command: Command,
        selection: Selection,
    ) -> Result<(), ExecuteError> {
        if self.gesture.is_some() {
            return self.execute_in_gesture(&command);
        }
        match self.session.run(&command, selection) {
            Ok(()) => {
                self.restored();
                Ok(())
            }
            Err(err) => {
                self.refused(&err);
                Err(err)
            }
        }
    }

    /// Takes the Ops that committed steps, undo and redo applied since the last call, for the
    /// Recovery journal.
    pub fn take_applied(&mut self) -> Vec<Op> {
        self.session.take_applied()
    }

    /// Shows why a Command was refused, naming Groups and Objects the way the tree does.
    fn refused(&mut self, err: &ExecuteError) {
        if let Some(text) = self.refusal_text(err) {
            self.error(text);
        }
    }

    /// Why a Command was refused, or `None` when it needs no saying.
    fn refusal_text(&self, err: &ExecuteError) -> Option<String> {
        let name = |id: Id| format!("“{}”", node_name(self.session.map(), id));
        let text = match err {
            ExecuteError::Command(CommandError::Locked(id)) => format!("{} is locked", name(*id)),
            // The colored selection box already shows the Object is pinned, and a drag repeats
            // the attempt, so a toast would only stack up. The Object just stays put.
            ExecuteError::Command(CommandError::MoveLocked(_)) => return None,
            ExecuteError::Command(CommandError::InLockedGroup { target, group }) => {
                format!("{} is inside locked Group {}", name(*target), name(*group))
            }
            ExecuteError::Command(CommandError::ContainsLocked { target, locked }) => {
                format!("{} contains locked {}", name(*target), name(*locked))
            }
            ExecuteError::Command(CommandError::LinkedLocked { target, locked }) => format!(
                "{} is linked to locked {}, so nothing linked to it can move. Unlock it or unlink it first",
                name(*target),
                name(*locked)
            ),
            other => other.to_string(),
        };
        Some(text)
    }

    /// Brings the editor's own state in line after the Session restored a recorded Selection
    /// (a Command, undo, redo or a rolled-back gesture).
    fn restored(&mut self) {
        // Undo and redo can renumber nodes.
        self.select_nodes(Vec::new());
        // A selected board stays selected through its own edits, and undo and redo of them.
        let board = self
            .selected_board()
            .filter(|_| self.session.selection().is_empty());
        self.selection_replaced();
        self.selected_board = board;
    }
}
