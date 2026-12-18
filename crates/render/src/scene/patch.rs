//! Bringing the last build up to date by redrawing only what an edit touched.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use starscript_core::{Id, Map, MultiPolygon, Node, ObjectKind, RoseStyle, RoughnessCache};

use super::draw::{mark_object, placement_in, rounded, stamp_draw};
use super::grid;
use super::scope::{group_clip_targets, group_opacity, masks_scopes};
use super::{CachedStamp, GroupEnd, MapScene, Place, Replacement, outline};
use crate::canvas::Content;
use crate::stamp::PlacedStamp;

impl MapScene {
    /// Ends a full build that placed `stamps` Stamps: forgets what it did not draw.
    pub(super) fn forget_unused(&mut self, stamps: usize) {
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
    pub(super) fn patch(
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
                Some(Node::Object(object)) if self.objects.contains_key(&id) => {
                    dirty.push(id);
                    // A Windrose's Asset rose draws as a Stamp, in its Stamp slot: one that
                    // gains or loses its rose has no slot to draw in, so the build fails then.
                    if let ObjectKind::Windrose(windrose) = &object.kind
                        && (matches!(windrose.rose, RoseStyle::Asset { .. })
                            || self.slot_ids.contains(&id))
                    {
                        stamp_ids.push(id);
                    }
                }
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
        // A Grid under the Stamps must stay under the new ones too.
        if grid::under_stamps(map)
            && let Some(at) = self.grid.position_in(content)
            && places.iter().any(|(end, _, _)| end.groups <= at)
        {
            return None;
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
        if !matches!(object.kind, ObjectKind::Stamp(_)) {
            return None;
        }
        let opacity = group_opacity(map, id);
        let draw = stamp_draw(&object.kind, opacity)?;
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

    /// The Stamps of `previous` with those of `ids` drawn anew in the same slots: Stamps, and
    /// Windroses' Asset roses.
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
            // A Group that sorts by depth reorders its Stamps when one moves.
            let layer = map.parent(id).and_then(|layer| map.node(layer));
            if matches!(layer, Some(Node::Group(layer)) if layer.depth_sort) {
                return None;
            }
            let slot = *slots.get(&id)?;
            let opacity = group_opacity(map, id);
            let draw = stamp_draw(&object.kind, opacity)?;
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
    pub(super) fn replacements(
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
    pub(super) fn splice(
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
pub(super) fn run_keys(map: &Map) -> HashMap<Id, Id> {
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
