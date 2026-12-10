//! Brush and lasso strokes: smoothing a stroke into a region, and the Commands that add it to
//! or cut it from an outline.

use geo::bool_ops::{FillRule, OpType};
use geo::{BooleanOps, Buffer, ChaikinSmoothing, LineString, Simplify, buffer::BufferStyle};

use crate::command::Command;
use crate::geometry::{MultiPolygon, Point, Polygon};
use crate::id::Id;
use crate::map::Map;
use crate::node::{Node, ObjectKind};
use crate::roughness::{
    Roughness, RoughnessCache, roughen, roughen_chain, roughen_from, roughen_ring_from,
};

use super::keep_coast::Origins;
use super::{
    difference, difference_with_origins, from_geo, intersects, local_cut, normalised, signed_area,
    to_geo, union, union_with_origins,
};

/// Chaikin passes over a stroke's centerline before it becomes a region. Each pass doubles
/// the points and rounds every corner.
const SMOOTHING_PASSES: usize = 2;

/// How far simplification may move a brush stroke's outline, in Canvas units: a small share of
/// the brush radius, but never finer than half a screen pixel, which nobody would see.
pub fn simplify_tolerance(radius: f64, canvas_units_per_pixel: f64) -> f64 {
    (radius * 0.04).max(canvas_units_per_pixel * 0.5)
}

/// The area a round brush of `radius` covers along `points`, with round caps and joins. A
/// single point gives a disc. This is the live preview of a stroke; [`brush_region`] is what
/// a finished stroke commits.
pub fn stroke_region(points: &[Point], radius: f64) -> MultiPolygon {
    if points.is_empty() || !(radius.is_finite() && radius > 0.0) {
        return MultiPolygon::default();
    }
    from_geo(&centerline(points).buffer_with_style(BufferStyle::new(radius)))
}

/// The region a finished brush stroke adds or erases: the centerline smoothed (Chaikin),
/// stroked with round caps and joins, and its outline simplified (Ramer–Douglas–Peucker)
/// to within `tolerance`, so stored outlines stay light and every node stays editable.
pub fn brush_region(points: &[Point], radius: f64, tolerance: f64) -> MultiPolygon {
    if points.is_empty() || !(radius.is_finite() && radius > 0.0) {
        return MultiPolygon::default();
    }
    let mut kept: Vec<Point> = Vec::with_capacity(points.len());
    for &point in points {
        // Points closer than the tolerance only add noise for the smoothing to round off.
        if kept
            .last()
            .is_none_or(|&last| distance(last, point) >= tolerance)
        {
            kept.push(point);
        }
    }
    if kept.len() > 1
        && let (Some(&last), Some(end)) = (points.last(), kept.last_mut())
    {
        *end = last;
    }
    // A lone point has no line to stroke, so it is buffered as a point: a click is a dab.
    let stroked = match kept.as_slice() {
        [only] => geo::Point::new(only[0], only[1]).buffer_with_style(BufferStyle::new(radius)),
        _ => centerline(&kept)
            .chaikin_smoothing(SMOOTHING_PASSES)
            .buffer_with_style(BufferStyle::new(radius)),
    };
    let simplified = stroked.simplify(tolerance.max(0.0));
    // Simplifying can make a ring cross itself; uniting it with nothing cleans that up.
    normalised(simplified.union(&geo::MultiPolygon::<f64>::new(Vec::new())))
}

/// The region a lasso loop encloses: a freehand path simplified to within `tolerance`, or the
/// clicked corners as they are, with any self-crossing untangled (even-odd, so a figure eight
/// is two loops). Empty when the loop encloses no area.
pub fn lasso_region(points: &[Point], tolerance: f64) -> MultiPolygon {
    if points.len() < 3 {
        return MultiPolygon::default();
    }
    let ring = LineString::from(points.to_vec());
    let ring = if tolerance > 0.0 {
        ring.simplify(tolerance)
    } else {
        ring
    };
    if ring.0.len() < 3 {
        return MultiPolygon::default();
    }
    let polygon = geo::Polygon::new(ring, Vec::new());
    normalised(
        geo::MultiPolygon::new(vec![polygon]).union(&geo::MultiPolygon::<f64>::new(Vec::new())),
    )
}

/// The largest Irregularity: the biggest lobes then reach out (or in) by half the brush radius.
pub const MAX_IRREGULARITY: f64 = 0.5;

/// Irregularity's noise: (wavelength, amplitude) octaves, the wavelength in brush radii and the
/// amplitude as a share of the largest. Lobes about a brush wide, then smaller bumps on them;
/// anything finer is left to Roughness, which would only add stored points here.
const IRREGULARITY_OCTAVES: [(f64, f64); 2] = [(2.2, 1.0), (1.0, 0.45)];

/// How far apart, in brush radii, points are put along an outline before it is pushed about,
/// so that every lobe has points to move.
const IRREGULARITY_SPACING: f64 = 0.2;

/// Holes smaller than this share of the brush's disc are dropped from an irregular stroke: they
/// are slivers where the outline folded back on itself, not shapes anyone painted.
const MIN_HOLE_SHARE: f64 = 0.02;

/// The region a finished brush stroke adds or erases with Irregularity: [`brush_region`] with
/// its outline pushed out and in, at brush scale, by smooth noise that `seed` picks. The noise
/// is periodic around each ring, so the rings close without a seam. `irregularity` is the
/// largest push as a share of `radius`, up to [`MAX_IRREGULARITY`]; zero (or anything not
/// positive) gives exactly [`brush_region`]. The pushed outline is simplified to within
/// `tolerance` and untangled, so it is a valid stored outline like any other.
pub fn irregular_region(
    points: &[Point],
    radius: f64,
    tolerance: f64,
    irregularity: f64,
    seed: u32,
) -> MultiPolygon {
    let region = brush_region(points, radius, tolerance);
    if region.is_empty() || irregularity.is_nan() || irregularity <= 0.0 {
        return region;
    }
    let irregularity = irregularity.min(MAX_IRREGULARITY);
    let mut phases = Phases::new(seed);
    let pushed = MultiPolygon(
        region
            .0
            .iter()
            .map(|polygon| Polygon {
                exterior: push_ring(&polygon.exterior, radius, irregularity, &mut phases),
                holes: polygon
                    .holes
                    .iter()
                    .map(|hole| push_ring(hole, radius, irregularity, &mut phases))
                    .collect(),
            })
            .collect(),
    );
    let simplified = to_geo(&pushed).simplify(tolerance.max(0.0));
    let mut untangled = normalised(simplified.union(&geo::MultiPolygon::<f64>::new(Vec::new())));
    let min_hole = MIN_HOLE_SHARE * std::f64::consts::PI * radius * radius;
    for polygon in &mut untangled.0 {
        polygon
            .holes
            .retain(|hole| signed_area(hole).abs() >= min_hole);
    }
    untangled
}

/// `ring` pushed along its normals by the Irregularity noise. Each octave makes a whole number
/// of waves around the ring, so the last point meets the first.
fn push_ring(ring: &[Point], radius: f64, irregularity: f64, phases: &mut Phases) -> Vec<Point> {
    let step = radius * IRREGULARITY_SPACING;
    let mut dense: Vec<Point> = Vec::new();
    for (i, &a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        // At most a few thousand points per edge, whatever the radius.
        let pieces = (distance(a, b) / step).ceil().clamp(1.0, 4096.0) as usize;
        for k in 0..pieces {
            let t = k as f64 / pieces as f64;
            dense.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    let n = dense.len();
    let mut along = Vec::with_capacity(n);
    let mut length = 0.0;
    for (i, &p) in dense.iter().enumerate() {
        along.push(length);
        length += distance(p, dense[(i + 1) % n]);
    }
    if length.is_nan() || length <= 0.0 {
        return ring.to_vec();
    }
    let amplitude = radius * irregularity;
    let waves: Vec<(f64, f64, f64)> = IRREGULARITY_OCTAVES
        .iter()
        .map(|&(wavelength, share)| {
            let cycles = (length / (wavelength * radius)).round().max(1.0);
            (cycles, share * amplitude, phases.next())
        })
        .collect();
    (0..n)
        .map(|i| {
            let (prev, p, next) = (dense[(i + n - 1) % n], dense[i], dense[(i + 1) % n]);
            let (tx, ty) = (next[0] - prev[0], next[1] - prev[1]);
            let tangent = tx.hypot(ty);
            if tangent == 0.0 {
                return p;
            }
            let angle = std::f64::consts::TAU * along[i] / length;
            let push: f64 = waves
                .iter()
                .map(|&(cycles, size, phase)| size * (cycles * angle + phase).sin())
                .sum();
            [p[0] + ty / tangent * push, p[1] - tx / tangent * push]
        })
        .collect()
}

/// The phases of the Irregularity noise's waves, a seeded stream (splitmix64).
struct Phases(u64);

impl Phases {
    fn new(seed: u32) -> Self {
        Self(u64::from(seed))
    }

    /// The next phase, in radians.
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1_u64 << 53) as f64 * std::f64::consts::TAU
    }
}

/// One finished land brush stroke, ready to become a Command.
#[derive(Clone, PartialEq, Debug)]
pub struct BrushStroke {
    /// What the stroke covers, from [`brush_region`] or [`irregular_region`].
    pub region: MultiPolygon,
    /// Where the stroke began, in Canvas units.
    pub start: Point,
    /// Erasing (the modifier was held) rather than adding.
    pub erase: bool,
}

/// What a land brush stroke does, given the editor's Selection and the active Group (`None` for
/// the top level):
///
/// The land brush only makes or changes Landmasses; a selected Lake or any other Object is
/// ignored (the water brush, [`water_command`], is for Lakes).
///
/// - **Add** merges into the selected Landmass (the last selected, if several). With none
///   selected, it merges into the topmost Landmass under the stroke's start, or creates a
///   Landmass with id `new_id` in the active Group, or at the top level, if the stroke starts
///   on water.
/// - **Erase** cuts the stroke out of the selected Landmasses, or with none selected, out of
///   every Landmass directly in the active Group (or at the top level) that it touches.
///
/// Returns `None` when an erase touches nothing. An `active_group` that is not a Group on the
/// Map counts as the top level. Locked targets are kept, so the Command fails and says why.
pub fn brush_command(
    map: &Map,
    roughness: &mut RoughnessCache,
    selection: &[Id],
    active_group: Option<Id>,
    stroke: BrushStroke,
    new_id: Id,
) -> Option<Command> {
    let selected = |want: fn(&ObjectKind) -> bool| -> Vec<Id> {
        selection
            .iter()
            .copied()
            .filter(|&id| matches!(map.node(id), Some(Node::Object(o)) if want(&o.kind)))
            .collect()
    };
    let is_landmass = |kind: &ObjectKind| matches!(kind, ObjectKind::Landmass(_));
    let group = group_on(map, active_group);
    let BrushStroke {
        region,
        start,
        erase,
    } = stroke;

    if erase {
        let selected_land = selected(is_landmass);
        let ids = if selected_land.is_empty() {
            let touched = map
                .landmasses_in(group)
                .into_iter()
                .filter(|&id| match map.node(id) {
                    Some(Node::Object(o)) => o
                        .kind
                        .geometry()
                        .is_some_and(|geometry| intersects(geometry, &region)),
                    _ => false,
                })
                .collect();
            map.stacked(group, touched)
        } else {
            selected_land
        };
        return (!ids.is_empty()).then_some(Command::SubtractRegion { ids, region });
    }

    Some(match paint_target(map, roughness, selection, start) {
        Some(id) => Command::AddRegion { id, region },
        None => Command::CreateLandmass {
            id: new_id,
            parent: group,
            index: None,
            geometry: region,
            fill: None,
        },
    })
}

/// The Landmass a land brush stroke that adds land merges into, by the rules of
/// [`brush_command`]: the last selected Landmass, or the topmost one under `start`. `None` when
/// the stroke makes a new Landmass.
pub(super) fn paint_target(
    map: &Map,
    roughness: &mut RoughnessCache,
    selection: &[Id],
    start: Point,
) -> Option<Id> {
    let is_landmass = |id: Id| matches!(map.node(id), Some(Node::Object(o)) if matches!(o.kind, ObjectKind::Landmass(_)));
    if let Some(&id) = selection.iter().rev().find(|&&id| is_landmass(id)) {
        return Some(id);
    }
    map.draw_order().into_iter().rev().find(|&id| {
        is_landmass(id)
            && roughness
                .outline(map, id)
                .is_some_and(|outline| outline.contains(start))
    })
}

/// `group` if it is a Group on the Map, else `None`: the top level.
pub(super) fn group_on(map: &Map, group: Option<Id>) -> Option<Id> {
    group.filter(|&id| matches!(map.node(id), Some(Node::Group(_))))
}

/// What a Water Brush stroke does, given the editor's Selection (#1005):
///
/// - **Add** merges into the selected Lake (the last selected, if several), wherever the
///   stroke is, as the Land Brush does with the selected Landmass. With no Lake selected, it
///   merges into the topmost Lake under the stroke's start, or creates a Lake with id `new_id`
///   in `group` (`None`, or anything but a Group, for the top level). Narrow strokes make
///   rivers and wide ones lakes; both are Lakes, drawn above land.
/// - **Erase** cuts the stroke out of the selected Lakes and Rivers, or with none selected,
///   out of every Lake and River it touches. A River's path is cut where the stroke crosses
///   it ([`crate::River::cut_by`]): what is left of it stays that River, each further piece becomes
///   a River of its own just above it, and a River with nothing left is deleted.
///
/// Returns the Commands to run in order, as one Undo step: none when an erase touches
/// nothing, else a single Command for an add. Locked targets are kept, so the Command fails
/// and says why.
pub fn water_command(
    map: &Map,
    roughness: &mut RoughnessCache,
    selection: &[Id],
    group: Option<Id>,
    stroke: BrushStroke,
    new_id: Id,
) -> Vec<Command> {
    let kind_of = |id: Id| match map.node(id) {
        Some(Node::Object(o)) => Some(&o.kind),
        _ => None,
    };
    let is_lake = |id: Id| matches!(kind_of(id), Some(ObjectKind::Lake(_)));
    let BrushStroke {
        region,
        start,
        erase,
    } = stroke;

    if erase {
        let is_water = |id: Id| matches!(kind_of(id), Some(kind) if kind.is_water());
        let mut ids: Vec<Id> = selection
            .iter()
            .copied()
            .filter(|&id| is_water(id))
            .collect();
        if ids.is_empty() {
            ids = map
                .draw_order()
                .into_iter()
                .filter(|&id| {
                    is_water(id)
                        && kind_of(id)
                            .and_then(ObjectKind::geometry)
                            .is_some_and(|geometry| intersects(geometry, &region))
                })
                .collect();
        }
        let (lakes, rivers): (Vec<Id>, Vec<Id>) = ids.into_iter().partition(|&id| is_lake(id));
        let mut commands = Vec::new();
        if !lakes.is_empty() {
            commands.push(Command::SubtractRegion {
                ids: lakes,
                region: region.clone(),
            });
        }
        for id in rivers {
            commands.extend(cut_river(map, id, &region));
        }
        return commands;
    }

    let target = selection
        .iter()
        .rev()
        .copied()
        .find(|&id| is_lake(id))
        .or_else(|| {
            map.draw_order().into_iter().rev().find(|&id| {
                is_lake(id)
                    && roughness
                        .outline(map, id)
                        .is_some_and(|outline| outline.contains(start))
            })
        });
    vec![match target {
        Some(id) => Command::AddRegion { id, region },
        None => Command::CreateLake {
            id: new_id,
            parent: group_on(map, group),
            index: None,
            geometry: region,
            fill: None,
        },
    }]
}

/// The Commands that cut `region` out of River `id`'s path: none when the path doesn't enter
/// it, a Delete when nothing is left, else a SetRiver with the first piece and a CreateRiver
/// for each further piece, stacked just above the River in its Group.
fn cut_river(map: &Map, id: Id, region: &MultiPolygon) -> Vec<Command> {
    let Some(Node::Object(object)) = map.node(id) else {
        return Vec::new();
    };
    let ObjectKind::River(river) = &object.kind else {
        return Vec::new();
    };
    let Some(pieces) = river.cut_by(region) else {
        return Vec::new();
    };
    let mut pieces = pieces.into_iter();
    let Some(first) = pieces.next() else {
        return vec![Command::Delete { ids: vec![id] }];
    };
    let mut commands = vec![Command::SetRiver {
        id,
        river: Box::new((**river).clone().with_path(first)),
    }];
    let parent = map.parent(id);
    let index = map
        .children(parent)
        .iter()
        .position(|&child| child == id)
        .map(|index| index + 1);
    // Each further piece goes just above the last, so they keep the order of the path.
    for (offset, piece) in pieces.enumerate() {
        commands.push(Command::CreateRiver {
            id: Id::new(),
            parent,
            index: index.map(|index| index + offset),
            river: Box::new((**river).clone().with_path(piece).with_open_source(false)),
        });
    }
    commands
}

/// The live preview of a Water Brush stroke's `commands` (from [`water_command`]): the area
/// it adds, or what it takes away from Lakes and Rivers. A River's part is what its outline
/// loses: the old outline less the outlines of the pieces it is cut into. `None` when
/// nothing changes.
pub fn water_preview(
    map: &Map,
    roughness: &mut RoughnessCache,
    commands: &[Command],
) -> Option<MultiPolygon> {
    let mut area = MultiPolygon::default();
    let mut before = MultiPolygon::default();
    let mut after = MultiPolygon::default();
    for command in commands {
        match command {
            Command::SetRiver { id, river } => {
                before = union(&before, river_outline(map, *id)?);
                after = union(&after, river.outline());
            }
            Command::Delete { ids } => {
                for &id in ids {
                    before = union(&before, river_outline(map, id)?);
                }
            }
            Command::CreateRiver { river, .. } => after = union(&after, river.outline()),
            command => {
                if let Some(part) = preview_area(map, roughness, command) {
                    area = union(&area, &part);
                }
            }
        }
    }
    area = union(&area, &difference(&before, &after));
    (!area.is_empty()).then_some(area)
}

/// The outline of River `id`, if it is one.
fn river_outline(map: &Map, id: Id) -> Option<&MultiPolygon> {
    match map.node(id) {
        Some(Node::Object(o)) => match &o.kind {
            ObjectKind::River(river) => Some(river.outline()),
            _ => None,
        },
        _ => None,
    }
}

/// The live preview of a brush stroke: the area, with its rough shoreline, that `command` (from
/// [`brush_command`] or [`water_command`]) adds to the Map (an add) or takes away (an erase).
/// It is made from the same unions and differences the Command runs, then roughened as a
/// render does, so the outline the user sees while painting is the one the stroke commits.
/// `None` for any other Command, or when nothing changes.
pub fn preview_area(
    map: &Map,
    roughness: &mut RoughnessCache,
    command: &Command,
) -> Option<MultiPolygon> {
    let area = match command {
        Command::CreateLandmass { geometry, .. } | Command::CreateLake { geometry, .. } => {
            roughen(geometry, &map.defaults.roughness)
        }
        Command::AddRegion { id, region } => {
            let (geometry, origin) = outline_of(map, *id)?;
            let rough = map.roughness(*id)?;
            let (after, origins) = union_with_origins(geometry, region);
            let before = roughness.outline(map, *id)?;
            match changed_loops(geometry, &after, &origins, rough, origin) {
                Some(loops) => between(&loops, false),
                None => between(&whole_loops(&after, &before, rough, origin), false),
            }
        }
        Command::SubtractRegion { ids, region } => {
            let mut removed = MultiPolygon::default();
            for &id in ids {
                let Some((geometry, origin)) = outline_of(map, id) else {
                    continue;
                };
                if !intersects(geometry, region) {
                    continue;
                }
                let rough = map.roughness(id)?;
                let cut = difference(geometry, region);
                let gone = match removed_inside(geometry, &cut, region, rough, origin) {
                    Some(gone) => gone,
                    None => {
                        let (cut, origins) = difference_with_origins(geometry, region);
                        let before = roughness.outline(map, id)?;
                        match changed_loops(geometry, &cut, &origins, rough, origin) {
                            Some(loops) => between(&loops, true),
                            None => between(&whole_loops(&cut, &before, rough, origin), true),
                        }
                    }
                };
                removed = union(&removed, &gone);
            }
            removed
        }
        _ => return None,
    };
    (!area.is_empty()).then_some(area)
}

/// What cutting `geometry` down to `cut` takes away, roughened, worked out from the holes alone
/// (#696): the new water, less the water and the land that were already there. Only when the
/// cut kept every part's exterior as it was and each exterior stays clear of `region` by twice
/// the Roughness, as both rings move by up to its amount; `None` otherwise. The roughened coast
/// is then the same before and after, so it needn't be roughened or cut at all.
fn removed_inside(
    geometry: &MultiPolygon,
    cut: &MultiPolygon,
    region: &MultiPolygon,
    rough: &Roughness,
    origin: Point,
) -> Option<MultiPolygon> {
    let bounds = region.bounds()?;
    let reach = 2.0 * rough.amount.max(0.0);
    if !geometry
        .0
        .iter()
        .all(|part| local_cut::stays_clear(&part.exterior, region, bounds, reach))
    {
        return None;
    }
    // Each part's exterior, in order; a part between two is land the cut left inside water.
    let mut islands: Vec<&Polygon> = Vec::new();
    let mut holes_after: Vec<&Vec<Point>> = Vec::new();
    let mut next = 0;
    for part in &geometry.0 {
        let found = next
            + cut
                .0
                .get(next..)?
                .iter()
                .position(|p| p.exterior == part.exterior)?;
        islands.extend(&cut.0[next..found]);
        holes_after.extend(&cut.0[found].holes);
        next = found + 1;
    }
    islands.extend(&cut.0[next..]);
    let holes_before: Vec<&Vec<Point>> = geometry.0.iter().flat_map(|p| &p.holes).collect();
    // A hole both before and after is water either way, and leaves the result alone.
    let new = holes_after.iter().filter(|h| !holes_before.contains(h));
    let old = holes_before.iter().filter(|h| !holes_after.contains(h));

    let rough_ring = |ring: &[Point]| roughen_ring_from(ring, rough, origin);
    let water = |ring: &[Point]| {
        MultiPolygon(vec![Polygon {
            exterior: rough_ring(ring).into_iter().rev().collect(),
            holes: Vec::new(),
        }])
    };
    let gained = new.fold(MultiPolygon::default(), |all, hole| {
        union(&all, &water(hole))
    });
    let kept = old.fold(MultiPolygon::default(), |all, hole| {
        union(&all, &water(hole))
    });
    let kept = islands.into_iter().fold(kept, |all, island| {
        let land = Polygon {
            exterior: rough_ring(&island.exterior),
            holes: island.holes.iter().map(|hole| rough_ring(hole)).collect(),
        };
        union(&all, &MultiPolygon(vec![land]))
    });
    Some(difference(&gained, &kept))
}

/// Closed loops around everything an edit changed in the roughened coast, from `before` to
/// `after` (whose vertices `origins` traces back to `before`'s), without roughening or comparing
/// the coast the edit left alone (#729). Each stretch of a ring that changed is the new rough
/// coast between two unchanged vertices, back along the old one between the same two. Rings
/// all new are loops as they are, and rings gone are loops run backwards.
///
/// Both sides are roughened from `origin`, the Object's
/// [`roughness_origin`](ObjectKind::roughness_origin), which the edit keeps even when it moves
/// the first vertex (#736). `None` when this can't be worked out locally: the edit split a ring
/// or joined two.
fn changed_loops(
    before: &MultiPolygon,
    after: &MultiPolygon,
    origins: &Origins,
    rough: &Roughness,
    origin: Point,
) -> Option<Vec<Vec<Point>>> {
    let old: Vec<&[Point]> = before.0.iter().flat_map(Polygon::rings).collect();
    let new: Vec<&[Point]> = after.0.iter().flat_map(Polygon::rings).collect();
    if new.len() != origins.len() {
        return None;
    }
    let mut used = vec![false; old.len()];
    let mut loops = Vec::new();
    for (ring, from) in new.iter().zip(origins) {
        let mut rings = from.iter().flatten().map(|&(r, _)| r);
        let Some(r) = rings.next() else {
            loops.push(roughen_ring_from(ring, rough, origin));
            continue;
        };
        if rings.any(|other| other != r) || std::mem::replace(&mut used[r], true) {
            return None;
        }
        loops.extend(stretch_loops(old[r], ring, from, rough, origin)?);
    }
    for (r, ring) in old.iter().enumerate() {
        if !used[r] {
            let mut gone = roughen_ring_from(ring, rough, origin);
            gone.reverse();
            loops.push(gone);
        }
    }
    Some(loops)
}

/// The loops of [`changed_loops`] for one ring of the edited outline and the ring `old` it came
/// from (`from` gives each vertex's index there).
fn stretch_loops(
    old: &[Point],
    ring: &[Point],
    from: &[Option<(usize, usize)>],
    rough: &Roughness,
    origin: Point,
) -> Option<Vec<Vec<Point>>> {
    let (n, m) = (old.len(), ring.len());
    let index = |k: usize| from[k % m].map(|(_, i)| i);
    // The edge from vertex k to the next is the old coast's, unchanged.
    let steady = |k: usize| match (index(k), index(k + 1)) {
        (Some(i), Some(j)) => j == (i + 1) % n,
        _ => false,
    };
    let Some(start) = (0..m).find(|&k| steady(k)) else {
        // Nothing of the old ring is left as it was: the whole ring is the change.
        let mut gone = roughen_ring_from(old, rough, origin);
        gone.reverse();
        return Some(vec![roughen_ring_from(ring, rough, origin), gone]);
    };
    let mut loops = Vec::new();
    let mut k = start;
    while k < start + m {
        if steady(k) {
            k += 1;
            continue;
        }
        // A stretch from vertex k (on the old coast: the edge before it was steady) to the
        // next vertex on the old coast whose following edge is steady again.
        let begin = k;
        let mut end = k + 1;
        while !(index(end).is_some() && steady(end)) {
            end += 1;
            if end > begin + m {
                return None;
            }
        }
        let (i, j) = (index(begin)?, index(end)?);
        let new_chain: Vec<Point> = (begin..=end).map(|t| ring[t % m]).collect();
        let span = match (j + n - i) % n {
            0 => n,
            span => span,
        };
        let old_chain: Vec<Point> = (0..=span).map(|t| old[(i + t) % n]).collect();
        let mut lap = roughen_chain(&new_chain, rough, origin);
        let back = roughen_chain(&old_chain, rough, origin);
        lap.extend(back.iter().rev().skip(1).take(back.len().saturating_sub(2)));
        loops.push(lap);
        k = end;
    }
    Some(loops)
}

/// What the edit [`changed_loops`] traced changed, on one side: the land it took away if
/// `taken`, else the land it added. Land lies left of every stored ring, so the loops wind once
/// anticlockwise around land added and once clockwise around land taken away.
fn between(loops: &[Vec<Point>], taken: bool) -> MultiPolygon {
    winding(
        loops,
        if taken {
            FillRule::Negative
        } else {
            FillRule::Positive
        },
    )
}

/// Loops for [`between`] when [`changed_loops`] can't find the stretches that changed: every
/// ring of `after` roughened, and every ring of `before` (already roughened) run backwards.
/// Exact, but the whole coast goes through the boolean. Comparing the two roughened coasts
/// with a plain difference is not exact now that they share long stretches vertex for vertex
/// (#729): i_overlay then gives some of the change to the wrong side.
fn whole_loops(
    after: &MultiPolygon,
    before: &MultiPolygon,
    rough: &Roughness,
    origin: Point,
) -> Vec<Vec<Point>> {
    let mut loops: Vec<Vec<Point>> = roughen_from(after, rough, origin)
        .0
        .iter()
        .flat_map(Polygon::rings)
        .map(<[Point]>::to_vec)
        .collect();
    loops.extend(
        before
            .0
            .iter()
            .flat_map(Polygon::rings)
            .map(|ring| ring.iter().rev().copied().collect()),
    );
    loops
}

/// The area the closed `loops` cover, filled by `rule`.
fn winding(loops: &[Vec<Point>], rule: FillRule) -> MultiPolygon {
    let rings = MultiPolygon(
        loops
            .iter()
            .filter(|ring| ring.len() >= 3)
            .map(|ring| Polygon {
                exterior: ring.clone(),
                holes: Vec::new(),
            })
            .collect(),
    );
    normalised(to_geo(&rings).boolean_op_with_fill_rule(
        &geo::MultiPolygon::new(Vec::new()),
        OpType::Union,
        rule,
    ))
}

/// The outline of Landmass or Lake `id`, and where its Roughness is measured from.
fn outline_of(map: &Map, id: Id) -> Option<(&MultiPolygon, Point)> {
    match map.node(id)? {
        Node::Object(o) => Some((o.kind.geometry()?, o.kind.roughness_origin()?)),
        _ => None,
    }
}

fn centerline(points: &[Point]) -> LineString<f64> {
    LineString::from(points.to_vec())
}

fn distance(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f64, y: f64, size: f64) -> MultiPolygon {
        MultiPolygon(vec![Polygon {
            exterior: vec![[x, y], [x + size, y], [x + size, y + size], [x, y + size]],
            holes: Vec::new(),
        }])
    }

    fn area(region: &MultiPolygon) -> f64 {
        region
            .0
            .iter()
            .flat_map(Polygon::rings)
            .map(signed_area)
            .sum()
    }

    /// The loops' added land less their lost land is how much the roughened coast grew, by the
    /// shoelace formula: the local preview agrees with the coasts it stands for.
    #[test]
    fn the_changed_loops_account_for_exactly_the_change_in_rough_land() {
        let rough = Roughness::new(8.0, 25.0, 7);
        let land = difference(&square(100.0, 100.0, 600.0), &square(500.0, 500.0, 60.0));
        let edits: [(MultiPolygon, bool); 4] = [
            (square(660.0, 150.0, 80.0), true),
            (stroke_region(&[[300.0, 100.0], [500.0, 90.0]], 25.0), true),
            (square(490.0, 490.0, 80.0), true),
            (
                stroke_region(&[[400.0, 100.0], [420.0, 140.0]], 30.0),
                false,
            ),
        ];
        for (region, add) in edits {
            let (after, origins) = if add {
                union_with_origins(&land, &region)
            } else {
                difference_with_origins(&land, &region)
            };
            let origin = crate::roughness::first_vertex(&land);
            let loops =
                changed_loops(&land, &after, &origins, &rough, origin).expect("worked out locally");
            let before = roughen(&land, &rough);
            let grew = area(&roughen_from(&after, &rough, origin)) - area(&before);
            let added = area(&between(&loops, false));
            let taken = area(&between(&loops, true));
            assert!(added + taken > 0.0, "add = {add}");
            // To i_overlay's accuracy on jagged loops; the whole-coast boolean this replaces was
            // off by over 1% of the change here.
            assert!(
                (added - taken - grew).abs() < 1e-4 * (added + taken),
                "add = {add}: added {added} less taken {taken} vs grew {grew}"
            );
        }
    }
}
