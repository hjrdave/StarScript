//! Clip scopes: the Landmasses and water a Group or Object is clipped to, and their masks.

use starscript_core::{Id, Map, Node, ObjectKind, RoughnessCache};

use super::shore::strokes;
use super::{MapScene, ScopeKey, outline};
use crate::canvas::{ClipScope, Content};
use crate::color::Color;
use crate::vector::{FillRule, ObjectRef, VectorGroup};

impl MapScene {
    /// The scope `key` names, starting at group `start`.
    pub(super) fn scope(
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
    pub(super) fn lake_scope(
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
    pub(super) fn rescoped(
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
pub(super) fn masks_scopes(map: &Map, id: Id) -> bool {
    matches!(map.node(id), Some(Node::Object(o))
        if matches!(o.kind, ObjectKind::Landmass(_)) || o.kind.is_water())
}

/// The opacity `id` draws with: its own, times that of every Group above it.
pub(super) fn group_opacity(map: &Map, id: Id) -> f32 {
    let own = match map.node(id) {
        Some(Node::Object(object)) => object.opacity,
        _ => 1.0,
    };
    own * opacity_above(map, id)
}

/// The Landmasses the Groups above `id` clip it to, leaving out the Object's own Attach.
pub(super) fn group_clip_targets(map: &Map, id: Id) -> Vec<Id> {
    map.parent(id)
        .map(|group| map.clip_targets(group))
        .unwrap_or_default()
}

/// The product of the opacities of every Group above `id`.
pub(super) fn opacity_above(map: &Map, id: Id) -> f32 {
    std::iter::successors(map.parent(id), |&layer| map.parent(layer))
        .filter_map(|layer| match map.node(layer) {
            Some(Node::Group(layer)) => Some(layer.opacity),
            _ => None,
        })
        .product()
}
