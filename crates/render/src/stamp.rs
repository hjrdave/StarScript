//! Drawing Stamps: instanced quads sampling atlas pages (ADR 0003). The Silhouette is filled
//! under the line art, so overlapping Stamps hide each other's lines.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use starscript_core::asset::AssetRef;
use starscript_core::{Color, Point};

use crate::atlas::{Atlas, AtlasEntry};
use crate::canvas::{CLIP_INSIDE, StencilUse};
use crate::color::ColorExt as _;
use crate::sprite::{SpriteState, SpriteStore};
use crate::vector::{Placement, overlaps};

/// One Stamp as the Canvas draws it.
#[derive(Clone, PartialEq, Debug)]
pub struct StampDraw {
    pub asset: AssetRef,
    pub position: Point,
    pub scale: f64,
    /// Degrees clockwise about the Anchor.
    pub rotation: f64,
    pub flip: bool,
    pub tint: Option<Color>,
    /// The Silhouette's fill.
    pub fill: Color,
    /// Already faded by the Groups holding the Stamp.
    pub opacity: f32,
    /// A Windrose's Asset rose (ADR 0035): centered, its larger side this many Canvas units.
    pub fit: Option<f64>,
}

/// A Stamp and where it sits in the draw order: it draws over the first `after` vector groups
/// of the content, and under the rest.
#[derive(Clone, PartialEq, Debug)]
pub struct PlacedStamp {
    pub after: usize,
    /// The index of the content's Clip scope it shows inside, if any.
    pub clip: Option<usize>,
    /// Which board's edge clips the Stamp, or none when it sits off the boards and is drawn
    /// in full.
    pub placement: Placement,
    /// Shared with [`MapScene`](crate::MapScene)'s cache, so an unchanged Stamp is not copied.
    pub draw: Arc<StampDraw>,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Instance {
    anchor: [f32; 2],
    column_x: [f32; 2],
    column_y: [f32; 2],
    rect_min: [f32; 2],
    rect_size: [f32; 2],
    art_uv: [f32; 4],
    silhouette_uv: [f32; 4],
    tint: [f32; 4],
    fill: [f32; 4],
    opacity: f32,
    _pad: [f32; 3],
}

/// The box around a Stamp's quad: the corners of its art rectangle, carried to the Canvas by
/// the instance's columns.
fn quad_bounds(
    anchor: [f32; 2],
    column_x: [f32; 2],
    column_y: [f32; 2],
    rect_min: [f32; 2],
    rect_size: [f32; 2],
) -> [f32; 4] {
    let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for corner in [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]] {
        let x = rect_min[0] + corner[0] * rect_size[0];
        let y = rect_min[1] + corner[1] * rect_size[1];
        let cx = anchor[0] + column_x[0] * x + column_y[0] * y;
        let cy = anchor[1] + column_x[1] * x + column_y[1] * y;
        bounds = [
            bounds[0].min(cx),
            bounds[1].min(cy),
            bounds[2].max(cx),
            bounds[3].max(cy),
        ];
    }
    bounds
}

/// An Asset's art on atlas pages.
#[derive(Clone, Copy)]
struct Uploaded {
    art: AtlasEntry,
    silhouette: AtlasEntry,
    size: [f64; 2],
    anchor: [f64; 2],
    tint_from_fill: bool,
}

/// What the last [`StampRenderer::prepare`] built, kept so that the next can update only the
/// Stamps that changed.
struct Prepared {
    stamps: Arc<[PlacedStamp]>,
    /// The instances as uploaded, in draw order.
    instances: Vec<Instance>,
    /// For each Stamp, where its instance is, or [`NO_INSTANCE`] if it draws nothing.
    slot: Vec<u32>,
    /// The store generation and finished-raster count it was built at.
    generation: u64,
    completed: u64,
    /// Whether it left a Stamp out for art that was not ready.
    skipped: bool,
}

/// The part of the last prepare that the next one keeps: see
/// [`StampRenderer::keep_unchanged_start`].
struct Kept {
    instances: Vec<Instance>,
    bounds: Vec<[f32; 4]>,
    slot: Vec<u32>,
    runs: Vec<Run>,
    skipped: bool,
}

impl Kept {
    /// Nothing kept, with room for `stamps` Stamps.
    fn with_capacity(stamps: usize) -> Self {
        Self {
            instances: Vec::with_capacity(stamps),
            bounds: Vec::with_capacity(stamps),
            slot: Vec::with_capacity(stamps),
            runs: Vec::new(),
            skipped: false,
        }
    }
}

/// A Stamp with no instance, because its Asset has no usable art.
const NO_INSTANCE: u32 = u32::MAX;

/// How many unchanged instances a write to the GPU buffer will cover to join two changed ones.
const WRITE_GAP: usize = 16;

/// The instance for `draw` with `uploaded` art, and the Canvas area it covers.
fn instance(draw: &StampDraw, uploaded: &Uploaded, page_size: u32) -> (Instance, [f32; 4]) {
    let (sin, cos) = draw.rotation.to_radians().sin_cos();
    let flip = if draw.flip { -1.0 } else { 1.0 };
    let [width, height] = uploaded.size;
    let (scale, anchor) = draw.fit.map_or((draw.scale, uploaded.anchor), |span| {
        (span / width.max(height).max(f64::EPSILON), [0.5, 0.5])
    });
    let column_x = [(scale * flip * cos) as f32, (scale * flip * sin) as f32];
    let column_y = [(-scale * sin) as f32, (scale * cos) as f32];
    let rect_min = [(-anchor[0] * width) as f32, (-anchor[1] * height) as f32];
    let rect_size = [width as f32, height as f32];
    let anchor: [f32; 2] = draw.position.map(|v| v as f32);
    let bounds = quad_bounds(anchor, column_x, column_y, rect_min, rect_size);
    let instance = Instance {
        anchor,
        column_x,
        column_y,
        rect_min,
        rect_size,
        art_uv: uploaded.art.uv(page_size),
        silhouette_uv: uploaded.silhouette.uv(page_size),
        tint: tint(draw, uploaded.tint_from_fill),
        fill: draw.fill.to_linear_premultiplied(),
        opacity: draw.opacity,
        _pad: [0.0; 3],
    };
    (instance, bounds)
}

/// The color the Stamp's art is multiplied by, linear and premultiplied: its tint, and for an
/// Asset that takes its color from the fill, the fill's color too, so white art turns the
/// fill color and black lines stay black.
fn tint(draw: &StampDraw, tint_from_fill: bool) -> [f32; 4] {
    let mut tint = draw
        .tint
        .map_or([1.0; 4], |tint| tint.to_linear_premultiplied());
    if tint_from_fill {
        let fill = Color {
            a: 255,
            ..draw.fill
        }
        .to_linear_premultiplied();
        for (channel, fill) in tint.iter_mut().zip(fill).take(3) {
            *channel *= fill;
        }
    }
    tint
}

/// Instances drawn with the same pair of atlas pages.
pub(crate) struct Batch {
    pages: (u32, u32),
    instances: Range<u32>,
}

/// The Stamps of one Clip scope drawn after the first `after` vector groups.
struct Run {
    after: usize,
    clip: Option<usize>,
    placement: Placement,
    batches: Vec<Batch>,
}

pub(crate) struct StampRenderer {
    pipeline: wgpu::RenderPipeline,
    clipped: wgpu::RenderPipeline,
    texture_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    atlas: Atlas,
    store: Option<SpriteStore>,
    /// The store's generation the uploaded art came from.
    generation: u64,
    /// `None` records an Asset that has no usable art. An Asset whose art is still being
    /// rasterised is not recorded.
    uploaded: HashMap<AssetRef, Option<Uploaded>>,
    /// The stand-in box for Assets with no art, once uploaded.
    placeholder: Option<Option<Uploaded>>,
    /// The store's finished-raster count when the Stamps were last prepared.
    completed: u64,
    /// Whether the last prepare skipped a Stamp for art that was not ready.
    skipped_pending: bool,
    bind_groups: HashMap<(u32, u32), wgpu::BindGroup>,
    instances: Option<wgpu::Buffer>,
    /// The Canvas area each instance covers, as `[min_x, min_y, max_x, max_y]`, so a frame
    /// draws only the Stamps in view.
    bounds: Vec<[f32; 4]>,
    runs: Vec<Run>,
    prepared: Option<Prepared>,
    /// How many prepares only updated instances.
    #[cfg(test)]
    pub(crate) patches: u64,
    /// How many prepares kept the instances of unchanged Stamps at the start.
    #[cfg(test)]
    pub(crate) kept: u64,
}

impl StampRenderer {
    pub(crate) fn new(
        device: &wgpu::Device,
        view_layout: &wgpu::BindGroupLayout,
        samples: u32,
        page_size: u32,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("stamp"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("shaders/view.wgsl"),
                    include_str!("shaders/stamp.wgsl")
                )
                .into(),
            ),
        });
        let texture_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("stamp textures"),
            entries: &[
                texture_entry(0),
                texture_entry(1),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("stamp"),
            bind_group_layouts: &[Some(view_layout), Some(&texture_layout)],
            immediate_size: 0,
        });
        let pipeline = |label, stencil| {
            crate::canvas::canvas_pipeline(
                device,
                label,
                &layout,
                &shader,
                &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x2, 1 => Float32x2, 2 => Float32x2, 3 => Float32x2,
                        4 => Float32x2, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4,
                        8 => Float32x4, 9 => Float32
                    ],
                })],
                samples,
                stencil,
            )
        };
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("stamp atlas"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            pipeline: pipeline("stamp", StencilUse::Ignore),
            clipped: pipeline("stamp clipped", StencilUse::Clipped),
            texture_layout,
            sampler,
            atlas: Atlas::new(page_size),
            store: None,
            generation: 0,
            uploaded: HashMap::new(),
            placeholder: None,
            completed: 0,
            skipped_pending: false,
            bind_groups: HashMap::new(),
            instances: None,
            bounds: Vec::new(),
            runs: Vec::new(),
            prepared: None,
            #[cfg(test)]
            patches: 0,
            #[cfg(test)]
            kept: 0,
        }
    }

    pub(crate) fn store(&self) -> Option<&SpriteStore> {
        self.store.as_ref()
    }

    /// Where Asset art comes from. Replacing the store forgets everything uploaded.
    pub(crate) fn set_store(&mut self, store: SpriteStore) {
        self.generation = store.generation();
        self.store = Some(store);
        self.forget_uploads();
    }

    /// Forgets everything uploaded if the store's embedded Assets changed since. Returns
    /// whether Stamps must be prepared again: they did, or art that a Stamp was skipped for
    /// has been rasterised since.
    pub(crate) fn refresh_store(&mut self) -> bool {
        let Some(store) = &self.store else {
            return false;
        };
        let generation = store.generation();
        if generation != self.generation {
            self.generation = generation;
            self.forget_uploads();
            return true;
        }
        self.skipped_pending && store.completed() != self.completed
    }

    fn forget_uploads(&mut self) {
        self.atlas = Atlas::new(self.atlas.page_size());
        self.uploaded.clear();
        self.placeholder = None;
        self.bind_groups.clear();
        self.prepared = None;
    }

    /// Uploads any art `stamps` need and builds their instances. Stamps whose Asset has no
    /// usable art draw nothing, and neither do those whose art is still being rasterised: they
    /// appear when [`StampRenderer::refresh_store`] next asks for them to be prepared again.
    ///
    /// When the Stamps are the last ones with some changed only in what they look like, only
    /// those instances are updated.
    pub(crate) fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        stamps: &Arc<[PlacedStamp]>,
    ) {
        // Read before polling: a raster that lands during the loop is then seen as new.
        self.completed = self.store.as_ref().map_or(0, SpriteStore::completed);
        if self.patch(device, queue, stamps) {
            return;
        }
        let Kept {
            mut instances,
            mut bounds,
            mut slot,
            mut runs,
            skipped,
        } = self.keep_unchanged_start(stamps);
        self.skipped_pending = skipped;
        let kept_stamps = slot.len();
        let kept_instances = instances.len();
        let page_size = self.atlas.page_size();
        for placed in &stamps[kept_stamps..] {
            let Some(uploaded) = self.upload(device, queue, &placed.draw.asset) else {
                slot.push(NO_INSTANCE);
                continue;
            };
            let (built, area) = instance(&placed.draw, &uploaded, page_size);
            bounds.push(area);
            instances.push(built);
            let index = instances.len() as u32 - 1;
            slot.push(index);
            let pages = (uploaded.art.page, uploaded.silhouette.page);
            if runs.last().is_none_or(|run| {
                (run.after, run.clip, run.placement)
                    != (placed.after, placed.clip, placed.placement)
            }) {
                runs.push(Run {
                    after: placed.after,
                    clip: placed.clip,
                    placement: placed.placement,
                    batches: Vec::new(),
                });
            }
            if let Some(run) = runs.last_mut() {
                match run.batches.last_mut() {
                    Some(batch) if batch.pages == pages => batch.instances.end = index + 1,
                    _ => run.batches.push(Batch {
                        pages,
                        instances: index..index + 1,
                    }),
                }
            }
            self.bind_group(device, pages);
        }
        self.write_instances(device, queue, &instances, kept_instances);
        self.bounds = bounds;
        self.runs = runs;
        self.prepared = Some(Prepared {
            stamps: stamps.clone(),
            instances,
            slot,
            generation: self.generation,
            completed: self.completed,
            skipped: self.skipped_pending,
        });
    }

    /// What the last prepare built for the longest run of Stamps at the start of `stamps` that
    /// are the same as before, so that only the rest is built again. Stamps added at the end, as
    /// a Scatter stroke adds them to its Group, then cost only their own instances (issue 696).
    /// Nothing is kept if art landed that a kept Stamp might have been left out for.
    fn keep_unchanged_start(&mut self, stamps: &[PlacedStamp]) -> Kept {
        let Some(prepared) = self.prepared.take() else {
            return Kept::with_capacity(stamps.len());
        };
        if prepared.generation != self.generation
            || (prepared.skipped && prepared.completed != self.completed)
        {
            return Kept::with_capacity(stamps.len());
        }
        let same = prepared
            .stamps
            .iter()
            .zip(stamps)
            .take_while(|(old, new)| {
                Arc::ptr_eq(&old.draw, &new.draw)
                    && (old.after, old.clip, old.placement) == (new.after, new.clip, new.placement)
            })
            .count();
        if same == 0 {
            return Kept::with_capacity(stamps.len());
        }
        let Prepared {
            mut instances,
            mut slot,
            skipped,
            ..
        } = prepared;
        slot.truncate(same);
        // Instances are in Stamp order, so the kept Stamps' instances are the first ones.
        let kept = slot.iter().filter(|&&index| index != NO_INSTANCE).count();
        instances.truncate(kept);
        let mut bounds = std::mem::take(&mut self.bounds);
        bounds.truncate(kept);
        let end = kept as u32;
        let mut runs = std::mem::take(&mut self.runs);
        for run in &mut runs {
            run.batches.retain_mut(|batch| {
                batch.instances.end = batch.instances.end.min(end);
                batch.instances.start < batch.instances.end
            });
        }
        runs.retain(|run| !run.batches.is_empty());
        #[cfg(test)]
        {
            self.kept += 1;
        }
        Kept {
            instances,
            bounds,
            slot,
            runs,
            skipped,
        }
    }

    /// Puts `instances` in the GPU buffer, writing only those from `from` on when the buffer
    /// already holds the ones before and has room. A new buffer gets room to grow, so Stamps
    /// added a few at a time don't make one every frame.
    fn write_instances(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        instances: &[Instance],
        from: usize,
    ) {
        if instances.is_empty() {
            self.instances = None;
            return;
        }
        let size = std::mem::size_of::<Instance>();
        let needed = std::mem::size_of_val(instances) as u64;
        if let Some(buffer) = &self.instances
            && buffer.size() >= needed
        {
            if from < instances.len() {
                queue.write_buffer(
                    buffer,
                    (from * size) as u64,
                    bytemuck::cast_slice(&instances[from..]),
                );
            }
            return;
        }
        let capacity = instances.len() + instances.len() / 4;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("stamp instances"),
            size: (capacity * size) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&buffer, 0, bytemuck::cast_slice(instances));
        self.instances = Some(buffer);
    }

    /// Brings the last prepare up to date with `stamps` if they are the same Stamps in the same
    /// places and runs, with only some drawn differently, and says whether it did. Anything
    /// else (Stamps added, removed or moved to another run, another Asset, art that has landed)
    /// is left to a full prepare.
    fn patch(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        stamps: &Arc<[PlacedStamp]>,
    ) -> bool {
        let Some(prepared) = self.prepared.take() else {
            return false;
        };
        // Art that landed since only matters to a Stamp that was left out for want of it.
        if prepared.stamps.len() != stamps.len()
            || prepared.generation != self.generation
            || (prepared.skipped && prepared.completed != self.completed)
        {
            // Kept for a full prepare, which may still reuse its start.
            self.prepared = Some(prepared);
            return false;
        }
        let Prepared {
            stamps: before,
            mut instances,
            slot,
            generation,
            skipped,
            ..
        } = prepared;
        let page_size = self.atlas.page_size();
        let mut changed: Vec<usize> = Vec::new();
        for (number, (old, new)) in before.iter().zip(stamps.iter()).enumerate() {
            if Arc::ptr_eq(&old.draw, &new.draw)
                && (old.after, old.clip, old.placement) == (new.after, new.clip, new.placement)
            {
                continue;
            }
            if (old.after, old.clip, old.placement) != (new.after, new.clip, new.placement)
                || old.draw.asset != new.draw.asset
            {
                // Prepared again from scratch, which replaces what was kept.
                return false;
            }
            let Some(index) = Some(slot[number]).filter(|&index| index != NO_INSTANCE) else {
                continue;
            };
            let Some(uploaded) = self.upload(device, queue, &new.draw.asset) else {
                return false;
            };
            let (built, area) = instance(&new.draw, &uploaded, page_size);
            instances[index as usize] = built;
            self.bounds[index as usize] = area;
            changed.push(index as usize);
        }
        if let Some(buffer) = &self.instances {
            let size = std::mem::size_of::<Instance>();
            // Instances are in draw order, which `changed` follows.
            changed.sort_unstable();
            let mut at = 0;
            while at < changed.len() {
                let first = changed[at];
                let mut last = first;
                while at + 1 < changed.len() && changed[at + 1] - last <= WRITE_GAP {
                    at += 1;
                    last = changed[at];
                }
                at += 1;
                queue.write_buffer(
                    buffer,
                    (first * size) as u64,
                    bytemuck::cast_slice(&instances[first..=last]),
                );
            }
        }
        self.prepared = Some(Prepared {
            stamps: stamps.clone(),
            instances,
            slot,
            generation,
            completed: self.completed,
            skipped,
        });
        #[cfg(test)]
        {
            self.patches += 1;
        }
        true
    }

    /// The vector-group counts that Stamps draw after, in order.
    pub(crate) fn cuts(&self) -> impl Iterator<Item = usize> + '_ {
        self.runs.iter().map(|run| run.after)
    }

    /// The Stamps placed after `after` vector groups, in draw order: for each Clip scope
    /// they show inside, which board clips them, and its batches.
    pub(crate) fn runs_after(
        &self,
        after: usize,
    ) -> impl Iterator<Item = (Option<usize>, Placement, &[Batch])> + '_ {
        self.runs
            .iter()
            .filter(move |run| run.after == after)
            .map(|run| (run.clip, run.placement, run.batches.as_slice()))
    }

    /// Draws batches from [`StampRenderer::runs_after`], only inside the active Clip if
    /// `clipped`, and only the Stamps that reach `visible` (`[min_x, min_y, max_x, max_y]`).
    pub(crate) fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        batches: &[Batch],
        clipped: bool,
        visible: [f32; 4],
    ) {
        let Some(instances) = &self.instances else {
            return;
        };
        pass.set_pipeline(if clipped {
            &self.clipped
        } else {
            &self.pipeline
        });
        pass.set_stencil_reference(if clipped { CLIP_INSIDE } else { 0 });
        pass.set_vertex_buffer(0, instances.slice(..));
        for batch in batches {
            let mut bound = false;
            // One draw per stretch of consecutive visible instances.
            let mut start = None;
            for index in batch
                .instances
                .clone()
                .chain(std::iter::once(batch.instances.end))
            {
                let shown =
                    index < batch.instances.end && overlaps(self.bounds[index as usize], visible);
                match (shown, start) {
                    (true, None) => start = Some(index),
                    (false, Some(first)) => {
                        if !bound {
                            pass.set_bind_group(1, &self.bind_groups[&batch.pages], &[]);
                            bound = true;
                        }
                        pass.draw(0..6, first..index);
                        start = None;
                    }
                    _ => {}
                }
            }
        }
    }

    fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        asset: &AssetRef,
    ) -> Option<Uploaded> {
        if let Some(uploaded) = self.uploaded.get(asset) {
            return *uploaded;
        }
        let uploaded = match self.store.as_ref().map(|store| store.poll(asset)) {
            Some(SpriteState::Ready(sprite)) => (|| {
                Some(Uploaded {
                    art: self.atlas.insert(device, queue, &sprite.art).ok()?,
                    silhouette: self.atlas.insert(device, queue, &sprite.silhouette).ok()?,
                    size: sprite.shape.size,
                    anchor: sprite.shape.anchor,
                    tint_from_fill: sprite.tint_from_fill,
                })
            })(),
            Some(SpriteState::Pending) => {
                // Not cached: ask again once the raster lands.
                self.skipped_pending = true;
                return None;
            }
            // The Asset is not installed (a pack was deleted, say): a plain box stands in.
            Some(SpriteState::Missing) => self.upload_placeholder(device, queue),
            None => None,
        };
        self.uploaded.insert(asset.clone(), uploaded);
        uploaded
    }

    /// The box drawn for a Stamp with no art, uploaded once and shared.
    fn upload_placeholder(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Option<Uploaded> {
        if self.placeholder.is_none() {
            let sprite = crate::sprite::placeholder();
            self.placeholder = Some((|| {
                Some(Uploaded {
                    art: self.atlas.insert(device, queue, &sprite.art).ok()?,
                    silhouette: self.atlas.insert(device, queue, &sprite.silhouette).ok()?,
                    size: sprite.shape.size,
                    anchor: sprite.shape.anchor,
                    tint_from_fill: sprite.tint_from_fill,
                })
            })());
        }
        self.placeholder.flatten()
    }

    fn bind_group(&mut self, device: &wgpu::Device, pages: (u32, u32)) {
        let (atlas, layout, sampler) = (&self.atlas, &self.texture_layout, &self.sampler);
        self.bind_groups.entry(pages).or_insert_with(|| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("stamp textures"),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(atlas.page_view(pages.0)),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(atlas.page_view(pages.1)),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(sampler),
                    },
                ],
            })
        });
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use starscript_core::asset::{PackLibrary, PackRoots};
    use starscript_core::{
        Canvas, Command, DistanceUnit, Id, Map, Node, ObjectKind, RoughnessCache, Scale,
        Stamp as MapStamp,
    };

    use crate::canvas::{CanvasRenderer, CanvasScene};
    use crate::gpu::{GpuCapabilities, Headless};
    use crate::scene::MapScene;
    use crate::sprite::SpriteStore;
    use crate::text::Fonts;
    use crate::{RgbaImage, View, render_to_image};

    fn gpu() -> Option<Headless> {
        Headless::new(true).or_else(|_| Headless::new(false)).ok()
    }

    fn sprites() -> SpriteStore {
        let roots = PackRoots {
            built_in: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/it/packs"),
            user: None,
        };
        let (library, problems) = PackLibrary::load(&roots);
        assert!(problems.is_empty(), "{problems:?}");
        SpriteStore::synchronous(std::sync::Arc::new(library))
    }

    fn stamp(asset: &str, x: f64, y: f64) -> MapStamp {
        MapStamp::new(asset.parse().unwrap(), [x, y])
    }

    fn renderer(headless: &Headless) -> CanvasRenderer {
        let capabilities = GpuCapabilities::query(&headless.adapter, &headless.device);
        let mut renderer = CanvasRenderer::new(&headless.device, capabilities);
        renderer.set_sprites(sprites());
        renderer
    }

    fn draw(
        headless: &Headless,
        renderer: &mut CanvasRenderer,
        map: &Map,
        scene: &mut MapScene,
    ) -> RgbaImage {
        let content = scene.content(map, &mut RoughnessCache::new());
        let canvas = CanvasScene::new(map.canvas()).with_content(content);
        let view = View::whole_canvas(canvas.canvas_size, 480);
        render_to_image(&headless.device, &headless.queue, renderer, &canvas, &view).unwrap()
    }

    /// What a renderer that has never seen the Map draws for it.
    fn fresh(headless: &Headless, map: &Map) -> RgbaImage {
        draw(
            headless,
            &mut renderer(headless),
            map,
            &mut MapScene::new(Fonts::bundled()),
        )
    }

    fn change(map: &mut Map, id: Id, edit: impl FnOnce(&mut MapStamp)) {
        let Some(Node::Object(object)) = map.node(id) else {
            panic!()
        };
        let ObjectKind::Stamp(stamp) = &object.kind else {
            panic!()
        };
        let mut stamp = stamp.clone();
        edit(&mut stamp);
        map.execute(&Command::SetStamp {
            id,
            stamp: Box::new(stamp),
        })
        .unwrap();
    }

    #[test]
    fn changed_stamps_are_updated_in_place_and_look_as_if_all_were_prepared() {
        let Some(headless) = gpu() else { return };
        let mut map = Map::new(Canvas::new(240, 160, Scale::new(1.0, DistanceUnit::Miles)));
        let layer = Id::new();
        map.execute(&Command::CreateEmptyGroup {
            id: layer,
            parent: None,
            index: None,
            name: "Assets".into(),
        })
        .unwrap();
        let assets = ["test-pack/tree", "test-pack/castle", "test-pack/mountain-1"];
        let ids: Vec<Id> = (0..30).map(|_| Id::new()).collect();
        for (i, &id) in ids.iter().enumerate() {
            map.execute(&Command::CreateStamp {
                id,
                parent: Some(layer),
                index: None,
                stamp: Box::new(stamp(
                    assets[i % 3],
                    20.0 + (i % 10) as f64 * 20.0,
                    30.0 + (i / 10) as f64 * 40.0,
                )),
            })
            .unwrap();
        }
        let mut scene = MapScene::new(Fonts::bundled());
        let mut renderer = renderer(&headless);
        draw(&headless, &mut renderer, &map, &mut scene);
        assert_eq!(
            renderer.stamp_patches(),
            0,
            "the first frame prepares them all"
        );
        // Moved, scaled, flipped, tinted and faded, over several frames.
        for step in 0..4u32 {
            let at = f64::from(step);
            change(&mut map, ids[3], |s| s.position = [50.0 + at * 9.0, 20.0]);
            change(&mut map, ids[7], |s| {
                s.scale = 1.0 + at * 0.3;
                s.flip = step % 2 == 1;
            });
            change(&mut map, ids[20], |s| {
                s.tint = Some(starscript_core::Color::rgb(200, 40 + 30 * step as u8, 40));
                s.opacity = 1.0 - at as f32 * 0.2;
                s.rotation = at * 15.0;
            });
            let patched = draw(&headless, &mut renderer, &map, &mut scene);
            assert_eq!(renderer.stamp_patches(), u64::from(step) + 1);
            assert_eq!(patched.pixels, fresh(&headless, &map).pixels, "step {step}");
        }
    }

    #[test]
    fn other_changes_prepare_everything_again() {
        let Some(headless) = gpu() else { return };
        let mut map = Map::new(Canvas::new(240, 160, Scale::new(1.0, DistanceUnit::Miles)));
        let layer = Id::new();
        map.execute(&Command::CreateEmptyGroup {
            id: layer,
            parent: None,
            index: None,
            name: "Assets".into(),
        })
        .unwrap();
        let ids: Vec<Id> = (0..6).map(|_| Id::new()).collect();
        for (i, &id) in ids.iter().enumerate() {
            map.execute(&Command::CreateStamp {
                id,
                parent: Some(layer),
                index: None,
                stamp: Box::new(stamp("test-pack/tree", 20.0 + i as f64 * 30.0, 60.0)),
            })
            .unwrap();
        }
        let mut scene = MapScene::new(Fonts::bundled());
        let mut renderer = renderer(&headless);
        draw(&headless, &mut renderer, &map, &mut scene);
        // Another Asset.
        change(&mut map, ids[2], |s| {
            s.asset = "test-pack/castle".parse().unwrap()
        });
        let image = draw(&headless, &mut renderer, &map, &mut scene);
        assert_eq!(image.pixels, fresh(&headless, &map).pixels);
        // A Stamp added, then one removed.
        map.execute(&Command::CreateStamp {
            id: Id::new(),
            parent: Some(layer),
            index: None,
            stamp: Box::new(stamp("test-pack/tree", 200.0, 100.0)),
        })
        .unwrap();
        let image = draw(&headless, &mut renderer, &map, &mut scene);
        assert_eq!(image.pixels, fresh(&headless, &map).pixels);
        map.execute(&Command::Delete { ids: vec![ids[0]] }).unwrap();
        let image = draw(&headless, &mut renderer, &map, &mut scene);
        assert_eq!(image.pixels, fresh(&headless, &map).pixels);
        assert_eq!(
            renderer.stamp_patches(),
            0,
            "none of those could be patched"
        );
    }

    #[test]
    fn stamps_added_at_the_end_keep_the_ones_before_and_look_as_if_all_were_prepared() {
        let Some(headless) = gpu() else { return };
        let mut map = Map::new(Canvas::new(240, 160, Scale::new(1.0, DistanceUnit::Miles)));
        let layer = Id::new();
        map.execute(&Command::CreateEmptyGroup {
            id: layer,
            parent: None,
            index: None,
            name: "Assets".into(),
        })
        .unwrap();
        let assets = ["test-pack/tree", "test-pack/castle", "test-pack/mountain-1"];
        let place = |map: &mut Map, from: usize, count: usize| {
            let stamps = (from..from + count)
                .map(|i| starscript_core::PlacedStamp {
                    id: Id::new(),
                    name: None,
                    stamp: stamp(
                        assets[i % 3],
                        15.0 + (i % 12) as f64 * 18.0,
                        20.0 + (i / 12) as f64 * 30.0,
                    ),
                })
                .collect();
            map.execute(&Command::PlaceStamps {
                parent: Some(layer),
                stamps,
            })
            .unwrap();
        };
        place(&mut map, 0, 12);
        let mut scene = MapScene::new(Fonts::bundled());
        let mut renderer = renderer(&headless);
        draw(&headless, &mut renderer, &map, &mut scene);
        assert_eq!(
            renderer.stamps_kept(),
            0,
            "the first frame prepares them all"
        );
        // A few more each frame, as a Scatter stroke places them, past the buffer's spare room.
        let mut placed = 12;
        for step in 0..4 {
            place(&mut map, placed, 3 + step * 4);
            placed += 3 + step * 4;
            let image = draw(&headless, &mut renderer, &map, &mut scene);
            assert_eq!(renderer.stamps_kept(), step as u64 + 1);
            assert_eq!(image.pixels, fresh(&headless, &map).pixels, "step {step}");
        }
        // The last one removed: the rest are kept.
        let Some(&last) = map.children(Some(layer)).last() else {
            panic!("the Group holds the Stamps")
        };
        map.execute(&Command::Delete { ids: vec![last] }).unwrap();
        let image = draw(&headless, &mut renderer, &map, &mut scene);
        assert_eq!(renderer.stamps_kept(), 5);
        assert_eq!(image.pixels, fresh(&headless, &map).pixels);
        assert_eq!(renderer.stamp_patches(), 0);
    }

    fn stamp_draw(tint: Option<starscript_core::Color>) -> super::StampDraw {
        super::StampDraw {
            asset: "p/a".parse().unwrap(),
            position: [0.0, 0.0],
            scale: 1.0,
            rotation: 0.0,
            flip: false,
            tint,
            fill: starscript_core::Color::rgb(255, 0, 0),
            opacity: 1.0,
            fit: None,
        }
    }

    #[test]
    fn art_that_takes_its_color_from_the_fill_is_multiplied_by_it() {
        use starscript_core::Color;
        // Plain art keeps its colors.
        assert_eq!(super::tint(&stamp_draw(None), false), [1.0; 4]);
        // White art turns the fill's color, which a half-transparent fill doesn't fade.
        let mut draw = stamp_draw(None);
        assert_eq!(super::tint(&draw, true), [1.0, 0.0, 0.0, 1.0]);
        draw.fill.a = 128;
        assert_eq!(super::tint(&draw, true), [1.0, 0.0, 0.0, 1.0]);
        // A tint multiplies on top.
        let draw = stamp_draw(Some(Color::rgb(255, 255, 0)));
        assert_eq!(super::tint(&draw, true), [1.0, 0.0, 0.0, 1.0]);
        let draw = stamp_draw(Some(Color::rgb(0, 255, 255)));
        assert_eq!(super::tint(&draw, true), [0.0, 0.0, 0.0, 1.0]);
    }
}
