//! Group meshes kept in persistent GPU buffers between frames, so an edit uploads only the
//! meshes that changed (ADR 0019).
//!
//! Each mesh gets a range of vertices and a range of indices in one page (a vertex buffer and
//! an index buffer, each under the device's `max_buffer_size`). Its indices are stored counted
//! from the page's first vertex, so the meshes of neighbouring groups that sit next to each
//! other in a page still merge into one draw, as `chunk::merge` merges them. Stacking
//! order lives in the draw list, which is rebuilt on every update; the buffer layout follows it
//! only until an edit moves something.
//!
//! Stroke widths live apart from the pages, in one width buffer that every page's stroke
//! vertices index (ADR 0021; on the GPU it is a texture, see `WidthTable` in `renderer.rs`). Each mesh gets a range of width slots there, and its stroke
//! vertices' slots are counted from the start of that range when it is written.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use super::chunk::{Draw, DrawnWidths, GroupMesh, MERGE_LIMIT, Vertex, union};

/// Space left over when the pages are laid out again, as a fraction of what is in them, so the
/// next edits fit without another layout.
const SPARE: (u64, u64) = (1, 2);

/// The smallest page, in vertices and indices, so a small Map does not lay out again on every
/// edit that grows it a little.
const MIN_PAGE: (u32, u32) = (4096, 16_384);

/// The smallest width buffer, in widths.
const MIN_WIDTHS: u32 = 64;

/// What a frame may spend writing finished background results to the pages. Anything over
/// carries to the next frame, so input is never held up for more than about one frame.
pub(crate) const APPLY_BUDGET: Duration = Duration::from_millis(4);

/// Free ranges of a page's vertices or indices, kept sorted and merged with their neighbours.
#[derive(Debug)]
pub(super) struct Allocator {
    capacity: u32,
    free: Vec<Range<u32>>,
}

impl Allocator {
    pub(super) fn new(capacity: u32) -> Self {
        Self {
            capacity,
            free: std::iter::once(0..capacity)
                .filter(|range| range.start < range.end)
                .collect(),
        }
    }

    /// The first free range that holds `len`, or `None` if none does.
    pub(super) fn allocate(&mut self, len: u32) -> Option<Range<u32>> {
        let at = self
            .free
            .iter()
            .position(|range| range.len() >= len as usize)?;
        let range = &mut self.free[at];
        let taken = range.start..range.start + len;
        range.start += len;
        if range.start == range.end {
            self.free.remove(at);
        }
        Some(taken)
    }

    /// Gives `range` back, merging it with the free ranges either side.
    pub(super) fn release(&mut self, range: Range<u32>) {
        if range.start >= range.end {
            return;
        }
        let at = self.free.partition_point(|free| free.start < range.start);
        let joins_before = at > 0 && self.free[at - 1].end == range.start;
        let joins_after = at < self.free.len() && self.free[at].start == range.end;
        match (joins_before, joins_after) {
            (true, true) => {
                self.free[at - 1].end = self.free[at].end;
                self.free.remove(at);
            }
            (true, false) => self.free[at - 1].end = range.end,
            (false, true) => self.free[at].start = range.start,
            (false, false) => self.free.insert(at, range),
        }
    }

    pub(super) fn capacity(&self) -> u32 {
        self.capacity
    }

    /// Makes room for `capacity`, keeping what is allocated where it is.
    fn grow(&mut self, capacity: u32) {
        let old = self.capacity;
        if capacity > old {
            self.capacity = capacity;
            self.release(old..capacity);
        }
    }
}

/// Where a page's buffers live: the GPU in the renderer, plain arrays in tests.
pub(super) trait Pages {
    /// Drops every page and makes new, empty ones of these sizes (vertices, indices).
    fn reset(&mut self, sizes: &[(u32, u32)]);
    /// Adds an empty page of this size (vertices, indices) after the others, which are kept.
    fn add(&mut self, size: (u32, u32));
    /// Writes `vertices` from vertex `vertex_at`, with their width slots moved on by
    /// `width_base` (see `Vertex::rebased`), and `indices` from index `index_at` of `page`.
    fn write(
        &mut self,
        page: usize,
        vertex_at: u32,
        vertices: &[Vertex],
        width_base: u32,
        index_at: u32,
        indices: &[u32],
    );
    /// Drops the width buffer and makes a new, empty one of `capacity` widths.
    fn reset_widths(&mut self, capacity: u32);
    /// Writes `widths` to the width buffer from slot `at`.
    fn write_widths(&mut self, at: u32, widths: &[f32]);
}

/// One mesh's place in a page. It holds the mesh, so the address it is found by is never
/// reused by another mesh while it is here.
struct Slot {
    _mesh: Arc<GroupMesh>,
    page: usize,
    vertices: Range<u32>,
    indices: Range<u32>,
    /// Its range of the width buffer.
    widths: Range<u32>,
}

struct Page {
    vertices: Allocator,
    indices: Allocator,
}

/// Draws that read one page, which is bound once for all of them.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Segment {
    pub(super) page: usize,
    pub(super) draws: Range<usize>,
}

/// How long an update may spend writing meshes, and how long it has spent so far (a test gives
/// it a clock it controls, so the budget is checked without depending on the machine).
pub(super) struct Budget<'a> {
    pub(super) limit: Duration,
    pub(super) elapsed: &'a dyn Fn() -> Duration,
}

/// What an update did.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Update {
    /// How many vertices were written.
    pub(super) written: usize,
    /// Whether every mesh is drawn; `false` if the budget ran out first.
    pub(super) done: bool,
}

/// Every mesh drawn, where it sits in the pages, and the draws in stacking order.
pub(super) struct Resident {
    /// The most vertices and indices one page may hold (the device's `max_buffer_size`).
    max: (u32, u32),
    pages: Vec<Page>,
    /// Free slots of the width buffer.
    widths: Allocator,
    /// What the width buffer holds, so it can be written again when it grows.
    width_values: Vec<f32>,
    /// The slots of `width_values` changed since they were last written to the pages. They
    /// are written in one go at the end of an update, not one mesh at a time.
    dirty_widths: Option<Range<u32>>,
    /// Found by the mesh's address (see [`key`]).
    slots: HashMap<usize, Slot>,
    pub(super) draws: Vec<Draw>,
    pub(super) segments: Vec<Segment>,
    /// Ranges of `segments`, one per run (see `LyonRenderer::set_runs`).
    pub(super) runs: Vec<Range<usize>>,
}

/// The most elements of `size` bytes a buffer of `max_bytes` holds, as a `u32`.
fn elements(max_bytes: u64, size: usize) -> u32 {
    (max_bytes / size as u64).min(u64::from(u32::MAX)) as u32
}

/// A mesh's address, which its [`Slot`] keeps from being reused while the mesh is there.
fn key(mesh: &Arc<GroupMesh>) -> usize {
    Arc::as_ptr(mesh) as usize
}

impl Resident {
    /// No pages yet; each buffer will stay under `max_buffer_size` bytes.
    pub(super) fn new(max_buffer_size: u64) -> Self {
        Self {
            max: (
                elements(max_buffer_size, std::mem::size_of::<Vertex>()),
                elements(max_buffer_size, std::mem::size_of::<u32>()),
            ),
            pages: Vec::new(),
            widths: Allocator::new(0),
            width_values: Vec::new(),
            dirty_widths: None,
            slots: HashMap::new(),
            draws: Vec::new(),
            segments: Vec::new(),
            runs: Vec::new(),
        }
    }

    /// Whether a mesh this size fits in a page at all. One that doesn't is left out, as the
    /// device could not hold it in any buffer.
    fn fits_a_page(&self, mesh: &GroupMesh) -> bool {
        mesh.vertices.len() as u64 <= u64::from(self.max.0)
            && mesh.indices.len() as u64 <= u64::from(self.max.1)
    }

    /// Draws `meshes` in order, split into runs at `cuts` (as `merge` does), writing to `pages`
    /// only the meshes that are not there yet. Meshes no longer drawn give their space back.
    /// With a `budget`, writing stops before a mesh that would spend it, judged by the slowest
    /// write so far (at least one mesh is always written), and the meshes not written are left
    /// out of the draws until a later update writes them. A budgeted update that runs out of
    /// room adds a page instead of laying every page out again, which would write everything.
    /// Strokes are drawn at `widths`: a mesh already in the pages whose widths changed has only
    /// its widths written (ADR 0021).
    pub(super) fn update(
        &mut self,
        meshes: &[Option<Arc<GroupMesh>>],
        widths: &DrawnWidths,
        cuts: &[usize],
        budget: Option<Budget<'_>>,
        pages: &mut impl Pages,
    ) -> Update {
        let drawn: Vec<&Arc<GroupMesh>> = meshes
            .iter()
            .flatten()
            .filter(|mesh| !mesh.indices.is_empty() && self.fits_a_page(mesh))
            .collect();
        let wanted: HashSet<usize> = drawn.iter().map(|&mesh| key(mesh)).collect();
        let gone: Vec<usize> = self
            .slots
            .keys()
            .filter(|key| !wanted.contains(key))
            .copied()
            .collect();
        for key in gone {
            if let Some(slot) = self.slots.remove(&key) {
                let page = &mut self.pages[slot.page];
                page.vertices.release(slot.vertices);
                page.indices.release(slot.indices);
                self.widths.release(slot.widths);
            }
        }
        let mut written = 0;
        let mut placed = true;
        let mut done = true;
        let mut slowest = Duration::ZERO;
        for (at, &mesh) in drawn.iter().enumerate() {
            if self.slots.contains_key(&key(mesh)) {
                continue;
            }
            let began = budget.as_ref().map(|budget| (budget.elapsed)());
            if let (Some(budget), Some(began)) = (&budget, began)
                && written > 0
                && began + slowest > budget.limit
            {
                done = false;
                break;
            }
            let mut count = self.place(mesh, pages);
            if count.is_none() && budget.is_some() {
                self.add_page(&drawn[at..], pages);
                count = self.place(mesh, pages);
            }
            match count {
                Some(count) => written += count,
                None => {
                    placed = false;
                    break;
                }
            }
            if let (Some(budget), Some(began)) = (&budget, began) {
                slowest = slowest.max((budget.elapsed)().saturating_sub(began));
            }
        }
        // A budgeted update has only begun filling the page it may have added, so it never
        // counts as mostly empty.
        if !placed || (budget.is_none() && self.mostly_empty()) {
            written = self.lay_out(&drawn, pages);
            done = true;
        }
        self.set_widths(meshes, widths);
        if let Some(dirty) = self.dirty_widths.take() {
            pages.write_widths(
                dirty.start,
                &self.width_values[dirty.start as usize..dirty.end as usize],
            );
        }
        self.list_draws(meshes, cuts);
        Update { written, done }
    }

    /// Finds room for `mesh` in some page and writes it there. `None` if no page has room.
    fn place(&mut self, mesh: &Arc<GroupMesh>, pages: &mut impl Pages) -> Option<usize> {
        let (vertices, indices) = (mesh.vertices.len() as u32, mesh.indices.len() as u32);
        for (index, page) in self.pages.iter_mut().enumerate() {
            let Some(vertex_range) = page.vertices.allocate(vertices) else {
                continue;
            };
            let Some(index_range) = page.indices.allocate(indices) else {
                page.vertices.release(vertex_range);
                continue;
            };
            let width_range = self.place_widths(mesh, pages);
            write(
                pages,
                index,
                mesh,
                &vertex_range,
                &index_range,
                &width_range,
            );
            self.slots.insert(
                key(mesh),
                Slot {
                    _mesh: mesh.clone(),
                    page: index,
                    vertices: vertex_range,
                    indices: index_range,
                    widths: width_range,
                },
            );
            return Some(vertices as usize);
        }
        None
    }

    /// Puts the widths each mesh is drawn at in its width slots, marking the slots that change.
    fn set_widths(&mut self, meshes: &[Option<Arc<GroupMesh>>], drawn: &DrawnWidths) {
        for (position, mesh) in meshes.iter().enumerate() {
            let Some(mesh) = mesh else { continue };
            let Some(slot) = self.slots.get(&key(mesh)) else {
                continue;
            };
            let range = slot.widths.start as usize..slot.widths.end as usize;
            let want = drawn.for_mesh(position, mesh);
            let Some(have) = self.width_values.get_mut(range.clone()) else {
                continue;
            };
            if have != want && have.len() == want.len() {
                have.copy_from_slice(want);
                let range = slot.widths.clone();
                self.dirty_widths = Some(match self.dirty_widths.take() {
                    Some(dirty) => dirty.start.min(range.start)..dirty.end.max(range.end),
                    None => range,
                });
            }
        }
    }

    /// Finds width slots for `mesh`'s strokes and writes their widths there, growing the width
    /// buffer if it is full.
    fn place_widths(&mut self, mesh: &GroupMesh, pages: &mut impl Pages) -> Range<u32> {
        let len = mesh.widths.len() as u32;
        if len == 0 {
            return 0..0;
        }
        let range = match self.widths.allocate(len) {
            Some(range) => range,
            None => {
                let old = self.widths.capacity();
                let capacity = old.saturating_mul(2).max(old + len).max(MIN_WIDTHS);
                self.widths.grow(capacity);
                self.width_values.resize(capacity as usize, 0.0);
                pages.reset_widths(capacity);
                // The new buffer is empty, so everything in it is written.
                self.dirty_widths = Some(0..old);
                // Grown by at least `len` past everything allocated, so this always fits.
                self.widths.allocate(len).unwrap_or(old..old + len)
            }
        };
        self.width_values[range.start as usize..range.end as usize].copy_from_slice(&mesh.widths);
        self.dirty_widths = Some(match self.dirty_widths.take() {
            Some(dirty) => dirty.start.min(range.start)..dirty.end.max(range.end),
            None => range.clone(),
        });
        range
    }

    /// Adds a page with room for the meshes of `rest` that are not written yet, with spare room,
    /// and at least as big as the pages so far together, so a Map that lands bit by bit needs
    /// only a few pages.
    fn add_page(&mut self, rest: &[&Arc<GroupMesh>], pages: &mut impl Pages) {
        let unwritten: Vec<&&Arc<GroupMesh>> = rest
            .iter()
            .filter(|&&mesh| !self.slots.contains_key(&key(mesh)))
            .collect();
        let with_spare = |n: u64| n + n * SPARE.0 / SPARE.1;
        let total = |count: fn(&GroupMesh) -> usize| -> u64 {
            unwritten.iter().map(|mesh| count(mesh) as u64).sum()
        };
        let so_far = |capacity: fn(&Page) -> u32| -> u64 {
            self.pages
                .iter()
                .map(|page| u64::from(capacity(page)))
                .sum()
        };
        let size = |want: u64, so_far: u64, min: u32, max: u32| {
            want.max(so_far).max(u64::from(min)).min(u64::from(max)) as u32
        };
        let page_size = (
            size(
                with_spare(total(|m| m.vertices.len())),
                so_far(|page| page.vertices.capacity()),
                MIN_PAGE.0,
                self.max.0,
            ),
            size(
                with_spare(total(|m| m.indices.len())),
                so_far(|page| page.indices.capacity()),
                MIN_PAGE.1,
                self.max.1,
            ),
        );
        pages.add(page_size);
        self.pages.push(Page {
            vertices: Allocator::new(page_size.0),
            indices: Allocator::new(page_size.1),
        });
    }

    /// Whether the pages hold under a quarter of their room, so laying them out again (with
    /// the usual spare room) gives memory back.
    fn mostly_empty(&self) -> bool {
        let capacity: u64 = self
            .pages
            .iter()
            .map(|page| u64::from(page.vertices.capacity()))
            .sum();
        let used: u64 = self
            .slots
            .values()
            .map(|slot| slot.vertices.len() as u64)
            .sum();
        capacity > u64::from(MIN_PAGE.0) && used * 4 < capacity
    }

    /// Makes new pages for `drawn`, with spare room, and writes every mesh into them in
    /// stacking order, so neighbouring groups sit next to each other again and merge.
    fn lay_out(&mut self, drawn: &[&Arc<GroupMesh>], pages: &mut impl Pages) -> usize {
        self.slots.clear();
        let mut unique: Vec<&Arc<GroupMesh>> = Vec::with_capacity(drawn.len());
        let mut seen = HashSet::new();
        for &mesh in drawn {
            if seen.insert(key(mesh)) {
                unique.push(mesh);
            }
        }
        let total = |count: fn(&GroupMesh) -> usize| -> u64 {
            unique.iter().map(|mesh| count(mesh) as u64).sum()
        };
        let with_spare = |n: u64| n + n * SPARE.0 / SPARE.1;
        let want = (
            with_spare(total(|m| m.vertices.len())),
            with_spare(total(|m| m.indices.len())),
        );
        // Every page is filled to leave the same share of spare room.
        let page_size = (
            want.0.max(u64::from(MIN_PAGE.0)).min(u64::from(self.max.0)) as u32,
            want.1.max(u64::from(MIN_PAGE.1)).min(u64::from(self.max.1)) as u32,
        );
        let one_page = want.0 <= u64::from(self.max.0) && want.1 <= u64::from(self.max.1);
        let fill = if one_page {
            (u64::MAX, u64::MAX)
        } else {
            (
                (u64::from(page_size.0) * SPARE.1 / (SPARE.0 + SPARE.1)).max(1),
                (u64::from(page_size.1) * SPARE.1 / (SPARE.0 + SPARE.1)).max(1),
            )
        };
        // Which page each mesh goes in.
        let mut assigned: Vec<usize> = Vec::with_capacity(unique.len());
        let mut used = (0u64, 0u64);
        let mut count = 1;
        for mesh in &unique {
            let size = (mesh.vertices.len() as u64, mesh.indices.len() as u64);
            if used != (0, 0) && (used.0 + size.0 > fill.0 || used.1 + size.1 > fill.1) {
                count += 1;
                used = (0, 0);
            }
            used = (used.0 + size.0, used.1 + size.1);
            assigned.push(count - 1);
        }
        let sizes = vec![page_size; count];
        pages.reset(&sizes);
        let width_capacity = (with_spare(total(|m| m.widths.len())))
            .max(u64::from(MIN_WIDTHS))
            .min(u64::from(u32::MAX)) as u32;
        self.widths = Allocator::new(width_capacity);
        self.width_values = vec![0.0; width_capacity as usize];
        self.pages = sizes
            .iter()
            .map(|&(vertices, indices)| Page {
                vertices: Allocator::new(vertices),
                indices: Allocator::new(indices),
            })
            .collect();
        let mut written = 0;
        for (mesh, page) in unique.into_iter().zip(assigned) {
            let target = &mut self.pages[page];
            let (Some(vertex_range), Some(index_range)) = (
                target.vertices.allocate(mesh.vertices.len() as u32),
                target.indices.allocate(mesh.indices.len() as u32),
            ) else {
                continue;
            };
            let width_range = self
                .widths
                .allocate(mesh.widths.len() as u32)
                .filter(|_| !mesh.widths.is_empty())
                .unwrap_or(0..0);
            self.width_values[width_range.start as usize..width_range.end as usize]
                .copy_from_slice(&mesh.widths[..width_range.len()]);
            write(pages, page, mesh, &vertex_range, &index_range, &width_range);
            written += mesh.vertices.len();
            self.slots.insert(
                key(mesh),
                Slot {
                    _mesh: mesh.clone(),
                    page,
                    vertices: vertex_range,
                    indices: index_range,
                    widths: width_range,
                },
            );
        }
        // Written in one go, once every mesh has its slots.
        pages.reset_widths(width_capacity);
        self.dirty_widths = Some(0..width_capacity);
        written
    }

    /// The draws for `meshes` in stacking order, merging neighbours as `merge` does when they
    /// also sit next to each other in one page.
    fn list_draws(&mut self, meshes: &[Option<Arc<GroupMesh>>], cuts: &[usize]) {
        self.draws.clear();
        self.segments.clear();
        self.runs.clear();
        let mut run_start = 0;
        let mut remaining_cuts = cuts.iter().peekable();
        let mut split = false;
        for (position, mesh) in meshes.iter().enumerate() {
            while remaining_cuts.next_if(|&&cut| cut <= position).is_some() {
                self.runs.push(run_start..self.segments.len());
                run_start = self.segments.len();
                split = true;
            }
            let Some(mesh) = mesh else { continue };
            let Some(slot) = self.slots.get(&key(mesh)) else {
                continue;
            };
            let same_page = !split
                && self
                    .segments
                    .last()
                    .is_some_and(|segment| segment.page == slot.page);
            let next = self.draws.len();
            match self.draws.last_mut() {
                Some(last)
                    if same_page
                        && !mesh.once
                        && !last.once
                        && last.effect == mesh.effect
                        && last.indices.end == slot.indices.start
                        && slot.indices.end - last.indices.start <= MERGE_LIMIT =>
                {
                    last.indices.end = slot.indices.end;
                    last.bounds = union(last.bounds, mesh.bounds);
                }
                _ => {
                    self.draws.push(Draw {
                        indices: slot.indices.clone(),
                        once: mesh.once,
                        effect: mesh.effect,
                        bounds: mesh.bounds,
                    });
                    match self.segments.last_mut() {
                        Some(segment) if same_page => segment.draws.end = next + 1,
                        _ => self.segments.push(Segment {
                            page: slot.page,
                            draws: next..next + 1,
                        }),
                    }
                }
            }
            split = false;
        }
        for _ in remaining_cuts {
            self.runs.push(run_start..self.segments.len());
            run_start = self.segments.len();
        }
        self.runs.push(run_start..self.segments.len());
    }

    /// How many pages there are.
    #[cfg(test)]
    pub(super) fn page_count(&self) -> usize {
        self.pages.len()
    }
}

/// Writes `mesh` at its ranges, its indices counted from the page's first vertex and its
/// stroke vertices' width slots from the start of `widths`.
fn write(
    pages: &mut impl Pages,
    page: usize,
    mesh: &GroupMesh,
    vertices: &Range<u32>,
    indices: &Range<u32>,
    widths: &Range<u32>,
) {
    let base = vertices.start;
    let rebased: Vec<u32> = mesh.indices.iter().map(|&index| index + base).collect();
    pages.write(
        page,
        base,
        &mesh.vertices,
        widths.start,
        indices.start,
        &rebased,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Color;
    use crate::vector::cache::TessellationCache;
    use crate::vector::chunk::{Tessellators, merge, mesh_group, resolve};
    use crate::vector::{ObjectRef, Paint, Placement, VectorGroup, VectorShape};
    use lyon::math::point;
    use lyon::path::Path;
    use starscript_core::{FillStyle, Id};
    use std::cell::Cell;

    /// Pages as plain arrays, counting what is written.
    #[derive(Default)]
    struct Arrays {
        pages: Vec<(Vec<Vertex>, Vec<u32>)>,
        widths: Vec<f32>,
        width_resets: usize,
        resets: usize,
        adds: usize,
        writes: usize,
    }

    impl Pages for Arrays {
        fn reset(&mut self, sizes: &[(u32, u32)]) {
            self.resets += 1;
            self.pages = sizes
                .iter()
                .map(|&(v, i)| {
                    (
                        vec![bytemuck::Zeroable::zeroed(); v as usize],
                        vec![u32::MAX; i as usize],
                    )
                })
                .collect();
        }

        fn write(
            &mut self,
            page: usize,
            vertex_at: u32,
            vertices: &[Vertex],
            width_base: u32,
            index_at: u32,
            indices: &[u32],
        ) {
            self.writes += 1;
            let (v, i) = &mut self.pages[page];
            for (to, from) in v[vertex_at as usize..].iter_mut().zip(vertices) {
                *to = from.rebased(width_base);
            }
            i[index_at as usize..index_at as usize + indices.len()].copy_from_slice(indices);
        }

        fn add(&mut self, (v, i): (u32, u32)) {
            self.adds += 1;
            self.pages.push((
                vec![bytemuck::Zeroable::zeroed(); v as usize],
                vec![u32::MAX; i as usize],
            ));
        }

        fn reset_widths(&mut self, capacity: u32) {
            self.width_resets += 1;
            self.widths = vec![f32::NAN; capacity as usize];
        }

        fn write_widths(&mut self, at: u32, widths: &[f32]) {
            self.widths[at as usize..at as usize + widths.len()].copy_from_slice(widths);
        }
    }

    /// The corners `run` draws, in draw order, read back from the pages.
    fn drawn(resident: &Resident, arrays: &Arrays, run: usize) -> Vec<[f32; 2]> {
        resident.segments[resident.runs[run].clone()]
            .iter()
            .flat_map(|segment| {
                let (vertices, indices) = &arrays.pages[segment.page];
                resident.draws[segment.draws.clone()]
                    .iter()
                    .flat_map(|draw| draw.indices.clone())
                    .map(|i| vertices[indices[i as usize] as usize].drawn_position(&arrays.widths))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// The corners `merge` gives for run `run` of the same meshes.
    fn merged(meshes: &[Option<Arc<GroupMesh>>], cuts: &[usize], run: usize) -> Vec<[f32; 2]> {
        let built = merge(meshes, &DrawnWidths::default(), cuts);
        built.draws[built.runs[run].clone()]
            .iter()
            .flat_map(|draw| draw.indices.clone())
            .map(|i| {
                built.geometry.vertices[built.geometry.indices[i as usize] as usize]
                    .drawn_position(&built.widths)
            })
            .collect()
    }

    fn square(x: f32, size: f32) -> VectorGroup {
        let mut builder = Path::builder();
        builder.begin(point(x, 0.0));
        builder.line_to(point(x + size, 0.0));
        builder.line_to(point(x + size, size));
        builder.line_to(point(x, size));
        builder.close();
        VectorGroup::fill(
            builder.build(),
            Color::rgb(10, 20, 30),
            lyon::tessellation::FillRule::EvenOdd,
        )
    }

    /// A many-sided shape, so its mesh is bigger than a square's.
    fn blob(x: f32, sides: usize) -> VectorGroup {
        let mut builder = Path::builder();
        for k in 0..sides {
            let angle = k as f32 / sides as f32 * std::f32::consts::TAU;
            let p = point(x + 10.0 * angle.cos(), 10.0 * angle.sin());
            if k == 0 {
                builder.begin(p);
            } else {
                builder.line_to(p);
            }
        }
        builder.close();
        VectorGroup::fill(
            builder.build(),
            Color::rgb(1, 2, 3),
            lyon::tessellation::FillRule::EvenOdd,
        )
    }

    fn meshes_of(groups: &[VectorGroup]) -> Vec<Option<Arc<GroupMesh>>> {
        let mut tessellators = Tessellators::default();
        groups
            .iter()
            .map(|group| Some(Arc::new(mesh_group(group, &mut tessellators))))
            .collect()
    }

    fn check_every_run(
        resident: &Resident,
        arrays: &Arrays,
        meshes: &[Option<Arc<GroupMesh>>],
        cuts: &[usize],
    ) {
        assert_eq!(resident.runs.len(), cuts.len() + 1);
        for run in 0..=cuts.len() {
            assert_eq!(
                drawn(resident, arrays, run),
                merged(meshes, cuts, run),
                "run {run}"
            );
        }
    }

    #[test]
    fn the_allocator_reuses_and_merges_freed_ranges() {
        let mut allocator = Allocator::new(9);
        let a = allocator.allocate(3).unwrap();
        let b = allocator.allocate(3).unwrap();
        let c = allocator.allocate(3).unwrap();
        assert_eq!((a.clone(), b.clone(), c.clone()), (0..3, 3..6, 6..9));
        assert_eq!(allocator.allocate(1), None, "full");
        allocator.release(a);
        allocator.release(c);
        assert_eq!(allocator.allocate(4), None, "the holes are apart");
        allocator.release(b);
        assert_eq!(allocator.free.len(), 1, "all merged back");
        assert_eq!(allocator.free[0], 0..9);
        assert_eq!(allocator.allocate(9), Some(0..9));
    }

    #[test]
    fn a_first_update_draws_what_merge_draws() {
        let groups: Vec<VectorGroup> = (0..12).map(|i| square(i as f32 * 20.0, 10.0)).collect();
        let meshes = meshes_of(&groups);
        let cuts = [3, 3, 8];
        let mut resident = Resident::new(u64::MAX);
        let mut arrays = Arrays::default();
        resident.update(&meshes, &DrawnWidths::default(), &cuts, None, &mut arrays);
        check_every_run(&resident, &arrays, &meshes, &cuts);
        // Laid out in order on one page, so neighbours merge into as few draws as `merge`.
        assert_eq!(
            resident.draws.len(),
            merge(&meshes, &DrawnWidths::default(), &cuts).draws.len()
        );
    }

    #[test]
    fn an_edit_writes_only_the_changed_mesh_and_keeps_stacking_order() {
        let groups: Vec<VectorGroup> = (0..20).map(|i| square(i as f32 * 20.0, 10.0)).collect();
        let mut meshes = meshes_of(&groups);
        let cuts = [10];
        let mut resident = Resident::new(u64::MAX);
        let mut arrays = Arrays::default();
        resident.update(&meshes, &DrawnWidths::default(), &cuts, None, &mut arrays);
        // Group 4 is edited into a bigger shape, which no longer fits its old place.
        let edited = meshes_of(&[blob(80.0, 40)]).remove(0);
        let size = edited.as_ref().unwrap().vertices.len();
        meshes[4] = edited;
        let written = resident
            .update(&meshes, &DrawnWidths::default(), &cuts, None, &mut arrays)
            .written;
        assert_eq!(written, size, "only the edited mesh is written");
        assert_eq!(arrays.resets, 1, "the spare room took it");
        check_every_run(&resident, &arrays, &meshes, &cuts);
        // The edited group now sits apart from its neighbours, so its draw splits from theirs.
        assert!(resident.draws.len() > merge(&meshes, &DrawnWidths::default(), &cuts).draws.len());
        // Nothing changed: nothing is written.
        assert_eq!(
            resident
                .update(&meshes, &DrawnWidths::default(), &cuts, None, &mut arrays)
                .written,
            0
        );
        check_every_run(&resident, &arrays, &meshes, &cuts);
    }

    #[test]
    fn reordering_groups_moves_draws_not_bytes() {
        let groups: Vec<VectorGroup> = (0..6).map(|i| square(i as f32 * 20.0, 10.0)).collect();
        let mut meshes = meshes_of(&groups);
        let mut resident = Resident::new(u64::MAX);
        let mut arrays = Arrays::default();
        resident.update(&meshes, &DrawnWidths::default(), &[], None, &mut arrays);
        // A Group moved up: the same meshes in another stacking order.
        meshes.swap(1, 4);
        assert_eq!(
            resident
                .update(&meshes, &DrawnWidths::default(), &[], None, &mut arrays)
                .written,
            0
        );
        check_every_run(&resident, &arrays, &meshes, &[]);
    }

    #[test]
    fn running_out_of_room_lays_everything_out_again() {
        let groups: Vec<VectorGroup> = (0..4).map(|i| square(i as f32 * 20.0, 10.0)).collect();
        let mut meshes = meshes_of(&groups);
        let mut resident = Resident::new(u64::MAX);
        let mut arrays = Arrays::default();
        resident.update(&meshes, &DrawnWidths::default(), &[], None, &mut arrays);
        // Far more than the spare room: every group becomes a big blob.
        let blobs: Vec<VectorGroup> = (0..4).map(|i| blob(i as f32 * 30.0, 4000)).collect();
        meshes = meshes_of(&blobs);
        let total: usize = meshes.iter().flatten().map(|m| m.vertices.len()).sum();
        let written = resident
            .update(&meshes, &DrawnWidths::default(), &[], None, &mut arrays)
            .written;
        assert_eq!(arrays.resets, 2);
        assert_eq!(written, total);
        check_every_run(&resident, &arrays, &meshes, &[]);
        assert_eq!(
            resident.draws.len(),
            merge(&meshes, &DrawnWidths::default(), &[]).draws.len(),
            "laid out in order again, so it merges as before"
        );
    }

    #[test]
    fn pages_stay_under_the_buffer_limit() {
        let groups: Vec<VectorGroup> = (0..30).map(|i| blob(i as f32 * 30.0, 64)).collect();
        let meshes = meshes_of(&groups);
        let biggest = meshes
            .iter()
            .flatten()
            .map(|m| m.indices.len() * 4)
            .max()
            .unwrap();
        // Room for a few meshes per buffer, but above the smallest page.
        let limit = (biggest * 8).max(MIN_PAGE.1 as usize * 4) as u64;
        let mut resident = Resident::new(limit);
        let mut arrays = Arrays::default();
        resident.update(&meshes, &DrawnWidths::default(), &[7], None, &mut arrays);
        assert!(resident.page_count() > 1);
        for (vertices, indices) in &arrays.pages {
            assert!(vertices.len() as u64 * 36 <= limit);
            assert!(indices.len() as u64 * 4 <= limit);
        }
        check_every_run(&resident, &arrays, &meshes, &[7]);
    }

    #[test]
    fn a_mesh_too_big_for_any_buffer_is_left_out() {
        let meshes = meshes_of(&[square(0.0, 10.0), blob(30.0, 4000), square(60.0, 10.0)]);
        let mut resident = Resident::new(1024 * 36);
        let mut arrays = Arrays::default();
        resident.update(&meshes, &DrawnWidths::default(), &[], None, &mut arrays);
        let small: Vec<_> = vec![meshes[0].clone(), None, meshes[2].clone()];
        assert_eq!(drawn(&resident, &arrays, 0), merged(&small, &[], 0));
    }

    #[test]
    fn removing_most_of_the_content_gives_memory_back() {
        let groups: Vec<VectorGroup> = (0..40).map(|i| blob(i as f32 * 30.0, 400)).collect();
        let meshes = meshes_of(&groups);
        let mut resident = Resident::new(u64::MAX);
        let mut arrays = Arrays::default();
        resident.update(&meshes, &DrawnWidths::default(), &[], None, &mut arrays);
        let before = arrays.pages[0].0.len();
        let few = meshes[..2].to_vec();
        resident.update(&few, &DrawnWidths::default(), &[], None, &mut arrays);
        assert_eq!(arrays.resets, 2);
        assert!(arrays.pages[0].0.len() < before / 4);
        check_every_run(&resident, &arrays, &few, &[]);
    }

    fn object() -> ObjectRef {
        ObjectRef {
            id: Id::new(),
            version: 1,
        }
    }

    fn outline(x: f32, object: ObjectRef) -> VectorGroup {
        let mut group = square(x, 10.0).of_object(object);
        group.shapes = vec![VectorShape {
            paint: Paint::Stroke { width: 2.0 },
            style: FillStyle::FLAT,
            ..group.shapes.remove(0)
        }];
        group.placement = Placement::Canvas;
        group
    }

    /// Objects whose groups are not next to each other, like ripples drawn before the fill.
    fn interleaved(objects: usize, plain: bool) -> Vec<VectorGroup> {
        let refs: Vec<ObjectRef> = (0..objects).map(|_| object()).collect();
        let mut groups: Vec<VectorGroup> = refs
            .iter()
            .enumerate()
            .map(|(i, &o)| outline(30.0 * i as f32, o))
            .collect();
        for (i, &o) in refs.iter().enumerate() {
            groups.push(square(30.0 * i as f32, 10.0).of_object(o));
            if plain {
                groups.push(square(-30.0 * i as f32, 10.0));
            }
        }
        groups
    }

    fn resolved(groups: &[VectorGroup], cache: &TessellationCache) -> Vec<Option<Arc<GroupMesh>>> {
        resolve(groups, cache, &mut Tessellators::default())
    }

    #[test]
    fn objects_split_across_the_stacking_order_draw_what_merge_draws() {
        let groups = interleaved(100, true);
        let cuts = [70, 70, 140];
        let cache = TessellationCache::new();
        cache.rebuild(&groups).run(|| {});
        let meshes = resolved(&groups, &cache);
        let mut resident = Resident::new(u64::MAX);
        let mut arrays = Arrays::default();
        resident.update(&meshes, &DrawnWidths::default(), &cuts, None, &mut arrays);
        check_every_run(&resident, &arrays, &meshes, &cuts);
    }

    #[test]
    fn a_landing_object_writes_only_its_meshes() {
        let groups = interleaved(300, true);
        let cache = TessellationCache::new();
        let rebuild = cache.rebuild(&groups);
        let mut resident = Resident::new(u64::MAX);
        let mut arrays = Arrays::default();
        // Nothing is ready: only the groups of no Object are drawn.
        let before = resolved(&groups, &cache);
        resident.update(&before, &DrawnWidths::default(), &[], None, &mut arrays);
        let plain: usize = before.iter().flatten().map(|m| m.vertices.len()).sum();
        let mut landed = 0;
        let mut first = None;
        rebuild.run(|| {
            landed += 1;
            if landed == 1 {
                let meshes = resolved(&groups, &cache);
                let new: Vec<usize> = (0..groups.len())
                    .filter(|&i| before[i].is_none() && meshes[i].is_some())
                    .collect();
                let size: usize = new
                    .iter()
                    .filter_map(|&i| meshes[i].as_ref())
                    .map(|m| m.vertices.len())
                    .sum();
                let budget = Some(Budget {
                    limit: APPLY_BUDGET,
                    elapsed: &|| Duration::ZERO,
                });
                let update =
                    resident.update(&meshes, &DrawnWidths::default(), &[], budget, &mut arrays);
                check_every_run(&resident, &arrays, &meshes, &[]);
                first = Some((new.len(), update, size));
            }
        });
        let (new, update, size) = first.unwrap();
        // The first Object has one group in the outlines and one in the fills. The groups of
        // no Object are tessellated again on every update, so they are written again too.
        assert_eq!(new, 2);
        assert_eq!(
            update,
            Update {
                written: size + plain,
                done: true
            }
        );
        assert_eq!(arrays.resets, 1, "the spare room took it");
    }

    /// Clip masks as the Canvas lists them: the land of two scopes, the first Landmass in
    /// both, then the second scope's Coastline holes.
    fn masks(a: ObjectRef, b: ObjectRef, paths: &[VectorGroup; 3]) -> Vec<VectorGroup> {
        let [land_a, land_b, coast_a] = paths.clone();
        vec![
            land_a.clone().of_object(a),
            land_a.of_object(a),
            land_b.of_object(b),
            coast_a.of_object(a),
        ]
    }

    #[test]
    fn clip_masks_are_cached_per_object_and_a_moved_one_writes_only_its_meshes() {
        let (a, b) = (object(), object());
        let paths = [square(0.0, 10.0), square(40.0, 10.0), outline(0.0, a)];
        let cuts = [1, 1, 3];
        let cache = TessellationCache::new();
        let groups = masks(a, b, &paths);
        let first = resolved(&groups, &cache);
        // Unchanged paths tessellate nothing: the very meshes come back.
        let again = resolved(&groups, &cache);
        assert!(
            first
                .iter()
                .zip(&again)
                .all(|(x, y)| Arc::ptr_eq(x.as_ref().unwrap(), y.as_ref().unwrap()))
        );
        let mut resident = Resident::new(u64::MAX);
        let mut arrays = Arrays::default();
        resident.update(&again, &DrawnWidths::of(&groups), &cuts, None, &mut arrays);
        // The second Landmass moves while a gesture is live: a new version, the same paths,
        // drawn moved.
        let moved_b = ObjectRef {
            version: b.version + 1,
            ..b
        };
        let mut moved = masks(a, moved_b, &paths);
        moved[2] = moved[2].clone().with_offset([5.0, -2.0]);
        let meshes = resolved(&moved, &cache);
        for i in [0, 1, 3] {
            assert!(Arc::ptr_eq(
                meshes[i].as_ref().unwrap(),
                first[i].as_ref().unwrap()
            ));
        }
        let size = meshes[2].as_ref().unwrap().vertices.len();
        let written = resident
            .update(&meshes, &DrawnWidths::of(&moved), &cuts, None, &mut arrays)
            .written;
        assert_eq!(written, size, "only the moved Landmass's mask is written");
        assert_eq!(cache.len(), 2, "one entry per Object, however many scopes");
    }

    #[test]
    fn an_update_with_no_budget_left_writes_one_mesh() {
        let groups = interleaved(10, false);
        let cache = TessellationCache::new();
        cache.rebuild(&groups).run(|| {});
        let meshes = resolved(&groups, &cache);
        let mut resident = Resident::new(u64::MAX);
        let mut arrays = Arrays::default();
        let over = || Duration::from_secs(1);
        let mut updates = 0;
        loop {
            let budget = Some(Budget {
                limit: Duration::ZERO,
                elapsed: &over,
            });
            let update =
                resident.update(&meshes, &DrawnWidths::default(), &[], budget, &mut arrays);
            assert!(update.written > 0, "an update always writes a mesh");
            updates += 1;
            if update.done {
                break;
            }
            // What is written so far draws as `merge` draws it, the rest left out.
            let written: Vec<_> = meshes
                .iter()
                .map(|m| m.clone().filter(|m| resident.slots.contains_key(&key(m))))
                .collect();
            check_every_run(&resident, &arrays, &written, &[]);
        }
        assert_eq!(updates, groups.len());
        assert_eq!(arrays.resets, 0, "never laid out again");
        check_every_run(&resident, &arrays, &meshes, &[]);
    }

    #[test]
    fn writing_results_stays_inside_the_frame_budget() {
        // Big outlines, as on the large benchmark Map.
        let groups: Vec<VectorGroup> = (0..600)
            .map(|i| blob(50.0 * i as f32, 400).of_object(object()))
            .collect();
        let cache = TessellationCache::new();
        let rebuild = cache.rebuild(&groups);
        let mut resident = Resident::new(u64::MAX);
        let mut arrays = Arrays::default();
        // A fake clock: every mesh written costs a millisecond, whatever the machine.
        let clock = Cell::new(Duration::ZERO);
        let tick = Duration::from_millis(1);
        let allowed = APPLY_BUDGET.as_millis() as usize;
        let mut frames = Vec::new();
        let mut frame = |resident: &mut Resident, arrays: &mut Arrays| {
            let meshes = resolved(&groups, &cache);
            let start = clock.get();
            let elapsed = || clock.get() - start;
            let before = arrays.writes;
            let update = resident.update(
                &meshes,
                &DrawnWidths::default(),
                &[],
                Some(Budget {
                    limit: APPLY_BUDGET,
                    elapsed: &elapsed,
                }),
                &mut Ticking {
                    arrays: &mut *arrays,
                    clock: &clock,
                    tick,
                },
            );
            frames.push(arrays.writes - before);
            update.done
        };
        // Frames are slower than landings, so results pile up between them.
        let mut landed = 0;
        rebuild.run(|| {
            landed += 1;
            if landed % 10 == 0 {
                frame(&mut resident, &mut arrays);
            }
        });
        while !frame(&mut resident, &mut arrays) {}
        assert!(
            frames.iter().all(|&writes| writes <= allowed),
            "a frame wrote more meshes than the {APPLY_BUDGET:?} budget allows: {frames:?}"
        );
        assert!(frames.contains(&allowed), "{frames:?}");
        assert_eq!(
            arrays.resets, 0,
            "never laid out again, which writes everything"
        );
        assert!(
            resident.page_count() < 12,
            "{} pages",
            resident.page_count()
        );
        let meshes = resolved(&groups, &cache);
        check_every_run(&resident, &arrays, &meshes, &[]);
    }

    #[test]
    fn strokes_draw_at_their_widths_after_edits_free_and_reuse_slots() {
        let a = object();
        let mut wide = outline(0.0, a);
        wide.shapes[0].paint = Paint::Stroke { width: 7.0 };
        let groups = vec![square(40.0, 10.0), outline(20.0, object()), wide];
        let mut meshes = meshes_of(&groups);
        let mut resident = Resident::new(u64::MAX);
        let mut arrays = Arrays::default();
        resident.update(&meshes, &DrawnWidths::default(), &[], None, &mut arrays);
        check_every_run(&resident, &arrays, &meshes, &[]);
        // The middle stroke is edited: its old slot is freed and a new one written.
        let mut edited = outline(25.0, object());
        edited.shapes[0].paint = Paint::Stroke { width: 3.0 };
        meshes[1] = meshes_of(&[edited]).remove(0);
        resident.update(&meshes, &DrawnWidths::default(), &[], None, &mut arrays);
        assert_eq!(arrays.resets, 1, "the spare room took it");
        check_every_run(&resident, &arrays, &meshes, &[]);
    }

    #[test]
    fn a_full_width_buffer_grows_and_keeps_the_widths_it_had() {
        // A big fill leaves the page plenty of spare room, but the width buffer has little.
        let mut meshes = meshes_of(&[blob(0.0, 20_000), outline(0.0, object())]);
        let mut resident = Resident::new(u64::MAX);
        let mut arrays = Arrays::default();
        resident.update(&meshes, &DrawnWidths::default(), &[], None, &mut arrays);
        let strokes: Vec<VectorGroup> = (0..MIN_WIDTHS * 2)
            .map(|i| {
                let mut group = outline(i as f32 * 3.0, object());
                group.shapes[0].paint = Paint::Stroke {
                    width: 1.0 + i as f32 / 10.0,
                };
                group
            })
            .collect();
        meshes.extend(meshes_of(&strokes));
        resident.update(&meshes, &DrawnWidths::default(), &[], None, &mut arrays);
        assert_eq!(
            arrays.resets, 1,
            "the pages had room, so nothing was laid out"
        );
        assert!(arrays.width_resets > 1, "the width buffer grew");
        check_every_run(&resident, &arrays, &meshes, &[]);
    }

    #[test]
    fn a_width_change_within_its_range_writes_only_the_widths() {
        let a = object();
        let shore = |width: f32| -> Vec<VectorGroup> {
            let mut outline = outline(0.0, a);
            outline.shapes[0].paint = Paint::Stroke { width };
            vec![square(0.0, 10.0).of_object(a), outline]
        };
        let cache = TessellationCache::new();
        let mut resident = Resident::new(u64::MAX);
        let mut arrays = Arrays::default();
        let before = shore(2.5);
        let meshes = resolved(&before, &cache);
        resident.update(&meshes, &DrawnWidths::of(&before), &[], None, &mut arrays);
        let writes = arrays.writes;
        let after = shore(3.75);
        let same = resolved(&after, &cache);
        assert!(
            meshes.iter().zip(&same).all(|(a, b)| match (a, b) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                _ => false,
            }),
            "the cache keeps the meshes"
        );
        let update = resident.update(&same, &DrawnWidths::of(&after), &[], None, &mut arrays);
        assert_eq!(update.written, 0, "no vertices");
        assert_eq!(arrays.writes, writes, "no mesh written");
        let expected = merge(&same, &DrawnWidths::of(&after), &[]);
        let corners: Vec<[f32; 2]> = expected
            .geometry
            .indices
            .iter()
            .map(|&i| expected.geometry.vertices[i as usize].drawn_position(&expected.widths))
            .collect();
        assert_eq!(drawn(&resident, &arrays, 0), corners, "drawn at 3.75");
    }

    /// Pages whose writes move a fake clock on.
    struct Ticking<'a> {
        arrays: &'a mut Arrays,
        clock: &'a Cell<Duration>,
        tick: Duration,
    }

    impl Pages for Ticking<'_> {
        fn reset(&mut self, sizes: &[(u32, u32)]) {
            self.arrays.reset(sizes);
        }

        fn add(&mut self, size: (u32, u32)) {
            self.arrays.add(size);
        }

        fn write(
            &mut self,
            page: usize,
            vertex_at: u32,
            vertices: &[Vertex],
            width_base: u32,
            index_at: u32,
            indices: &[u32],
        ) {
            self.clock.set(self.clock.get() + self.tick);
            self.arrays
                .write(page, vertex_at, vertices, width_base, index_at, indices);
        }

        fn reset_widths(&mut self, capacity: u32) {
            self.arrays.reset_widths(capacity);
        }

        fn write_widths(&mut self, at: u32, widths: &[f32]) {
            self.arrays.write_widths(at, widths);
        }
    }
}
