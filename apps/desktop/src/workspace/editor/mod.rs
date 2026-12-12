//! Editor state around one Map: its Session (History, Selection, active Group), the active
//! tool, and the message bar. Every change to the Map goes through a Command here.

mod align;
mod arrange;
mod boards;
mod caches;
mod clipboard;
mod gesture;
mod history;
mod new_object;
mod nudge;
mod paste;
mod placement;
mod rivers;
mod shapes;
mod strokes;
mod structure;
#[cfg(test)]
mod tests;
mod toasts;

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use starscript_core::asset::{AssetRef, credit_lines};
use starscript_core::file::Recovered;
use starscript_core::land::{self, BrushStroke};
use starscript_core::scatter::{self, ScatterBrush, ScatterStroke, Terrain, VariantMode};
use starscript_core::{
    Align, Blob, BrushSettings, Command, CommandError, DefaultGroups, EmbedAsset, EmbedFont,
    ExecuteError, ExportSettings, Id, Label, Map, MultiPolygon, Node, NodeRef, ObjectKind, Op,
    OpError, PasteGaps, Point, Rect, ResolvedLabel, Selection, Stamp, Subtree,
};
use starscript_fonts::FALLBACK_FAMILY;
use starscript_render::wgpu;
use starscript_render::{
    CanvasRenderer, Content, ExportContext, ExportError, ExportJob, ExportStep, Fonts, LabelLayout,
    MapScene, SpriteState, SpriteStore,
};
use starscript_session::Session;

use crate::clipboard::Clipboard;
use crate::handles::Bounds;
use crate::layer_tree::node_name;
use crate::toast::Toasts;
use crate::tools::ToolId;
pub use align::{Alignment, Distribute};
pub use arrange::Arrange;
use caches::Caches;
use clipboard::ClipboardSlot;
use gesture::OpenGesture;
pub use gesture::{Gesture, GestureId};
pub use new_object::{DraftKind, NewObject};
pub use rivers::DEFAULT_RIVER_WIDTH;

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
    /// What the Land Brush gives each Landmass it creates while nothing is selected, and the
    /// Water Brush each Lake and River. Kept for the session only: not in the Map, not saved,
    /// no Undo step.
    drafts: new_object::Drafts,
}

/// What a new Object is, for choosing the Group it goes into.
#[derive(Clone, Copy)]
enum Placing {
    Land,
    Stamp,
    Label,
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

/// Node-edit mode: one Lake whose stored vertices show as nodes, or one River whose
/// path's points do, and the nodes selected among them.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeEdit {
    pub id: Id,
    pub nodes: Vec<NodeRef>,
}

impl Editor {
    /// The Map's brush settings, which the tool settings write outside Commands (ADR 0020).
    /// A change marks the Tab unsaved; it makes no Undo step and no journal entry.
    pub fn brush_settings_mut(&mut self) -> &mut BrushSettings {
        self.session.brush_settings_mut()
    }

    /// The Land Brush's settings in the mode that paints (`erase` false) or erases.
    pub fn land_settings(&self, erase: bool) -> &LandSettings {
        let brushes = &self.session.map().brush_settings;
        if erase {
            &brushes.land_erase
        } else {
            &brushes.land_paint
        }
    }

    /// The Land Brush's settings in the mode that paints (`erase` false) or erases, to change.
    pub fn land_settings_mut(&mut self, erase: bool) -> &mut LandSettings {
        let brushes = self.brush_settings_mut();
        if erase {
            &mut brushes.land_erase
        } else {
            &mut brushes.land_paint
        }
    }

    /// Raise's settings, or with `lower`, Lower's.
    pub fn sculpt_settings(&self, lower: bool) -> &SculptSettings {
        let brushes = &self.session.map().brush_settings;
        if lower {
            &brushes.land_lower
        } else {
            &brushes.land_raise
        }
    }

    /// Raise's settings, or with `lower`, Lower's, to change.
    pub fn sculpt_settings_mut(&mut self, lower: bool) -> &mut SculptSettings {
        let brushes = self.brush_settings_mut();
        if lower {
            &mut brushes.land_lower
        } else {
            &mut brushes.land_raise
        }
    }

    /// Whether the Land Brush is in Raise or Lower, where `erase` means Lower.
    pub fn sculpting(&self) -> bool {
        self.draw_mode == DrawMode::Sculpt
    }

    /// Whether the active tool is the Land Brush in its Select mode.
    pub fn land_selecting(&self) -> bool {
        self.active_tool == ToolId::LandBrush && self.draw_mode == DrawMode::Select
    }

    /// Whether the active tool moves the Selection with a box and handles: the Select tool, or
    /// the Land Brush in Select mode.
    pub fn selects(&self) -> bool {
        self.active_tool == ToolId::Select || self.land_selecting()
    }

    /// Narrows the Selection to the Landmass the Land Brush paints into, or to nothing when
    /// there is none. Called while the Land Brush is in Select mode, so only that Landmass has
    /// a box. Does nothing when the Selection is already that.
    pub(crate) fn scope_land_selection(&mut self) {
        let scoped: Vec<Id> = self.land_brush_target().into_iter().collect();
        if self.session.selection() != scoped {
            self.select(scoped);
        }
    }

    /// The brush diameter `tool` uses in the mode that paints (`erase` false) or erases. The
    /// Stamp tools have one size for both.
    pub fn brush_size_of(&self, tool: ToolId, erase: bool) -> f64 {
        match tool {
            ToolId::LandBrush if self.sculpting() => self.sculpt_settings(erase).size,
            ToolId::LandBrush => self.land_settings(erase).size,
            ToolId::WaterBrush if erase => self.session.map().brush_settings.water_erase_size,
            ToolId::WaterBrush => self.session.map().brush_settings.water_paint_size,
            _ => self.brush_size,
        }
    }

    /// The brush diameter `tool` uses in that mode, to change.
    pub fn brush_size_mut(&mut self, tool: ToolId, erase: bool) -> &mut f64 {
        match tool {
            ToolId::LandBrush if self.sculpting() => &mut self.sculpt_settings_mut(erase).size,
            ToolId::LandBrush => &mut self.land_settings_mut(erase).size,
            ToolId::WaterBrush if erase => &mut self.brush_settings_mut().water_erase_size,
            ToolId::WaterBrush => &mut self.brush_settings_mut().water_paint_size,
            _ => &mut self.brush_size,
        }
    }

    /// The Land Brush's mode: the draw mode and the erase default as one of six.
    pub fn land_mode(&self) -> LandMode {
        match (self.draw_mode, self.erase_default) {
            (DrawMode::Select, _) => LandMode::Select,
            (DrawMode::Lasso, _) => LandMode::PaintLasso,
            (DrawMode::Sculpt, true) => LandMode::Lower,
            (DrawMode::Sculpt, false) => LandMode::Raise,
            (DrawMode::Brush, true) => LandMode::Erase,
            (DrawMode::Brush, false) => LandMode::Paint,
        }
    }

    /// Sets the Land Brush's mode. Paint Lasso paints; holding the erase modifier erases with
    /// it. Paint and Erase are remembered for [`Editor::use_stroke_mode`]. In Raise, holding
    /// the erase modifier lowers, and in Lower it raises. Select narrows the Selection to the
    /// Landmass the brush paints into ([`Editor::land_brush_target`]), so its box shows at
    /// once; leaving Select keeps that Landmass selected, so the next stroke still adds to it.
    pub fn set_land_mode(&mut self, mode: LandMode) {
        match mode {
            LandMode::Select => {
                self.draw_mode = DrawMode::Select;
                self.erase_default = false;
                self.scope_land_selection();
            }
            LandMode::Paint | LandMode::Erase => {
                self.draw_mode = DrawMode::Brush;
                self.erase_default = mode == LandMode::Erase;
                self.stroke_erase = self.erase_default;
            }
            LandMode::PaintLasso => {
                self.draw_mode = DrawMode::Lasso;
                self.erase_default = false;
            }
            LandMode::Raise | LandMode::Lower => {
                self.draw_mode = DrawMode::Sculpt;
                self.erase_default = mode == LandMode::Lower;
            }
        }
    }

    /// The Water Brush's mode: River, or else Lake or Erase as the erase default says.
    pub fn water_mode(&self) -> WaterMode {
        match (self.water_river, self.erase_default) {
            (true, _) => WaterMode::River,
            (false, true) => WaterMode::Erase,
            (false, false) => WaterMode::Lake,
        }
    }

    /// Sets the Water Brush's mode. In Lake, holding the erase modifier erases, and in Erase
    /// it paints; in River it places a straight stretch instead.
    pub fn set_water_mode(&mut self, mode: WaterMode) {
        self.water_river = mode == WaterMode::River;
        if mode != WaterMode::River {
            self.erase_default = mode == WaterMode::Erase;
        }
    }

    /// The Stamp tool's mode, as chosen with its mode buttons (or E and S).
    pub fn stamp_mode(&self) -> StampMode {
        if self.stamp_erase {
            StampMode::Erase
        } else {
            StampMode::Stamp
        }
    }

    /// Sets the Stamp tool's mode.
    pub fn set_stamp_mode(&mut self, mode: StampMode) {
        self.stamp_erase = mode == StampMode::Erase;
    }

    /// Whether a Stamp tool stroke erases now: the mode, swapped while `alt` (the erase
    /// modifier) is held.
    pub fn stamp_erasing(&self, alt: bool) -> bool {
        alt != self.stamp_erase
    }

    /// Whether the active tool is the Water Brush in River mode, placing River points.
    pub fn drawing_river(&self) -> bool {
        self.active_tool == ToolId::WaterBrush && self.water_river
    }

    /// The Land Brush back in the stroke mode it was last used in (`B` after the lasso or
    /// Select).
    pub fn use_stroke_mode(&mut self) {
        if matches!(self.draw_mode, DrawMode::Lasso | DrawMode::Select) {
            self.draw_mode = DrawMode::Brush;
            self.erase_default = self.stroke_erase;
        }
    }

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
            drafts: new_object::Drafts::default(),
            brush_size: DEFAULT_BRUSH_SIZE,
            draw_mode: DrawMode::default(),
            erase_default: false,
            stroke_erase: false,
            water_river: false,
            stamp_erase: false,
            last_stamp_layer: None,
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

    /// Where Stamp art comes from: it sizes Stamps for picking and handles.
    pub fn set_sprites(&mut self, sprites: SpriteStore) {
        self.caches.set_sprites(sprites);
        self.sync_embedded();
        self.prefetch_sprites();
    }

    /// Starts rasterising the art of the Map's Stamps in the background, so a Map that has
    /// just opened shows them as they finish rather than waiting on each at first draw.
    fn prefetch_sprites(&self) {
        let Some(sprites) = self.caches.sprites() else {
            return;
        };
        let map = &self.session.map();
        let assets: Vec<AssetRef> = map
            .draw_order()
            .into_iter()
            .filter_map(|id| match map.node(id) {
                Some(Node::Object(object)) => match &object.kind {
                    ObjectKind::Stamp(stamp) => Some(stamp.asset.clone()),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        sprites.prefetch(&assets);
    }

    /// Points the sprite store at the Assets the Map embeds, which win over the installed
    /// packs'. Run before anything reads sprites, since an Op, Undo or Redo can change them.
    fn sync_embedded(&mut self) {
        self.caches.sync_embedded(self.session.map());
    }

    /// The Stamps whose Asset is neither embedded nor installed, with the Asset's name: the
    /// Canvas draws a box for each and the app writes the name on it.
    pub fn missing_stamps(&self) -> Vec<(Point, f64, String)> {
        let Some(sprites) = self.caches.sprites() else {
            return Vec::new();
        };
        let library = sprites.library();
        let map = &self.session.map();
        map.draw_order()
            .into_iter()
            .filter_map(|id| match map.node(id) {
                Some(Node::Object(object)) => match &object.kind {
                    ObjectKind::Stamp(stamp) => Some(stamp),
                    _ => None,
                },
                _ => None,
            })
            .filter(|stamp| matches!(sprites.poll(&stamp.asset), SpriteState::Missing))
            .map(|stamp| {
                let name = library
                    .asset(&stamp.asset)
                    .map_or_else(|| stamp.asset.to_string(), |(_, found)| found.name.clone());
                (stamp.position, stamp.scale, name)
            })
            .collect()
    }

    pub fn sprites(&self) -> Option<&SpriteStore> {
        self.caches.sprites()
    }

    pub fn selection(&self) -> &[Id] {
        self.session.selection()
    }

    pub fn active_group(&self) -> Option<Id> {
        self.session.active_group()
    }

    /// Replaces the Selection. The active Group follows it: a selected Group, or the Group
    /// holding a selected Object.
    pub fn select(&mut self, ids: Vec<Id>) {
        self.session.select(ids);
        self.selection_replaced();
    }

    /// What replacing the Selection does to the editor's own state: node editing ends unless
    /// its Lake or River is still the Selection, no board is selected, and a Land Brush pick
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

    /// Replaces the Selection with what the person picked in the layer tree or with the
    /// Select tool. A pick that changes the Selection to exactly one Landmass makes the Land
    /// Brush the active tool, so a stroke paints into that Landmass. Switching into it from
    /// another tool puts it in Paint; when the Land Brush is already active its mode (Erase,
    /// Raise, Lower, a lasso) stays. Picking the same Selection again leaves the tool alone,
    /// so choosing Select afterwards sticks, and so does a tool the Export dialog is drawing a
    /// region with. Switching tools is not a Map edit: it makes no Undo step.
    pub(crate) fn pick_selection(&mut self, ids: Vec<Id>) {
        let changed = self.session.selection() != ids;
        self.select(ids);
        if changed
            && self.active_tool != ToolId::ExportRegion
            && let [id] = self.session.selection()[..]
            && matches!(
                self.session.map().node(id),
                Some(Node::Object(o)) if matches!(o.kind, ObjectKind::Landmass(_))
            )
        {
            let switching = self.active_tool != ToolId::LandBrush;
            self.active_tool = ToolId::LandBrush;
            if switching {
                self.set_land_mode(LandMode::Paint);
                self.picked_land_brush = true;
            }
        }
    }

    /// Makes `tool` the active tool, as the person picked it from the tool dock or with its
    /// key. Picking the Select tool from another tool starts it fresh: nothing is selected, so
    /// the Properties panel shows the Select tool's empty state. Picking the active tool again
    /// changes nothing.
    pub(crate) fn choose_tool(&mut self, tool: ToolId) {
        if tool == ToolId::Select && self.active_tool != ToolId::Select {
            self.select(Vec::new());
        }
        self.active_tool = tool;
    }

    /// Whether the last pick switched to the Land Brush and no press has come since; the
    /// mark is cleared. See [`crate::tools::canvas_input`].
    pub(crate) fn take_picked_land_brush(&mut self) -> bool {
        std::mem::take(&mut self.picked_land_brush)
    }

    /// The board selected with the Artboard tool: the Canvas or an Artboard. A board that
    /// no longer exists (deleted, or undone away) is not selected.
    pub fn selected_board(&self) -> Option<Id> {
        self.selected_board
            .filter(|&id| self.session.map().board(id).is_some())
    }

    /// Selects the board `id`, which empties the Selection; `None` deselects.
    pub fn select_board(&mut self, id: Option<Id>) {
        if id.is_some() {
            self.select(Vec::new());
        }
        self.selected_board = id.filter(|&id| self.session.map().board(id).is_some());
    }

    /// Whether the Canvas itself is selected (by the Artboard tool).
    pub fn canvas_selected(&self) -> bool {
        self.selected_board() == Some(self.session.map().primary_board())
    }

    /// Selects the Canvas, which empties the Selection; `false` deselects it.
    pub fn select_canvas(&mut self, selected: bool) {
        let canvas = selected.then(|| self.session.map().primary_board());
        self.select_board(canvas);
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

    /// The Stamp with id `id`, if it is one.
    pub fn stamp(&self, id: Id) -> Option<&Stamp> {
        match self.session.map().node(id) {
            Some(Node::Object(object)) => match &object.kind {
                ObjectKind::Stamp(stamp) => Some(stamp),
                _ => None,
            },
            _ => None,
        }
    }

    /// The box around a Stamp's placed art, if its Asset is installed.
    pub fn stamp_bounds(&self, id: Id) -> Option<Rect> {
        let stamp = self.stamp(id)?;
        Some(stamp.bounds(&self.caches.sprites()?.shape(&stamp.asset)?))
    }

    /// Computes every roughened outline on a thread of its own, so a Map that has just opened
    /// shows at once with its stored outlines. `repaint` is called as each outline completes.
    pub fn start_background_roughness(&mut self, repaint: impl Fn() + Send + 'static) {
        self.caches
            .start_background_roughness(self.session.map(), repaint);
    }

    /// Computes the rings shore ripples and shading follow on a thread of their own, so
    /// dragging a Roughness slider over a rough coastline never waits for them, and does the
    /// same for the outlines when the Map-wide Roughness changes. `repaint` is called as each
    /// Object's rings or outline land.
    pub fn compute_shore_rings_in_background(
        &mut self,
        repaint: impl Fn() + Send + Sync + 'static,
    ) {
        let repaint: Arc<dyn Fn() + Send + Sync> = Arc::new(repaint);
        let rings = repaint.clone();
        self.scene.compute_rings_in_background(move || rings());
        self.repaint = Some(repaint);
    }

    /// When the Map-wide defaults changed since last asked, computes the outlines that now need
    /// it on a thread of their own, so a Roughness slider never waits for them: until they land,
    /// Objects draw the outlines they had. Does nothing without a window to repaint.
    fn rebuild_outlines_for_defaults(&mut self) {
        let revision = self.session.map().revision();
        let seen = std::mem::replace(&mut self.outlines_checked, revision);
        if seen == revision {
            return;
        }
        let changed = self
            .session
            .map()
            .changes_since(seen)
            .is_some_and(|changes| changes.defaults);
        if let (true, Some(repaint)) = (changed, self.repaint.clone()) {
            self.caches
                .start_background_roughness(self.session.map(), move || repaint());
        }
    }

    /// Whether roughened outlines are still being computed in the background.
    pub fn outlines_rebuilding(&self) -> bool {
        self.caches.outlines_rebuilding()
    }

    /// Drops the pick index once the background outlines have landed.
    fn sync_background_outlines(&mut self) {
        // The scene notices the outlines that landed, and redraws only their Objects.
        self.caches.sync_background_outlines();
    }

    /// What the Canvas draws for the Map, rebuilt only once it has changed. Drops roughened
    /// outlines of Objects that are gone.
    pub fn scene_content(&mut self) -> Content {
        self.sync_embedded();
        self.rebuild_outlines_for_defaults();
        self.sync_background_outlines();
        self.caches.retain(self.session.map());
        // While a gesture is open, a moved Landmass or Lake draws its last meshes moved; the
        // first build after it ends redraws them in full.
        self.scene.set_live(self.gesture_open());
        self.scene
            .content(self.session.map(), self.caches.roughness())
    }

    /// Advances an export by one step, drawing from this Editor's Map and caches.
    pub fn step_export(
        &mut self,
        job: &mut ExportJob,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        renderer: &mut CanvasRenderer,
    ) -> Result<ExportStep, ExportError> {
        self.sync_embedded();
        self.sync_background_outlines();
        self.caches.retain(self.session.map());
        job.step(&mut ExportContext {
            device,
            queue,
            renderer,
            scene: &mut self.scene,
            map: self.session.map(),
            roughness: self.caches.roughness(),
        })
    }

    /// The selected Landmasses and Lakes, which move and resize with the handles.
    pub fn selected_outlines(&self) -> Vec<Id> {
        self.session.selection()
            .iter()
            .copied()
            .filter(|&id| {
                matches!(self.session.map().node(id), Some(Node::Object(o)) if o.kind.geometry().is_some())
            })
            .collect()
    }

    pub fn is_selected(&self, id: Id) -> bool {
        self.session.selection().contains(&id)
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

    /// Embeds every Asset and bundled font the Map uses that it doesn't embed yet, as one Undo
    /// step (ADR 0005). Assets no installed pack provides are skipped, and an Asset already
    /// embedded keeps its embedded copy. Returns whether anything was embedded.
    pub fn embed_used_assets(&mut self) -> bool {
        let mut assets = Vec::new();
        if let Some(library) = self
            .caches
            .sprites()
            .map(|sprites| sprites.library().clone())
        {
            for reference in self.session.map().used_assets() {
                if self
                    .session
                    .map()
                    .embedded()
                    .assets
                    .contains_key(&reference)
                {
                    continue;
                }
                let Some((pack, asset)) = library.asset(&reference) else {
                    continue;
                };
                match EmbedAsset::read(pack, asset) {
                    Ok(embed) => assets.push(embed),
                    Err(err) => self.error(format!("Couldn’t embed {reference}: {err}")),
                }
            }
        }
        let mut families = self.session.map().used_font_families();
        if !families.is_empty() {
            families.insert(FALLBACK_FAMILY.to_owned());
        }
        let fonts: Vec<EmbedFont> = starscript_fonts::FONTS
            .iter()
            .filter(|font| families.contains(font.family))
            .filter(|font| !self.session.map().embedded().fonts.contains_key(font.file))
            .filter_map(|font| {
                let family = starscript_fonts::FAMILIES
                    .iter()
                    .find(|f| f.name == font.family)?;
                Some(EmbedFont {
                    family: font.family.to_owned(),
                    file: font.file.to_owned(),
                    license: family.license.to_owned(),
                    data: Blob::new(font.data),
                })
            })
            .collect();
        if assets.is_empty() && fonts.is_empty() {
            return false;
        }
        self.run(Command::EmbedAssets { assets, fonts }).is_ok()
    }

    /// Re-pulls the art of every embedded Asset that an installed pack now provides differently,
    /// as one Undo step ("Update from pack"). Returns whether anything changed.
    pub fn update_from_packs(&mut self) -> bool {
        self.update_from_pack(None)
    }

    /// Whether the Map keeps its own copy of any Asset of pack `id`.
    pub fn embeds_pack(&self, id: &str) -> bool {
        self.session
            .map()
            .embedded()
            .assets
            .keys()
            .any(|reference| reference.pack == id)
    }

    /// [`update_from_packs`](Self::update_from_packs), for the Assets of pack `only` when given.
    pub fn update_from_pack(&mut self, only: Option<&str>) -> bool {
        let Some(library) = self
            .caches
            .sprites()
            .map(|sprites| sprites.library().clone())
        else {
            return false;
        };
        let mut assets = Vec::new();
        let mut errors = Vec::new();
        for (reference, current) in &self.session.map().embedded().assets {
            if only.is_some_and(|id| reference.pack != id) {
                continue;
            }
            let Some((pack, asset)) = library.asset(reference) else {
                continue;
            };
            match EmbedAsset::read(pack, asset) {
                Ok(embed) if embed.record != *current => assets.push(embed),
                Ok(_) => {}
                Err(err) => errors.push(format!("Couldn’t update {reference}: {err}")),
            }
        }
        for message in errors {
            self.error(message);
        }
        if assets.is_empty() {
            return false;
        }
        self.run(Command::UpdateFromPack { assets }).is_ok()
    }

    /// Takes the Ops that committed steps, undo and redo applied since the last call, for the
    /// Recovery journal.
    pub fn take_applied(&mut self) -> Vec<Op> {
        self.session.take_applied()
    }

    /// Shows why a Command was refused, naming Groups and Objects the way the tree does.
    fn refused(&mut self, err: &ExecuteError) {
        let name = |id: Id| format!("“{}”", node_name(self.session.map(), id));
        let text = match err {
            ExecuteError::Command(CommandError::Locked(id)) => format!("{} is locked", name(*id)),
            // The colored selection box already shows the Object is pinned, and a drag repeats
            // the attempt, so a toast would only stack up. The Object just stays put.
            ExecuteError::Command(CommandError::MoveLocked(_)) => return,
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
        self.error(text);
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
