//! Tessellation of groups, merged into draws and split to fit the device's buffers.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use lyon::tessellation::{
    BuffersBuilder, FillOptions, FillTessellator, FillVertex, LineCap, LineJoin, StrokeOptions,
    StrokeTessellator, StrokeVertex, VertexBuffers,
};
use starscript_core::{
    FillStyle, Id, MAX_GRAIN_SIZE, MAX_MOTTLE_SCALE, MAX_TEXTURE_SCALE, MIN_GRAIN_SIZE,
    MIN_MOTTLE_SCALE, MIN_TEXTURE_SCALE,
};

use super::cache::{Previous, TessellationCache, mesh_object};
use super::{ObjectRef, Paint, VectorGroup, VectorShape, tessellated_width};
use crate::color::ColorExt as _;
use crate::fill_texture::slot_for;
use crate::profile::{self, Stage};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct Vertex {
    /// Where a fill vertex is drawn, or where a stroke vertex sits on its path (the shader
    /// moves it out along its normal by half the stroke's width; ADR 0021).
    pub(super) position: [f32; 2],
    color: [f32; 4],
    /// A fill's grain and mottle settings, packed as the shader unpacks them (see
    /// [`pack_style`]). A stroke's normal, as two f16 values (x, then y).
    look: [u8; 4],
    /// A fill's mottle colour (sRGB) and the byte that offsets its patches. A stroke's width
    /// slot, as a little-endian `u32`: an index into the width buffer.
    tint: [u8; 4],
    /// A fill's texture: its slot (0 for none), its amount and its scale (see
    /// [`pack_texture`]). The fourth byte is [`STROKE`] for a stroke vertex, [`CLOUDY`] for a
    /// fill with a cloudy mottle, else 0.
    texture: [u8; 4],
}

/// The fourth byte of a stroke vertex's `texture`, which tells the shader to read `look` and
/// `tint` as a normal and a width slot. `fill.wgsl` checks for the same value.
const STROKE: u8 = 1;

/// The fourth byte of a fill vertex's `texture` when its mottle is cloudy (issue 921), which
/// `fill.wgsl` also checks for.
const CLOUDY: u8 = 2;

impl Vertex {
    /// A stroke vertex at `on_path`, moved out along `normal` by half the width in `slot`.
    fn stroke(on_path: [f32; 2], normal: [f32; 2], color: [f32; 4], slot: u32) -> Self {
        let [x, y] = normal.map(f16_bits);
        let [x0, x1] = x.to_le_bytes();
        let [y0, y1] = y.to_le_bytes();
        Self {
            position: on_path,
            color,
            look: [x0, x1, y0, y1],
            tint: slot.to_le_bytes(),
            texture: [0, 0, 0, STROKE],
        }
    }

    pub(super) fn is_stroke(&self) -> bool {
        self.texture[3] == STROKE
    }

    /// The index of a stroke vertex's width in the width buffer.
    pub(super) fn width_slot(&self) -> u32 {
        u32::from_le_bytes(self.tint)
    }

    /// The vertex pointing at width slot `slot`, if it is a stroke vertex.
    fn with_width_slot(mut self, slot: u32) -> Self {
        if self.is_stroke() {
            self.tint = slot.to_le_bytes();
        }
        self
    }

    /// The vertex with its width slot moved on by `base`, as when its mesh's widths are put
    /// after others in one width buffer. A fill vertex is left as it is.
    pub(super) fn rebased(mut self, base: u32) -> Self {
        if self.is_stroke() {
            self.tint = (self.width_slot() + base).to_le_bytes();
        }
        self
    }

    /// `vertices`, rebased by `base` as [`Vertex::rebased`] does, added to `out`. It has no
    /// branch per vertex, so it keeps up with a plain copy of a large mesh.
    pub(super) fn extend_rebased(out: &mut Vec<Vertex>, vertices: &[Vertex], base: u32) {
        out.extend(vertices.iter().map(|vertex| {
            let mut vertex = *vertex;
            let stroke = u32::from(vertex.texture[3] == STROKE);
            vertex.tint = (u32::from_le_bytes(vertex.tint) + base * stroke).to_le_bytes();
            vertex
        }));
    }

    /// A stroke vertex's normal, as the shader reads it.
    fn normal(&self) -> [f32; 2] {
        [
            f16_value(u16::from_le_bytes([self.look[0], self.look[1]])),
            f16_value(u16::from_le_bytes([self.look[2], self.look[3]])),
        ]
    }

    /// Where the vertex is drawn, as the shader works it out, with `widths` as the width
    /// buffer.
    pub(super) fn drawn_position(&self, widths: &[f32]) -> [f32; 2] {
        if !self.is_stroke() {
            return self.position;
        }
        let half = widths
            .get(self.width_slot() as usize)
            .copied()
            .unwrap_or(0.0)
            * 0.5;
        let [nx, ny] = self.normal();
        [self.position[0] + nx * half, self.position[1] + ny * half]
    }
}

/// `value` as the bits of an f16, rounded to the nearest (ties to even), as the shader's
/// `unpack2x16float` reads them. Too big gives infinity.
fn f16_bits(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xff) as i32;
    let mantissa = bits & 0x7f_ffff;
    if exponent == 0xff {
        return sign | 0x7c00 | if mantissa == 0 { 0 } else { 0x200 };
    }
    let half_exponent = exponent - 127 + 15;
    if half_exponent >= 0x1f {
        return sign | 0x7c00;
    }
    // Drops the low `shift` bits of `value`, rounding to the nearest, ties to even.
    let round = |value: u32, shift: u32| {
        let kept = value >> shift;
        let rest = value & ((1 << shift) - 1);
        let halfway = 1 << (shift - 1);
        kept + u32::from(rest > halfway || (rest == halfway && kept & 1 == 1))
    };
    if half_exponent <= 0 {
        // Subnormal: the implicit bit shows, and the value is a multiple of 2^-24.
        if half_exponent < -10 {
            return sign;
        }
        return sign | round(mantissa | 0x80_0000, (14 - half_exponent) as u32) as u16;
    }
    // A carry out of the mantissa moves into the exponent, which is what rounding up wants.
    sign | round(((half_exponent as u32) << 23) | mantissa, 13) as u16
}

/// The value of f16 `bits`.
fn f16_value(bits: u16) -> f32 {
    let sign = if bits & 0x8000 == 0 { 1.0 } else { -1.0 };
    let exponent = i32::from((bits >> 10) & 0x1f);
    let mantissa = f32::from(bits & 0x3ff);
    sign * match exponent {
        0 => mantissa * 2f32.powi(-24),
        0x1f if mantissa == 0.0 => f32::INFINITY,
        0x1f => f32::NAN,
        _ => (1.0 + mantissa / 1024.0) * 2f32.powi(exponent - 15),
    }
}

/// A value on a log scale from `min` to `max`, as a byte. The shader undoes it with
/// `min * pow(max / min, byte / 255)`, so the ranges here and in `fill.wgsl` must agree.
fn log_byte(value: f64, min: f64, max: f64) -> u8 {
    ((value / min).ln() / (max / min).ln() * 255.0)
        .round()
        .clamp(0.0, 255.0) as u8
}

/// A fraction from 0 to 1 as a byte.
fn unit_byte(value: f64) -> u8 {
    (value * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Packs a fill's style into two 4-byte vertex attributes, so the vertex stays 32 bytes:
/// `look` is the grain amount, the grain size, the mottle contrast and the mottle scale, and
/// `tint` is the mottle colour and a byte that moves its patches about. An amount or contrast
/// of 0 means that part is off.
pub(super) fn pack_style(style: &FillStyle) -> ([u8; 4], [u8; 4]) {
    let mut look = [0; 4];
    let mut tint = [0; 4];
    if let Some(grain) = &style.grain {
        look[0] = unit_byte(grain.amount);
        look[1] = log_byte(grain.size, MIN_GRAIN_SIZE, MAX_GRAIN_SIZE);
    }
    if let Some(mottle) = &style.mottle {
        look[2] = unit_byte(mottle.contrast);
        look[3] = log_byte(mottle.scale, MIN_MOTTLE_SCALE, MAX_MOTTLE_SCALE);
        // Spread the seed over the byte, so nearby seeds do not look alike.
        let offset = mottle.seed.wrapping_mul(2_654_435_761) >> 24;
        tint = [mottle.color.r, mottle.color.g, mottle.color.b, offset as u8];
    }
    (look, tint)
}

/// Packs a fill's texture into a vertex attribute: the slot of its image (see
/// `fill_texture::slot_for`; 0 means none), the amount, and the scale on a log scale, as the
/// shader unpacks them. The fourth byte is [`CLOUDY`] when the fill's mottle is cloudy.
pub(super) fn pack_texture(style: &FillStyle) -> [u8; 4] {
    let kind = if style.mottle.is_some_and(|mottle| mottle.cloudy) {
        CLOUDY
    } else {
        0
    };
    let Some(texture) = &style.texture else {
        return [0, 0, 0, kind];
    };
    let slot = slot_for(&texture.asset);
    if slot == 0 || texture.amount <= 0.0 {
        return [0, 0, 0, kind];
    }
    [
        slot,
        unit_byte(texture.amount),
        log_byte(texture.scale, MIN_TEXTURE_SCALE, MAX_TEXTURE_SCALE),
        kind,
    ]
}

/// A run of indices: either several groups that can't overlap themselves, drawn plainly,
/// or one group drawn once per sample.
pub(super) struct Draw {
    pub(super) indices: Range<u32>,
    pub(super) once: bool,
    pub(super) effect: bool,
    /// The Canvas area its triangles cover, as `[min_x, min_y, max_x, max_y]`.
    pub(super) bounds: [f32; 4],
}

/// Merged groups stop growing here, so one draw's bounds stay small enough to cull by.
pub(super) const MERGE_LIMIT: u32 = 30_000;

pub(super) const EMPTY_BOUNDS: [f32; 4] = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];

pub(super) fn union(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

fn bounds_of(vertices: &[Vertex], widths: &[f32]) -> [f32; 4] {
    vertices.iter().fold(EMPTY_BOUNDS, |bounds, v| {
        let [x, y] = v.drawn_position(widths);
        union(bounds, [x, y, x, y])
    })
}

/// Curve flattening tolerance in Canvas units.
const TOLERANCE: f32 = 0.05;

/// Adds one shape's triangles. A stroke is tessellated at the top of its width range (see
/// [`tessellated_width`]), and adds that width to `widths`, which its vertices point at; it is
/// drawn at its own width by writing that to the width table instead. A path lyon cannot
/// tessellate draws nothing rather than failing the frame.
fn tessellate(
    shape: &VectorShape,
    geometry: &mut VertexBuffers<Vertex, u32>,
    widths: &mut Vec<f32>,
    fill: &mut FillTessellator,
    stroke: &mut StrokeTessellator,
) {
    let color = shape.color.to_linear_premultiplied();
    match shape.paint {
        Paint::Fill(rule) => {
            let (look, tint) = pack_style(&shape.style);
            let texture = pack_texture(&shape.style);
            let options = FillOptions::tolerance(TOLERANCE).with_fill_rule(rule);
            let _ = fill.tessellate_path(
                &*shape.path,
                &options,
                &mut BuffersBuilder::new(geometry, |vertex: FillVertex| Vertex {
                    position: vertex.position().to_array(),
                    color,
                    look,
                    tint,
                    texture,
                }),
            );
        }
        Paint::Shaded(rule) => {
            let options = FillOptions::tolerance(TOLERANCE).with_fill_rule(rule);
            let mut shaded: VertexBuffers<Vertex, u32> = VertexBuffers::new();
            let _ = fill.tessellate_path(
                &*shape.path,
                &options,
                &mut BuffersBuilder::new(&mut shaded, |mut vertex: FillVertex| {
                    let strength = vertex
                        .interpolated_attributes()
                        .first()
                        .copied()
                        .unwrap_or(1.0)
                        .clamp(0.0, 1.0);
                    Vertex {
                        position: vertex.position().to_array(),
                        color: color.map(|channel| channel * strength),
                        look: [0; 4],
                        tint: [0; 4],
                        texture: [0; 4],
                    }
                }),
            );
            let points: Vec<[f32; 2]> = shaded.vertices.iter().map(|v| v.position).collect();
            delaunay(&points, &mut shaded.indices);
            let base = geometry.vertices.len() as u32;
            geometry.vertices.extend(shaded.vertices);
            geometry
                .indices
                .extend(shaded.indices.into_iter().map(|index| index + base));
        }
        Paint::Stroke { width } => {
            let width = tessellated_width(width);
            let options = StrokeOptions::tolerance(TOLERANCE)
                .with_line_width(width)
                .with_line_join(LineJoin::Round)
                .with_line_cap(LineCap::Round);
            let slot = widths.len() as u32;
            widths.push(width);
            let _ = stroke.tessellate_path(
                &*shape.path,
                &options,
                &mut BuffersBuilder::new(geometry, |vertex: StrokeVertex| {
                    Vertex::stroke(
                        vertex.position_on_path().to_array(),
                        vertex.normal().to_array(),
                        color,
                        slot,
                    )
                }),
            );
        }
    }
}

/// Flips the edges `indices` share between two triangles until no triangle's circle holds the
/// far corner of its neighbour: a Delaunay triangulation of the same region, with the same
/// outline. A shaded fill (see [`Paint::Shaded`]) runs its strength evenly over each triangle,
/// and the long thin triangles the sweep tessellator makes along a strip between two rings
/// join points of one ring far apart, which shows as streaks. Delaunay triangles span the strip.
/// Bounded at a few flips a triangle, so a degenerate mesh can't keep it busy.
fn delaunay(points: &[[f32; 2]], indices: &mut [u32]) {
    const NONE: u32 = u32::MAX;
    // Half-edge `e` runs from `indices[e]` to the next corner of its triangle; `twin[e]` is the
    // same edge in the triangle across it, or NONE along the outline.
    let next = |e: usize| e - e % 3 + (e + 1) % 3;
    let mut twin = vec![NONE; indices.len()];
    let mut ends: Vec<(u64, u32)> = (0..indices.len())
        .map(|e| {
            let (a, b) = (indices[e], indices[next(e)]);
            let (lo, hi) = if a < b { (a, b) } else { (b, a) };
            ((u64::from(lo) << 32) | u64::from(hi), e as u32)
        })
        .collect();
    ends.sort_unstable();
    for run in ends.chunk_by(|x, y| x.0 == y.0) {
        if let [(_, e), (_, f)] = run {
            twin[*e as usize] = *f;
            twin[*f as usize] = *e;
        }
    }
    let at = |i: u32| {
        let [x, y] = points[i as usize];
        [f64::from(x), f64::from(y)]
    };
    let cross = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    let mut stack: Vec<u32> = (0..indices.len() as u32)
        .filter(|&e| twin[e as usize] != NONE && e < twin[e as usize])
        .collect();
    let mut budget = indices.len() * 3;
    while let Some(e) = stack.pop() {
        let e = e as usize;
        let f = twin[e];
        if f == NONE {
            continue;
        }
        let f = f as usize;
        let (e1, f1) = (next(e), next(f));
        let (e2, f2) = (next(e1), next(f1));
        let (a, b, c, d) = (indices[e], indices[e1], indices[e2], indices[f2]);
        let (pa, pb, pc, pd) = (at(a), at(b), at(c), at(d));
        // Only a convex quad can be flipped: `c` and `d` either side of `ab`, `a` and `b`
        // either side of `cd`.
        if cross(pa, pb, pc) * cross(pa, pb, pd) >= 0.0
            || cross(pc, pd, pa) * cross(pc, pd, pb) >= 0.0
        {
            continue;
        }
        // Whether `d` is inside the circle through `a`, `b` and `c`, whichever way they wind.
        let [ax, ay] = [pa[0] - pd[0], pa[1] - pd[1]];
        let [bx, by] = [pb[0] - pd[0], pb[1] - pd[1]];
        let [cx, cy] = [pc[0] - pd[0], pc[1] - pd[1]];
        let det = (ax * ax + ay * ay) * (bx * cy - cx * by)
            - (bx * bx + by * by) * (ax * cy - cx * ay)
            + (cx * cx + cy * cy) * (ax * by - bx * ay);
        if det * cross(pa, pb, pc) <= 1e-9 {
            continue;
        }
        if budget == 0 {
            break;
        }
        budget -= 1;
        // Triangles a-b-c and b-a-d become c-a-d and d-b-c, joined along c-d.
        let (t1, t2) = (e - e % 3, f - f % 3);
        let outer = [twin[e2], twin[f1], twin[f2], twin[e1]];
        indices[t1..t1 + 3].copy_from_slice(&[c, a, d]);
        indices[t2..t2 + 3].copy_from_slice(&[d, b, c]);
        for (edge, across) in [t1, t1 + 1, t2, t2 + 1].into_iter().zip(outer) {
            twin[edge] = across;
            if across != NONE {
                twin[across as usize] = edge as u32;
            }
            stack.push(edge as u32);
        }
        twin[t1 + 2] = (t2 + 2) as u32;
        twin[t2 + 2] = (t1 + 2) as u32;
    }
}

/// One group's triangles, with indices counted from its own first vertex.
pub(super) struct GroupMesh {
    pub(super) vertices: Vec<Vertex>,
    pub(super) indices: Vec<u32>,
    /// Where each of the group's shapes put its triangles, in shape order.
    shapes: Vec<ShapeMesh>,
    /// The width each stroke in the group was tessellated at, which its vertices' width slots
    /// count from. It is drawn at the widest it can be, so its bounds hold any narrower one.
    pub(super) widths: Vec<f32>,
    pub(super) once: bool,
    pub(super) effect: bool,
    pub(super) bounds: [f32; 4],
}

impl GroupMesh {
    /// The mesh moved by `offset`: every vertex (a stroke vertex's point on its path) and the
    /// bounds. Its triangles, widths and normals stay as they are.
    pub(super) fn translated(&self, offset: [f32; 2]) -> Self {
        let [dx, dy] = offset;
        let [min_x, min_y, max_x, max_y] = self.bounds;
        Self {
            vertices: self
                .vertices
                .iter()
                .map(|vertex| {
                    let mut vertex = *vertex;
                    vertex.position = [vertex.position[0] + dx, vertex.position[1] + dy];
                    vertex
                })
                .collect(),
            indices: self.indices.clone(),
            shapes: self.shapes.clone(),
            widths: self.widths.clone(),
            once: self.once,
            effect: self.effect,
            bounds: if self.vertices.is_empty() {
                self.bounds
            } else {
                [min_x + dx, min_y + dy, max_x + dx, max_y + dy]
            },
        }
    }
}

/// `mesh` as `group` draws it: moved by the group's offset, or itself when there is none.
fn placed(group: &VectorGroup, mesh: Arc<GroupMesh>) -> Arc<GroupMesh> {
    if group.offset == [0.0, 0.0] {
        mesh
    } else {
        Arc::new(mesh.translated(group.offset))
    }
}

#[derive(Default)]
pub(super) struct Tessellators {
    fill: FillTessellator,
    stroke: StrokeTessellator,
}

/// The vertices and indices one shape added to its group's mesh.
#[derive(Clone)]
struct ShapeMesh {
    vertices: Range<usize>,
    indices: Range<usize>,
}

pub(super) fn mesh_group(group: &VectorGroup, tessellators: &mut Tessellators) -> GroupMesh {
    mesh_group_keeping(group, None, tessellators)
}

/// Meshes `group`, copying from `kept` (an earlier group and its mesh) the triangles of every
/// shape that meshes like the shape at the same place there, so only the shapes that changed
/// are tessellated. An eraser stroke inside land changes the holes but not the coast (#696).
pub(super) fn mesh_group_keeping(
    group: &VectorGroup,
    kept: Option<(&VectorGroup, &GroupMesh)>,
    tessellators: &mut Tessellators,
) -> GroupMesh {
    let mut geometry: VertexBuffers<Vertex, u32> = VertexBuffers::new();
    let mut widths = Vec::new();
    let mut shapes = Vec::with_capacity(group.shapes.len());
    for (i, shape) in group.shapes.iter().enumerate() {
        let (vertices, indices) = (geometry.vertices.len(), geometry.indices.len());
        let same = kept.and_then(|(old, mesh)| {
            let old_shape = old.shapes.get(i)?;
            let range = mesh.shapes.get(i)?;
            old_shape.meshes_like(shape).then_some((mesh, range))
        });
        match same {
            Some((mesh, range)) => {
                let slot = widths.len() as u32;
                if let Paint::Stroke { width } = shape.paint {
                    widths.push(tessellated_width(width));
                }
                let base = vertices as u32;
                let old_base = range.vertices.start as u32;
                geometry.vertices.extend(
                    mesh.vertices[range.vertices.clone()]
                        .iter()
                        .map(|v| v.with_width_slot(slot)),
                );
                geometry.indices.extend(
                    mesh.indices[range.indices.clone()]
                        .iter()
                        .map(|&index| index - old_base + base),
                );
            }
            None => tessellate(
                shape,
                &mut geometry,
                &mut widths,
                &mut tessellators.fill,
                &mut tessellators.stroke,
            ),
        }
        shapes.push(ShapeMesh {
            vertices: vertices..geometry.vertices.len(),
            indices: indices..geometry.indices.len(),
        });
    }
    GroupMesh {
        shapes,
        bounds: bounds_of(&geometry.vertices, &widths),
        vertices: geometry.vertices,
        indices: geometry.indices,
        widths,
        once: group.may_overlap(),
        effect: group.effect,
    }
}

/// The width each group's strokes are drawn at, in group order, as one array.
#[derive(Default)]
pub(super) struct DrawnWidths {
    values: Vec<f32>,
    /// Where each group's widths end in `values`.
    ends: Vec<usize>,
}

impl DrawnWidths {
    pub(super) fn of(groups: &[VectorGroup]) -> Self {
        let mut drawn = Self {
            values: Vec::new(),
            ends: Vec::with_capacity(groups.len()),
        };
        for group in groups {
            drawn.values.extend(group.stroke_widths());
            drawn.ends.push(drawn.values.len());
        }
        drawn
    }

    /// The widths that the mesh of group `position` is drawn at: the group's own, or the ones
    /// the mesh was tessellated at if the group is not known (or its strokes don't match).
    pub(super) fn for_mesh<'a>(&'a self, position: usize, mesh: &'a GroupMesh) -> &'a [f32] {
        let start = position
            .checked_sub(1)
            .and_then(|before| self.ends.get(before))
            .copied()
            .unwrap_or(0);
        match self.ends.get(position) {
            Some(&end) if end - start == mesh.widths.len() => &self.values[start..end],
            _ => &mesh.widths,
        }
    }
}

/// The merged buffers and draws for a list of groups.
pub(super) struct Built {
    pub(super) geometry: VertexBuffers<Vertex, u32>,
    /// The width buffer the stroke vertices' slots index.
    pub(super) widths: Vec<f32>,
    pub(super) draws: Vec<Draw>,
    pub(super) runs: Vec<Range<usize>>,
}

/// Merges the groups' triangles into draws, split into runs at `cuts` (see
/// `LyonRenderer::set_runs`). The triangles of an Object come from `cache`. While the cache
/// is being filled in the background, an Object that is not ready is left out, and appears in
/// a later frame; otherwise it is tessellated now and kept.
pub(super) fn build(groups: &[VectorGroup], cuts: &[usize], cache: &TessellationCache) -> Built {
    let mut tessellators = Tessellators::default();
    let meshes = resolve(groups, cache, &mut tessellators);
    merge(&meshes, &DrawnWidths::of(groups), cuts)
}

/// Merges the triangles of resolved groups into draws, split into runs at `cuts`, with their
/// strokes drawn at `drawn`.
pub(super) fn merge(
    meshes: &[Option<Arc<GroupMesh>>],
    drawn: &DrawnWidths,
    cuts: &[usize],
) -> Built {
    let mut geometry: VertexBuffers<Vertex, u32> = VertexBuffers::new();
    let mut widths: Vec<f32> = Vec::new();
    let mut draws: Vec<Draw> = Vec::new();
    let mut runs: Vec<Range<usize>> = Vec::new();
    let mut run_start = 0;
    let mut remaining_cuts = cuts.iter().peekable();
    // The first group after a cut starts a new draw, so no draw spans two runs.
    let mut split = false;
    for (position, mesh) in meshes.iter().enumerate() {
        while remaining_cuts.next_if(|&&cut| cut <= position).is_some() {
            runs.push(run_start..draws.len());
            run_start = draws.len();
            split = true;
        }
        let Some(mesh) = mesh else { continue };
        if mesh.indices.is_empty() {
            continue;
        }
        let start = geometry.indices.len() as u32;
        let base = geometry.vertices.len() as u32;
        let width_base = widths.len() as u32;
        widths.extend_from_slice(drawn.for_mesh(position, mesh));
        geometry.vertices.extend(
            mesh.vertices
                .iter()
                .map(|vertex| vertex.rebased(width_base)),
        );
        geometry
            .indices
            .extend(mesh.indices.iter().map(|&index| index + base));
        let end = geometry.indices.len() as u32;
        match draws.last_mut() {
            Some(last)
                if !split
                    && !mesh.once
                    && !last.once
                    && last.effect == mesh.effect
                    && end - last.indices.start <= MERGE_LIMIT =>
            {
                last.indices.end = end;
                last.bounds = union(last.bounds, mesh.bounds);
            }
            _ => draws.push(Draw {
                indices: start..end,
                once: mesh.once,
                effect: mesh.effect,
                bounds: mesh.bounds,
            }),
        }
        split = false;
    }
    for _ in remaining_cuts {
        runs.push(run_start..draws.len());
        run_start = draws.len();
    }
    runs.push(run_start..draws.len());
    Built {
        geometry,
        widths,
        draws,
        runs,
    }
}

/// Splits `built` into pieces whose vertex and index data each fit in `max_bytes`, so each
/// can be one GPU buffer (the device caps `max_buffer_size`). A piece has its own vertices,
/// indices counted from its first vertex, draws, and one range of draws per run of `built`
/// (empty if the piece has none of that run). A draw that alone is too big is left out. Every
/// piece keeps the whole width buffer, so its stroke vertices' slots stay as they are.
pub(super) fn split(built: Built, max_bytes: u64) -> Vec<Built> {
    let max_vertices = (max_bytes / std::mem::size_of::<Vertex>() as u64).max(1);
    let max_indices = max_bytes / std::mem::size_of::<u32>() as u64;
    let fits = |vertices: usize, indices: usize| {
        vertices as u64 <= max_vertices && indices as u64 <= max_indices
    };
    if fits(built.geometry.vertices.len(), built.geometry.indices.len()) {
        return vec![built];
    }
    let Built {
        geometry,
        widths,
        draws,
        runs,
    } = built;
    let mut run_of = vec![0; draws.len()];
    for (run, range) in runs.iter().enumerate() {
        run_of[range.clone()].fill(run);
    }
    // The vertices a draw uses, then greedily the draws that share a piece.
    let mut spans: Vec<(Range<usize>, Vec<usize>)> = Vec::new();
    for (position, draw) in draws.iter().enumerate() {
        let used = &geometry.indices[draw.indices.start as usize..draw.indices.end as usize];
        let (Some(&low), Some(&high)) = (used.iter().min(), used.iter().max()) else {
            continue;
        };
        let (low, high) = (low as usize, high as usize + 1);
        if !fits(high - low, used.len()) {
            continue;
        }
        if let Some((vertices, members)) = spans.last_mut() {
            let first = &draws[members[0]];
            if fits(
                high - vertices.start,
                (draw.indices.end - first.indices.start) as usize,
            ) {
                vertices.end = high;
                members.push(position);
                continue;
            }
        }
        spans.push((low..high, vec![position]));
    }
    spans
        .into_iter()
        .map(|(vertices, members)| {
            let first = draws[members[0]].indices.start;
            let last = draws[members[members.len() - 1]].indices.end;
            let mut piece_runs: Vec<Range<usize>> = vec![0..0; runs.len()];
            let mut seen = vec![false; runs.len()];
            let mut piece_draws = Vec::with_capacity(members.len());
            for (local, &position) in members.iter().enumerate() {
                let draw = &draws[position];
                let run = run_of[position];
                if !seen[run] {
                    seen[run] = true;
                    piece_runs[run].start = local;
                }
                piece_runs[run].end = local + 1;
                piece_draws.push(Draw {
                    indices: draw.indices.start - first..draw.indices.end - first,
                    once: draw.once,
                    effect: draw.effect,
                    bounds: draw.bounds,
                });
            }
            let base = vertices.start as u32;
            Built {
                geometry: VertexBuffers {
                    vertices: geometry.vertices[vertices].to_vec(),
                    indices: geometry.indices[first as usize..last as usize]
                        .iter()
                        .map(|&index| index - base)
                        .collect(),
                },
                widths: widths.clone(),
                draws: piece_draws,
                runs: piece_runs,
            }
        })
        .collect()
}

type ObjectMeshes = std::vec::IntoIter<Arc<GroupMesh>>;

/// The mesh of each group, `None` for the groups of an Object left out of the frame. The cache
/// keeps each mesh where its paths are; a group with an offset gets a moved copy.
pub(super) fn resolve(
    groups: &[VectorGroup],
    cache: &TessellationCache,
    tessellators: &mut Tessellators,
) -> Vec<Option<Arc<GroupMesh>>> {
    let _stage = profile::stage(Stage::Tessellation);
    let mut by_object: HashMap<Id, Vec<&VectorGroup>> = HashMap::new();
    let mut objects: Vec<ObjectRef> = Vec::new();
    for group in groups {
        if let Some(object) = group.object {
            let sources = by_object.entry(object.id).or_default();
            if sources.is_empty() {
                objects.push(object);
            }
            sources.push(group);
            cache.note_version(object.id, object.version);
        }
    }
    let building = cache.is_building();
    // Every Object is looked up first, so the ones to tessellate are meshed together.
    let mut found: HashMap<Id, Option<ObjectMeshes>> = HashMap::new();
    let mut misses: Vec<(ObjectRef, Option<Previous>)> = Vec::new();
    for &object in &objects {
        if let Some(meshes) = cache.lookup(object, &by_object[&object.id]) {
            found.insert(object.id, Some(meshes.into_iter()));
        } else if building {
            found.insert(object.id, None);
        } else {
            misses.push((object, cache.previous(object.id)));
        }
    }
    let jobs: Vec<(&[&VectorGroup], Option<&Previous>)> = misses
        .iter()
        .map(|(object, previous)| (by_object[&object.id].as_slice(), previous.as_ref()))
        .collect();
    let meshed = mesh_objects(&jobs, tessellators);
    for ((object, _), meshes) in misses.iter().zip(meshed) {
        cache.store(*object, &by_object[&object.id], meshes.clone());
        found.insert(object.id, Some(meshes.into_iter()));
    }
    let out = groups
        .iter()
        .map(|group| {
            let Some(object) = group.object else {
                return Some(placed(group, Arc::new(mesh_group(group, tessellators))));
            };
            found
                .get_mut(&object.id)
                .and_then(Option::as_mut)
                .and_then(Iterator::next)
                .map(|mesh| placed(group, mesh))
        })
        .collect();
    if !building {
        cache.retain(|id| by_object.contains_key(&id));
    }
    out
}

/// Meshes the groups of each Object in `jobs` (see [`mesh_object`]), giving the same meshes in
/// the same order as meshing them one by one. Several Objects are meshed on a thread per core,
/// as when a Shore setting changes every Landmass's outline at once (#692); one is meshed here.
pub(super) fn mesh_objects(
    jobs: &[(&[&VectorGroup], Option<&Previous>)],
    tessellators: &mut Tessellators,
) -> Vec<Vec<Arc<GroupMesh>>> {
    let threads = std::thread::available_parallelism()
        .map_or(1, std::num::NonZeroUsize::get)
        .min(jobs.len());
    if threads <= 1 {
        return jobs
            .iter()
            .map(|&(sources, previous)| mesh_object(sources, previous, tessellators))
            .collect();
    }
    let next = AtomicUsize::new(0);
    let mut meshed: Vec<Vec<Arc<GroupMesh>>> = vec![Vec::new(); jobs.len()];
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut tessellators = Tessellators::default();
                    let mut done = Vec::new();
                    loop {
                        let at = next.fetch_add(1, Ordering::Relaxed);
                        let Some(&(sources, previous)) = jobs.get(at) else {
                            break;
                        };
                        done.push((at, mesh_object(sources, previous, &mut tessellators)));
                    }
                    done
                })
            })
            .collect();
        for worker in workers {
            match worker.join() {
                Ok(done) => {
                    for (at, meshes) in done {
                        meshed[at] = meshes;
                    }
                }
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
    });
    meshed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Color;
    use crate::vector::ObjectRef;
    use lyon::math::point;
    use lyon::path::Path;

    fn built_of(count: usize) -> Built {
        let mut tessellators = Tessellators::default();
        let groups: Vec<VectorGroup> = (0..count).map(|i| fill(i as f32 * 20.0, None)).collect();
        let meshes: Vec<_> = groups
            .iter()
            .map(|g| Some(Arc::new(mesh_group(g, &mut tessellators))))
            .collect();
        // A cut after every second group, and once-draws, so draws stay separate.
        merge(&meshes, &DrawnWidths::default(), &[2, 4])
    }

    #[test]
    fn split_keeps_everything_when_it_fits() {
        let built = built_of(6);
        let draws = built.draws.len();
        let pieces = split(built, u64::MAX);
        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0].draws.len(), draws);
    }

    #[test]
    fn split_pieces_fit_and_draw_the_same_triangles() {
        let whole = built_of(6);
        let all_vertices = whole.geometry.vertices.len();
        let all_indices = whole.geometry.indices.len();
        // Room for about two groups' vertices per piece.
        let max = (all_vertices / 3 * std::mem::size_of::<Vertex>()) as u64;
        let positions: Vec<Vec<[f32; 2]>> = {
            let g = &whole.geometry;
            whole
                .draws
                .iter()
                .map(|d| {
                    g.indices[d.indices.start as usize..d.indices.end as usize]
                        .iter()
                        .map(|&i| g.vertices[i as usize].position)
                        .collect()
                })
                .collect()
        };
        let runs = whole.runs.len();
        let pieces = split(whole, max);
        assert!(pieces.len() > 1);
        let mut drawn = Vec::new();
        let mut total_indices = 0;
        for piece in &pieces {
            assert!(piece.geometry.vertices.len() as u64 * 36 <= max);
            assert_eq!(piece.runs.len(), runs);
            total_indices += piece.geometry.indices.len();
            assert!(
                piece
                    .geometry
                    .indices
                    .iter()
                    .all(|&i| (i as usize) < piece.geometry.vertices.len())
            );
            for draw in &piece.draws {
                drawn.push(
                    piece.geometry.indices[draw.indices.start as usize..draw.indices.end as usize]
                        .iter()
                        .map(|&i| piece.geometry.vertices[i as usize].position)
                        .collect::<Vec<_>>(),
                );
            }
            // Every draw is in exactly one run.
            let in_runs: usize = piece.runs.iter().map(Range::len).sum();
            assert_eq!(in_runs, piece.draws.len());
        }
        assert_eq!(total_indices, all_indices);
        assert_eq!(drawn, positions);
    }

    #[test]
    fn split_leaves_out_a_draw_too_big_for_any_buffer() {
        let pieces = split(built_of(3), 36);
        assert!(pieces.is_empty());
    }

    fn square(x: f32) -> Path {
        let mut builder = Path::builder();
        builder.begin(point(x, 0.0));
        builder.line_to(point(x + 10.0, 0.0));
        builder.line_to(point(x + 10.0, 10.0));
        builder.line_to(point(x, 10.0));
        builder.close();
        builder.build()
    }

    fn fill(x: f32, object: Option<ObjectRef>) -> VectorGroup {
        let group = VectorGroup::fill(
            square(x),
            Color::rgb(10, 20, 30),
            lyon::tessellation::FillRule::EvenOdd,
        );
        match object {
            Some(object) => group.of_object(object),
            None => group,
        }
    }

    fn stroke(x: f32, object: ObjectRef) -> VectorGroup {
        VectorGroup {
            shapes: vec![VectorShape {
                path: Arc::new(square(x)),
                color: Color::rgb(200, 0, 0),
                paint: Paint::Stroke { width: 2.0 },
                style: FillStyle::FLAT,
            }],
            effect: false,
            object: Some(object),
            placement: crate::vector::Placement::Canvas,
            offset: [0.0, 0.0],
        }
    }

    fn object(version: u64) -> ObjectRef {
        ObjectRef {
            id: Id::new(),
            version,
        }
    }

    /// Every group tessellated into one shared buffer, as the batched pass did before the cache.
    fn batched(groups: &[VectorGroup]) -> (VertexBuffers<Vertex, u32>, Vec<f32>) {
        let mut geometry = VertexBuffers::new();
        let mut widths = Vec::new();
        let mut fill = FillTessellator::new();
        let mut stroke = StrokeTessellator::new();
        for shape in groups.iter().flat_map(|group| &group.shapes) {
            tessellate(shape, &mut geometry, &mut widths, &mut fill, &mut stroke);
        }
        // Drawn at the groups' own widths, not the tops of their ranges.
        let drawn: Vec<f32> = groups.iter().flat_map(VectorGroup::stroke_widths).collect();
        assert_eq!(drawn.len(), widths.len());
        (geometry, drawn)
    }

    /// Where each vertex is drawn.
    fn positions(geometry: &VertexBuffers<Vertex, u32>, widths: &[f32]) -> Vec<[f32; 2]> {
        geometry
            .vertices
            .iter()
            .map(|v| v.drawn_position(widths))
            .collect()
    }

    #[test]
    fn a_full_frame_equals_the_batched_pass() {
        let (a, b, c) = (object(1), object(2), object(3));
        let groups = vec![
            fill(0.0, Some(a)),
            stroke(20.0, b),
            fill(40.0, None),
            fill(60.0, Some(c)),
            stroke(80.0, a),
        ];
        let (expected, widths) = batched(&groups);
        let cache = TessellationCache::new();
        // Tessellated on the spot, then again from the cache.
        for _ in 0..2 {
            let built = build(&groups, &[2], &cache);
            assert_eq!(built.geometry.indices, expected.indices);
            assert_eq!(built.widths, widths);
            assert_eq!(
                positions(&built.geometry, &built.widths),
                positions(&expected, &widths)
            );
            assert_eq!(built.runs.len(), 2);
        }
        // Filled by a worker instead.
        let background = TessellationCache::new();
        background.rebuild(&groups).run(|| {});
        let built = build(&groups, &[2], &background);
        assert_eq!(built.geometry.indices, expected.indices);
        assert_eq!(
            positions(&built.geometry, &built.widths),
            positions(&expected, &widths)
        );
    }

    /// The corners of `mesh`'s triangles, in order.
    fn corners(mesh: &GroupMesh) -> Vec<[f32; 2]> {
        mesh.indices
            .iter()
            .map(|&i| mesh.vertices[i as usize].position)
            .collect()
    }

    #[test]
    fn objects_meshed_together_get_the_meshes_of_one_by_one() {
        let objects: Vec<ObjectRef> = (0..40).map(|_| object(1)).collect();
        let groups: Vec<VectorGroup> = objects
            .iter()
            .enumerate()
            .flat_map(|(i, &o)| {
                let x = 30.0 * i as f32;
                [stroke(x, o), fill(x, Some(o))]
            })
            .collect();
        let sources: Vec<Vec<&VectorGroup>> = objects
            .iter()
            .map(|o| groups.iter().filter(|g| g.object == Some(*o)).collect())
            .collect();
        let jobs: Vec<(&[&VectorGroup], Option<&Previous>)> =
            sources.iter().map(|s| (s.as_slice(), None)).collect();
        let together = mesh_objects(&jobs, &mut Tessellators::default());
        let mut tessellators = Tessellators::default();
        assert_eq!(together.len(), objects.len());
        for (job, meshes) in jobs.iter().zip(&together) {
            let alone = mesh_object(job.0, None, &mut tessellators);
            let corners_of = |meshes: &[Arc<GroupMesh>]| -> Vec<Vec<[f32; 2]>> {
                meshes.iter().map(|m| corners(m)).collect()
            };
            assert_eq!(corners_of(meshes), corners_of(&alone));
        }
        // And through `resolve`, which stores each in the cache.
        let cache = TessellationCache::new();
        let resolved = resolve(&groups, &cache, &mut Tessellators::default());
        assert_eq!(cache.len(), objects.len());
        for (group, mesh) in groups.iter().zip(&resolved) {
            let alone = mesh_group(group, &mut tessellators);
            assert_eq!(corners(mesh.as_ref().unwrap()), corners(&alone));
        }
    }

    #[test]
    fn an_object_not_ready_is_left_out_until_it_is() {
        let (a, b) = (object(1), object(1));
        let groups = vec![fill(0.0, Some(a)), fill(20.0, Some(b)), fill(40.0, Some(a))];
        let cache = TessellationCache::new();
        let rebuild = cache.rebuild(&groups);
        assert_eq!(rebuild.len(), 2);
        assert!(cache.is_building());
        let during = build(&groups, &[1], &cache);
        assert!(during.geometry.indices.is_empty(), "nothing is ready");
        assert_eq!(during.runs.len(), 2, "runs stay as cut");
        assert!(cache.is_empty());

        let mut landed = Vec::new();
        let seen = cache.clone();
        rebuild.run(|| {
            let ready = seen.len();
            let built = build(&groups, &[], &seen);
            landed.push((ready, built.geometry.indices.len()));
        });
        assert!(!cache.is_building());
        // After the first Object only its two groups (a), then all three, then the end.
        let one = batched(&[groups[0].clone(), groups[2].clone()])
            .0
            .indices
            .len();
        let all = batched(&groups).0.indices.len();
        assert_eq!(landed, vec![(1, one), (2, all), (2, all)]);
    }

    #[test]
    fn a_stale_result_is_discarded() {
        let id = Id::new();
        let old = ObjectRef { id, version: 1 };
        let new = ObjectRef { id, version: 2 };
        let before = vec![fill(0.0, Some(old))];
        let after = vec![fill(5.0, Some(new))];
        let cache = TessellationCache::new();
        let rebuild = cache.rebuild(&before);
        // The Object is edited while the job is queued, and a frame sees the new version.
        let during = build(&after, &[], &cache);
        assert!(during.geometry.indices.is_empty());
        let mut repaints = 0;
        rebuild.run(|| repaints += 1);
        assert_eq!(repaints, 1, "only the end of the rebuild");
        assert!(cache.is_empty());
        assert!(!cache.is_ready(id, 1, &before));
        // The new version is tessellated by the next pass and then ready.
        cache.rebuild(&after).run(|| {});
        assert!(cache.is_ready(id, 2, &after));
        assert!(!cache.is_ready(id, 1, &before));
    }

    #[test]
    fn grain_and_mottle_reach_the_fill_vertices_and_only_those() {
        let style = FillStyle {
            grain: Some(starscript_core::Grain {
                amount: 0.5,
                size: 4.0,
            }),
            mottle: Some(starscript_core::Mottle {
                color: Color::rgb(10, 20, 30),
                scale: 100.0,
                contrast: 1.0,
                seed: 9,
                cloudy: false,
            }),
            texture: None,
        };
        let object = object(1);
        let styled = fill(0.0, Some(object)).with_style(style.clone());
        let plain = fill(20.0, Some(object));
        let mut stroked = stroke(40.0, object);
        stroked.shapes[0].style = style.clone();
        let (built, _) = batched(&[styled, plain, stroked]);
        let (strokes, fills): (Vec<&Vertex>, Vec<&Vertex>) =
            built.vertices.iter().partition(|v| v.is_stroke());
        let (with, without): (Vec<&Vertex>, Vec<&Vertex>) =
            fills.into_iter().partition(|v| v.position[0] < 15.0);
        let (look, tint) = pack_style(&style);
        assert!(with.iter().all(|v| v.look == look && v.tint == tint));
        assert_eq!(look[0], 128, "half the grain amount");
        assert_eq!(look[2], 255, "full contrast");
        assert_eq!(tint[..3], [10, 20, 30]);
        // Plain fills carry nothing, and a stroke carries its normal and width slot, not the
        // style it was given.
        assert!(without.iter().all(|v| v.look == [0; 4] && v.tint == [0; 4]));
        assert!(!strokes.is_empty());
        assert!(strokes.iter().all(|v| v.texture == [0, 0, 0, STROKE]));
        assert!(strokes.iter().all(|v| v.width_slot() == 0));
    }

    #[test]
    fn sizes_and_scales_survive_packing_to_within_a_few_percent() {
        // The shader's decode: `min * pow(max / min, byte / 255)`.
        let decode = |byte: u8, min: f64, max: f64| min * (max / min).powf(f64::from(byte) / 255.0);
        for size in [0.25, 1.0, 2.0, 7.5, 16.0] {
            let style = FillStyle {
                grain: Some(starscript_core::Grain { amount: 1.0, size }),
                mottle: None,
                texture: None,
            };
            let (look, _) = pack_style(&style);
            let back = decode(look[1], 0.25, 16.0);
            assert!(
                (back / size - 1.0).abs() < 0.02,
                "{size} came back as {back}"
            );
        }
        for scale in [10.0, 80.0, 150.0, 1200.0, 5000.0] {
            let style = FillStyle {
                grain: None,
                mottle: Some(starscript_core::Mottle {
                    scale,
                    ..starscript_core::Mottle::DEFAULT
                }),
                texture: None,
            };
            let (look, _) = pack_style(&style);
            let back = decode(look[3], 10.0, 5000.0);
            assert!(
                (back / scale - 1.0).abs() < 0.03,
                "{scale} came back as {back}"
            );
        }
    }

    #[test]
    fn a_flat_style_packs_to_nothing_and_each_part_is_off_alone() {
        assert_eq!(pack_style(&FillStyle::FLAT), ([0; 4], [0; 4]));
        let grain_only = FillStyle {
            grain: Some(starscript_core::Grain::DEFAULT),
            mottle: None,
            texture: None,
        };
        let (look, tint) = pack_style(&grain_only);
        assert_eq!((look[2], look[3], tint), (0, 0, [0; 4]));
        let mottle_only = FillStyle {
            grain: None,
            mottle: Some(starscript_core::Mottle::DEFAULT),
            texture: None,
        };
        let (look, _) = pack_style(&mottle_only);
        assert_eq!((look[0], look[1]), (0, 0));
    }

    #[test]
    fn nearby_mottle_seeds_pick_different_offsets() {
        let offset = |seed| {
            pack_style(&FillStyle {
                grain: None,
                mottle: Some(starscript_core::Mottle {
                    seed,
                    ..starscript_core::Mottle::DEFAULT
                }),
                texture: None,
            })
            .1[3]
        };
        assert_eq!(offset(5), offset(5));
        let offsets: std::collections::HashSet<u8> = (1..=8).map(offset).collect();
        assert!(offsets.len() >= 6, "{offsets:?}");
    }

    #[test]
    fn a_style_change_retessellates_even_at_the_same_version() {
        let a = object(1);
        let cache = TessellationCache::new();
        let flat = vec![fill(0.0, Some(a))];
        build(&flat, &[], &cache);
        assert!(cache.is_ready(a.id, 1, &flat));
        for style in [
            FillStyle {
                grain: Some(starscript_core::Grain::DEFAULT),
                mottle: None,
                texture: None,
            },
            FillStyle {
                grain: None,
                mottle: Some(starscript_core::Mottle::DEFAULT),
                texture: None,
            },
        ] {
            let styled = vec![fill(0.0, Some(a)).with_style(style)];
            assert!(!cache.is_ready(a.id, 1, &styled));
        }
    }

    #[test]
    fn an_edit_that_keeps_the_version_still_retessellates() {
        // A Group's opacity changes the group but not the Object.
        let a = object(1);
        let cache = TessellationCache::new();
        let first = vec![fill(0.0, Some(a))];
        build(&first, &[], &cache);
        assert!(cache.is_ready(a.id, 1, &first));
        let mut faded = first.clone();
        faded[0].shapes[0].color.a = 128;
        assert!(!cache.is_ready(a.id, 1, &faded));
        let built = build(&faded, &[], &cache);
        assert_eq!(
            built.geometry.vertices[0].color,
            batched(&faded).0.vertices[0].color
        );
    }

    #[test]
    fn objects_that_left_the_frame_are_forgotten() {
        let (a, b) = (object(1), object(1));
        let cache = TessellationCache::new();
        build(&[fill(0.0, Some(a)), fill(20.0, Some(b))], &[], &cache);
        assert_eq!(cache.len(), 2);
        build(&[fill(0.0, Some(a))], &[], &cache);
        assert_eq!(cache.len(), 1);
    }

    /// The meshes the cache keeps for Object `object` with these groups.
    fn kept(cache: &TessellationCache, groups: &[VectorGroup]) -> Vec<Arc<GroupMesh>> {
        let object = groups[0].object.expect("an Object's groups");
        let sources: Vec<&VectorGroup> = groups.iter().collect();
        cache.lookup(object, &sources).expect("tessellated")
    }

    /// A Landmass's fill and outline, the outline `width` wide, at `version`.
    fn landmass(id: Id, version: u64, x: f32, width: f32) -> Vec<VectorGroup> {
        let object = ObjectRef { id, version };
        let mut outline = stroke(0.0, object);
        outline.shapes[0].paint = Paint::Stroke { width };
        vec![fill(x, Some(object)), outline]
    }

    #[test]
    fn a_shore_edit_keeps_the_mesh_of_the_unchanged_fill() {
        let id = Id::new();
        let cache = TessellationCache::new();
        let before = landmass(id, 1, 0.0, 2.0);
        build(&before, &[], &cache);
        let old = kept(&cache, &before);
        // A new outline width, and a new version, as a Shore edit gives.
        let after = landmass(id, 2, 0.0, 6.0);
        let built = build(&after, &[], &cache);
        let new = kept(&cache, &after);
        assert!(
            Arc::ptr_eq(&old[0], &new[0]),
            "the fill is not tessellated again"
        );
        assert!(!Arc::ptr_eq(&old[1], &new[1]), "the outline is");
        let (expected, widths) = batched(&after);
        assert_eq!(
            positions(&built.geometry, &built.widths),
            positions(&expected, &widths)
        );
    }

    #[test]
    fn a_width_change_within_its_range_keeps_every_mesh() {
        let id = Id::new();
        let cache = TessellationCache::new();
        let before = landmass(id, 1, 0.0, 2.5);
        build(&before, &[], &cache);
        let old = kept(&cache, &before);
        // Within (2, 4]: the same version, as a Shore edit leaves the Object.
        let after = landmass(id, 1, 0.0, 3.9);
        assert!(cache.is_ready(id, 1, &after), "nothing to tessellate");
        let built = build(&after, &[], &cache);
        let new = kept(&cache, &after);
        assert!(old.iter().zip(&new).all(|(a, b)| Arc::ptr_eq(a, b)));
        assert_eq!(built.widths, [3.9], "drawn at the new width");
        // Out of the range: the outline is tessellated again.
        let wider = landmass(id, 1, 0.0, 4.1);
        assert!(!cache.is_ready(id, 1, &wider));
        build(&wider, &[], &cache);
        let newer = kept(&cache, &wider);
        assert!(Arc::ptr_eq(&old[0], &newer[0]));
        assert!(!Arc::ptr_eq(&old[1], &newer[1]));
        assert_eq!(newer[1].widths, [8.0]);
    }

    /// A stroke group of one square per `x`, red, 2 wide.
    fn squares(xs: &[f32], object: ObjectRef) -> VectorGroup {
        let mut group = stroke(xs[0], object);
        let shape = group.shapes[0].clone();
        group.shapes = xs
            .iter()
            .map(|&x| VectorShape {
                path: Arc::new(square(x)),
                ..shape.clone()
            })
            .collect();
        group
    }

    /// A strip between two circles, the inner one's points at strength 1 and the outer's at 0.
    fn shaded_ring() -> VectorGroup {
        let mut builder = Path::builder_with_attributes(1);
        for (radius, strength) in [(100.0_f32, 1.0_f32), (140.0, 0.0)] {
            for i in 0..64 {
                let a = i as f32 / 64.0 * std::f32::consts::TAU;
                let at = point(radius * a.cos(), radius * a.sin());
                if i == 0 {
                    builder.begin(at, &[strength]);
                } else {
                    builder.line_to(at, &[strength]);
                }
            }
            builder.end(true);
        }
        VectorGroup {
            shapes: vec![VectorShape {
                path: Arc::new(builder.build()),
                color: Color::rgba(0, 0, 0, 255),
                paint: Paint::Shaded(lyon::tessellation::FillRule::EvenOdd),
                style: FillStyle::FLAT,
            }],
            effect: true,
            object: None,
            placement: crate::vector::Placement::Canvas,
            offset: [0.0, 0.0],
        }
    }

    #[test]
    fn a_shaded_fill_takes_each_points_strength_and_its_triangles_span_the_strip() {
        let mesh = mesh_group(&shaded_ring(), &mut Tessellators::default());
        let strength = |v: &Vertex| v.color[3];
        let inner = |v: &Vertex| {
            let [x, y] = v.position;
            (x.hypot(y) - 100.0).abs() < 0.5
        };
        assert!(!mesh.indices.is_empty());
        for v in &mesh.vertices {
            assert!(
                (strength(v) - if inner(v) { 1.0 } else { 0.0 }).abs() < 1e-6,
                "at {:?}",
                v.position
            );
        }
        let mut area = 0.0;
        for t in mesh.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[t[i] as usize].position);
            area += ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / 2.0;
            // Each triangle joins the two circles, so its strength runs across the strip
            // rather than along one circle (the streaks of the sweep's long thin triangles).
            let on_inner = t
                .iter()
                .filter(|&&i| inner(&mesh.vertices[i as usize]))
                .count();
            assert!(
                on_inner == 1 || on_inner == 2,
                "a triangle along one circle"
            );
        }
        // The flips keep the region: the strip between the two 64-gons.
        let polygon = |r: f32| 32.0 * r * r * (std::f32::consts::TAU / 64.0).sin();
        assert!(
            (area - (polygon(140.0) - polygon(100.0))).abs() < 1.0,
            "{area}"
        );
    }

    fn same_mesh(a: &GroupMesh, b: &GroupMesh) -> bool {
        bytemuck::cast_slice::<Vertex, u8>(&a.vertices)
            == bytemuck::cast_slice::<Vertex, u8>(&b.vertices)
            && a.indices == b.indices
            && a.widths == b.widths
    }

    #[test]
    fn a_group_keeps_the_triangles_of_the_shapes_that_did_not_change() {
        let object = object(1);
        let mut tessellators = Tessellators::default();
        let before = squares(&[0.0, 20.0], object);
        let mut old = mesh_group(&before, &mut tessellators);
        // Marked, to tell kept triangles from fresh ones.
        let coast = old.shapes[0].vertices.clone();
        for vertex in &mut old.vertices[coast] {
            vertex.color = [0.25; 4];
        }
        // The first square as it was (another Arc, the same points), the second moved.
        let after = squares(&[0.0, 50.0], object);
        let kept = mesh_group_keeping(&after, Some((&before, &old)), &mut tessellators);
        let fresh = mesh_group(&after, &mut tessellators);
        let marked = |mesh: &GroupMesh, shape: usize| {
            mesh.vertices[mesh.shapes[shape].vertices.clone()]
                .iter()
                .all(|v| v.color == [0.25; 4])
        };
        assert!(marked(&kept, 0), "the unchanged square is copied");
        assert!(!marked(&kept, 1), "the moved one is tessellated");
        // Unmarked, the kept mesh is the fresh one exactly.
        let old = mesh_group(&before, &mut tessellators);
        let kept = mesh_group_keeping(&after, Some((&before, &old)), &mut tessellators);
        assert!(same_mesh(&kept, &fresh));
    }

    #[test]
    fn a_kept_stroke_points_at_its_new_width_slot() {
        let object = object(1);
        let mut tessellators = Tessellators::default();
        let before = squares(&[0.0, 20.0], object);
        let old = mesh_group(&before, &mut tessellators);
        // The first shape becomes a fill, so the kept stroke's width moves to slot 0.
        let mut after = before.clone();
        after.shapes[0].paint = Paint::Fill(lyon::tessellation::FillRule::EvenOdd);
        let kept = mesh_group_keeping(&after, Some((&before, &old)), &mut tessellators);
        assert_eq!(kept.widths.len(), 1);
        let range = kept.shapes[1].vertices.clone();
        assert!(kept.vertices[range].iter().all(|v| v.width_slot() == 0));
        assert!(same_mesh(&kept, &mesh_group(&after, &mut tessellators)));
    }

    /// A path with sharp turns, close and nearly back on itself, where lyon folds inner joins.
    fn zigzag() -> Path {
        let mut builder = Path::builder();
        builder.begin(point(0.0, 0.0));
        for (i, (x, y)) in [
            (30.0, 2.0),
            (4.0, 9.0),
            (40.0, 14.0),
            (38.0, 40.0),
            (36.0, 15.0),
            (60.0, 30.0),
            (61.0, 0.0),
            (70.0, 31.0),
        ]
        .into_iter()
        .enumerate()
        {
            if i == 4 {
                builder.quadratic_bezier_to(point(50.0, 60.0), point(x, y));
            } else {
                builder.line_to(point(x, y));
            }
        }
        builder.end(false);
        builder.build()
    }

    /// How a mesh covers a grid of samples over `path`'s stroke at `width`: how many samples it
    /// covers outside the true stroke, and how many inside it are left uncovered.
    fn coverage(path: &Path, width: f32, mesh: &[[[f32; 2]; 3]]) -> (usize, usize) {
        let segments: Vec<([f32; 2], [f32; 2])> = {
            let mut segments = Vec::new();
            for event in lyon::path::iterator::PathIterator::flattened(path.iter(), TOLERANCE / 4.0)
            {
                if let lyon::path::Event::Line { from, to } = event {
                    segments.push((from.to_array(), to.to_array()));
                }
            }
            segments
        };
        let distance = |[x, y]: [f32; 2]| {
            segments
                .iter()
                .map(|&([ax, ay], [bx, by])| {
                    let (dx, dy) = (bx - ax, by - ay);
                    let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy).max(1e-12))
                        .clamp(0.0, 1.0);
                    (x - ax - t * dx).hypot(y - ay - t * dy)
                })
                .fold(f32::MAX, f32::min)
        };
        let inside = |[x, y]: [f32; 2], [a, b, c]: &[[f32; 2]; 3]| {
            let side = |[px, py]: [f32; 2], [qx, qy]: [f32; 2]| {
                (qx - px) * (y - py) - (qy - py) * (x - px)
            };
            let (d0, d1, d2) = (side(*a, *b), side(*b, *c), side(*c, *a));
            (d0 >= 0.0 && d1 >= 0.0 && d2 >= 0.0) || (d0 <= 0.0 && d1 <= 0.0 && d2 <= 0.0)
        };
        let margin = TOLERANCE * 1.5;
        let step = (width / 5.0).max(0.15);
        let (mut outside, mut gaps) = (0, 0);
        let mut y = -width - 2.0;
        while y < 60.0 + width {
            let mut x = -width - 2.0;
            while x < 72.0 + width {
                let d = distance([x, y]);
                let covered = mesh.iter().any(|triangle| inside([x, y], triangle));
                if covered && d > width / 2.0 + margin {
                    outside += 1;
                }
                if !covered && d < width / 2.0 - margin {
                    gaps += 1;
                }
                x += step;
            }
            y += step;
        }
        (outside, gaps)
    }

    /// `path`'s stroke tessellated at `tessellated` and drawn at `drawn`, as triangles.
    fn stroke_triangles(path: &Path, tessellated: f32, drawn: f32) -> Vec<[[f32; 2]; 3]> {
        let mut geometry: VertexBuffers<Vertex, u32> = VertexBuffers::new();
        let options = StrokeOptions::tolerance(TOLERANCE)
            .with_line_width(tessellated)
            .with_line_join(LineJoin::Round)
            .with_line_cap(LineCap::Round);
        let _ = StrokeTessellator::new().tessellate_path(
            path,
            &options,
            &mut BuffersBuilder::new(&mut geometry, |v: StrokeVertex| {
                Vertex::stroke(
                    v.position_on_path().to_array(),
                    v.normal().to_array(),
                    [0.0; 4],
                    0,
                )
            }),
        );
        let corner = |i: u32| geometry.vertices[i as usize].drawn_position(&[drawn]);
        geometry
            .indices
            .chunks_exact(3)
            .map(|t| [corner(t[0]), corner(t[1]), corner(t[2])])
            .collect()
    }

    /// The check on `WIDTH_RANGE` (ADR 0021): a mesh narrowed to the bottom of its range covers
    /// what a fresh tessellation at that width covers, outside the stroke and inside it.
    /// Widening, the control, draws outside, which shows the check can tell. The gaps that rule
    /// out ranges of 3 and 4 are thinner than this grid sees; #692 measured them by rasterizing
    /// the generated Map's coasts and sharp paths finely.
    #[test]
    fn a_mesh_narrowed_within_its_range_covers_what_a_fresh_one_does() {
        for path in [wiggle(), zigzag()] {
            for top in [2.0, 4.0, 8.0, 16.0] {
                for drawn in [top / crate::vector::WIDTH_RANGE * 1.001, top * 0.7] {
                    let fresh = coverage(&path, drawn, &stroke_triangles(&path, drawn, drawn));
                    let narrowed = coverage(&path, drawn, &stroke_triangles(&path, top, drawn));
                    assert!(
                        narrowed.0 <= fresh.0 && narrowed.1 <= fresh.1 + 2,
                        "{top} drawn at {drawn}: narrowed {narrowed:?}, fresh {fresh:?}"
                    );
                }
            }
        }
        let path = zigzag();
        let widened = coverage(&path, 16.0, &stroke_triangles(&path, 4.0, 16.0));
        let fresh = coverage(&path, 16.0, &stroke_triangles(&path, 16.0, 16.0));
        assert!(
            widened.0 > fresh.0 + 3,
            "widened {widened:?}, fresh {fresh:?}"
        );
    }

    #[test]
    fn a_moved_fill_is_tessellated_again() {
        let id = Id::new();
        let cache = TessellationCache::new();
        let before = landmass(id, 1, 0.0, 2.0);
        build(&before, &[], &cache);
        let old = kept(&cache, &before);
        let after = landmass(id, 2, 5.0, 2.0);
        let built = build(&after, &[], &cache);
        let new = kept(&cache, &after);
        assert!(!Arc::ptr_eq(&old[0], &new[0]));
        // The outline is unchanged, so it keeps its mesh.
        assert!(Arc::ptr_eq(&old[1], &new[1]));
        let (expected, widths) = batched(&after);
        assert_eq!(
            positions(&built.geometry, &built.widths),
            positions(&expected, &widths)
        );
    }

    fn resolved(groups: &[VectorGroup], cache: &TessellationCache) -> Vec<Arc<GroupMesh>> {
        resolve(groups, cache, &mut Tessellators::default())
            .into_iter()
            .map(|mesh| mesh.expect("resolved"))
            .collect()
    }

    #[test]
    fn a_moved_group_draws_its_cached_mesh_moved() {
        let id = Id::new();
        let cache = TessellationCache::new();
        let before = landmass(id, 1, 0.0, 2.0);
        let drawn = resolved(&before, &cache);
        let stored = kept(&cache, &before);
        let d = [7.5, -3.25];
        // A moved Object gets a new version, but its paths stay where they were.
        let after: Vec<VectorGroup> = landmass(id, 2, 0.0, 2.0)
            .into_iter()
            .map(|group| group.with_offset(d))
            .collect();
        let moved = resolved(&after, &cache);
        let new = kept(&cache, &after);
        assert!(
            stored.iter().zip(&new).all(|(a, b)| Arc::ptr_eq(a, b)),
            "the cache keeps the meshes where the paths are, so nothing is tessellated"
        );
        for (old, moved) in drawn.iter().zip(&moved) {
            assert_eq!(moved.indices, old.indices);
            assert_eq!(moved.widths, old.widths);
            assert_eq!(moved.vertices.len(), old.vertices.len());
            for (a, b) in old.vertices.iter().zip(&moved.vertices) {
                assert_eq!(b.position, [a.position[0] + d[0], a.position[1] + d[1]]);
                assert_eq!(b.is_stroke(), a.is_stroke());
                assert_eq!(b.width_slot(), a.width_slot());
                let [ax, ay] = a.drawn_position(&old.widths);
                let [bx, by] = b.drawn_position(&moved.widths);
                assert!((bx - ax - d[0]).abs() < 1e-4 && (by - ay - d[1]).abs() < 1e-4);
            }
            let [x0, y0, x1, y1] = old.bounds;
            assert_eq!(moved.bounds, [x0 + d[0], y0 + d[1], x1 + d[0], y1 + d[1]]);
        }
        assert!(
            moved[1].vertices.iter().all(Vertex::is_stroke),
            "the outline's stroke moved too"
        );
    }

    #[test]
    fn a_group_with_no_offset_draws_the_cached_mesh_itself() {
        let id = Id::new();
        let cache = TessellationCache::new();
        let groups = landmass(id, 1, 0.0, 2.0);
        resolved(&groups, &cache);
        let stored = kept(&cache, &groups);
        let drawn = resolved(&groups, &cache);
        assert!(stored.iter().zip(&drawn).all(|(a, b)| Arc::ptr_eq(a, b)));
    }

    #[test]
    fn a_group_of_no_object_is_moved_by_its_offset() {
        let cache = TessellationCache::new();
        let still = fill(0.0, None);
        let moved = still.clone().with_offset([2.0, 5.0]);
        let meshes = resolved(&[still, moved], &cache);
        for (a, b) in meshes[0].vertices.iter().zip(&meshes[1].vertices) {
            assert_eq!(b.position, [a.position[0] + 2.0, a.position[1] + 5.0]);
        }
    }

    #[test]
    fn a_background_rebuild_also_keeps_unchanged_meshes() {
        let id = Id::new();
        let cache = TessellationCache::new();
        let before = landmass(id, 1, 0.0, 2.0);
        cache.rebuild(&before).run(|| {});
        let old = kept(&cache, &before);
        let after = landmass(id, 2, 0.0, 6.0);
        cache.rebuild(&after).run(|| {});
        let new = kept(&cache, &after);
        assert!(Arc::ptr_eq(&old[0], &new[0]));
        assert!(!Arc::ptr_eq(&old[1], &new[1]));
    }

    #[test]
    fn f16_packing_matches_ieee_half_precision() {
        for (value, bits) in [
            (0.0, 0x0000),
            (-0.0, 0x8000),
            (1.0, 0x3c00),
            (-2.0, 0xc000),
            (0.5, 0x3800),
            (65504.0, 0x7bff),
            (1.0e6, 0x7c00),
            (2f32.powi(-24), 0x0001),
            (2f32.powi(-14), 0x0400),
            // Halfway between 1 and the next f16 rounds to the even one.
            (1.0 + 2f32.powi(-11), 0x3c00),
            (1.0 + 3.0 * 2f32.powi(-11), 0x3c02),
        ] {
            assert_eq!(f16_bits(value), bits, "{value}");
        }
        for value in [0.0, 1.0, -0.75, 0.333, 1.414, -3.9, 2f32.powi(-20)] {
            let back = f16_value(f16_bits(value));
            assert!(
                (back - value).abs() <= value.abs() / 2048.0,
                "{value} → {back}"
            );
        }
    }

    /// A stroke with curves and sharp turns, so it has round joins and folded inner joins.
    fn wiggle() -> Path {
        let mut builder = Path::builder();
        builder.begin(point(0.0, 0.0));
        builder.line_to(point(40.0, 3.0));
        builder.quadratic_bezier_to(point(80.0, 60.0), point(20.0, 50.0));
        builder.line_to(point(35.0, 10.0));
        builder.cubic_bezier_to(point(90.0, -30.0), point(120.0, 80.0), point(60.0, 90.0));
        builder.end(false);
        builder.build()
    }

    #[test]
    fn a_stroke_is_drawn_where_lyon_puts_it_to_within_f16_precision() {
        // Widths at the top of their range, so the mesh is tessellated at the width drawn.
        for width in [0.5, 2.0, 16.0] {
            let group = VectorGroup {
                shapes: vec![VectorShape {
                    path: Arc::new(wiggle()),
                    color: Color::rgb(1, 2, 3),
                    paint: Paint::Stroke { width },
                    style: FillStyle::FLAT,
                }],
                effect: false,
                object: None,
                placement: crate::vector::Placement::Canvas,
                offset: [0.0, 0.0],
            };
            let mesh = mesh_group(&group, &mut Tessellators::default());
            assert_eq!(mesh.widths, [width]);
            let mut lyon: VertexBuffers<[f32; 2], u32> = VertexBuffers::new();
            let options = StrokeOptions::tolerance(TOLERANCE)
                .with_line_width(width)
                .with_line_join(LineJoin::Round)
                .with_line_cap(LineCap::Round);
            let _ = StrokeTessellator::new().tessellate_path(
                &wiggle(),
                &options,
                &mut BuffersBuilder::new(&mut lyon, |v: StrokeVertex| v.position().to_array()),
            );
            assert_eq!(mesh.indices, lyon.indices);
            let worst = mesh
                .vertices
                .iter()
                .zip(&lyon.vertices)
                .map(|(v, &[x, y])| {
                    let [dx, dy] = v.drawn_position(&mesh.widths);
                    (dx - x).hypot(dy - y)
                })
                .fold(0.0, f32::max);
            // ADR 0021: about 0.02 Canvas units at a width of 20, under `TOLERANCE`.
            assert!(
                worst <= 0.001 * width.max(1.0),
                "width {width}: off by {worst}"
            );
            // The bounds take in the stroke's width.
            let expected = lyon
                .vertices
                .iter()
                .fold(EMPTY_BOUNDS, |b, &[x, y]| union(b, [x, y, x, y]));
            for (got, want) in mesh.bounds.iter().zip(expected) {
                assert!(
                    (got - want).abs() <= 0.001 * width.max(1.0),
                    "{got} vs {want}"
                );
            }
        }
    }

    #[test]
    fn merging_moves_each_meshs_width_slots_after_the_ones_before() {
        let (a, b) = (object(1), object(1));
        let mut wide = stroke(20.0, b);
        wide.shapes[0].paint = Paint::Stroke { width: 6.0 };
        let groups = [fill(0.0, Some(a)), stroke(0.0, a), wide];
        let meshes: Vec<_> = groups
            .iter()
            .map(|g| Some(Arc::new(mesh_group(g, &mut Tessellators::default()))))
            .collect();
        let built = merge(&meshes, &DrawnWidths::of(&groups), &[]);
        assert_eq!(built.widths, [2.0, 6.0]);
        // Without the groups' widths, the meshes draw at the widths they were tessellated at.
        let tops = merge(&meshes, &DrawnWidths::default(), &[]);
        assert_eq!(tops.widths, [2.0, 8.0]);
        let slots: Vec<Option<u32>> = built
            .geometry
            .vertices
            .iter()
            .map(|v| v.is_stroke().then(|| v.width_slot()))
            .collect();
        let fills = meshes[0].as_ref().map_or(0, |m| m.vertices.len());
        let first = meshes[1].as_ref().map_or(0, |m| m.vertices.len());
        assert!(slots[..fills].iter().all(Option::is_none));
        assert!(slots[fills..fills + first].iter().all(|&s| s == Some(0)));
        assert!(slots[fills + first..].iter().all(|&s| s == Some(1)));
    }
}
