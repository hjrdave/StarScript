//! Turns a Map into what the Canvas draws, keeping derived data (Label layouts) between
//! edits so only what changed is rebuilt. Roughened outlines come from the caller's
//! [`RoughnessCache`], which picking shares.

mod draw;
mod frame;
mod grid;
mod patch;
mod paths;
mod scope;
mod shore;
#[cfg(test)]
mod tests;
mod windrose;

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use lyon::path::Path;
use starscript_core::{
    ContentHash, FillStyle, Id, Map, Membership, MultiPolygon, Node, ObjectKind, Rect,
    ResolvedLabel, RoughnessCache, ShoreStyle,
};

use crate::canvas::{ClipScope, Content};
use crate::color::Color;
use crate::profile::{self, Stage};
use crate::shore_rings::RingStore;
use crate::stamp::StampDraw;
use crate::text::{Fonts, LabelLayout, LayoutKey};
use crate::vector::{Placement, VectorGroup};
use draw::{mark_object, placement_in, rounded};
use patch::run_keys;
use paths::{coast_paths, polygon_path};
use scope::{group_clip_targets, opacity_above};

/// The roughened outline of `id`, timed as the Roughness stage (a cache hit is near free).
fn outline(roughness: &mut RoughnessCache, map: &Map, id: Id) -> Option<Arc<MultiPolygon>> {
    let _stage = profile::stage(Stage::Roughness);
    roughness.outline(map, id)
}

/// The Map's drawn Objects and the derived data behind them. The editor keeps one per open
/// Map; export builds its own.
pub struct MapScene {
    fonts: Fonts,
    /// The embedded font files `fonts` was built with in place of the bundled ones.
    font_overrides: Vec<(String, ContentHash)>,
    layouts: HashMap<Id, (LayoutKey, Arc<LabelLayout>)>,
    /// The rings each Landmass and Lake draws its ripples and shading along, so an edit offsets
    /// only the outlines it changed.
    rings: RingStore,
    /// Set while a build must not draw rings still being computed in the background.
    complete: bool,
    /// The content last built, and what it was built from.
    built: Option<Built>,
    /// What each Stamp last drew, so an edit that leaves a Stamp alone does not rebuild it.
    stamps: HashMap<Id, CachedStamp>,
    /// The paths of each Landmass's, Lake's and River's outline, so a change that leaves the
    /// outline alone, such as a Shore setting, keeps them (#692).
    outline_paths: HashMap<Id, OutlinePaths>,
    /// The Stamps of `built`, in the order of its Stamps.
    slot_ids: Vec<Id>,
    /// Where each of `slot_ids` is, made when an edit first needs it.
    slots: Option<HashMap<Id, usize>>,
    /// Where each Object that draws vector groups has them among the groups of `built`.
    objects: HashMap<Id, ObjectGroups>,
    /// Where each run of Objects ends, by the run's key (see [`run_keys`]).
    ends: HashMap<Id, GroupEnd>,
    /// The run each top-level Object of `built` draws in, by its key (see [`run_keys`]).
    runs: HashMap<Id, Id>,
    /// What each clip scope of `built` is clipped to and which stretches it holds, in the
    /// order of its clips.
    scopes: Vec<ScopeInfo>,
    /// The Labels the build in progress has drawn, to forget the layouts of the rest.
    seen: HashSet<Id>,
    /// Counts builds, to tell the entries of `stamps` the last build used from the rest.
    build: u64,
    /// The Frame's groups, drawn after every Object.
    frame: frame::FrameCache,
    /// The Grid's group, drawn at its Draws place.
    grid: grid::GridCache,
    /// The Canvas area on screen, which the Grid and the rhumb lines are built for; the whole
    /// Canvas when `None`.
    view: Option<Rect>,
    /// The Windroses `built` draws.
    windroses: HashSet<Id>,
    /// The area of the Canvas the rhumb lines of `built` were built for, a little larger than the
    /// view; the whole Canvas when `None`.
    rhumb_window: Option<Rect>,
    /// Set while a gesture is live: a Landmass or Lake that has only moved since it was drawn
    /// draws its last groups moved (see [`MapScene::set_live`]).
    live: bool,
    /// What each Landmass and Lake last drew in each stretch, so a live gesture that only
    /// moves it can draw it moved.
    drawn: HashMap<(Id, Stretch), Drawn>,
    /// The Objects drawn moved while a gesture was live, to draw anew once it ends.
    offset_ids: HashSet<Id>,
}

/// One of the stretches of groups an Object draws (see [`ObjectGroups`]).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Stretch {
    Ripples,
    Own,
}

/// What decides how a Landmass or Lake draws, apart from where its outline is.
#[derive(PartialEq, Debug)]
struct Look {
    lake: bool,
    fill: Option<Color>,
    opacity: f32,
    style: FillStyle,
    shore: Option<ShoreStyle>,
    rounded: bool,
}

impl Look {
    /// How `id` draws at `opacity`, if it is a Landmass or Lake.
    fn of(map: &Map, id: Id, opacity: f32) -> Option<Self> {
        let Some(Node::Object(object)) = map.node(id) else {
            return None;
        };
        let lake = match object.kind {
            ObjectKind::Landmass(_) => false,
            ObjectKind::Lake(_) => true,
            _ => return None,
        };
        Some(Self {
            lake,
            fill: object.kind.fill(),
            opacity,
            style: map.fill_style(id),
            shore: map.shore(id).cloned(),
            rounded: rounded(map, id),
        })
    }
}

/// The groups a Landmass or Lake drew in one stretch, as they were emitted, and what they were
/// drawn from.
struct Drawn {
    /// The roughened outline they were drawn around.
    outline: Arc<MultiPolygon>,
    look: Look,
    groups: Vec<VectorGroup>,
    /// The build that last used them.
    build: u64,
}

/// The content last built, and the state of everything it was built from.
struct Built {
    /// The Map revision.
    revision: u64,
    /// The generation of the shore rings, which changes as they land in the background.
    rings: u64,
    /// The generation of the roughened outlines, which changes as they land in the background.
    outlines: u64,
    content: Content,
}

/// Where a stretch of groups is among the content's, and where it comes in draw order.
#[derive(Clone, Debug, Default)]
struct Slot {
    /// The groups, which may be none.
    range: Range<usize>,
    /// Counts the stretches in the order the build emitted them, empty ones included.
    ord: usize,
    /// How many Stamps the build had placed before it. A Stamp is drawn after the stretch
    /// when its number is at least this.
    stamps: usize,
}

/// Where an Object's vector groups are among the content's, so an edit can replace just them.
#[derive(Clone, Debug, Default)]
struct ObjectGroups {
    /// The groups of its fill, shading and outline, or of its text.
    own: Slot,
    /// The groups of its ripples, which draw beneath every fill of its Group. Only Objects
    /// with a Shore have them.
    ripples: Option<Slot>,
    /// Whether it has a Shore, whose rings can land in the background.
    shore: bool,
    /// The roughened outline it was drawn from, which is another once a better one lands.
    outline: Option<Arc<MultiPolygon>>,
    /// The serial of its rings when it was drawn.
    serial: u64,
}

/// Where a run of Objects (a Group's, or one at the top level) ends before its Lakes, which is
/// where Stamps added to the top of the run go.
#[derive(Clone, Copy, Debug)]
struct GroupEnd {
    /// How many Stamps the build had placed.
    stamps: usize,
    /// How many groups the build had emitted.
    groups: usize,
    /// How many stretches the build had emitted, as [`Slot::ord`] counts them.
    ord: usize,
}

/// What a clip scope is clipped to.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ScopeKey {
    /// The Landmasses whose land it shows.
    targets: Vec<Id>,
    /// A Lake's scope, which leaves out the Landmasses' Coastlines instead of the water over
    /// them (see [`MapScene::lake_scope`]).
    lake: bool,
}

impl ScopeKey {
    /// The scope an Object of `kind` draws in, if any, when its Groups clip it to `targets`
    /// and `lands` are the Landmasses drawn before it. A Lake shows only on land, and stops
    /// short of the Coastline (#948).
    fn of(kind: &ObjectKind, targets: Vec<Id>, lands: &[Id]) -> Option<Self> {
        let lake = matches!(kind, ObjectKind::Lake(_));
        let targets = match (lake, targets.is_empty()) {
            (false, true) => return None,
            (true, true) => lands.to_vec(),
            (_, false) => targets,
        };
        Some(Self { targets, lake })
    }
}

/// A clip scope of the content, and the stretches it holds.
#[derive(Clone, Debug)]
struct ScopeInfo {
    key: ScopeKey,
    /// The stretches it holds, as [`Slot::ord`] counts them.
    ords: Range<usize>,
}

/// A stretch of the content's groups, and the groups that now go there.
struct Replacement {
    id: Id,
    ripples: bool,
    slot: Slot,
    new: Vec<VectorGroup>,
}

/// The paths drawn from one roughened outline. The same `Arc`s frame after frame let the
/// tessellation cache see an unchanged path without walking its points, and spare building
/// the paths again.
struct OutlinePaths {
    /// The roughened outline they were built from.
    outline: Arc<MultiPolygon>,
    /// The fill path of each part.
    fills: Vec<Arc<Path>>,
    /// The coast's stroke paths, made when first asked for.
    coast: Option<Vec<Arc<Path>>>,
    /// The build that last used them.
    build: u64,
}

impl OutlinePaths {
    fn new(outline: Arc<MultiPolygon>, build: u64) -> Self {
        let fills = outline
            .0
            .iter()
            .map(|polygon| Arc::new(polygon_path(polygon)))
            .collect();
        Self {
            outline,
            fills,
            coast: None,
            build,
        }
    }

    fn coast(&mut self) -> Vec<Arc<Path>> {
        let outline = &self.outline;
        self.coast
            .get_or_insert_with(|| coast_paths(outline).into_iter().map(Arc::new).collect())
            .clone()
    }
}

/// A Stamp's draw, and what it was built from.
struct CachedStamp {
    /// The version of the Stamp when it was built.
    version: u64,
    /// The opacity of the Groups above it when it was built.
    opacity: f32,
    /// The build that last used it.
    build: u64,
    draw: Arc<StampDraw>,
}

impl MapScene {
    /// A scene shaping Labels with `fonts`, which should be [`Fonts::bundled`]. A Map that
    /// embeds other font files gets those instead.
    pub fn new(fonts: Fonts) -> Self {
        Self {
            fonts,
            font_overrides: Vec::new(),
            layouts: HashMap::new(),
            rings: RingStore::default(),
            complete: false,
            built: None,
            stamps: HashMap::new(),
            outline_paths: HashMap::new(),
            seen: HashSet::new(),
            slot_ids: Vec::new(),
            slots: None,
            objects: HashMap::new(),
            ends: HashMap::new(),
            runs: HashMap::new(),
            scopes: Vec::new(),
            build: 0,
            frame: frame::FrameCache::default(),
            grid: grid::GridCache::default(),
            view: None,
            windroses: HashSet::new(),
            rhumb_window: None,
            live: false,
            drawn: HashMap::new(),
            offset_ids: HashSet::new(),
        }
    }

    /// Forgets everything derived, as when another Map opens.
    pub fn clear(&mut self) {
        self.layouts.clear();
        self.rings.clear();
        self.stamps.clear();
        self.outline_paths.clear();
        self.drawn.clear();
        self.offset_ids.clear();
        self.windroses.clear();
        self.built = None;
    }

    /// Says whether a gesture, such as a drag, is live. While it is, a Landmass or Lake whose
    /// outline has only moved since it was drawn, and nothing else about it changed, draws its
    /// last groups moved instead of building its paths, rings and water lines again. The next
    /// [`MapScene::content`] after it ends draws them anew where they are, as a build that was
    /// never live would. Off by default; [`MapScene::complete_content`] ignores it.
    pub fn set_live(&mut self, live: bool) {
        self.live = live;
    }

    /// Says which part of the Canvas is on screen, in Canvas units, or `None` for all of it.
    /// The Grid and the Windroses' rhumb lines are built only near that part, and built again
    /// once the view leaves it; nothing else depends on the view.
    /// [`MapScene::complete_content`] ignores it and draws them whole.
    pub fn set_view(&mut self, view: Option<Rect>) {
        self.view = view;
    }

    /// Computes the rings ripples and shading follow on a thread of their own from now on, so a
    /// slider over a rough coastline never waits for them. Until an Object's new rings land it
    /// draws the ones it had; `repaint` is called from that thread as each lands. Export asks
    /// for [`MapScene::complete_content`] instead, which waits for none of this.
    pub fn compute_rings_in_background(&mut self, repaint: impl Fn() + Send + Sync + 'static) {
        self.rings.compute_in_background(repaint);
        self.built = None;
    }

    /// Whether rings computed in the background (see [`MapScene::compute_rings_in_background`])
    /// are still to be drawn: some are being computed, or have landed and the next
    /// [`MapScene::content`] will pick them up.
    pub fn rings_pending(&self) -> bool {
        self.rings.is_busy()
    }

    /// Like [`MapScene::content`], but always rebuilt, from roughened outlines only and with
    /// every ring computed for the outline it is drawn around, as export needs. Never live: an
    /// Object a live gesture moved is drawn anew where it is.
    pub fn complete_content(&mut self, map: &Map, roughness: &mut RoughnessCache) -> Content {
        self.built = None;
        self.complete = true;
        let live = std::mem::replace(&mut self.live, false);
        let view = self.view.take();
        let content = self.content(map, roughness);
        self.live = live;
        self.view = view;
        self.complete = false;
        content
    }

    /// Drops the built content so the next call rebuilds it, keeping shaped text.
    pub fn invalidate(&mut self) {
        self.built = None;
    }

    /// Switches to the fonts the Map embeds, which win over the bundled ones, if they
    /// differ from the ones in use. Labels are shaped again when they do.
    fn use_embedded_fonts(&mut self, map: &Map) {
        let overrides = Fonts::embedded_overrides(map.embedded());
        if overrides == self.font_overrides {
            return;
        }
        self.fonts = if overrides.is_empty() {
            Fonts::bundled()
        } else {
            Fonts::with_embedded(map.embedded())
        };
        self.font_overrides = overrides;
        self.layouts.clear();
        self.built = None;
    }

    /// The content built last, if it is still current, or brought up to date by redrawing only
    /// what changed, with the Grid's lines and the rhumb lines built for the view. `None` when it
    /// must be built again.
    fn reuse(&mut self, map: &Map, roughness: &mut RoughnessCache) -> Option<Content> {
        let content = self.reuse_built(map, roughness)?;
        let content = self.with_rhumbs_in_view(map, roughness, content)?;
        self.with_grid_in_view(map, content)
    }

    /// [`MapScene::reuse`] before the Grid is brought up to date for the view.
    fn reuse_built(&mut self, map: &Map, roughness: &mut RoughnessCache) -> Option<Content> {
        if self
            .built
            .as_ref()
            .is_none_or(|built| built.revision != map.revision())
        {
            self.use_embedded_fonts(map);
        }
        let rings = self.rings.generation();
        let outlines = roughness.generation();
        // Objects drawn moved while a gesture was live are drawn anew once it ends.
        let settle = !self.live && !self.offset_ids.is_empty();
        if let Some(built) = &self.built
            && !settle
            && built.revision == map.revision()
            && built.rings == rings
            && built.outlines == outlines
        {
            return Some(built.content.clone());
        }
        let previous = self.built.as_ref().map(|built| {
            let landed = built.rings != rings || built.outlines != outlines;
            (built.revision, landed, built.content.clone())
        });
        if let Some((since, landed, previous)) = previous
            && let Some(patched) = self.patch(map, roughness, since, landed, &previous)
        {
            self.built = Some(Built {
                revision: map.revision(),
                rings,
                outlines,
                content: patched.clone(),
            });
            return Some(patched);
        }
        None
    }

    /// What the Canvas draws for `map`, rebuilt only when the Map has changed since.
    /// Landmasses and Lakes use their roughened outlines from `roughness`.
    pub fn content(&mut self, map: &Map, roughness: &mut RoughnessCache) -> Content {
        let _stage = profile::stage(Stage::Update);
        if let Some(content) = self.reuse(map, roughness) {
            return content;
        }
        let (rings, outlines) = (self.rings.generation(), roughness.generation());
        let mut groups = Vec::new();
        let mut stamps = Vec::new();
        let mut slot_ids = Vec::new();
        let mut objects: HashMap<Id, ObjectGroups> = HashMap::new();
        let mut emitted = 0;
        let mut ends: HashMap<Id, GroupEnd> = HashMap::new();
        let mut latest: Option<(Id, GroupEnd)> = None;
        self.begin_build(map);
        let mut clips: Vec<ClipScope> = Vec::new();
        let mut scopes: Vec<ScopeInfo> = Vec::new();
        // What the last scope is clipped to, while that scope is still growing.
        let mut open: Option<ScopeKey> = None;
        // The Landmasses drawn so far, which a Lake outside any clipped Group is clipped to.
        let mut lands: Vec<Id> = Vec::new();
        let order = map.draw_order();
        // What the Groups above an Object decide, worked out once per Group and not per Object.
        let mut above: HashMap<Option<Id>, (Vec<Id>, f32)> = HashMap::new();
        let mut placements: Vec<(Membership, Placement)> = Vec::new();
        let runs = run_keys(map);
        // Drawn before the first Object its Draws place puts above it, or after the last.
        let mut grid = self.grid.group(map, self.view);
        let run_of = |id: Id| map.parent(id).or_else(|| runs.get(&id).copied());
        // Each run's ripples draw beneath every fill of that run, so they never cover land of
        // that run.
        let mut rippled = HashSet::new();
        for &id in &order {
            let Some(Node::Object(object)) = map.node(id) else {
                continue;
            };
            if grid.is_some() && grid::draws_before(map, &object.kind) {
                groups.extend(grid.take());
                // Outside every clip scope: the next Object starts a scope of its own.
                open = None;
            }
            let (mut target, layers) = above
                .entry(map.parent(id))
                .or_insert_with(|| (group_clip_targets(map, id), opacity_above(map, id)))
                .clone();
            // An Object attached itself clips by its own Layer below, not by its Groups.
            if object.attached {
                target = map.clip_targets(id);
            }
            let opacity = layers * object.opacity;
            let placement = match placements.iter().find(|(m, _)| *m == object.membership) {
                Some(&(_, placement)) => placement,
                None => {
                    let placement = placement_in(map, object.membership);
                    placements.push((object.membership, placement));
                    placement
                }
            };
            // Consecutive Objects clipped to the same Landmasses share a scope.
            let key = ScopeKey::of(&object.kind, target, &lands);
            if key != open {
                open = key;
                if let Some(open) = &open {
                    clips.push(self.scope(open, map, roughness, &order, groups.len()));
                    scopes.push(ScopeInfo {
                        key: open.clone(),
                        ords: emitted..emitted,
                    });
                }
            }
            if matches!(object.kind, ObjectKind::Landmass(_)) {
                lands.push(id);
            }
            let clip = open.is_some().then(|| clips.len() - 1);
            if let Some(run) = run_of(id)
                && !matches!(object.kind, ObjectKind::Stamp(_))
                && map.shore(id).is_some()
                && rippled.insert(run)
            {
                for &sibling in order.iter().filter(|&&other| run_of(other) == Some(run)) {
                    let (first, placed) = (groups.len(), stamps.len());
                    self.ripples(map, roughness, sibling, &mut groups);
                    if map.shore(sibling).is_some() {
                        objects.entry(sibling).or_default().ripples = Some(Slot {
                            range: first..groups.len(),
                            ord: emitted,
                            stamps: placed,
                        });
                        emitted += 1;
                    }
                }
            }
            let first_stamp = stamps.len();
            let first_group = groups.len();
            let place = Place { opacity, placement };
            self.draw(map, roughness, id, place, &mut groups, &mut stamps);
            mark_object(map, id, placement, &mut groups[first_group..]);
            if !matches!(object.kind, ObjectKind::Stamp(_)) {
                let slot = objects.entry(id).or_default();
                slot.own = Slot {
                    range: first_group..groups.len(),
                    ord: emitted,
                    stamps: first_stamp,
                };
                emitted += 1;
                slot.shore = map.shore(id).is_some();
                slot.serial = self.rings.serial(id);
                slot.outline = slot.shore.then(|| outline(roughness, map, id)).flatten();
            }
            for placed in &mut stamps[first_stamp..] {
                placed.clip = clip;
            }
            if stamps.len() > first_stamp {
                slot_ids.push(id);
            }
            if let Some(scope) = clips.last_mut().filter(|_| open.is_some()) {
                scope.groups.end = groups.len();
            }
            if let Some(scope) = scopes.last_mut().filter(|_| open.is_some()) {
                scope.ords.end = emitted;
            }
            if let Some(run) = run_of(id)
                && !object.kind.is_water()
            {
                let end = GroupEnd {
                    stamps: stamps.len(),
                    groups: groups.len(),
                    ord: emitted,
                };
                // A run's Objects draw one after another, so only a change of run needs recording.
                match &mut latest {
                    Some((last, at)) if *last == run => *at = end,
                    other => {
                        if let Some((last, at)) = other.replace((run, end)) {
                            ends.insert(last, at);
                        }
                    }
                }
            }
        }
        if let Some((last, at)) = latest {
            ends.insert(last, at);
        }
        self.forget_unused(stamps.len());
        self.slot_ids = slot_ids;
        self.slots = None;
        self.objects = objects;
        self.ends = ends;
        self.runs = runs;
        self.scopes = scopes;
        groups.extend(grid);
        // Over everything else, and outside every clip scope.
        groups.extend(self.frame.groups(map));
        let content = Content::with_clips(groups, stamps, clips);
        self.built = Some(Built {
            revision: map.revision(),
            rings,
            outlines,
            content: content.clone(),
        });
        content
    }

    /// `content` with the Grid's group built for the view, if the view has left the area its
    /// lines were built for. `None` when the content has no Grid group to replace, so it must
    /// be built again.
    fn with_grid_in_view(&mut self, map: &Map, content: Content) -> Option<Content> {
        if self.grid.current(map, self.view) {
            return Some(content);
        }
        let at = self.grid.position_in(&content)?;
        let mut groups = content.groups().to_vec();
        groups[at] = self.grid.group(map, self.view)?;
        let content = content.replaced(Some(groups), None);
        if let Some(built) = &mut self.built {
            built.content = content.clone();
        }
        Some(content)
    }

    /// Starts a full build: forgets what the last one drew, and picks the window the rhumb lines
    /// are built for.
    fn begin_build(&mut self, map: &Map) {
        self.build += 1;
        self.seen.clear();
        self.offset_ids.clear();
        self.windroses.clear();
        self.rhumb_window = self.rhumb_window_for(map);
    }

    /// The window the rhumb lines are built for while `self.view` is on screen, or `None` for
    /// the whole Canvas.
    fn rhumb_window_for(&self, map: &Map) -> Option<Rect> {
        let canvas = map.canvas().rect();
        self.view
            .map(|view| grid::window_for(grid::needed(canvas, Some(view)), canvas))
    }

    /// `content` with every Windrose's rhumb lines built again for the view, if it has left the
    /// window they were built for. `None` when that fails, so the content must be built again.
    fn with_rhumbs_in_view(
        &mut self,
        map: &Map,
        roughness: &mut RoughnessCache,
        content: Content,
    ) -> Option<Content> {
        let canvas = map.canvas().rect();
        let current = match (self.rhumb_window, self.view) {
            (None, None) => true,
            (Some(window), Some(view)) => {
                grid::fits(window, grid::needed(canvas, Some(view)), true)
            }
            _ => false,
        };
        if current || self.windroses.is_empty() {
            return Some(content);
        }
        self.rhumb_window = self.rhumb_window_for(map);
        let ids: Vec<Id> = self
            .windroses
            .iter()
            .copied()
            .filter(|&id| {
                matches!(map.node(id), Some(Node::Object(object))
                    if matches!(&object.kind, ObjectKind::Windrose(w) if w.rhumb_lines.shown))
            })
            .collect();
        if ids.is_empty() {
            return Some(content);
        }
        let replacements = self.replacements(map, roughness, &ids)?;
        let content = self.splice(&content, None, replacements)?;
        if let Some(built) = &mut self.built {
            built.content = content.clone();
        }
        Some(content)
    }

    /// The shaped text of a Label, shaping it only if its text or typography changed.
    pub fn label_layout(&mut self, id: Id, label: &ResolvedLabel) -> Arc<LabelLayout> {
        let key = LayoutKey::of(label);
        if let Some((cached, layout)) = self.layouts.get(&id)
            && *cached == key
        {
            return layout.clone();
        }
        let layout = Arc::new(LabelLayout::shape(&mut self.fonts, label));
        self.layouts.insert(id, (key, layout.clone()));
        layout
    }
}

/// What the Groups above an Object and its membership decide about how it draws.
#[derive(Clone, Copy)]
struct Place {
    /// The product of the opacities of the Groups above it.
    opacity: f32,
    placement: Placement,
}
