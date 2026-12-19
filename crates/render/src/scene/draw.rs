//! Drawing one Object: its fills, strokes and Shore effects, or its last groups moved.

use std::sync::Arc;

use starscript_core::{
    Id, Landmass, Map, Membership, MultiPolygon, Node, ObjectKind, RoughnessCache,
};

use super::path;
use super::paths::{coast_paths, lines_path, polygon_path, region_path};
use super::scale_bar;
use super::scope::group_opacity;
use super::shore::{glow_groups, line_groups, ripple_groups, shading_groups, strokes, wave_groups};
use super::windrose;
use super::{CachedStamp, Drawn, Look, MapScene, OutlinePaths, Place, Stretch, outline};
use crate::color::ColorExt as _;
use crate::shore_rings::shading_bands;
use crate::stamp::{PlacedStamp, StampDraw};
use crate::vector::{FillRule, ObjectRef, Placement, VectorGroup};

impl MapScene {
    /// Adds the ripples of `sibling`, which draw beneath every fill of its Group.
    pub(super) fn ripples(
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

    /// Adds what the Object `id` draws, faded by the opacity of the Groups holding it.
    pub(super) fn draw(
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
            ObjectKind::Path(path) => groups.extend(path::group(path, opacity)),
            ObjectKind::ScaleBar(bar) => {
                let scale = &map.canvas().scale;
                groups.extend(scale_bar::group(&mut self.fonts, bar, scale, opacity));
            }
            ObjectKind::Stamp(_) | ObjectKind::Windrose(_) => {
                if let ObjectKind::Windrose(windrose) = &object.kind {
                    self.windroses.insert(id);
                    let canvas = map.canvas().rect();
                    let area = self.rhumb_window.unwrap_or(canvas);
                    groups.extend(windrose::groups(windrose, canvas, area, opacity));
                }
                let Some(draw) = self.cached_stamp(map, id, &object.kind, opacity) else {
                    return;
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

    /// What the Stamp, or the Windrose's Asset rose, `id` of `kind` draws at `opacity`: the
    /// draw kept from before if it has not changed since. `None` for a Windrose's star.
    pub(super) fn cached_stamp(
        &mut self,
        map: &Map,
        id: Id,
        kind: &ObjectKind,
        opacity: f32,
    ) -> Option<Arc<StampDraw>> {
        let version = map.version(id).unwrap_or_default();
        let build = self.build;
        if let Some(cached) = self.stamps.get_mut(&id)
            && cached.version == version
            && cached.opacity == opacity
        {
            cached.build = build;
            return Some(cached.draw.clone());
        }
        let draw = stamp_draw(kind, opacity)?;
        self.stamps.insert(
            id,
            CachedStamp {
                version,
                opacity,
                build,
                draw: draw.clone(),
            },
        );
        Some(draw)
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
    pub(super) fn outline_paths_for(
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

/// Whether `id`'s shading rings are rounded: all but a River's (see [`shading_rings`](crate::shore_rings::shading_rings)).
pub(super) fn rounded(map: &Map, id: Id) -> bool {
    !matches!(map.node(id), Some(Node::Object(o)) if matches!(o.kind, ObjectKind::River(_)))
}

/// What the Stamp draws, faded by `opacity` as well as its own, or a Windrose's Asset rose
/// faded by `opacity`. `None` for a Windrose's star, and for any other kind.
pub(super) fn stamp_draw(kind: &ObjectKind, opacity: f32) -> Option<Arc<StampDraw>> {
    let stamp = match kind {
        ObjectKind::Stamp(stamp) => stamp,
        ObjectKind::Windrose(windrose) => {
            return windrose::rose_stamp(windrose, opacity).map(Arc::new);
        }
        _ => return None,
    };
    Some(Arc::new(StampDraw {
        asset: stamp.asset.clone(),
        position: stamp.position,
        scale: stamp.scale,
        rotation: stamp.rotation,
        flip: stamp.flip,
        tint: stamp.tint,
        fill: stamp.fill.unwrap_or(Landmass::DEFAULT_FILL),
        opacity: stamp.opacity * opacity,
        fit: None,
    }))
}

/// Records that `groups` draw Object `id`, at its current version.
pub(super) fn mark_object(map: &Map, id: Id, placement: Placement, groups: &mut [VectorGroup]) {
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

/// Where the Object `id` is drawn: the board that clips it, or none. Artboards are counted
/// in the Map's order without the Canvas, as [`CanvasScene::for_map`](crate::CanvasScene::for_map) lists them.
fn placement_of(map: &Map, id: Id) -> Placement {
    match map.node(id) {
        Some(Node::Object(object)) => placement_in(map, object.membership),
        _ => Placement::Canvas,
    }
}

/// Where an Object with `membership` is drawn.
pub(super) fn placement_in(map: &Map, membership: Membership) -> Placement {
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
