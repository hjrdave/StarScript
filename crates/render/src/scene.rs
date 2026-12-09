//! Turns a Map into what the Canvas draws, keeping derived data (Label layouts) between
//! edits so only what changed is rebuilt. Roughened outlines come from the caller's
//! [`RoughnessCache`], which picking shares.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use lyon::math::point;
use lyon::path::Path;
use starscript_core::{
    ContentHash, FillStyle, Id, Landmass, Map, Membership, MultiPolygon, Node, ObjectKind, Polygon,
    ResolvedLabel, RoughnessCache, ShoreStyle, Stamp, falloff_strength, land,
};

use crate::canvas::{ClipScope, Content};
use crate::color::Color;
use crate::color::ColorExt as _;
use crate::profile::{self, Stage};
use crate::shore_rings::{
    GLOW_BANDS, RingKey, RingStore, glow_rings, ripple_rings, shading_bands, shading_rings,
};
use crate::stamp::{PlacedStamp, StampDraw};
use crate::text::{Fonts, LabelLayout, LayoutKey};
use crate::vector::{FillRule, ObjectRef, Paint, Placement, VectorGroup, VectorShape};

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
        let content = self.content(map, roughness);
        self.live = live;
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
    /// what changed. `None` when it must be built again.
    fn reuse(&mut self, map: &Map, roughness: &mut RoughnessCache) -> Option<Content> {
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
        self.seen.clear();
        let mut clips: Vec<ClipScope> = Vec::new();
        let mut scopes: Vec<ScopeInfo> = Vec::new();
        // What the last scope is clipped to, while that scope is still growing.
        let mut open: Option<ScopeKey> = None;
        // The Landmasses drawn so far, which a Lake outside any clipped Group is clipped to.
        let mut lands: Vec<Id> = Vec::new();
        let order = map.draw_order();
        self.build += 1;
        self.offset_ids.clear();
        // What the Groups above an Object decide, worked out once per Group and not per Object.
        let mut above: HashMap<Option<Id>, (Vec<Id>, f32)> = HashMap::new();
        let mut placements: Vec<(Membership, Placement)> = Vec::new();
        let runs = run_keys(map);
        let run_of = |id: Id| map.parent(id).or_else(|| runs.get(&id).copied());
        // Each run's ripples draw beneath every fill of that run, so they never cover land of
        // that run.
        let mut rippled = HashSet::new();
        for &id in &order {
            let Some(Node::Object(object)) = map.node(id) else {
                continue;
            };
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
        let content = Content::with_clips(groups, stamps, clips);
        self.built = Some(Built {
            revision: map.revision(),
            rings,
            outlines,
            content: content.clone(),
        });
        content
    }

    /// Ends a full build that placed `stamps` Stamps: forgets what it did not draw.
    fn forget_unused(&mut self, stamps: usize) {
        let seen = &self.seen;
        self.layouts.retain(|id, _| seen.contains(id));
        let build = self.build;
        if self.stamps.len() > stamps {
            self.stamps.retain(|_, cached| cached.build == build);
        }
        self.outline_paths.retain(|_, paths| paths.build == build);
        self.drawn.retain(|_, drawn| drawn.build == build);
        self.rings.end_build();
    }

    /// `previous`, built when the Map was at revision `since`, brought up to date by redrawing
    /// only the Objects that were edited in place since (or whose rings or outlines have landed
    /// since, if `landed`), if that is all that changed. `None` when anything else changed, and the
    /// content must be built again.
    fn patch(
        &mut self,
        map: &Map,
        roughness: &mut RoughnessCache,
        since: u64,
        landed: bool,
        previous: &Content,
    ) -> Option<Content> {
        let changes = map.changes_since(since)?;
        if changes.other {
            return None;
        }
        let clipped = !previous.clips().is_empty();
        let mut stamp_ids = Vec::new();
        let mut dirty = Vec::new();
        for &id in &changes.edited {
            match map.node(id) {
                Some(Node::Object(object)) if matches!(object.kind, ObjectKind::Stamp(_)) => {
                    stamp_ids.push(id);
                }
                Some(Node::Object(_)) if self.objects.contains_key(&id) => dirty.push(id),
                _ => return None,
            }
        }
        // Masks drawn moved while a gesture was live are drawn anew with the rest.
        let settling = !self.live && !self.offset_ids.is_empty();
        if !self.live {
            for id in std::mem::take(&mut self.offset_ids) {
                if !dirty.contains(&id) && self.objects.contains_key(&id) {
                    dirty.push(id);
                }
            }
        }
        if changes.defaults {
            // Roughness, Shore and Label styles reach every Object that draws groups, and
            // no Stamp.
            let have: HashSet<Id> = dirty.iter().copied().collect();
            dirty.extend(self.objects.keys().filter(|id| !have.contains(id)).copied());
        }
        if landed {
            self.pick_up_landed(map, roughness, &mut dirty)?;
        }
        // Clip scopes are masked by the outlines of Landmasses and water, and their
        // Coastlines, so a change to any of those masks them again.
        let remask = clipped && (settling || dirty.iter().any(|&id| masks_scopes(map, id)));
        let stamps = if stamp_ids.is_empty() {
            None
        } else {
            Some(self.patch_stamps(map, &stamp_ids, previous)?)
        };
        let replacements = self.replacements(map, roughness, &dirty)?;
        let content = if stamps.is_none() && replacements.is_empty() {
            previous.clone()
        } else {
            self.splice(previous, stamps, replacements)?
        };
        let content = if remask {
            self.rescoped(map, roughness, content)?
        } else {
            content
        };
        if changes.inserted.is_empty() {
            return Some(content);
        }
        self.insert_stamps(map, &changes.inserted, &content)
    }

    /// `content` with the Stamps `ids`, which were added to the top of their Groups, drawn
    /// after what those Groups drew. `None` if any is somewhere else, or not a Stamp.
    fn insert_stamps(&mut self, map: &Map, ids: &[Id], content: &Content) -> Option<Content> {
        if content.stamps().len() != self.slot_ids.len() {
            return None;
        }
        let mut by_group: HashMap<Option<Id>, Vec<Id>> = HashMap::new();
        for &id in ids {
            let Some(Node::Object(object)) = map.node(id) else {
                return None;
            };
            if !matches!(object.kind, ObjectKind::Stamp(_)) {
                return None;
            }
            by_group.entry(map.parent(id)).or_default().push(id);
        }
        // Where each run's new Stamps go, in draw order.
        let mut places: Vec<(GroupEnd, Option<usize>, Vec<Id>)> = Vec::new();
        for (layer, added) in by_group {
            if let Some(layer) = layer {
                let Some(Node::Group(held)) = map.node(layer) else {
                    return None;
                };
                if held.depth_sort {
                    return None;
                }
            }
            let (top, below) = top_of_run(map, layer, &added)?;
            let run = match layer {
                Some(layer) => layer,
                None => *self.runs.get(&below)?,
            };
            let end = *self.ends.get(&run)?;
            let clip = self.inserted_clip(map, &top, end, content)?;
            if layer.is_none() {
                self.runs.extend(top.iter().map(|&id| (id, run)));
            }
            places.push((end, clip, top));
        }
        places.sort_by_key(|(end, _, _)| (end.ord, end.stamps));
        let total: usize = places.iter().map(|(_, _, added)| added.len()).sum();
        let mut stamps = Vec::with_capacity(content.stamps().len() + total);
        let mut slot_ids = Vec::with_capacity(stamps.capacity());
        let mut cursor = 0;
        for &(end, clip, ref added) in &places {
            stamps.extend_from_slice(&content.stamps()[cursor..end.stamps]);
            slot_ids.extend_from_slice(&self.slot_ids[cursor..end.stamps]);
            cursor = end.stamps;
            for &id in added {
                let mut stamp = self.new_stamp(map, id, end.groups)?;
                stamp.clip = clip;
                stamps.push(stamp);
                slot_ids.push(id);
            }
        }
        stamps.extend_from_slice(&content.stamps()[cursor..]);
        slot_ids.extend_from_slice(&self.slot_ids[cursor..]);
        // What is drawn after an insertion point moves on by the Stamps put there.
        let put_before = |ord: usize, stamps: usize| -> usize {
            places
                .iter()
                .filter(|(end, _, _)| (end.ord, end.stamps) <= (ord, stamps))
                .map(|(_, _, added)| added.len())
                .sum()
        };
        for object in self.objects.values_mut() {
            let slots = [Some(&mut object.own), object.ripples.as_mut()];
            for slot in slots.into_iter().flatten() {
                slot.stamps += put_before(slot.ord, usize::MAX);
            }
        }
        for end in self.ends.values_mut() {
            end.stamps += put_before(end.ord, end.stamps);
        }
        self.slot_ids = slot_ids;
        self.slots = None;
        Some(content.replaced(None, Some(stamps)))
    }

    /// The clip scope Stamps `added` to the top of a run that ends at `end` draw in: the
    /// scope the run's last Object draws in, if they are clipped to the same Landmasses.
    /// `Some(None)` when they are not clipped, and `None` when they would need a scope of
    /// their own, so the content must be built again.
    fn inserted_clip(
        &self,
        map: &Map,
        added: &[Id],
        end: GroupEnd,
        content: &Content,
    ) -> Option<Option<usize>> {
        let clip_of = |id: Id| -> Option<Option<usize>> {
            let targets = match map.node(id) {
                Some(Node::Object(object)) if object.attached => map.clip_targets(id),
                _ => group_clip_targets(map, id),
            };
            if targets.is_empty() {
                return Some(None);
            }
            let scope = self.scopes.iter().position(|scope| {
                !scope.key.lake
                    && scope.key.targets == targets
                    && scope.ords.start < end.ord
                    && end.ord <= scope.ords.end
            })?;
            // The scope must end where the Stamps go, so they stay inside it.
            (content.clips().get(scope)?.groups.end == end.groups).then_some(Some(scope))
        };
        let (&first, rest) = added.split_first()?;
        let clip = clip_of(first)?;
        // Stamps that clip differently would need scopes of their own.
        for &id in rest {
            if clip_of(id)? != clip {
                return None;
            }
        }
        Some(clip)
    }

    /// The Stamp `id` as the content draws it, placed after `groups` groups.
    fn new_stamp(&mut self, map: &Map, id: Id, groups: usize) -> Option<PlacedStamp> {
        let Some(Node::Object(object)) = map.node(id) else {
            return None;
        };
        let ObjectKind::Stamp(stamp) = &object.kind else {
            return None;
        };
        let opacity = group_opacity(map, id);
        let draw = stamp_draw(stamp, opacity);
        self.stamps.insert(
            id,
            CachedStamp {
                version: map.version(id)?,
                opacity,
                build: self.build,
                draw: draw.clone(),
            },
        );
        Some(PlacedStamp {
            after: groups,
            clip: None,
            placement: placement_in(map, object.membership),
            draw,
        })
    }

    /// Adds to `dirty` the Objects whose outlines or rings have landed in the background since
    /// they were drawn. `None` if one of them can no longer be drawn.
    fn pick_up_landed(
        &mut self,
        map: &Map,
        roughness: &mut RoughnessCache,
        dirty: &mut Vec<Id>,
    ) -> Option<()> {
        let shored: Vec<(Id, u64, Option<Arc<MultiPolygon>>)> = self
            .objects
            .iter()
            .filter(|(_, slot)| slot.shore)
            .map(|(&id, slot)| (id, slot.serial, slot.outline.clone()))
            .collect();
        for (id, serial, drawn) in shored {
            if dirty.contains(&id) {
                continue;
            }
            let (shore, latest) = (map.shore(id)?, outline(roughness, map, id)?);
            // Until the roughened outline is ready, what was drawn stands.
            let ready = roughness.is_ready(map, id);
            let current = match (&drawn, ready) {
                (Some(drawn), false) => drawn.clone(),
                _ => latest,
            };
            if ready
                && !drawn
                    .as_ref()
                    .is_some_and(|drawn| Arc::ptr_eq(drawn, &current))
            {
                dirty.push(id);
                continue;
            }
            self.rings
                .prepare(id, &current, shore, rounded(map, id), false);
            if self.rings.serial(id) != serial {
                dirty.push(id);
            }
        }
        Some(())
    }

    /// The Stamps of `previous` with those of `ids` drawn anew in the same slots.
    fn patch_stamps(
        &mut self,
        map: &Map,
        ids: &[Id],
        previous: &Content,
    ) -> Option<Vec<PlacedStamp>> {
        if previous.stamps().len() != self.slot_ids.len() {
            return None;
        }
        let Self {
            slots,
            slot_ids,
            stamps: cache,
            build,
            ..
        } = self;
        let slots = slots.get_or_insert_with(|| {
            slot_ids
                .iter()
                .enumerate()
                .map(|(slot, &id)| (id, slot))
                .collect()
        });
        let mut placed = previous.stamps().to_vec();
        for &id in ids {
            let Some(Node::Object(object)) = map.node(id) else {
                return None;
            };
            let ObjectKind::Stamp(stamp) = &object.kind else {
                return None;
            };
            // A Group that sorts by depth reorders its Stamps when one moves.
            let layer = map.parent(id).and_then(|layer| map.node(layer));
            if matches!(layer, Some(Node::Group(layer)) if layer.depth_sort) {
                return None;
            }
            let slot = *slots.get(&id)?;
            let opacity = group_opacity(map, id);
            let draw = stamp_draw(stamp, opacity);
            cache.insert(
                id,
                CachedStamp {
                    version: map.version(id)?,
                    opacity,
                    build: *build,
                    draw: draw.clone(),
                },
            );
            let slot = placed.get_mut(slot)?;
            slot.draw = draw;
            slot.placement = placement_in(map, object.membership);
        }
        Some(placed)
    }

    /// What the Objects `ids` draw now, in place of what they drew. `None` if one of them is
    /// not one the build recorded.
    fn replacements(
        &mut self,
        map: &Map,
        roughness: &mut RoughnessCache,
        ids: &[Id],
    ) -> Option<Vec<Replacement>> {
        let mut out = Vec::new();
        for &id in ids {
            let Some(Node::Object(object)) = map.node(id) else {
                return None;
            };
            let slot = self.objects.get(&id)?.clone();
            let place = Place {
                opacity: group_opacity(map, id),
                placement: placement_in(map, object.membership),
            };
            let mut ripples = Vec::new();
            self.ripples(map, roughness, id, &mut ripples);
            let mut own = Vec::new();
            self.draw(map, roughness, id, place, &mut own, &mut Vec::new());
            mark_object(map, id, place.placement, &mut own);
            let latest = outline(roughness, map, id);
            let recorded = self.objects.get_mut(&id)?;
            recorded.serial = self.rings.serial(id);
            recorded.outline = recorded.shore.then_some(latest).flatten();
            let stretches = [(true, slot.ripples, ripples), (false, Some(slot.own), own)];
            for (is_ripples, old, new) in stretches {
                let Some(old) = old else { continue };
                if old.range.is_empty() && new.is_empty() {
                    continue;
                }
                out.push(Replacement {
                    id,
                    ripples: is_ripples,
                    slot: old,
                    new,
                });
            }
        }
        Some(out)
    }

    /// `previous` with `replacements` swapped in for the groups they name, `stamps` for its
    /// Stamps if given, and the Stamps and `self.objects` moved to follow.
    fn splice(
        &mut self,
        previous: &Content,
        stamps: Option<Vec<PlacedStamp>>,
        mut replacements: Vec<Replacement>,
    ) -> Option<Content> {
        replacements.sort_by_key(|r| r.slot.ord);
        if !replacements
            .windows(2)
            .all(|pair| pair[0].slot.range.end <= pair[1].slot.range.start)
        {
            return None;
        }
        if replacements.is_empty() {
            return Some(previous.replaced(None, stamps));
        }
        let before = previous.groups();
        let mut groups = Vec::with_capacity(before.len());
        let mut cursor = 0;
        for replacement in &replacements {
            groups.extend_from_slice(&before[cursor..replacement.slot.range.start]);
            groups.extend(replacement.new.iter().cloned());
            cursor = replacement.slot.range.end;
        }
        groups.extend_from_slice(&before[cursor..]);
        // What comes after a replaced stretch moves by how much it grew.
        let grew = |r: &Replacement| r.new.len() as isize - r.slot.range.len() as isize;
        let mut placed = stamps;
        for r in &replacements {
            // Stamps drawn before a stretch end before it starts, and the rest begin after it.
            let list = placed.as_deref().unwrap_or(previous.stamps());
            let (earlier, later) = (r.slot.stamps.checked_sub(1), list.get(r.slot.stamps));
            let ok = earlier.is_none_or(|i| list[i].after <= r.slot.range.start)
                && later.is_none_or(|stamp| stamp.after >= r.slot.range.end);
            if !ok {
                return None;
            }
        }
        if replacements.iter().any(|r| grew(r) != 0) {
            let list = placed.get_or_insert_with(|| previous.stamps().to_vec());
            let (mut next, mut moved) = (0, 0isize);
            for (number, stamp) in list.iter_mut().enumerate() {
                while next < replacements.len() && replacements[next].slot.stamps <= number {
                    moved += grew(&replacements[next]);
                    next += 1;
                }
                stamp.after = stamp.after.checked_add_signed(moved)?;
            }
        }
        let replaced: HashMap<(Id, bool), usize> = replacements
            .iter()
            .map(|r| ((r.id, r.ripples), r.new.len()))
            .collect();
        let moved_before = |ord: usize| -> isize {
            replacements
                .iter()
                .take_while(|r| r.slot.ord < ord)
                .map(grew)
                .sum()
        };
        for (&id, object) in &mut self.objects {
            let slots = [
                (false, Some(&mut object.own)),
                (true, object.ripples.as_mut()),
            ];
            for (is_ripples, slot) in slots {
                let Some(slot) = slot else { continue };
                let start = slot
                    .range
                    .start
                    .checked_add_signed(moved_before(slot.ord))?;
                let len = replaced
                    .get(&(id, is_ripples))
                    .copied()
                    .unwrap_or_else(|| slot.range.len());
                slot.range = start..start + len;
            }
        }
        for end in self.ends.values_mut() {
            end.groups = end.groups.checked_add_signed(moved_before(end.ord))?;
        }
        let content = previous.replaced(Some(groups), placed);
        if previous.clips().is_empty() || replacements.iter().all(|r| grew(r) == 0) {
            return Some(content);
        }
        let mut ranges = Vec::with_capacity(self.scopes.len());
        for (clip, scope) in previous.clips().iter().zip(&self.scopes) {
            let start = clip
                .groups
                .start
                .checked_add_signed(moved_before(scope.ords.start))?;
            let end = clip
                .groups
                .end
                .checked_add_signed(moved_before(scope.ords.end))?;
            ranges.push(start..end);
        }
        Some(content.reclipped(ranges))
    }

    /// Adds the ripples of `sibling`, which draw beneath every fill of its Group.
    fn ripples(
        &mut self,
        map: &Map,
        roughness: &mut RoughnessCache,
        sibling: Id,
        groups: &mut Vec<VectorGroup>,
    ) {
        let (Some(shore), Some(outline)) = (map.shore(sibling), outline(roughness, map, sibling))
        else {
            return;
        };
        let first = groups.len();
        let opacity = group_opacity(map, sibling);
        if let Some(moved) = self.moved_draw(map, sibling, Stretch::Ripples, &outline, opacity) {
            groups.extend(moved);
        } else {
            self.rings.prepare(
                sibling,
                &outline,
                shore,
                rounded(map, sibling),
                self.complete,
            );
            // Only Landmasses have the glow and the water lines, and both lie beneath the
            // ripples.
            if matches!(map.node(sibling), Some(Node::Object(o)) if matches!(o.kind, ObjectKind::Landmass(_)))
            {
                glow_groups(
                    &mut |key| self.rings.ring(sibling, key),
                    shore,
                    opacity,
                    true,
                    groups,
                );
                line_groups(&outline, shore, opacity, groups);
                wave_groups(&outline, shore, opacity, groups);
            }
            ripple_groups(
                &mut |key| self.rings.ring(sibling, key),
                shore,
                opacity,
                groups,
            );
            self.record(
                map,
                sibling,
                Stretch::Ripples,
                &outline,
                opacity,
                &groups[first..],
            );
        }
        mark_object(
            map,
            sibling,
            placement_of(map, sibling),
            &mut groups[first..],
        );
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

    /// Adds what the Object `id` draws, faded by the opacity of the Groups holding it.
    fn draw(
        &mut self,
        map: &Map,
        roughness: &mut RoughnessCache,
        id: Id,
        place: Place,
        groups: &mut Vec<VectorGroup>,
        stamps: &mut Vec<PlacedStamp>,
    ) {
        let Some(Node::Object(object)) = map.node(id) else {
            return;
        };
        let Place { opacity, placement } = place;
        match &object.kind {
            ObjectKind::Label(label) => {
                self.seen.insert(id);
                let label = label.resolve(map.label_styles());
                let layout = self.label_layout(id, &label);
                groups.push(layout.group(&label, opacity));
            }
            ObjectKind::Stamp(stamp) => {
                let version = map.version(id).unwrap_or_default();
                let build = self.build;
                let draw = match self.stamps.get_mut(&id) {
                    Some(cached) if cached.version == version && cached.opacity == opacity => {
                        cached.build = build;
                        cached.draw.clone()
                    }
                    _ => {
                        let draw = stamp_draw(stamp, opacity);
                        self.stamps.insert(
                            id,
                            CachedStamp {
                                version,
                                opacity,
                                build,
                                draw: draw.clone(),
                            },
                        );
                        draw
                    }
                };
                stamps.push(PlacedStamp {
                    after: groups.len(),
                    clip: None,
                    placement,
                    draw,
                });
            }
            kind => {
                let Some(outline) = outline(roughness, map, id) else {
                    return;
                };
                if let Some(moved) = self.moved_draw(map, id, Stretch::Own, &outline, opacity) {
                    groups.extend(moved);
                    // The moved fills are drawn from its outline paths, which stay.
                    if let Some(paths) = self.outline_paths.get_mut(&id) {
                        paths.build = self.build;
                    }
                    return;
                }
                let first = groups.len();
                self.draw_outlined(map, id, kind, &outline, opacity, groups);
                self.record(map, id, Stretch::Own, &outline, opacity, &groups[first..]);
            }
        }
    }

    /// Adds the fill, shading and outline of the Landmass, Lake or River `id` of `kind`
    /// around its roughened `outline`.
    fn draw_outlined(
        &mut self,
        map: &Map,
        id: Id,
        kind: &ObjectKind,
        outline: &Arc<MultiPolygon>,
        opacity: f32,
        groups: &mut Vec<VectorGroup>,
    ) {
        let Some(fill) = kind.fill() else {
            return;
        };
        // One path per part, each holding its exterior and holes, filled even-odd so
        // holes stay open. Parts are separate groups so overlapping parts never
        // cancel out.
        let color = fill.faded(opacity);
        let style = map.fill_style(id);
        // A Lake's glow tints the land around it, beneath its fill (#947); a
        // Landmass's lies beneath its ripples instead, and a River has none.
        if let (ObjectKind::Lake(_), Some(shore)) = (kind, map.shore(id)) {
            self.rings.prepare(id, outline, shore, true, self.complete);
            glow_groups(
                &mut |key| self.rings.ring(id, key),
                shore,
                opacity,
                false,
                groups,
            );
        }
        let (paths, offset) = self.outline_paths_for(id, outline);
        groups.extend(paths.fills.iter().map(|path| {
            VectorGroup::fill(path.clone(), color, FillRule::EvenOdd)
                .with_style(style.clone())
                .with_offset(offset)
        }));
        // Shading is drawn around the outline where it is now, so moved paths will not do.
        let land_fills = if offset == [0.0, 0.0] {
            paths.fills.clone()
        } else {
            outline
                .0
                .iter()
                .map(|polygon| Arc::new(polygon_path(polygon)))
                .collect()
        };
        let Some(shore) = map.shore(id) else {
            return;
        };
        // A River's mouth opens into the water it flows into, so its line and
        // shading run along the banks only.
        let river = match kind {
            ObjectKind::River(river) => Some(river),
            _ => None,
        };
        self.rings
            .prepare(id, outline, shore, river.is_none(), self.complete);
        let reach = shore.shading.width / f64::from(shading_bands(shore));
        let land = if river.is_some() {
            Vec::new()
        } else {
            land_fills
        };
        shading_groups(
            &mut |key| self.rings.ring(id, key),
            river.is_some(),
            land,
            &|ring: &MultiPolygon, distance: f64| match river {
                Some(river) => lines_path(&river.away_from_mouth(ring, distance.abs() + reach)),
                None => region_path(ring),
            },
            shore,
            opacity,
            groups,
        );
        if shore.outline.width > 0.0 {
            let (paths, offset) = match river {
                Some(river) => (vec![Arc::new(lines_path(&river.banks()))], [0.0, 0.0]),
                None => self.outline_paths.get_mut(&id).map_or_else(
                    || {
                        let paths = coast_paths(outline).into_iter().map(Arc::new).collect();
                        (paths, [0.0, 0.0])
                    },
                    |paths| (paths.coast(), offset),
                ),
            };
            groups.push(
                strokes(
                    paths,
                    shore.outline.color,
                    shore.outline.width as f32,
                    opacity,
                )
                .with_offset(offset),
            );
        }
    }

    /// The paths of `id`'s roughened `outline`, and the offset to draw them at: the paths
    /// built before when it is the same outline, or while a gesture is live, the ones built
    /// from an outline it is that one moved by the offset. Otherwise they are built anew.
    fn outline_paths_for(
        &mut self,
        id: Id,
        outline: &Arc<MultiPolygon>,
    ) -> (&mut OutlinePaths, [f32; 2]) {
        let build = self.build;
        let offset = match self.outline_paths.get(&id) {
            Some(paths) if Arc::ptr_eq(&paths.outline, outline) => Some([0.0, 0.0]),
            Some(paths) if self.live => paths.outline.translation_to(outline).map(to_offset),
            _ => None,
        };
        let Some(offset) = offset else {
            let paths = self
                .outline_paths
                .entry(id)
                .insert_entry(OutlinePaths::new(outline.clone(), build))
                .into_mut();
            return (paths, [0.0, 0.0]);
        };
        if offset != [0.0, 0.0] {
            self.offset_ids.insert(id);
        }
        let paths = self
            .outline_paths
            .entry(id)
            .or_insert_with(|| OutlinePaths::new(outline.clone(), build));
        paths.build = build;
        (paths, offset)
    }

    /// What the Landmass or Lake `id` last drew in `stretch`, moved onto `outline`, while a
    /// gesture is live and its outline has only moved since and it draws alike at `opacity`.
    /// `None` when it must be drawn anew.
    fn moved_draw(
        &mut self,
        map: &Map,
        id: Id,
        stretch: Stretch,
        outline: &MultiPolygon,
        opacity: f32,
    ) -> Option<Vec<VectorGroup>> {
        if !self.live {
            return None;
        }
        let drawn = self.drawn.get_mut(&(id, stretch))?;
        if Look::of(map, id, opacity).as_ref() != Some(&drawn.look) {
            return None;
        }
        let offset = to_offset(drawn.outline.translation_to(outline)?);
        drawn.build = self.build;
        self.rings.keep(id);
        if offset != [0.0, 0.0] {
            self.offset_ids.insert(id);
        }
        Some(
            drawn
                .groups
                .iter()
                .map(|group| group.clone().with_offset(offset))
                .collect(),
        )
    }

    /// Keeps `groups`, which the Landmass or Lake `id` drew around `outline` at `opacity` in
    /// `stretch`, for [`MapScene::moved_draw`]. Groups drawn from rings still being computed,
    /// or already moved, are not kept.
    fn record(
        &mut self,
        map: &Map,
        id: Id,
        stretch: Stretch,
        outline: &Arc<MultiPolygon>,
        opacity: f32,
        groups: &[VectorGroup],
    ) {
        let Some(look) = Look::of(map, id, opacity) else {
            return;
        };
        let complete = look
            .shore
            .as_ref()
            .is_none_or(|shore| self.rings.has_all(id, shore, look.rounded));
        if !complete || groups.iter().any(|group| group.offset != [0.0, 0.0]) {
            self.drawn.remove(&(id, stretch));
            return;
        }
        self.drawn.insert(
            (id, stretch),
            Drawn {
                outline: outline.clone(),
                look,
                groups: groups.to_vec(),
                build: self.build,
            },
        );
    }
}

/// A shift between outlines as the offset a group is drawn at.
fn to_offset([x, y]: [f64; 2]) -> [f32; 2] {
    [x as f32, y as f32]
}

/// Whether `id`'s shading rings are rounded: all but a River's (see [`shading_rings`]).
fn rounded(map: &Map, id: Id) -> bool {
    !matches!(map.node(id), Some(Node::Object(o)) if matches!(o.kind, ObjectKind::River(_)))
}

/// What the Groups above an Object and its membership decide about how it draws.
#[derive(Clone, Copy)]
struct Place {
    /// The product of the opacities of the Groups above it.
    opacity: f32,
    placement: Placement,
}

/// The Stamps `added` in the order they draw, if they sit on top of the run of Objects in
/// `layer` (the top level when `None`): after every other child that draws before its Lakes,
/// the last of which is an Object, not a Group. With them, that Object.
fn top_of_run(map: &Map, layer: Option<Id>, added: &[Id]) -> Option<(Vec<Id>, Id)> {
    let new: HashSet<Id> = added.iter().copied().collect();
    let mut top = Vec::with_capacity(added.len());
    let mut below = None;
    for &child in map.children(layer).iter().rev() {
        if new.contains(&child) {
            top.push(child);
            continue;
        }
        match map.node(child) {
            Some(Node::Object(object)) if object.kind.is_water() => {}
            Some(Node::Object(_)) => {
                below = Some(child);
                break;
            }
            _ => return None,
        }
    }
    top.reverse();
    (top.len() == added.len()).then_some((top, below?))
}

/// The run each top-level Object draws in, by the run's key: the lowest Object of the
/// top-level Objects between two Groups. An Object inside a Group draws in that Group's run,
/// keyed by the Group, so it is not listed.
fn run_keys(map: &Map) -> HashMap<Id, Id> {
    let mut runs = HashMap::new();
    let mut key = None;
    for &id in map.children(None) {
        match map.node(id) {
            Some(Node::Object(_)) => {
                runs.insert(id, *key.get_or_insert(id));
            }
            _ => key = None,
        }
    }
    runs
}

/// What the Stamp draws, faded by `opacity` as well as its own.
fn stamp_draw(stamp: &Stamp, opacity: f32) -> Arc<StampDraw> {
    Arc::new(StampDraw {
        asset: stamp.asset.clone(),
        position: stamp.position,
        scale: stamp.scale,
        rotation: stamp.rotation,
        flip: stamp.flip,
        tint: stamp.tint,
        fill: stamp.fill.unwrap_or(Landmass::DEFAULT_FILL),
        opacity: stamp.opacity * opacity,
    })
}

/// Records that `groups` draw Object `id`, at its current version.
fn mark_object(map: &Map, id: Id, placement: Placement, groups: &mut [VectorGroup]) {
    if groups.is_empty() {
        return;
    }
    let Some(version) = map.version(id) else {
        return;
    };
    for group in groups {
        group.object = Some(ObjectRef { id, version });
        group.placement = placement;
    }
}

/// Where the Object `id` is drawn: the board that clips it, or none. Art boards are counted
/// in the Map's order without the Canvas, as [`CanvasScene::for_map`](crate::CanvasScene::for_map) lists them.
fn placement_of(map: &Map, id: Id) -> Placement {
    match map.node(id) {
        Some(Node::Object(object)) => placement_in(map, object.membership),
        _ => Placement::Canvas,
    }
}

/// Where an Object with `membership` is drawn.
fn placement_in(map: &Map, membership: Membership) -> Placement {
    match membership {
        Membership::Canvas => Placement::Canvas,
        Membership::OffCanvas => Placement::OffCanvas,
        Membership::Board(board) => map
            .boards()
            .iter()
            .filter(|other| other.id != map.primary_board())
            .position(|other| other.id == board)
            .map_or(Placement::Canvas, Placement::Board),
    }
}

impl MapScene {
    /// The scope `key` names, starting at group `start`.
    fn scope(
        &mut self,
        key: &ScopeKey,
        map: &Map,
        roughness: &mut RoughnessCache,
        order: &[Id],
        start: usize,
    ) -> ClipScope {
        if key.lake {
            self.lake_scope(map, roughness, &key.targets, start)
        } else {
            self.clip_scope(map, roughness, &key.targets, order, start)
        }
    }

    /// A scope starting at group `start`, clipped to the roughened outlines of the Landmasses
    /// `targets` minus every Lake that draws after the first of them.
    fn clip_scope(
        &mut self,
        map: &Map,
        roughness: &mut RoughnessCache,
        targets: &[Id],
        order: &[Id],
        start: usize,
    ) -> ClipScope {
        let mut land = Vec::new();
        for &target in targets {
            self.mask_groups(map, roughness, target, None, &mut land);
        }
        // Water that draws above the lowest of the Landmasses cuts into the scope.
        let after = targets
            .iter()
            .filter_map(|&target| order.iter().position(|&id| id == target))
            .min()
            .map_or(0, |at| at + 1);
        let mut holes = Vec::new();
        for &id in &order[after..] {
            if let Some(Node::Object(object)) = map.node(id)
                && object.kind.is_water()
            {
                self.mask_groups(map, roughness, id, None, &mut holes);
            }
        }
        ClipScope {
            groups: start..start,
            land,
            holes,
        }
    }

    /// A scope starting at group `start` for Lakes, clipped to the roughened outlines of the
    /// Landmasses `targets` less each one's Coastline stroke, so a Lake shows only on land and
    /// the Coastline draws unbroken across it (#948). With no `targets` it shows nothing.
    fn lake_scope(
        &mut self,
        map: &Map,
        roughness: &mut RoughnessCache,
        targets: &[Id],
        start: usize,
    ) -> ClipScope {
        let mut land = Vec::new();
        let mut holes = Vec::new();
        for &target in targets {
            let coast = map
                .shore(target)
                .map(|shore| shore.outline.width)
                .filter(|&width| width > 0.0);
            if let Some(coast) = self.mask_groups(map, roughness, target, coast, &mut land) {
                holes.push(coast);
            }
        }
        ClipScope {
            groups: start..start,
            land,
            holes,
        }
    }

    /// Adds to `fills` the fills of `id`'s roughened outline as a clip mask draws them, and
    /// with a `coast` width gives its Coastline's stroke. Both are drawn from its outline
    /// paths, so they share them with what `id` draws, move with it while a gesture is live,
    /// and are cached as `id`'s by the masks' tessellation cache.
    fn mask_groups(
        &mut self,
        map: &Map,
        roughness: &mut RoughnessCache,
        id: Id,
        coast: Option<f64>,
        fills: &mut Vec<VectorGroup>,
    ) -> Option<VectorGroup> {
        let outline = outline(roughness, map, id)?;
        let object = ObjectRef {
            id,
            version: map.version(id)?,
        };
        let black = Color::rgb(0, 0, 0);
        let (paths, offset) = self.outline_paths_for(id, &outline);
        fills.extend(paths.fills.iter().map(|path| {
            VectorGroup::fill(path.clone(), black, FillRule::EvenOdd)
                .of_object(object)
                .with_offset(offset)
        }));
        let width = coast?;
        Some(
            strokes(paths.coast(), black, width as f32, 1.0)
                .of_object(object)
                .with_offset(offset),
        )
    }

    /// `content` with every clip scope's masks built again from the outlines as they are now,
    /// each scope holding the groups it held. `None` if the scopes are not the content's.
    fn rescoped(
        &mut self,
        map: &Map,
        roughness: &mut RoughnessCache,
        content: Content,
    ) -> Option<Content> {
        if self.scopes.len() != content.clips().len() {
            return None;
        }
        let keys: Vec<ScopeKey> = self.scopes.iter().map(|scope| scope.key.clone()).collect();
        // Only a Landmass's own scope needs the draw order, for the water over it.
        let order = if keys.iter().all(|key| key.lake) {
            Vec::new()
        } else {
            map.draw_order()
        };
        let masks = keys
            .iter()
            .zip(content.clips())
            .map(|(key, clip)| self.scope(key, map, roughness, &order, clip.groups.start))
            .collect();
        Some(content.remasked(masks))
    }
}

/// Whether `id` is a Landmass or water, whose outline can mask a clip scope.
fn masks_scopes(map: &Map, id: Id) -> bool {
    matches!(map.node(id), Some(Node::Object(o))
        if matches!(o.kind, ObjectKind::Landmass(_)) || o.kind.is_water())
}

/// The opacity `id` draws with: its own, times that of every Group above it.
fn group_opacity(map: &Map, id: Id) -> f32 {
    let own = match map.node(id) {
        Some(Node::Object(object)) => object.opacity,
        _ => 1.0,
    };
    own * opacity_above(map, id)
}

/// The Landmasses the Groups above `id` clip it to, leaving out the Object's own Attach.
fn group_clip_targets(map: &Map, id: Id) -> Vec<Id> {
    map.parent(id)
        .map(|group| map.clip_targets(group))
        .unwrap_or_default()
}

/// The product of the opacities of every Group above `id`.
fn opacity_above(map: &Map, id: Id) -> f32 {
    std::iter::successors(map.parent(id), |&layer| map.parent(layer))
        .filter_map(|layer| match map.node(layer) {
            Some(Node::Group(layer)) => Some(layer.opacity),
            _ => None,
        })
        .product()
}

fn stroke(path: Path, color: Color, width: f32, opacity: f32) -> VectorGroup {
    strokes(vec![Arc::new(path)], color, width, opacity)
}

/// One group stroking every path alike, drawn once per sample as one stroke would be.
fn strokes(paths: Vec<Arc<Path>>, color: Color, width: f32, opacity: f32) -> VectorGroup {
    VectorGroup {
        shapes: paths
            .into_iter()
            .map(|path| VectorShape {
                path,
                color: color.faded(opacity),
                paint: Paint::Stroke { width },
                style: starscript_core::FillStyle::FLAT,
            })
            .collect(),
        effect: false,
        object: None,
        placement: Placement::Canvas,
        offset: [0.0, 0.0],
    }
}

/// A colour with its alpha scaled by `factor`.
fn faded(mut color: Color, factor: f64) -> Color {
    color.a = (f64::from(color.a) * factor.clamp(0.0, 1.0)).round() as u8;
    color
}

/// A tinted glow outward from the coast, filled between rings a gap apart, each ring's points
/// at its strength, so it fades smoothly between them (ADR 0023). It fades from the coast
/// closed by a gap. With `fill_coast`, as for a Landmass, that closed coast is filled at the
/// strength at the coast, so its inlets glow, and its land part lies beneath the land; a
/// Lake's is left out, since it would show through the Lake's translucent fill.
fn glow_groups(
    ring: &mut impl FnMut(RingKey) -> Option<Arc<MultiPolygon>>,
    shore: &ShoreStyle,
    opacity: f32,
    fill_coast: bool,
    groups: &mut Vec<VectorGroup>,
) {
    let glow = &shore.glow;
    let rings: Vec<Option<Arc<MultiPolygon>>> =
        glow_rings(shore).into_iter().map(&mut *ring).collect();
    let Some(Some(coast)) = rings.first() else {
        return;
    };
    let color = glow.color.faded(opacity);
    if fill_coast {
        groups.push(VectorGroup::fill(region_path(coast), color, FillRule::EvenOdd).with_effect());
    }
    let strength = |k: usize| falloff_strength(glow.falloff, k as f64 / f64::from(GLOW_BANDS));
    gradient_groups(&rings, strength, false, color, groups);
}

/// The fills between each ring of `rings` and the next, the first ring's points at strength
/// 1, the next ring's at `strength(1)` and so on. `stepped`, each fill is instead flat at the
/// strength of its nearer ring. A fill next to a ring still being computed, with nothing to
/// stand in for it, is left out for now.
fn gradient_groups(
    rings: &[Option<Arc<MultiPolygon>>],
    strength: impl Fn(usize) -> f64,
    stepped: bool,
    color: Color,
    groups: &mut Vec<VectorGroup>,
) {
    for (k, pair) in rings.windows(2).enumerate() {
        let [Some(near), Some(far)] = pair else {
            continue;
        };
        let far_strength = if stepped {
            strength(k)
        } else {
            strength(k + 1)
        };
        let path = shaded_path(&[(near, strength(k)), (far, far_strength)]);
        groups.push(
            VectorGroup {
                shapes: vec![VectorShape {
                    path: Arc::new(path),
                    color,
                    paint: Paint::Shaded(FillRule::EvenOdd),
                    style: starscript_core::FillStyle::FLAT,
                }],
                effect: false,
                object: None,
                placement: Placement::Canvas,
                offset: [0.0, 0.0],
            }
            .with_effect(),
        );
        // Land too narrow for the next ring has none further in either.
        if far.is_empty() {
            break;
        }
    }
}

/// Every ring of the regions as closed subpaths of one path, each point carrying its region's
/// strength as its one attribute.
fn shaded_path(regions: &[(&MultiPolygon, f64)]) -> Path {
    let mut builder = Path::builder_with_attributes(1);
    for &(region, strength) in regions {
        let strength = [strength as f32];
        for ring in region.0.iter().flat_map(Polygon::rings) {
            let mut points = ring.iter().map(|&[x, y]| point(x as f32, y as f32));
            let Some(first) = points.next() else {
                continue;
            };
            builder.begin(first, &strength);
            for p in points {
                builder.line_to(p, &strength);
            }
            builder.end(true);
        }
    }
    builder.build()
}

/// How strong each stretch of a water line is, from the coast outward: a line is drawn in
/// stretches, each fainter than the one before, as one stroke cannot fade along its length.
const LINE_FADE: [f64; 3] = [1.0, 0.6, 0.25];

/// The short horizontal lines beside the coast, fading as they run out over the water.
fn line_groups(
    outline: &MultiPolygon,
    shore: &ShoreStyle,
    opacity: f32,
    groups: &mut Vec<VectorGroup>,
) {
    let lines = &shore.lines;
    if lines.length <= 0.0 || lines.width <= 0.0 || lines.color.a == 0 {
        return;
    }
    if lines.hug > 0.0 {
        ink_groups(&land::hugging_lines(outline, lines), lines, opacity, groups);
        return;
    }
    let found = land::shore_lines(outline, lines.spacing, lines.length);
    if lines.taper > 0.0 || lines.variation > 0.0 || lines.length_spread > 0.0 {
        let drawn = land::hand_drawn(&found, lines.variation, lines.length_spread, lines.seed);
        hand_drawn_groups(&drawn, lines, opacity, groups);
        return;
    }
    let stretches = LINE_FADE.len();
    for (k, strength) in LINE_FADE.into_iter().enumerate() {
        let (from, to) = (
            k as f64 / stretches as f64,
            (k + 1) as f64 / stretches as f64,
        );
        let point = |line: &land::ShoreLine, t: f64| {
            [line[0][0] + (line[1][0] - line[0][0]) * t, line[0][1]]
        };
        let pieces: Vec<Vec<[f64; 2]>> = found
            .iter()
            .map(|line| vec![point(line, from), point(line, to)])
            .collect();
        if pieces.is_empty() {
            return;
        }
        groups.push(
            stroke(
                lines_path(&pieces),
                faded(lines.color, strength),
                lines.width as f32,
                opacity,
            )
            .with_effect(),
        );
    }
}

/// Small wavy marks scattered over the open water, past the end of the water lines.
fn wave_groups(
    outline: &MultiPolygon,
    shore: &ShoreStyle,
    opacity: f32,
    groups: &mut Vec<VectorGroup>,
) {
    let waves = &shore.waves;
    if waves.density <= 0.0 || waves.color.a == 0 {
        return;
    }
    // Start beyond the water lines, which reach `length` out; the glow is soft and not avoided.
    let clearance = shore.lines.length.max(0.0);
    let marks = land::wave_marks(outline, waves.density, waves.size, waves.seed, clearance);
    if marks.is_empty() {
        return;
    }
    groups.push(
        stroke(
            lines_path(&marks),
            waves.color,
            (waves.size / 8.0).max(0.5) as f32,
            opacity,
        )
        .with_effect(),
    );
}

/// Slices a hand-drawn water line is filled in. One fill has one colour, so the ink fades in
/// this many steps; at 12 they read as one continuous fade even at 200%.
const HAND_SLICES: usize = 12;

/// Points along each slice's edges, so the width curve stays smooth between slices.
const HAND_SLICE_POINTS: usize = 3;

/// How strong the ink of a hand-drawn line is at `t`, from 0 at the coast to 1 at its far end:
/// full at the coast, fading smoothly to 15% at the tip, like a pen running dry.
fn hand_strength(t: f64) -> f64 {
    1.0 - 0.85 * t.clamp(0.0, 1.0).powf(1.6)
}

/// How much of a hand-drawn line's half width is left at `t` (0 at the coast, 1 at the far
/// end): thick near the coast, then thinning by `taper` as the pen lifts.
fn hand_width(t: f64, taper: f64) -> f64 {
    1.0 - taper * t.clamp(0.0, 1.0).powf(2.0)
}

/// Water lines that taper and differ in weight, as ink strokes: each is filled with a width
/// that narrows smoothly by `taper` towards its far end and ink that fades smoothly along it
/// (see [`hand_strength`] and [`hand_width`]). Plain lines keep [`LINE_FADE`].
fn hand_drawn_groups(
    drawn: &[land::DrawnLine],
    lines: &starscript_core::ShoreLines,
    opacity: f32,
    groups: &mut Vec<VectorGroup>,
) {
    if drawn.is_empty() {
        return;
    }
    let taper = lines.taper.clamp(0.0, 1.0);
    for k in 0..HAND_SLICES {
        let (from, to) = (
            k as f64 / HAND_SLICES as f64,
            (k + 1) as f64 / HAND_SLICES as f64,
        );
        let along: Vec<f64> = (0..=HAND_SLICE_POINTS)
            .map(|i| from + (to - from) * i as f64 / HAND_SLICE_POINTS as f64)
            .collect();
        let mut builder = Path::builder();
        for line in drawn {
            let half = |t: f64| lines.width * line.weight * 0.5 * hand_width(t, taper);
            let x = |t: f64| line.from[0] + (line.to[0] - line.from[0]) * t;
            let y = line.from[1];
            let top = along.iter().map(|&t| [x(t), y - half(t)]);
            let bottom = along.iter().rev().map(|&t| [x(t), y + half(t)]);
            let mut outline = top.chain(bottom);
            let Some(first) = outline.next() else {
                continue;
            };
            builder.begin(point(first[0] as f32, first[1] as f32));
            for q in outline {
                builder.line_to(point(q[0] as f32, q[1] as f32));
            }
            builder.close();
        }
        // The middle of the slice sets its ink, so the steps sit evenly on the curve.
        let strength = hand_strength((from + to) / 2.0);
        groups.push(
            VectorGroup::fill(
                builder.build(),
                faded(lines.color, strength).faded(opacity),
                FillRule::NonZero,
            )
            .with_effect(),
        );
    }
}

/// How many strengths the ink of hugging water lines is drawn in. One fill has one colour,
/// so a line's ink steps between them; at 16 the steps don't show.
const INK_LEVELS: usize = 16;

/// Water lines that hug the coast (issue 921): each stretch between neighbouring points of a
/// line is a quad, as wide as the line is there, filled with the ink of its middle, rounded to
/// one of [`INK_LEVELS`] strengths. A level's quads are one fill.
fn ink_groups(
    drawn: &[land::InkLine],
    lines: &starscript_core::ShoreLines,
    opacity: f32,
    groups: &mut Vec<VectorGroup>,
) {
    let mut builders: Vec<Option<lyon::path::path::Builder>> =
        (0..INK_LEVELS).map(|_| None).collect();
    for line in drawn {
        let y = line.y;
        for pair in line.points.windows(2) {
            let [p, q] = [pair[0], pair[1]];
            let level = ((p.strength + q.strength) / 2.0 * INK_LEVELS as f64).round() as usize;
            let Some(slot) = level.checked_sub(1).and_then(|k| builders.get_mut(k)) else {
                continue;
            };
            let builder = slot.get_or_insert_with(Path::builder);
            let (hp, hq) = (lines.width * 0.5 * p.width, lines.width * 0.5 * q.width);
            builder.begin(point(p.x as f32, (y - hp) as f32));
            builder.line_to(point(q.x as f32, (y - hq) as f32));
            builder.line_to(point(q.x as f32, (y + hq) as f32));
            builder.line_to(point(p.x as f32, (y + hp) as f32));
            builder.close();
        }
    }
    for (k, builder) in builders.into_iter().enumerate() {
        let Some(builder) = builder else {
            continue;
        };
        let strength = (k + 1) as f64 / INK_LEVELS as f64;
        groups.push(
            VectorGroup::fill(
                builder.build(),
                faded(lines.color, strength).faded(opacity),
                FillRule::NonZero,
            )
            .with_effect(),
        );
    }
}

/// Lines stepping outward from the coast, each fainter than the last.
fn ripple_groups(
    ring: &mut impl FnMut(RingKey) -> Option<Arc<MultiPolygon>>,
    shore: &ShoreStyle,
    opacity: f32,
    groups: &mut Vec<VectorGroup>,
) {
    let ripples = &shore.ripples;
    let keys = ripple_rings(shore);
    let last = keys.len().saturating_sub(1).max(1);
    for (k, key) in keys.into_iter().enumerate() {
        let along = k as f64 / last as f64;
        // A ring still being computed with nothing to stand in for it is left out for now.
        let Some(ring) = ring(key) else {
            continue;
        };
        groups.push(
            stroke(
                region_path(&ring),
                faded(ripples.color, 1.0 - ripples.fade * along),
                ripples.width as f32,
                opacity,
            )
            .with_effect(),
        );
    }
}

/// A glow inward from the coast. A Landmass or Lake's is filled between rings a gap apart, as
/// the Outer glow is (ADR 0023): it fades from the coast opened by a gap, and the land that
/// opening leaves out (narrow points and spits, of `land`, the fill paths) is filled at the
/// strength at the coast. A River's, `river`, is bands along its banks, each fainter than the
/// last, as before: `path` makes the path along a ring at a distance, and its mouth stays open.
fn shading_groups(
    ring: &mut impl FnMut(RingKey) -> Option<Arc<MultiPolygon>>,
    river: bool,
    land: Vec<Arc<Path>>,
    path: &impl Fn(&MultiPolygon, f64) -> Path,
    shore: &ShoreStyle,
    opacity: f32,
    groups: &mut Vec<VectorGroup>,
) {
    let shading = &shore.shading;
    let keys = shading_rings(shore, !river);
    if keys.is_empty() {
        return;
    }
    let bands = shading_bands(shore);
    let strength = |k: f64| falloff_strength(shading.falloff, k / f64::from(bands));
    let color = shading.color.faded(opacity);
    if river {
        let band = shading.width / f64::from(bands);
        for (k, key) in keys.into_iter().enumerate() {
            let Some(ring) = ring(key) else {
                continue;
            };
            if ring.is_empty() {
                break;
            }
            groups.push(
                strokes(
                    vec![Arc::new(path(&ring, key.distance))],
                    faded(shading.color, strength(k as f64 + 0.5)),
                    band as f32,
                    opacity,
                )
                .with_effect(),
            );
        }
        return;
    }
    let rings: Vec<Option<Arc<MultiPolygon>>> = keys.into_iter().map(&mut *ring).collect();
    let Some(Some(coast)) = rings.first() else {
        return;
    };
    groups.push(beyond(coast, land, color));
    if coast.is_empty() {
        return;
    }
    // Banded, each stretch is one flat strength (issue 921).
    let stepped = shading.bands > 0;
    gradient_groups(&rings, |k| strength(k as f64), stepped, color, groups);
}

/// The land of `land` (fill paths) outside `ring`, filled with `color`: a group whose first
/// shape, clear, covers the ring, so each sample of it takes no colour, and whose next shapes
/// fill the land.
fn beyond(ring: &MultiPolygon, land: Vec<Arc<Path>>, color: Color) -> VectorGroup {
    let mut group = VectorGroup::fill(
        region_path(ring),
        Color::rgba(0, 0, 0, 0),
        FillRule::EvenOdd,
    );
    group
        .shapes
        .extend(land.into_iter().map(|path| VectorShape {
            path,
            color,
            paint: Paint::Fill(FillRule::EvenOdd),
            style: starscript_core::FillStyle::FLAT,
        }));
    group.with_effect()
}

/// Every ring of a region as closed subpaths of one path.
fn region_path(region: &MultiPolygon) -> Path {
    rings_path(region.0.iter().flat_map(Polygon::rings))
}

/// A coast as paths to stroke: the exteriors, then the holes if it has any. An eraser stroke
/// inside land changes only the holes, so the coast's stroke keeps its mesh (#696).
fn coast_paths(region: &MultiPolygon) -> Vec<Path> {
    let exteriors = rings_path(region.0.iter().map(|polygon| polygon.exterior.as_slice()));
    let mut holes = region
        .0
        .iter()
        .flat_map(|polygon| polygon.holes.iter().map(Vec::as_slice))
        .peekable();
    if holes.peek().is_none() {
        return vec![exteriors];
    }
    vec![exteriors, rings_path(holes)]
}

/// The rings as closed subpaths of one path.
fn rings_path<'a>(rings: impl IntoIterator<Item = &'a [[f64; 2]]>) -> Path {
    let mut builder = Path::builder();
    for ring in rings {
        let mut points = ring.iter().map(|&[x, y]| point(x as f32, y as f32));
        let Some(first) = points.next() else {
            continue;
        };
        builder.begin(first);
        for p in points {
            builder.line_to(p);
        }
        builder.close();
    }
    builder.build()
}

/// Open lines, each drawn from its first point to its last.
fn lines_path(lines: &[Vec<[f64; 2]>]) -> Path {
    let mut builder = Path::builder();
    for line in lines {
        let mut points = line.iter().map(|&[x, y]| point(x as f32, y as f32));
        let Some(first) = points.next() else {
            continue;
        };
        builder.begin(first);
        for p in points {
            builder.line_to(p);
        }
        builder.end(false);
    }
    builder.build()
}

fn polygon_path(polygon: &Polygon) -> Path {
    let mut builder = Path::builder();
    for ring in polygon.rings() {
        let mut points = ring.iter().map(|&[x, y]| point(x as f32, y as f32));
        let Some(first) = points.next() else {
            continue;
        };
        builder.begin(first);
        for p in points {
            builder.line_to(p);
        }
        builder.close();
    }
    builder.build()
}

#[cfg(test)]
mod tests {
    use super::*;
    use starscript_core::{Canvas, Command, DistanceUnit, Label, MultiPolygon, Polygon, Scale};

    fn map_with_label() -> (Map, Id, Id) {
        let mut map = Map::new(Canvas::new(800, 600, Scale::new(1.0, DistanceUnit::Miles)));
        let layer = Id::new();
        let label = Id::new();
        map.execute(&Command::CreateEmptyGroup {
            id: layer,
            parent: None,
            index: None,
            name: "Labels".into(),
        })
        .unwrap();
        map.execute(&Command::CreateLabel {
            id: label,
            parent: Some(layer),
            index: None,
            label: Box::new(Label {
                text: "Thule".into(),
                ..Label::default()
            }),
        })
        .unwrap();
        (map, layer, label)
    }

    #[test]
    fn content_is_rebuilt_only_after_an_edit() {
        let (mut map, layer, _) = map_with_label();
        let mut scene = MapScene::new(Fonts::bundled());
        let first = scene.content(&map, &mut RoughnessCache::new());
        assert_eq!(first.groups().len(), 1);
        assert_eq!(
            scene.content(&map, &mut RoughnessCache::new()),
            first,
            "same build"
        );
        map.execute(&Command::SetOpacity {
            id: layer,
            opacity: 0.5,
        })
        .unwrap();
        let faded = scene.content(&map, &mut RoughnessCache::new());
        assert_ne!(faded, first);
        assert_eq!(faded.groups()[0].shapes[0].color.a, 128);
    }

    #[test]
    fn moving_a_label_reuses_its_layout() {
        let (mut map, _, id) = map_with_label();
        let mut scene = MapScene::new(Fonts::bundled());
        let Some(Node::Object(object)) = map.node(id) else {
            panic!()
        };
        let ObjectKind::Label(label) = &object.kind else {
            panic!()
        };
        let mut label = (**label).clone();
        let before = scene.label_layout(id, &label.resolve(map.label_styles()));
        label.position = [400.0, 300.0];
        label.rotation = 30.0;
        map.execute(&Command::SetLabel {
            id,
            label: Box::new(label.clone()),
        })
        .unwrap();
        let moved = label.resolve(map.label_styles());
        assert!(Arc::ptr_eq(&before, &scene.label_layout(id, &moved)));
        label.size = Some(96.0);
        let bigger = label.resolve(map.label_styles());
        assert!(!Arc::ptr_eq(&before, &scene.label_layout(id, &bigger)));
    }

    #[test]
    fn content_is_rebuilt_when_background_rings_land() {
        let mut map = Map::new(Canvas::new(800, 600, Scale::new(1.0, DistanceUnit::Miles)));
        let layer = Id::new();
        map.execute(&Command::CreateEmptyGroup {
            id: layer,
            parent: None,
            index: None,
            name: "Land".into(),
        })
        .unwrap();
        map.execute(&Command::SetDefaultRoughness {
            roughness: starscript_core::Roughness::new(8.0, 16.0, 3),
        })
        .unwrap();
        // Ripples and shade, which wait for rings; Inked's water lines would draw at once.
        map.execute(&Command::SetDefaultShore {
            kind: starscript_core::ShoreKind::Landmass,
            shore: ShoreStyle::landmass_waves(),
        })
        .unwrap();
        map.execute(&Command::CreateLandmass {
            id: Id::new(),
            parent: Some(layer),
            index: None,
            geometry: MultiPolygon(vec![Polygon {
                exterior: vec![
                    [100.0, 100.0],
                    [500.0, 100.0],
                    [500.0, 400.0],
                    [100.0, 400.0],
                ],
                holes: Vec::new(),
            }]),
            fill: None,
        })
        .unwrap();
        let (sender, landed) = std::sync::mpsc::channel();
        let sender = std::sync::Mutex::new(sender);
        let mut scene = MapScene::new(Fonts::bundled());
        scene.compute_rings_in_background(move || {
            let _ = sender.lock().unwrap().send(());
        });
        let mut roughness = RoughnessCache::new();
        let effects = |content: &Content| content.groups().iter().filter(|g| g.effect).count();
        let before = scene.content(&map, &mut roughness);
        assert_eq!(effects(&before), 0, "no rings yet, and none to stand in");
        landed
            .recv_timeout(std::time::Duration::from_secs(30))
            .expect("the rings land");
        let after = scene.content(&map, &mut roughness);
        assert!(
            effects(&after) > effects(&before),
            "the same Map revision is rebuilt with its rings"
        );
    }

    #[test]
    fn hidden_groups_draw_nothing() {
        let (mut map, layer, _) = map_with_label();
        map.execute(&Command::SetVisible {
            id: layer,
            visible: false,
        })
        .unwrap();
        let mut scene = MapScene::new(Fonts::bundled());
        assert!(
            scene
                .content(&map, &mut RoughnessCache::new())
                .groups()
                .is_empty()
        );
    }

    /// A Map with a Group of `count` Stamps in a row; returns the Group and the Stamps.
    fn map_with_stamps(count: usize) -> (Map, Id, Vec<Id>) {
        let mut map = Map::new(Canvas::new(800, 600, Scale::new(1.0, DistanceUnit::Miles)));
        let layer = Id::new();
        map.execute(&Command::CreateEmptyGroup {
            id: layer,
            parent: None,
            index: None,
            name: "Trees".into(),
        })
        .unwrap();
        let ids: Vec<Id> = (0..count).map(|_| Id::new()).collect();
        for (i, &id) in ids.iter().enumerate() {
            map.execute(&Command::CreateStamp {
                id,
                parent: Some(layer),
                index: None,
                stamp: Box::new(starscript_core::Stamp::new(
                    "base/tree".parse().unwrap(),
                    [i as f64 * 10.0, 50.0],
                )),
            })
            .unwrap();
        }
        (map, layer, ids)
    }

    fn move_stamp(map: &mut Map, id: Id, to: [f64; 2]) {
        let Some(Node::Object(object)) = map.node(id) else {
            panic!()
        };
        let ObjectKind::Stamp(stamp) = &object.kind else {
            panic!()
        };
        let mut stamp = stamp.clone();
        stamp.position = to;
        map.execute(&Command::SetStamp {
            id,
            stamp: Box::new(stamp),
        })
        .unwrap();
    }

    #[test]
    fn an_edit_rebuilds_only_the_stamps_it_touched() {
        let (mut map, _, ids) = map_with_stamps(5);
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        let before = scene.content(&map, &mut roughness);
        move_stamp(&mut map, ids[2], [300.0, 70.0]);
        let after = scene.content(&map, &mut roughness);
        for (i, (old, new)) in before.stamps().iter().zip(after.stamps()).enumerate() {
            assert_eq!(
                Arc::ptr_eq(&old.draw, &new.draw),
                i != 2,
                "Stamp {i}: only the moved one is rebuilt"
            );
        }
        assert_eq!(after.stamps()[2].draw.position, [300.0, 70.0]);
    }

    #[test]
    fn a_groups_opacity_rebuilds_its_stamps() {
        let (mut map, layer, _) = map_with_stamps(3);
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        let before = scene.content(&map, &mut roughness);
        map.execute(&Command::SetOpacity {
            id: layer,
            opacity: 0.5,
        })
        .unwrap();
        let after = scene.content(&map, &mut roughness);
        assert!(
            after
                .stamps()
                .iter()
                .all(|placed| placed.draw.opacity == 0.5)
        );
        assert!(
            before
                .stamps()
                .iter()
                .all(|placed| placed.draw.opacity == 1.0)
        );
    }

    #[test]
    fn a_cached_build_equals_a_fresh_one_through_edits_and_deletes() {
        let (mut map, _, ids) = map_with_stamps(6);
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        scene.content(&map, &mut roughness);
        let edits: [(usize, [f64; 2]); 3] = [(1, [5.0, 5.0]), (4, [90.0, 9.0]), (1, [7.0, 1.0])];
        for (which, to) in edits {
            move_stamp(&mut map, ids[which], to);
            let cached = scene.content(&map, &mut roughness);
            let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
            assert_eq!(cached.stamps().len(), fresh.stamps().len());
            for (a, b) in cached.stamps().iter().zip(fresh.stamps()) {
                assert_eq!(a, b);
            }
        }
        map.execute(&Command::Delete {
            ids: vec![ids[0], ids[3]],
        })
        .unwrap();
        let cached = scene.content(&map, &mut roughness);
        let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        assert_eq!(cached.stamps().len(), 4);
        for (a, b) in cached.stamps().iter().zip(fresh.stamps()) {
            assert_eq!(a, b);
        }
        assert_eq!(
            scene.stamps.len(),
            4,
            "the cache forgets the Stamps that are gone"
        );
    }

    fn assert_same_stamps(a: &Content, b: &Content) {
        assert_eq!(a.stamps().len(), b.stamps().len());
        for (x, y) in a.stamps().iter().zip(b.stamps()) {
            assert_eq!(x, y);
        }
    }

    #[test]
    fn editing_only_stamps_patches_their_slots_and_shares_the_rest() {
        let (mut map, _, ids) = map_with_stamps(200);
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        let before = scene.content(&map, &mut roughness);
        for step in 0..3 {
            for &id in &ids[10..20] {
                move_stamp(&mut map, id, [f64::from(step), 99.0]);
            }
            let patched = scene.content(&map, &mut roughness);
            assert!(
                std::ptr::eq(patched.groups(), before.groups()),
                "the groups are shared, not rebuilt"
            );
            let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
            assert_same_stamps(&patched, &fresh);
        }
    }

    #[test]
    fn a_patched_build_follows_undo() {
        let (mut map, _, ids) = map_with_stamps(5);
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        let before = scene.content(&map, &mut roughness);
        let inverse = map
            .execute(&Command::SetStamp {
                id: ids[3],
                stamp: Box::new(starscript_core::Stamp::new(
                    "base/tree".parse().unwrap(),
                    [1.0, 1.0],
                )),
            })
            .unwrap();
        let moved = scene.content(&map, &mut roughness);
        assert_eq!(moved.stamps()[3].draw.position, [1.0, 1.0]);
        map.revert(inverse);
        let undone = scene.content(&map, &mut roughness);
        assert_same_stamps(&undone, &before);
    }

    #[test]
    fn other_edits_are_not_patched() {
        let (mut map, layer, ids) = map_with_stamps(4);
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        let before = scene.content(&map, &mut roughness);
        // A Group property, a deleted Stamp, and a Stamp edit together with an added one.
        map.execute(&Command::SetOpacity {
            id: layer,
            opacity: 0.25,
        })
        .unwrap();
        let faded = scene.content(&map, &mut roughness);
        assert!(faded.stamps().iter().all(|s| s.draw.opacity == 0.25));
        map.execute(&Command::Delete { ids: vec![ids[1]] }).unwrap();
        let fewer = scene.content(&map, &mut roughness);
        assert_eq!(fewer.stamps().len(), before.stamps().len() - 1);
        move_stamp(&mut map, ids[0], [3.0, 3.0]);
        map.execute(&Command::CreateStamp {
            id: Id::new(),
            parent: Some(layer),
            index: None,
            stamp: Box::new(starscript_core::Stamp::new(
                "base/tree".parse().unwrap(),
                [8.0, 8.0],
            )),
        })
        .unwrap();
        let both = scene.content(&map, &mut roughness);
        let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        assert_same_stamps(&both, &fresh);
        assert_eq!(both.stamps().len(), 4);
    }

    #[test]
    fn a_stamp_in_a_hidden_group_is_not_patched_in() {
        let (mut map, layer, ids) = map_with_stamps(3);
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        scene.content(&map, &mut roughness);
        map.execute(&Command::SetVisible {
            id: layer,
            visible: false,
        })
        .unwrap();
        assert!(scene.content(&map, &mut roughness).stamps().is_empty());
        move_stamp(&mut map, ids[0], [5.0, 5.0]);
        assert!(
            scene.content(&map, &mut roughness).stamps().is_empty(),
            "still hidden"
        );
    }

    #[test]
    fn moving_a_stamp_in_a_depth_sorted_group_rebuilds_the_order() {
        let (mut map, layer, ids) = map_with_stamps(4);
        map.execute(&Command::SetDepthSort {
            id: layer,
            depth_sort: true,
        })
        .unwrap();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        scene.content(&map, &mut roughness);
        // The first Stamp moves below the rest, so it must now draw last.
        move_stamp(&mut map, ids[0], [0.0, 500.0]);
        let patched = scene.content(&map, &mut roughness);
        let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        assert_same_stamps(&patched, &fresh);
        assert_eq!(patched.stamps()[3].draw.position, [0.0, 500.0]);
    }

    fn square(x: f64, size: f64) -> MultiPolygon {
        MultiPolygon(vec![Polygon {
            exterior: vec![
                [x, 100.0],
                [x + size, 100.0],
                [x + size, 100.0 + size],
                [x, 100.0 + size],
            ],
            holes: Vec::new(),
        }])
    }

    /// Stamps under, three Landmasses in the middle and Stamps above with a Label, in the
    /// Waves Shore look and a flat fill these tests were written for.
    fn map_with_land() -> (Map, Vec<Id>) {
        let mut map = Map::new(Canvas::new(800, 600, Scale::new(1.0, DistanceUnit::Miles)));
        map.execute(&Command::SetDefaultShore {
            kind: starscript_core::ShoreKind::Landmass,
            shore: ShoreStyle::landmass_waves(),
        })
        .unwrap();
        map.execute(&Command::SetDefaultFillStyle {
            style: starscript_core::FillStyle::FLAT,
        })
        .unwrap();
        let layer = |map: &mut Map, name: &str| {
            let id = Id::new();
            map.execute(&Command::CreateEmptyGroup {
                id,
                parent: None,
                index: None,
                name: name.into(),
            })
            .unwrap();
            id
        };
        let stamp = |map: &mut Map, parent: Id, x: f64| {
            map.execute(&Command::CreateStamp {
                id: Id::new(),
                parent: Some(parent),
                index: None,
                stamp: Box::new(starscript_core::Stamp::new(
                    "base/tree".parse().unwrap(),
                    [x, 10.0],
                )),
            })
            .unwrap();
        };
        let (below, land, above) = (
            layer(&mut map, "Below"),
            layer(&mut map, "Land"),
            layer(&mut map, "Above"),
        );
        for x in [1.0, 2.0] {
            stamp(&mut map, below, x);
        }
        let lands: Vec<Id> = (0..3).map(|_| Id::new()).collect();
        for (i, &id) in lands.iter().enumerate() {
            map.execute(&Command::CreateLandmass {
                id,
                parent: Some(land),
                index: None,
                geometry: square(i as f64 * 200.0, 100.0),
                fill: None,
            })
            .unwrap();
            map.execute(&Command::SetMoveLocked { id, locked: false })
                .unwrap();
        }
        for x in [3.0, 4.0] {
            stamp(&mut map, above, x);
        }
        map.execute(&Command::CreateLabel {
            id: Id::new(),
            parent: Some(above),
            index: None,
            label: Box::new(Label {
                text: "Thule".into(),
                ..Label::default()
            }),
        })
        .unwrap();
        (map, lands)
    }

    fn assert_same_content(a: &Content, b: &Content) {
        assert_eq!(a.groups().len(), b.groups().len(), "group count");
        for (i, (x, y)) in a.groups().iter().zip(b.groups()).enumerate() {
            assert_eq!(x, y, "group {i}");
        }
        assert_same_stamps(a, b);
    }

    #[test]
    fn editing_a_landmass_redraws_only_it() {
        let (mut map, lands) = map_with_land();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        let before = scene.content(&map, &mut roughness);
        map.execute(&Command::Translate {
            ids: vec![lands[1]],
            offset: [30.0, 20.0],
        })
        .unwrap();
        let after = scene.content(&map, &mut roughness);
        let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        assert_same_content(&after, &fresh);
        // The others' paths are the very ones built before; the moved one's are new.
        let shared = |id: Id| {
            let own = |content: &Content| {
                content
                    .groups()
                    .iter()
                    .filter(|g| g.object.is_some_and(|o| o.id == id) && !g.effect)
                    .map(|g| g.shapes[0].path.clone())
                    .collect::<Vec<_>>()
            };
            own(&before)
                .iter()
                .zip(own(&after))
                .all(|(x, y)| Arc::ptr_eq(x, &y))
        };
        assert!(shared(lands[0]) && shared(lands[2]));
        assert!(!shared(lands[1]));
    }

    /// A Shore change leaves every outline alone, so each Landmass draws its fill and coast
    /// from the very paths it had: the tessellation cache then sees them unchanged without
    /// walking their points (#692).
    #[test]
    fn a_shore_change_keeps_every_outlines_paths() {
        let (mut map, lands) = map_with_land();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        let paths = |content: &Content| {
            content
                .groups()
                .iter()
                .filter(|g| g.object.is_some_and(|o| lands.contains(&o.id)) && !g.effect)
                .flat_map(|g| g.shapes.iter().map(|shape| shape.path.clone()))
                .collect::<Vec<_>>()
        };
        let before = paths(&scene.content(&map, &mut roughness));
        let mut shore = map.shore(lands[0]).unwrap().clone();
        shore.outline.width += 1.5;
        map.execute(&Command::SetDefaultShore {
            kind: starscript_core::ShoreKind::Landmass,
            shore,
        })
        .unwrap();
        let content = scene.content(&map, &mut roughness);
        let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        assert_same_content(&content, &fresh);
        let after = paths(&content);
        assert_eq!(before.len(), after.len());
        assert!(before.len() >= 2 * lands.len(), "a fill and a coast each");
        assert!(before.iter().zip(&after).all(|(a, b)| Arc::ptr_eq(a, b)));
    }

    #[test]
    fn a_deleted_object_forgets_its_outline_paths() {
        let (mut map, lands) = map_with_land();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        scene.content(&map, &mut roughness);
        assert!(scene.outline_paths.contains_key(&lands[1]));
        map.execute(&Command::Delete {
            ids: vec![lands[1]],
        })
        .unwrap();
        scene.invalidate();
        scene.content(&map, &mut roughness);
        assert!(!scene.outline_paths.contains_key(&lands[1]));
        assert_eq!(scene.outline_paths.len(), lands.len() - 1);
    }

    #[test]
    fn a_landmass_fill_carries_its_style_and_nothing_else_does() {
        let (mut map, lands) = map_with_land();
        let style = starscript_core::FillStyle {
            grain: Some(starscript_core::Grain {
                amount: 0.3,
                size: 2.5,
            }),
            mottle: Some(starscript_core::Mottle::DEFAULT),
            texture: None,
        };
        map.execute(&Command::SetFillStyle {
            ids: vec![lands[1]],
            style: Some(style.clone()),
        })
        .unwrap();
        let mut scene = MapScene::new(Fonts::bundled());
        let content = scene.content(&map, &mut RoughnessCache::new());
        let styles = |id: Id| -> Vec<starscript_core::FillStyle> {
            content
                .groups()
                .iter()
                .filter(|g| g.object.is_some_and(|o| o.id == id))
                .flat_map(|g| g.shapes.iter().map(|shape| shape.style.clone()))
                .collect()
        };
        let styled = styles(lands[1]);
        // Its fill has the style; its outline and shore effects do not.
        assert!(styled.contains(&style));
        assert!(styled.contains(&starscript_core::FillStyle::FLAT));
        assert!(styles(lands[0]).iter().all(|s| s.is_flat()));
        // Switching back to flat draws the same as a Map that never had a style.
        map.execute(&Command::SetFillStyle {
            ids: vec![lands[1]],
            style: Some(starscript_core::FillStyle::FLAT),
        })
        .unwrap();
        let flat = scene.content(&map, &mut RoughnessCache::new());
        assert!(
            flat.groups()
                .iter()
                .flat_map(|g| &g.shapes)
                .all(|shape| shape.style.is_flat())
        );
    }

    #[test]
    fn a_glow_and_lines_add_their_bands_and_lines_beneath_the_land_and_nothing_else_changes() {
        let (mut map, lands) = map_with_land();
        let mut scene = MapScene::new(Fonts::bundled());
        let before = scene.content(&map, &mut RoughnessCache::new());
        let effects = |content: &Content, id: Id| {
            content
                .groups()
                .iter()
                .filter(|g| g.object.is_some_and(|o| o.id == id) && g.effect)
                .count()
        };
        let style = glow_and_lines();
        map.execute(&Command::SetShore {
            ids: vec![lands[1]],
            shore: Some(style.clone()),
        })
        .unwrap();
        let mut scene = MapScene::new(Fonts::bundled());
        let after = scene.content(&map, &mut RoughnessCache::new());
        // A fill between each Inner shade and glow ring and the next, a fill of the land and
        // the water each first ring rounds over, and the stretches of the lines, and no ripples.
        let expected =
            shading_rings(&style, true).len() + glow_rings(&style).len() + LINE_FADE.len();
        assert_eq!(effects(&after, lands[1]), expected);
        // The others are as they were.
        assert_eq!(effects(&after, lands[0]), effects(&before, lands[0]));
        assert_eq!(effects(&after, lands[2]), effects(&before, lands[2]));
        // The glow and shade fade in shaded fills.
        assert!(after.groups().iter().any(|g| {
            g.object.is_some_and(|o| o.id == lands[1])
                && matches!(g.shapes[0].paint, Paint::Shaded(_))
        }));
        // The styles from before glow and lines draw neither.
        let plain = ShoreStyle::landmass_waves();
        assert!(glow_rings(&plain).is_empty());
    }

    /// A Lake's glow lies on the land around it, beneath its fill and without the closed
    /// coast's fill; a River draws none though it shares the Lake's Shore style, and a
    /// Landmass's glow is as it was (#947).
    #[test]
    fn a_lakes_glow_draws_before_its_fill_and_a_river_has_none() {
        let mut map = Map::new(Canvas::new(800, 600, Scale::new(1.0, DistanceUnit::Miles)));
        let layer = Id::new();
        map.execute(&Command::CreateEmptyGroup {
            id: layer,
            parent: None,
            index: None,
            name: "Land".into(),
        })
        .unwrap();
        let (land, lake, river) = (Id::new(), Id::new(), Id::new());
        map.execute(&Command::CreateLandmass {
            id: land,
            parent: Some(layer),
            index: None,
            geometry: square(0.0, 600.0),
            fill: None,
        })
        .unwrap();
        map.execute(&Command::SetShore {
            ids: vec![land],
            shore: Some(glow_and_lines()),
        })
        .unwrap();
        map.execute(&Command::CreateLake {
            id: lake,
            parent: Some(layer),
            index: None,
            geometry: square(100.0, 150.0),
            fill: None,
        })
        .unwrap();
        map.execute(&Command::CreateRiver {
            id: river,
            parent: Some(layer),
            index: None,
            river: Box::new(starscript_core::River::new(vec![
                starscript_core::RiverPoint::new([350.0, 200.0], 6.0),
                starscript_core::RiverPoint::new([500.0, 400.0], 14.0),
            ])),
        })
        .unwrap();
        let shore = map.shore(lake).unwrap().clone();
        assert_eq!(
            map.shore(river),
            Some(&shore),
            "a River shares the Lake's style"
        );
        assert!(!glow_rings(&shore).is_empty(), "the Lake default glows");
        let content = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        // Each of an Object's groups in drawing order, as whether it is a glow fill.
        let drawn = |id: Id, glow: Color| -> Vec<(bool, bool)> {
            content
                .groups()
                .iter()
                .filter(|g| g.object.is_some_and(|o| o.id == id))
                .map(|g| (g.effect && g.shapes[0].color == glow, g.effect))
                .collect()
        };
        let lake_groups = drawn(lake, shore.glow.color);
        let glows = lake_groups.iter().filter(|(glow, _)| *glow).count();
        // A fill between each glow ring and the next, and none of the closed coast.
        assert_eq!(glows, glow_rings(&shore).len() - 1);
        // All of them first, then the Lake's fill.
        assert!(lake_groups[..glows].iter().all(|(glow, _)| *glow));
        assert_eq!(lake_groups[glows], (false, false), "the fill");
        let river_groups = drawn(river, shore.glow.color);
        assert!(!river_groups.is_empty());
        assert!(river_groups.iter().all(|(glow, _)| !glow));
        // The Landmass's glow still fills its closed coast too.
        let style = glow_and_lines();
        let land_glows = drawn(land, style.glow.color)
            .iter()
            .filter(|(glow, _)| *glow)
            .count();
        assert_eq!(land_glows, glow_rings(&style).len());
    }

    /// A thin outline, a little inner shade, an Outer glow and plain water lines (no taper,
    /// variation or seed), with no ripples.
    fn glow_and_lines() -> ShoreStyle {
        let waves = ShoreStyle::landmass_waves();
        ShoreStyle {
            ripples: starscript_core::ShoreRipples {
                count: 0,
                ..waves.ripples
            },
            shading: starscript_core::ShoreShading {
                width: 12.0,
                ..waves.shading
            },
            glow: starscript_core::ShoreGlow {
                width: 26.0,
                ..Default::default()
            },
            lines: starscript_core::ShoreLines {
                length: 44.0,
                ..Default::default()
            },
            ..waves
        }
    }

    /// The strengths at the points of each of `id`'s shaded fills of `color`, in drawing
    /// order, each fill's as the distinct values it has, nearest the coast (strongest) first.
    fn gradients(content: &Content, id: Id, color: Color) -> Vec<Vec<f32>> {
        content
            .groups()
            .iter()
            .filter(|g| g.object.is_some_and(|o| o.id == id) && g.effect)
            .filter(|g| {
                let c = g.shapes[0].color;
                matches!(g.shapes[0].paint, Paint::Shaded(_))
                    && (c.r, c.g, c.b) == (color.r, color.g, color.b)
            })
            .map(|g| {
                let mut values: Vec<f32> = g.shapes[0]
                    .path
                    .iter_with_attributes()
                    .filter_map(|event| match event {
                        lyon::path::Event::Begin { at } => Some(at.1[0]),
                        lyon::path::Event::Line { to, .. } => Some(to.1[0]),
                        _ => None,
                    })
                    .collect();
                values.sort_by(|a, b| b.total_cmp(a));
                values.dedup();
                values
            })
            .collect()
    }

    #[test]
    fn inner_shade_and_outer_glow_fade_in_fills_between_rings() {
        let (mut map, lands) = map_with_land();
        let mut style = glow_and_lines();
        style.glow.width = 300.0;
        style.shading.width = 24.0;
        let mut fills = |style: &ShoreStyle| {
            map.execute(&Command::SetShore {
                ids: vec![lands[1]],
                shore: Some(style.clone()),
            })
            .unwrap();
            let content = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
            (
                gradients(&content, lands[1], style.glow.color),
                gradients(&content, lands[1], style.shading.color),
            )
        };
        let (glow, shading) = fills(&style);
        assert_eq!(glow.len(), GLOW_BANDS as usize);
        assert_eq!(shading.len(), crate::shore_rings::SHADING_BANDS as usize);
        for fills in [&glow, &shading] {
            // Full at the coast, nothing at the far edge, and each fill starts where the one
            // before it ends.
            assert_eq!(fills[0][0], 1.0);
            assert_eq!(*fills.last().unwrap().last().unwrap(), 0.0);
            for fill in fills.iter() {
                assert_eq!(fill.len(), 2, "two rings, each at one strength: {fill:?}");
            }
            for pair in fills.windows(2) {
                assert_eq!(pair[0][1], pair[1][0]);
            }
        }

        // A soft Falloff keeps more of the strength near the coast than a linear one.
        style.glow.falloff = 0.0;
        style.shading.falloff = 0.0;
        let (linear_glow, linear_shading) = fills(&style);
        style.glow.falloff = 1.0;
        style.shading.falloff = 1.0;
        let (soft_glow, soft_shading) = fills(&style);
        assert!(soft_glow[0][1] > linear_glow[0][1]);
        assert!(soft_shading[0][1] > linear_shading[0][1]);
    }

    #[test]
    fn tapered_irregular_water_lines_are_filled_and_follow_the_seed() {
        let (mut map, lands) = map_with_land();
        let mut style = glow_and_lines();
        // Without the shade and glow, whose inlets and points are filled too.
        style.shading.width = 0.0;
        style.glow.width = 0.0;
        let mut effect_shapes = |style: &ShoreStyle| {
            map.execute(&Command::SetShore {
                ids: vec![lands[1]],
                shore: Some(style.clone()),
            })
            .unwrap();
            let content = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
            content
                .groups()
                .iter()
                .filter(|g| g.object.is_some_and(|o| o.id == lands[1]) && g.effect)
                .flat_map(|g| g.shapes.iter())
                .filter(|s| matches!(s.paint, Paint::Fill(_)))
                .map(|s| format!("{:?}", s.path))
                .collect::<Vec<_>>()
        };
        // Plain lines are strokes: nothing is filled by an effect.
        assert!(effect_shapes(&style).is_empty());
        style.lines.taper = 1.0;
        style.lines.variation = 0.5;
        style.lines.seed = 1;
        let first = effect_shapes(&style);
        // One filled shape for each slice of the smooth fade.
        assert_eq!(first.len(), HAND_SLICES);
        assert_eq!(effect_shapes(&style), first);
        style.lines.seed = 2;
        assert_ne!(effect_shapes(&style), first);
    }

    /// Issue 921: a banded Inner shade is flat fills, one per band, each at the strength of
    /// its coast side, stepping down from full at the coast.
    #[test]
    fn a_banded_inner_shade_steps_down_in_flat_fills() {
        let (mut map, lands) = map_with_land();
        let mut style = glow_and_lines();
        style.shading.width = 24.0;
        style.shading.bands = 4;
        map.execute(&Command::SetShore {
            ids: vec![lands[1]],
            shore: Some(style.clone()),
        })
        .unwrap();
        let content = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        let shading = gradients(&content, lands[1], style.shading.color);
        assert_eq!(shading.len(), 4);
        assert!(shading.iter().all(|fill| fill.len() == 1), "{shading:?}");
        assert_eq!(shading[0][0], 1.0);
        assert!(shading.windows(2).all(|w| w[1][0] < w[0][0]), "{shading:?}");
    }

    /// Issue 921: hugging water lines are filled quads at a few ink levels, never strokes; the
    /// same seed draws the same lines and another seed other ones.
    #[test]
    fn hugging_lines_are_filled_at_ink_levels() {
        let (mut map, lands) = map_with_land();
        let mut style = ShoreStyle::inked();
        style.shading.width = 0.0;
        style.glow.width = 0.0;
        style.lines.color.a = 255;
        let mut ink = |style: &ShoreStyle| {
            map.execute(&Command::SetShore {
                ids: vec![lands[1]],
                shore: Some(style.clone()),
            })
            .unwrap();
            let content = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
            content
                .groups()
                .iter()
                .filter(|g| g.object.is_some_and(|o| o.id == lands[1]) && g.effect)
                .flat_map(|g| g.shapes.iter())
                .filter(|s| {
                    let ink = style.lines.color;
                    (s.color.r, s.color.g, s.color.b) == (ink.r, ink.g, ink.b)
                })
                .map(|s| {
                    assert!(matches!(s.paint, Paint::Fill(_)), "filled, not stroked");
                    (s.color.a, format!("{:?}", s.path))
                })
                .collect::<Vec<_>>()
        };
        let first = ink(&style);
        assert!(!first.is_empty() && first.len() <= INK_LEVELS);
        assert!(
            first.windows(2).all(|w| w[0].0 < w[1].0),
            "one fill per level"
        );
        assert_eq!(ink(&style), first);
        style.lines.seed = 2;
        assert_ne!(ink(&style), first);
    }

    /// Issue #636: only hand-drawn lines fade smoothly. Plain lines (no taper and no
    /// variation) are still three strokes at [`LINE_FADE`]'s strengths, and
    /// hand-drawn ink fades from full at the coast, slice by slice, with no slice brighter
    /// than the one before.
    #[test]
    fn plain_lines_keep_the_three_step_fade_and_hand_drawn_ink_fades_smoothly() {
        let (mut map, lands) = map_with_land();
        let mut line_colors = |style: &ShoreStyle| {
            map.execute(&Command::SetShore {
                ids: vec![lands[1]],
                shore: Some(style.clone()),
            })
            .unwrap();
            let content = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
            content
                .groups()
                .iter()
                .filter(|g| g.object.is_some_and(|o| o.id == lands[1]) && g.effect)
                .flat_map(|g| g.shapes.iter())
                .filter(|s| {
                    let ink = style.lines.color;
                    (s.color.r, s.color.g, s.color.b) == (ink.r, ink.g, ink.b)
                })
                .map(|s| (s.color, matches!(s.paint, Paint::Stroke { .. })))
                .collect::<Vec<_>>()
        };
        let plain = glow_and_lines();
        let strokes = line_colors(&plain);
        let expected: Vec<_> = LINE_FADE
            .iter()
            .map(|&strength| (faded(plain.lines.color, strength), true))
            .collect();
        assert_eq!(strokes, expected);

        // Opaque ink, so the fade alone sets each slice's alpha; lines that cross the coast,
        // not hugging ones.
        let mut hand = ShoreStyle::inked();
        hand.lines.color.a = 255;
        hand.lines.hug = 0.0;
        let slices = line_colors(&hand);
        assert_eq!(slices.len(), HAND_SLICES);
        assert!(
            slices.iter().all(|&(_, stroke)| !stroke),
            "filled, not stroked"
        );
        let alphas: Vec<u8> = slices.iter().map(|(c, _)| c.a).collect();
        assert!(alphas[0] >= 250, "full ink at the coast: {alphas:?}");
        assert!(alphas.windows(2).all(|w| w[1] <= w[0]), "{alphas:?}");
        // Small steps: no jump like the three-step fade's 40% drop.
        assert!(alphas.windows(2).all(|w| w[0] - w[1] <= 30), "{alphas:?}");
        assert!(alphas[HAND_SLICES - 1] < alphas[0] / 3, "{alphas:?}");
    }

    #[test]
    fn hand_drawn_width_and_ink_are_continuous_curves() {
        // The ends of the curves, and no step anywhere along them.
        assert_eq!(hand_width(0.0, 0.9), 1.0);
        assert!((hand_width(1.0, 0.9) - 0.1).abs() < 1e-12);
        assert_eq!(hand_strength(0.0), 1.0);
        assert!((hand_strength(1.0) - 0.15).abs() < 1e-12);
        let samples: Vec<f64> = (0..=1000).map(|i| f64::from(i) / 1000.0).collect();
        for pair in samples.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            assert!(hand_width(b, 0.9) <= hand_width(a, 0.9));
            assert!((hand_width(a, 0.9) - hand_width(b, 0.9)).abs() < 0.002);
            assert!(hand_strength(b) <= hand_strength(a));
            assert!((hand_strength(a) - hand_strength(b)).abs() < 0.002);
        }
    }

    #[test]
    fn wave_marks_are_one_effect_stroke_that_follows_the_seed_and_density() {
        let (mut map, lands) = map_with_land();
        let mut style = ShoreStyle::inked();
        style.waves.density = 6.0;
        let mut marks = |style: &ShoreStyle| {
            map.execute(&Command::SetShore {
                ids: vec![lands[1]],
                shore: Some(style.clone()),
            })
            .unwrap();
            let content = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
            content
                .groups()
                .iter()
                .filter(|g| g.object.is_some_and(|o| o.id == lands[1]) && g.effect)
                .flat_map(|g| g.shapes.iter())
                .filter(|s| matches!(s.paint, Paint::Stroke { .. }) && s.color == style.waves.color)
                .map(|s| format!("{:?}", s.path))
                .collect::<Vec<_>>()
        };
        let first = marks(&style);
        assert_eq!(first.len(), 1);
        assert_eq!(marks(&style), first);
        style.waves.seed = 99;
        assert_ne!(marks(&style), first);
        style.waves.density = 0.0;
        assert!(marks(&style).is_empty());
    }

    #[test]
    fn a_landmass_that_draws_more_groups_moves_the_stamps_after_it() {
        let (mut map, lands) = map_with_land();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        let before = scene.content(&map, &mut roughness);
        let mut shore = map.shore(lands[1]).unwrap().clone();
        shore.ripples.count += 3;
        map.execute(&Command::SetShore {
            ids: vec![lands[1]],
            shore: Some(shore),
        })
        .unwrap();
        let after = scene.content(&map, &mut roughness);
        assert!(after.groups().len() > before.groups().len());
        let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        assert_same_content(&after, &fresh);
        // Edit again, to check the places it recorded moved too.
        map.execute(&Command::Translate {
            ids: vec![lands[0], lands[2]],
            offset: [5.0, 5.0],
        })
        .unwrap();
        let again = scene.content(&map, &mut roughness);
        let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        assert_same_content(&again, &fresh);
    }

    #[test]
    fn editing_land_and_stamps_together_patches_both() {
        let (mut map, lands) = map_with_land();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        let stamp_ids: Vec<Id> = map
            .draw_order()
            .into_iter()
            .filter(|&id| matches!(map.node(id), Some(Node::Object(o)) if matches!(o.kind, ObjectKind::Stamp(_))))
            .collect();
        scene.content(&map, &mut roughness);
        move_stamp(&mut map, stamp_ids[0], [77.0, 7.0]);
        map.execute(&Command::Translate {
            ids: vec![lands[2]],
            offset: [-20.0, 0.0],
        })
        .unwrap();
        move_stamp(&mut map, stamp_ids[3], [88.0, 8.0]);
        let patched = scene.content(&map, &mut roughness);
        let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        assert_same_content(&patched, &fresh);
    }

    #[test]
    fn editing_a_clipped_map_patches_its_scopes() {
        let (mut map, lands) = map_with_land();
        let layers: Vec<Id> = map.children(None).to_vec();
        map.execute(&Command::SetClip {
            id: layers[0],
            target: Some(lands[0]),
        })
        .unwrap();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        scene.content(&map, &mut roughness);
        let build = scene.build;
        map.execute(&Command::Translate {
            ids: vec![lands[0]],
            offset: [10.0, 10.0],
        })
        .unwrap();
        let patched = scene.content(&map, &mut roughness);
        assert_eq!(scene.build, build, "patched, not built again");
        let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        assert_same_content(&patched, &fresh);
        assert_same_clips(&patched, &fresh);
    }

    #[test]
    fn a_layer_attached_to_the_layer_below_clips_to_all_its_landmasses() {
        let (mut map, lands) = map_with_land();
        let layers: Vec<Id> = map.children(None).to_vec();
        // Above (the Stamps on top) is attached to Land, which holds three Landmasses.
        map.execute(&Command::SetAttached {
            id: layers[2],
            attached: true,
        })
        .unwrap();
        let mut scene = MapScene::new(Fonts::bundled());
        let content = scene.content(&map, &mut RoughnessCache::new());
        assert_eq!(content.clips().len(), 1);
        assert_eq!(content.clips()[0].land.len(), lands.len());
        // Only the attached Group's Stamps are clipped, not those of the Layer below Land.
        let clipped = content.stamps().iter().filter(|s| s.clip.is_some()).count();
        assert_eq!(clipped, 2);
        // Editing a Landmass rebuilds the scope, which holds a copy of its outline.
        map.execute(&Command::Translate {
            ids: vec![lands[0]],
            offset: [10.0, 10.0],
        })
        .unwrap();
        let rebuilt = scene.content(&map, &mut RoughnessCache::new());
        let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        assert_same_content(&rebuilt, &fresh);
    }

    #[test]
    fn an_object_attached_to_the_landmass_below_clips_only_itself() {
        let mut map = Map::new(Canvas::new(400, 400, Scale::new(1.0, DistanceUnit::Miles)));
        let coast = Id::new();
        map.execute(&Command::CreateLandmass {
            id: coast,
            parent: None,
            index: None,
            geometry: MultiPolygon(vec![Polygon {
                exterior: vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]],
                holes: Vec::new(),
            }]),
            fill: None,
        })
        .unwrap();
        let stamps: Vec<Id> = (0..2)
            .map(|_| {
                let id = Id::new();
                map.execute(&Command::CreateStamp {
                    id,
                    parent: None,
                    index: None,
                    stamp: Box::new(Stamp::default()),
                })
                .unwrap();
                id
            })
            .collect();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        assert!(scene.content(&map, &mut roughness).clips().is_empty());
        // The lower Stamp attaches to the Landmass; the upper one stays unclipped.
        map.execute(&Command::SetAttached {
            id: stamps[0],
            attached: true,
        })
        .unwrap();
        let content = scene.content(&map, &mut roughness);
        assert_eq!(content.clips().len(), 1);
        assert_eq!(content.clips()[0].land.len(), 1);
        let clipped = content.stamps().iter().filter(|s| s.clip.is_some()).count();
        assert_eq!(clipped, 1);
        let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        assert_same_content(&content, &fresh);
    }

    /// Builds `scene`'s content until no background rings are left to draw, waking when
    /// `landed` says some landed. Waits on that, not on a time or a count of landings, which a
    /// busy machine can miss; fails after a minute rather than hang.
    fn settle(
        scene: &mut MapScene,
        map: &Map,
        roughness: &mut RoughnessCache,
        landed: &std::sync::mpsc::Receiver<()>,
    ) -> Content {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        loop {
            let content = scene.content(map, roughness);
            if !scene.rings_pending() {
                return content;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "the rings land within a minute"
            );
            // A landing wakes the loop; the timeout only covers a wake-up it missed.
            let _ = landed.recv_timeout(std::time::Duration::from_millis(100));
        }
    }

    #[test]
    fn rings_that_land_after_an_edit_patch_only_that_landmass() {
        let (mut map, lands) = map_with_land();
        map.execute(&Command::SetDefaultRoughness {
            roughness: starscript_core::Roughness::new(8.0, 16.0, 3),
        })
        .unwrap();
        let (sender, landed) = std::sync::mpsc::channel();
        let sender = std::sync::Mutex::new(sender);
        let mut scene = MapScene::new(Fonts::bundled());
        scene.compute_rings_in_background(move || {
            let _ = sender.lock().unwrap().send(());
        });
        let mut roughness = RoughnessCache::new();
        // Every Landmass's rings land before the edit, so a late one can't pass for the
        // edited Landmass's.
        let settled = settle(&mut scene, &map, &mut roughness, &landed);
        let mut shore = map.shore(lands[1]).unwrap().clone();
        shore.ripples.spacing += 7.0;
        map.execute(&Command::SetShore {
            ids: vec![lands[1]],
            shore: Some(shore),
        })
        .unwrap();
        scene.content(&map, &mut roughness);
        assert!(scene.rings_pending(), "the edit asks for new rings");
        let after = settle(&mut scene, &map, &mut roughness, &landed);
        let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        assert_same_content(&after, &fresh);
        let first_path = |content: &Content, id: Id| {
            content
                .groups()
                .iter()
                .find(|g| g.object.is_some_and(|o| o.id == id) && !g.effect)
                .map(|g| g.shapes[0].path.clone())
                .unwrap()
        };
        assert!(
            Arc::ptr_eq(
                &first_path(&settled, lands[0]),
                &first_path(&after, lands[0])
            ),
            "the Landmass nobody touched was not drawn again"
        );
    }

    fn place(map: &mut Map, parent: Id, xs: &[f64]) -> Vec<Id> {
        let stamps: Vec<starscript_core::PlacedStamp> = xs
            .iter()
            .map(|&x| starscript_core::PlacedStamp {
                id: Id::new(),
                name: None,
                stamp: starscript_core::Stamp::new("base/tree".parse().unwrap(), [x, 33.0]),
            })
            .collect();
        let ids = stamps.iter().map(|placed| placed.id).collect();
        map.execute(&Command::PlaceStamps {
            parent: Some(parent),
            stamps,
        })
        .unwrap();
        ids
    }

    fn assert_matches_fresh(
        scene: &mut MapScene,
        map: &Map,
        roughness: &mut RoughnessCache,
    ) -> Content {
        let content = scene.content(map, roughness);
        let fresh = MapScene::new(Fonts::bundled()).content(map, &mut RoughnessCache::new());
        assert_same_content(&content, &fresh);
        content
    }

    #[test]
    fn stamps_placed_on_top_of_groups_are_patched_in() {
        let (mut map, lands) = map_with_land();
        let layers: Vec<Id> = map.children(None).to_vec();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        let before = scene.content(&map, &mut roughness);
        place(&mut map, layers[0], &[10.0, 11.0, 12.0]);
        let after = assert_matches_fresh(&mut scene, &map, &mut roughness);
        assert!(
            std::ptr::eq(after.groups(), before.groups()),
            "the groups are shared, not rebuilt"
        );
        assert_eq!(after.stamps().len(), before.stamps().len() + 3);
        // Another Group in the same patch, and one more patch after it.
        place(&mut map, layers[2], &[20.0]);
        place(&mut map, layers[0], &[30.0, 31.0]);
        assert_matches_fresh(&mut scene, &map, &mut roughness);
        // The places it recorded followed: edit land, a Stamp, and place again.
        map.execute(&Command::Translate {
            ids: vec![lands[0]],
            offset: [3.0, 3.0],
        })
        .unwrap();
        assert_matches_fresh(&mut scene, &map, &mut roughness);
        let stamp_ids: Vec<Id> = map
            .draw_order()
            .into_iter()
            .filter(|&id| matches!(map.node(id), Some(Node::Object(o)) if matches!(o.kind, ObjectKind::Stamp(_))))
            .collect();
        move_stamp(&mut map, stamp_ids[4], [5.0, 5.0]);
        place(&mut map, layers[2], &[40.0]);
        assert_matches_fresh(&mut scene, &map, &mut roughness);
    }

    /// `map` with the Groups `ids` dissolved, so what they held sits at the top level.
    fn ungrouped(map: &Map, ids: Vec<Id>) -> Map {
        let mut map = map.clone();
        map.execute(&Command::Ungroup { ids }).unwrap();
        map
    }

    /// What a fresh build of `map` draws, without the versions that edits bumped.
    fn drawn(map: &Map) -> (Vec<VectorGroup>, usize) {
        let content = MapScene::new(Fonts::bundled()).content(map, &mut RoughnessCache::new());
        let mut groups = content.groups().to_vec();
        for object in groups.iter_mut().filter_map(|group| group.object.as_mut()) {
            object.version = 0;
        }
        (groups, content.stamps().len())
    }

    #[test]
    fn top_level_objects_draw_as_they_do_in_a_group() {
        let (map, _) = map_with_land();
        let layers: Vec<Id> = map.children(None).to_vec();
        let in_groups = drawn(&map);
        // The Landmasses' ripples still draw beneath all three fills, and only theirs.
        assert_eq!(drawn(&ungrouped(&map, vec![layers[1]])), in_groups);
        // Each stretch of top-level Objects between two Groups is a run of its own.
        assert_eq!(
            drawn(&ungrouped(&map, vec![layers[0], layers[1]])),
            in_groups
        );
        assert_eq!(drawn(&ungrouped(&map, layers)), in_groups);
    }

    #[test]
    fn an_objects_own_opacity_draws_as_a_groups_does() {
        let (map, lands) = map_with_land();
        let layers: Vec<Id> = map.children(None).to_vec();
        let mut faded_group = map.clone();
        faded_group
            .execute(&Command::SetOpacity {
                id: layers[1],
                opacity: 0.5,
            })
            .unwrap();
        let mut faded_objects = ungrouped(&map, vec![layers[1]]);
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        scene.content(&faded_objects, &mut roughness);
        for &id in &lands {
            faded_objects
                .execute(&Command::SetOpacity { id, opacity: 0.5 })
                .unwrap();
            // Patched one Object at a time, the build stays the same as a fresh one.
            assert_matches_fresh(&mut scene, &faded_objects, &mut roughness);
        }
        assert_eq!(drawn(&faded_objects), drawn(&faded_group));
    }

    #[test]
    fn a_hidden_object_is_left_out() {
        let (map, lands) = map_with_land();
        let mut map = ungrouped(&map, vec![map.children(None)[1]]);
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        scene.content(&map, &mut roughness);
        map.execute(&Command::SetVisible {
            id: lands[1],
            visible: false,
        })
        .unwrap();
        let content = assert_matches_fresh(&mut scene, &map, &mut roughness);
        assert!(
            content
                .groups()
                .iter()
                .all(|group| group.object.is_none_or(|object| object.id != lands[1]))
        );
    }

    #[test]
    fn stamps_placed_on_top_of_the_top_level_are_patched_in() {
        let (map, _) = map_with_land();
        let mut map = ungrouped(&map, map.children(None).to_vec());
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        let before = scene.content(&map, &mut roughness);
        let place_on_top = |map: &mut Map, xs: &[f64]| {
            let stamps = xs
                .iter()
                .map(|&x| starscript_core::PlacedStamp {
                    id: Id::new(),
                    name: None,
                    stamp: starscript_core::Stamp::new("base/tree".parse().unwrap(), [x, 33.0]),
                })
                .collect();
            map.execute(&Command::PlaceStamps {
                parent: None,
                stamps,
            })
            .unwrap();
        };
        place_on_top(&mut map, &[10.0, 11.0]);
        let after = assert_matches_fresh(&mut scene, &map, &mut roughness);
        assert!(
            std::ptr::eq(after.groups(), before.groups()),
            "the groups are shared, not rebuilt"
        );
        assert_eq!(after.stamps().len(), before.stamps().len() + 2);
        // The Stamps just placed are part of the run the next ones go on top of.
        place_on_top(&mut map, &[12.0]);
        let again = assert_matches_fresh(&mut scene, &map, &mut roughness);
        assert!(std::ptr::eq(again.groups(), before.groups()));
    }

    #[test]
    fn placing_under_other_things_rebuilds() {
        let (mut map, _) = map_with_land();
        let layers: Vec<Id> = map.children(None).to_vec();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        scene.content(&map, &mut roughness);
        // Below the Group's other Stamps.
        map.execute(&Command::CreateStamp {
            id: Id::new(),
            parent: Some(layers[0]),
            index: Some(0),
            stamp: Box::new(starscript_core::Stamp::new(
                "base/tree".parse().unwrap(),
                [1.0, 2.0],
            )),
        })
        .unwrap();
        assert_matches_fresh(&mut scene, &map, &mut roughness);
        // Into a Group that holds a Group on top of its Objects.
        let inner = Id::new();
        map.execute(&Command::CreateEmptyGroup {
            id: inner,
            parent: Some(layers[0]),
            index: None,
            name: "Inner".into(),
        })
        .unwrap();
        scene.content(&map, &mut roughness);
        place(&mut map, layers[0], &[8.0]);
        assert_matches_fresh(&mut scene, &map, &mut roughness);
        // A Landmass is not a Stamp.
        map.execute(&Command::CreateLandmass {
            id: Id::new(),
            parent: Some(layers[1]),
            index: None,
            geometry: square(600.0, 50.0),
            fill: None,
        })
        .unwrap();
        assert_matches_fresh(&mut scene, &map, &mut roughness);
    }

    #[test]
    fn changing_a_map_wide_default_redraws_the_land_and_leaves_the_stamps() {
        let (mut map, _) = map_with_land();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        let before = scene.content(&map, &mut roughness);
        for (amount, scale) in [(6.0, 12.0), (9.0, 18.0)] {
            map.execute(&Command::SetDefaultRoughness {
                roughness: starscript_core::Roughness::new(amount, scale, 3),
            })
            .unwrap();
            let after = assert_matches_fresh(&mut scene, &map, &mut roughness);
            assert!(
                std::ptr::eq(after.stamps(), before.stamps()),
                "no Stamp is copied when no group count changes"
            );
        }
        let mut shore = map
            .shore(map.children(Some(map.children(None)[1]))[0])
            .unwrap()
            .clone();
        shore.ripples.count += 2;
        map.execute(&Command::SetDefaultShore {
            kind: starscript_core::ShoreKind::Landmass,
            shore,
        })
        .unwrap();
        let grown = assert_matches_fresh(&mut scene, &map, &mut roughness);
        assert!(grown.groups().len() > before.groups().len());
    }

    #[test]
    fn outlines_that_land_redraw_only_their_objects_and_until_then_the_last_ones_stand() {
        let (mut map, lands) = map_with_land();
        // One Landmass has its own Roughness, so a change to the default is not its.
        map.execute(&Command::SetRoughness {
            ids: vec![lands[0]],
            roughness: Some(starscript_core::Roughness::new(4.0, 20.0, 9)),
        })
        .unwrap();
        map.execute(&Command::SetDefaultRoughness {
            roughness: starscript_core::Roughness::new(6.0, 14.0, 2),
        })
        .unwrap();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        let before = scene.content(&map, &mut roughness);
        // The default changes, and a rebuild is started but not yet run.
        map.execute(&Command::SetDefaultRoughness {
            roughness: starscript_core::Roughness::new(11.0, 22.0, 4),
        })
        .unwrap();
        let rebuild = roughness.rebuild(&map);
        assert_eq!(rebuild.len(), 2, "the two without their own Roughness");
        let meanwhile = scene.content(&map, &mut roughness);
        assert_same_content(&meanwhile, &before);
        // The outlines land.
        rebuild.run(|| {});
        let after = scene.content(&map, &mut roughness);
        let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        assert_same_content(&after, &fresh);
        let first_path = |content: &Content, id: Id| {
            content
                .groups()
                .iter()
                .find(|g| g.object.is_some_and(|o| o.id == id) && !g.effect)
                .map(|g| g.shapes[0].path.clone())
                .unwrap()
        };
        assert!(
            Arc::ptr_eq(
                &first_path(&meanwhile, lands[0]),
                &first_path(&after, lands[0])
            ),
            "the Landmass with its own Roughness was not drawn again"
        );
        assert!(!Arc::ptr_eq(
            &first_path(&meanwhile, lands[1]),
            &first_path(&after, lands[1])
        ));
    }

    #[test]
    fn an_erase_inside_land_strokes_the_new_hole_apart_from_the_coast() {
        let (mut map, lands) = map_with_land();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        let outline = |content: &Content| -> Vec<Arc<Path>> {
            content
                .groups()
                .iter()
                .find(|g| {
                    g.object.is_some_and(|o| o.id == lands[0])
                        && !g.effect
                        && g.shapes
                            .iter()
                            .all(|s| matches!(s.paint, Paint::Stroke { .. }))
                })
                .map(|g| g.shapes.iter().map(|s| s.path.clone()).collect())
                .unwrap()
        };
        let before = outline(&scene.content(&map, &mut roughness));
        assert_eq!(before.len(), 1, "no holes, one path");
        map.execute(&Command::SubtractRegion {
            ids: vec![lands[0]],
            region: MultiPolygon(vec![Polygon {
                exterior: vec![[40.0, 140.0], [60.0, 140.0], [60.0, 160.0], [40.0, 160.0]],
                holes: Vec::new(),
            }]),
        })
        .unwrap();
        let after = outline(&scene.content(&map, &mut roughness));
        assert_eq!(after.len(), 2, "the coast, then the hole");
        assert!(
            before[0].iter().eq(after[0].iter()),
            "the coast's path is as it was, so its mesh is kept"
        );
        // Begin, three lines and the close: the hole's four corners.
        assert_eq!(after[1].iter().count(), 5);
    }

    /// A map with a Landmass from x 0 to 300 and a Lake straddling its east coast, both in one
    /// Group, and Stamps on top in a Group above. The Stamps are the last of the Objects.
    fn map_with_a_lake_on_the_coast() -> (Map, Id, Id, Vec<Id>) {
        let (mut map, trees, stamps) = map_with_stamps(5);
        let layer = Id::new();
        map.execute(&Command::CreateEmptyGroup {
            id: layer,
            parent: None,
            index: Some(0),
            name: "Land".into(),
        })
        .unwrap();
        let (land, lake) = (Id::new(), Id::new());
        map.execute(&Command::CreateLandmass {
            id: land,
            parent: Some(layer),
            index: None,
            geometry: square(0.0, 300.0),
            fill: None,
        })
        .unwrap();
        map.execute(&Command::CreateLake {
            id: lake,
            parent: Some(layer),
            index: None,
            geometry: square(250.0, 100.0),
            fill: None,
        })
        .unwrap();
        assert_eq!(map.children(None), [layer, trees]);
        (map, land, lake, stamps)
    }

    fn assert_same_clips(a: &Content, b: &Content) {
        assert_eq!(a.clips().len(), b.clips().len(), "clip count");
        for (x, y) in a.clips().iter().zip(b.clips()) {
            assert_eq!(x.groups, y.groups);
            assert_eq!(x.land, y.land);
            assert_eq!(x.holes, y.holes);
        }
    }

    /// A Lake is clipped to the land under it, less the Coastline's stroke, so it shows
    /// nothing over the sea and the Coastline draws unbroken across it (#948).
    #[test]
    fn a_lake_shows_only_on_land_and_leaves_the_coastline_whole() {
        let (map, land, lake, _) = map_with_a_lake_on_the_coast();
        let content = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        let [clip] = content.clips() else {
            panic!("one scope, the Lake's: {:?}", content.clips().len())
        };
        let drawn: Vec<usize> = (0..content.groups().len())
            .filter(|&i| content.groups()[i].object.is_some_and(|o| o.id == lake))
            .collect();
        assert!(!drawn.is_empty());
        assert!(drawn.iter().all(|i| clip.groups.contains(i)), "{drawn:?}");
        // The Landmass itself is not clipped.
        let first_land = content
            .groups()
            .iter()
            .position(|g| g.object.is_some_and(|o| o.id == land))
            .unwrap();
        assert!(!clip.groups.contains(&first_land));
        assert_eq!(clip.land.len(), 1, "the Landmass's fill");
        let width = map.shore(land).unwrap().outline.width as f32;
        let [hole] = clip.holes.as_slice() else {
            panic!("the Coastline: {:?}", clip.holes.len())
        };
        assert!(
            hole.shapes
                .iter()
                .all(|shape| shape.paint == Paint::Stroke { width })
        );
    }

    /// A Lake with no land under it is clipped to nothing, so it does not show.
    #[test]
    fn a_lake_on_open_sea_shows_nothing() {
        let mut map = Map::new(Canvas::new(400, 400, Scale::new(1.0, DistanceUnit::Miles)));
        let lake = Id::new();
        map.execute(&Command::CreateLake {
            id: lake,
            parent: None,
            index: None,
            geometry: square(50.0, 100.0),
            fill: None,
        })
        .unwrap();
        let content = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        let [clip] = content.clips() else {
            panic!("{:?}", content.clips().len())
        };
        assert!(clip.land.is_empty());
        assert_eq!(clip.groups, 0..content.groups().len());
    }

    /// The Lake's scope does not stop the Stamps above from being patched and added in place.
    #[test]
    fn stamps_on_a_map_with_a_lake_are_still_patched() {
        let (mut map, _, _, stamps) = map_with_a_lake_on_the_coast();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        let before = scene.content(&map, &mut roughness);
        move_stamp(&mut map, stamps[2], [5.0, 60.0]);
        let patched = scene.content(&map, &mut roughness);
        assert!(std::ptr::eq(patched.groups(), before.groups()), "patched");
        let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        assert_same_content(&patched, &fresh);
        assert_same_clips(&patched, &fresh);
        map.execute(&Command::CreateStamp {
            id: Id::new(),
            parent: map.parent(stamps[0]),
            index: None,
            stamp: Box::new(starscript_core::Stamp::new(
                "base/tree".parse().unwrap(),
                [70.0, 50.0],
            )),
        })
        .unwrap();
        let added = scene.content(&map, &mut roughness);
        assert!(std::ptr::eq(added.groups(), before.groups()), "patched");
        let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        assert_same_content(&added, &fresh);
        assert_same_clips(&added, &fresh);
    }

    /// Editing the land under a Lake builds the Lake's scope again, from the new outline.
    #[test]
    fn moving_the_land_under_a_lake_moves_its_scope() {
        let (mut map, land, _, _) = map_with_a_lake_on_the_coast();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        let before = scene.content(&map, &mut roughness);
        map.execute(&Command::Translate {
            ids: vec![land],
            offset: [40.0, 0.0],
        })
        .unwrap();
        let after = scene.content(&map, &mut roughness);
        assert_ne!(after.clips()[0].land, before.clips()[0].land);
        let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        assert_same_content(&after, &fresh);
        assert_same_clips(&after, &fresh);
    }

    /// A Stamp added to the top of an attached Group joins the Group's scope in place.
    #[test]
    fn a_stamp_added_to_an_attached_group_joins_its_scope() {
        let (mut map, _) = map_with_land();
        let layers: Vec<Id> = map.children(None).to_vec();
        map.execute(&Command::SetAttached {
            id: layers[2],
            attached: true,
        })
        .unwrap();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        scene.content(&map, &mut roughness);
        map.execute(&Command::CreateStamp {
            id: Id::new(),
            parent: Some(layers[2]),
            index: None,
            stamp: Box::new(starscript_core::Stamp::new(
                "base/tree".parse().unwrap(),
                [40.0, 10.0],
            )),
        })
        .unwrap();
        let added = scene.content(&map, &mut roughness);
        let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        assert_same_content(&added, &fresh);
        assert_same_clips(&added, &fresh);
        assert_eq!(
            added.stamps().iter().filter(|s| s.clip.is_some()).count(),
            3
        );
    }

    /// `map_with_land` in the Inked Shore look, so its Landmasses draw hugging water lines.
    fn map_with_inked_land() -> (Map, Vec<Id>) {
        let (mut map, lands) = map_with_land();
        map.execute(&Command::SetDefaultShore {
            kind: starscript_core::ShoreKind::Landmass,
            shore: ShoreStyle::landmass_default(),
        })
        .unwrap();
        (map, lands)
    }

    /// The groups that draw `id`, in order.
    fn groups_of(content: &Content, id: Id) -> Vec<VectorGroup> {
        content
            .groups()
            .iter()
            .filter(|g| g.object.is_some_and(|o| o.id == id))
            .cloned()
            .collect()
    }

    /// Whether `after` draws the very paths of `before`, shape for shape.
    fn same_paths(before: &[VectorGroup], after: &[VectorGroup]) -> bool {
        before.len() == after.len()
            && before.iter().zip(after).all(|(x, y)| {
                x.shapes.len() == y.shapes.len()
                    && x.shapes
                        .iter()
                        .zip(&y.shapes)
                        .all(|(a, b)| Arc::ptr_eq(&a.path, &b.path))
            })
    }

    fn translate(map: &mut Map, id: Id, offset: [f64; 2]) {
        map.execute(&Command::Translate {
            ids: vec![id],
            offset,
        })
        .unwrap();
    }

    /// While a gesture is live, a moved Landmass draws its fill, shading, coast, ripples and
    /// water lines from the paths it had, moved by the drag; the others are left alone.
    #[test]
    fn a_live_move_draws_the_last_groups_moved() {
        let (mut map, lands) = map_with_inked_land();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        let before = scene.content(&map, &mut roughness);
        scene.set_live(true);
        translate(&mut map, lands[1], [30.0, 20.0]);
        let first = scene.content(&map, &mut roughness);
        translate(&mut map, lands[1], [5.0, -4.0]);
        let after = scene.content(&map, &mut roughness);
        let (moved, now) = (groups_of(&before, lands[1]), groups_of(&after, lands[1]));
        assert!(moved.len() >= 4, "ripples, fill, shading and coast");
        assert!(
            moved.iter().any(|g| g.effect),
            "the Inked water lines or wave marks"
        );
        assert!(same_paths(&moved, &now));
        assert!(now.iter().all(|g| g.offset == [35.0, 16.0]));
        assert!(
            groups_of(&first, lands[1])
                .iter()
                .all(|g| g.offset == [30.0, 20.0])
        );
        for &other in [lands[0], lands[2]].iter() {
            assert_eq!(groups_of(&before, other), groups_of(&after, other));
        }
        assert_eq!(before.groups().len(), after.groups().len());
    }

    /// Without a live gesture a moved Landmass draws new paths where it is.
    #[test]
    fn a_move_that_is_not_live_draws_anew() {
        let (mut map, lands) = map_with_inked_land();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        let before = scene.content(&map, &mut roughness);
        translate(&mut map, lands[1], [30.0, 20.0]);
        let after = assert_matches_fresh(&mut scene, &map, &mut roughness);
        let now = groups_of(&after, lands[1]);
        assert!(now.iter().all(|g| g.offset == [0.0, 0.0]));
        let fills = |groups: &[VectorGroup]| -> Vec<Arc<Path>> {
            groups
                .iter()
                .filter(|g| !g.effect)
                .map(|g| g.shapes[0].path.clone())
                .collect()
        };
        let (old, new) = (fills(&groups_of(&before, lands[1])), fills(&now));
        assert!(old.iter().zip(&new).all(|(a, b)| !Arc::ptr_eq(a, b)));
    }

    /// Once the gesture ends the moved Landmass is drawn anew, as a scene that was never live
    /// draws it.
    #[test]
    fn ending_a_live_gesture_draws_moved_objects_anew() {
        let (mut map, lands) = map_with_inked_land();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        scene.content(&map, &mut roughness);
        scene.set_live(true);
        for step in [[30.0, 20.0], [12.5, -7.25]] {
            translate(&mut map, lands[1], step);
            scene.content(&map, &mut roughness);
        }
        assert!(scene.offset_ids.contains(&lands[1]));
        scene.set_live(false);
        let settled = assert_matches_fresh(&mut scene, &map, &mut roughness);
        assert!(settled.groups().iter().all(|g| g.offset == [0.0, 0.0]));
        assert!(scene.offset_ids.is_empty());
        // Nothing left to settle: the content stands.
        let again = scene.content(&map, &mut roughness);
        assert!(same_paths(settled.groups(), again.groups()));
    }

    /// Export is never live: during a live move it draws the moved Landmass anew where it is,
    /// as a scene that was never live draws it.
    #[test]
    fn complete_content_during_a_live_move_is_not_live() {
        let (mut map, lands) = map_with_inked_land();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        scene.content(&map, &mut roughness);
        scene.set_live(true);
        translate(&mut map, lands[1], [30.0, 20.0]);
        let live = scene.content(&map, &mut roughness);
        assert!(
            groups_of(&live, lands[1])
                .iter()
                .all(|g| g.offset == [30.0, 20.0])
        );
        let exported = scene.complete_content(&map, &mut roughness);
        let fresh =
            MapScene::new(Fonts::bundled()).complete_content(&map, &mut RoughnessCache::new());
        assert_same_content(&exported, &fresh);
        assert!(exported.groups().iter().all(|g| g.offset == [0.0, 0.0]));
        assert!(scene.live, "the gesture is still live after export");
    }

    /// A live full build that reuses an unmoved Landmass's groups does not mark it moved.
    #[test]
    fn a_live_build_does_not_mark_unmoved_objects_moved() {
        let (map, lands) = map_with_inked_land();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        scene.content(&map, &mut roughness);
        scene.set_live(true);
        scene.invalidate();
        let live = scene.content(&map, &mut roughness);
        assert!(
            groups_of(&live, lands[1])
                .iter()
                .all(|g| g.offset == [0.0, 0.0])
        );
        assert!(scene.offset_ids.is_empty());
    }

    /// A live gesture that does more than move a Landmass, or changes how it draws, draws it
    /// anew: only its fill and coast may still be drawn from the paths it had, moved, until
    /// the gesture ends.
    #[test]
    fn a_live_reshape_or_restyle_draws_anew() {
        let edits: [fn(&mut Map, Id); 3] = [
            |map, id| {
                map.execute(&Command::MoveNodes {
                    id,
                    nodes: vec![starscript_core::NodeRef {
                        part: 0,
                        ring: 0,
                        index: 0,
                    }],
                    offset: [-10.0, -5.0],
                })
                .unwrap();
            },
            |map, id| {
                let mut shore = map.shore(id).unwrap().clone();
                shore.outline.width += 1.0;
                map.execute(&Command::SetShore {
                    ids: vec![id],
                    shore: Some(shore),
                })
                .unwrap();
                translate(map, id, [3.0, 0.0]);
            },
            |map, id| {
                map.execute(&Command::SetOpacity { id, opacity: 0.5 })
                    .unwrap();
                translate(map, id, [3.0, 0.0]);
            },
        ];
        for edit in edits {
            let (mut map, lands) = map_with_inked_land();
            let mut scene = MapScene::new(Fonts::bundled());
            let mut roughness = RoughnessCache::new();
            let before = scene.content(&map, &mut roughness);
            scene.set_live(true);
            edit(&mut map, lands[1]);
            let after = scene.content(&map, &mut roughness);
            let now = groups_of(&after, lands[1]);
            assert!(!same_paths(&groups_of(&before, lands[1]), &now));
            // Its shading, water lines and ripples are drawn anew where it is; at most its
            // fill and coast are moved.
            let moved = now.iter().filter(|g| g.offset != [0.0, 0.0]).count();
            assert!(moved <= 2 && moved < now.len(), "{moved} of {}", now.len());
            scene.set_live(false);
            let settled = assert_matches_fresh(&mut scene, &map, &mut roughness);
            assert!(settled.groups().iter().all(|g| g.offset == [0.0, 0.0]));
        }
    }

    /// An Option-drag copies the Landmass anew each frame; from its second frame the copy
    /// draws its first frame's groups, moved.
    #[test]
    fn a_live_copy_draws_its_first_frame_moved() {
        let (mut map, lands) = map_with_inked_land();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        scene.content(&map, &mut roughness);
        scene.set_live(true);
        let copy = Id::new();
        let duplicate = |map: &mut Map, offset: [f64; 2]| {
            map.execute(&Command::Duplicate {
                ids: vec![lands[1]],
                new_ids: vec![copy],
                offset,
            })
            .unwrap()
        };
        let undo = duplicate(&mut map, [10.0, 300.0]);
        let first = groups_of(&scene.content(&map, &mut roughness), copy);
        assert!(!first.is_empty());
        assert!(first.iter().all(|g| g.offset == [0.0, 0.0]));
        map.revert(undo);
        duplicate(&mut map, [25.0, 310.0]);
        let second = groups_of(&scene.content(&map, &mut roughness), copy);
        assert!(same_paths(&first, &second));
        assert!(second.iter().all(|g| g.offset == [15.0, 10.0]));
        scene.set_live(false);
        assert_matches_fresh(&mut scene, &map, &mut roughness);
    }
    /// The paths of every shape of `groups`, in order.
    fn paths_of(groups: &[VectorGroup]) -> Vec<Arc<Path>> {
        groups
            .iter()
            .flat_map(|g| g.shapes.iter().map(|shape| shape.path.clone()))
            .collect()
    }

    /// Whether every path of `masks` is one of the paths `id` draws in `content`.
    fn masks_share_paths(content: &Content, id: Id, masks: &[VectorGroup]) -> bool {
        let own = paths_of(&groups_of(content, id));
        paths_of(masks)
            .iter()
            .all(|path| own.iter().any(|drawn| Arc::ptr_eq(drawn, path)))
    }

    /// A Lake's scope is masked with the very paths of the Landmass's fill and Coastline, and
    /// names the Landmass, so the masks' tessellation is cached with it.
    #[test]
    fn a_scopes_masks_share_the_outline_paths_of_their_landmass() {
        let (map, land, _, _) = map_with_a_lake_on_the_coast();
        let content = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        let [clip] = content.clips() else {
            panic!("{:?}", content.clips().len())
        };
        assert!(masks_share_paths(&content, land, &clip.land));
        assert!(masks_share_paths(&content, land, &clip.holes));
        let version = map.version(land);
        assert!(
            clip.land
                .iter()
                .chain(&clip.holes)
                .all(|g| g.object.map(|o| (o.id, Some(o.version))) == Some((land, version)))
        );
    }

    /// While a gesture is live, moving the land under a Lake patches the content: the Lake's
    /// scope is masked by the Landmass's last paths, moved, and once it ends, anew.
    #[test]
    fn a_live_move_of_the_land_under_a_lake_moves_its_masks() {
        let (mut map, land, lake, _) = map_with_a_lake_on_the_coast();
        let mut scene = MapScene::new(Fonts::bundled());
        let mut roughness = RoughnessCache::new();
        let before = scene.content(&map, &mut roughness);
        let build = scene.build;
        scene.set_live(true);
        translate(&mut map, land, [30.0, 20.0]);
        scene.content(&map, &mut roughness);
        translate(&mut map, land, [5.0, -4.0]);
        let after = scene.content(&map, &mut roughness);
        assert_eq!(scene.build, build, "patched, not built again");
        assert!(std::ptr::eq(after.stamps(), before.stamps()), "Stamps kept");
        assert!(same_paths(
            &groups_of(&before, lake),
            &groups_of(&after, lake)
        ));
        let (was, now) = (&before.clips()[0], &after.clips()[0]);
        assert_eq!(was.groups, now.groups);
        assert!(!now.land.is_empty() && !now.holes.is_empty());
        assert!(same_paths(&was.land, &now.land));
        assert!(same_paths(&was.holes, &now.holes));
        assert!(
            now.land
                .iter()
                .chain(&now.holes)
                .all(|g| g.offset == [35.0, 16.0])
        );
        scene.set_live(false);
        let settled = assert_matches_fresh(&mut scene, &map, &mut roughness);
        let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
        assert_same_clips(&settled, &fresh);
        assert!(scene.offset_ids.is_empty());
    }

    /// Without a live gesture, an edit to the land under a Lake, or to the Lake, patches the
    /// content and masks the scope anew, as a fresh build would.
    #[test]
    fn editing_land_or_water_on_a_clipped_map_patches_it() {
        let edits: [fn(&mut Map, Id, Id); 3] = [
            |map, land, _| {
                map.execute(&Command::MoveNodes {
                    id: land,
                    nodes: vec![starscript_core::NodeRef {
                        part: 0,
                        ring: 0,
                        index: 0,
                    }],
                    offset: [-10.0, -5.0],
                })
                .unwrap();
            },
            |map, land, _| translate(map, land, [12.0, 3.0]),
            |map, _, lake| translate(map, lake, [-20.0, 6.0]),
        ];
        for edit in edits {
            let (mut map, land, lake, _) = map_with_a_lake_on_the_coast();
            let mut scene = MapScene::new(Fonts::bundled());
            let mut roughness = RoughnessCache::new();
            scene.content(&map, &mut roughness);
            let build = scene.build;
            edit(&mut map, land, lake);
            let patched = assert_matches_fresh(&mut scene, &map, &mut roughness);
            assert_eq!(scene.build, build, "patched, not built again");
            let fresh = MapScene::new(Fonts::bundled()).content(&map, &mut RoughnessCache::new());
            assert_same_clips(&patched, &fresh);
            let clip = &patched.clips()[0];
            assert!(masks_share_paths(&patched, land, &clip.land));
            assert!(masks_share_paths(&patched, land, &clip.holes));
        }
    }
}
