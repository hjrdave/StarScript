//! The lyon renderer: its pipelines, GPU buffers and draw calls.

use std::ops::Range;
use std::time::{Duration, Instant};

use wgpu::util::DeviceExt;

use super::cache::TessellationCache;
use super::chunk::{Built, Draw, DrawnWidths, Tessellators, Vertex, build, resolve, split};
use super::resident::{Budget, Pages, Resident};
use super::{DrawFilter, VectorGroup, overlaps};
use crate::canvas::{CLIP_INSIDE, StencilUse};
use crate::fill_texture::FillTextures;

/// lyon tessellation drawn as plain triangles; antialiasing comes from the target's MSAA.
pub(crate) struct LyonRenderer {
    /// Draws without touching the stencil.
    plain: wgpu::RenderPipeline,
    /// Draws only inside the active Clip.
    clipped: wgpu::RenderPipeline,
    /// Draws only where the stencil equals the reference, and marks what it draws.
    once: wgpu::RenderPipeline,
    /// Draws no colour, and clears the marks `once` left.
    reset: wgpu::RenderPipeline,
    /// Draws no colour, and sets the stencil to the reference.
    mask: wgpu::RenderPipeline,
    mesh: Option<Mesh>,
    /// Drawn instead of `mesh` while `drawing_resident`: meshes kept on the GPU between
    /// updates (see [`LyonRenderer::update_runs`]).
    resident: Option<Resident>,
    resident_pages: Vec<GpuPage>,
    drawing_resident: bool,
    cache: TessellationCache,
    /// The texture array fills sample, as bind group 1.
    textures: wgpu::BindGroup,
    /// The layout of a width table, bind group 2.
    widths_layout: wgpu::BindGroupLayout,
    /// The widths `resident`'s stroke vertices read.
    resident_widths: WidthTable,
}

/// How many widths one row of a [`WidthTable`] holds. `fill.wgsl` finds a slot's texel with
/// the same number.
const WIDTH_ROW: u32 = 1024;

/// The stroke widths that stroke vertices index by their width slot (ADR 0021). It is a
/// one-channel float texture, `WIDTH_ROW` widths a row, not a storage buffer, because the
/// GL backend's devices have no storage buffers in the vertex stage.
struct WidthTable {
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

impl WidthTable {
    /// An empty table with room for at least `capacity` widths.
    fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, capacity: u32) -> Self {
        let rows = capacity.div_ceil(WIDTH_ROW).max(1);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("stroke widths"),
            size: wgpu::Extent3d {
                width: WIDTH_ROW,
                height: rows,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("stroke widths"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            }],
        });
        Self {
            texture,
            bind_group,
        }
    }

    /// A table holding `widths` from slot 0.
    fn with(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        widths: &[f32],
    ) -> Self {
        let table = Self::new(device, layout, widths.len() as u32);
        table.write(queue, 0, widths);
        table
    }

    /// Writes `widths` from slot `at`, a row at a time. Slots past the table are dropped.
    fn write(&self, queue: &wgpu::Queue, at: u32, widths: &[f32]) {
        let rows = self.texture.height();
        let mut slot = at;
        let mut rest = widths;
        while !rest.is_empty() && slot / WIDTH_ROW < rows {
            let column = slot % WIDTH_ROW;
            let len = rest.len().min((WIDTH_ROW - column) as usize);
            let (row, after) = rest.split_at(len);
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: column,
                        y: slot / WIDTH_ROW,
                        z: 0,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                bytemuck::cast_slice(row),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: None,
                    rows_per_image: None,
                },
                wgpu::Extent3d {
                    width: len as u32,
                    height: 1,
                    depth_or_array_layers: 1,
                },
            );
            slot += len as u32;
            rest = after;
        }
    }
}

fn widths_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("stroke widths"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        }],
    })
}

/// The whole Map's triangles, in as many buffer pairs as the device's `max_buffer_size` needs.
struct Mesh {
    parts: Vec<Part>,
    widths: WidthTable,
}

/// One vertex buffer and one index buffer, with the draws that use them.
struct Part {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    draws: Vec<Draw>,
    /// Ranges of `draws`, one per run (see [`LyonRenderer::set_runs`]).
    runs: Vec<Range<usize>>,
}

impl Part {
    fn bind(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
    }
}

/// Uploads `built` as buffers that each fit the device's `max_buffer_size`.
fn upload_parts(device: &wgpu::Device, built: Built, label: &str) -> Vec<Part> {
    split(built, device.limits().max_buffer_size)
        .into_iter()
        .filter(|piece| !piece.geometry.indices.is_empty())
        .map(|piece| Part {
            vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytemuck::cast_slice(&piece.geometry.vertices),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytemuck::cast_slice(&piece.geometry.indices),
                usage: wgpu::BufferUsages::INDEX,
            }),
            draws: piece.draws,
            runs: piece.runs,
        })
        .collect()
}

impl LyonRenderer {
    pub(crate) fn new(
        device: &wgpu::Device,
        view_layout: &wgpu::BindGroupLayout,
        textures: &FillTextures,
        samples: u32,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fill"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("../shaders/view.wgsl"),
                    include_str!("../shaders/fill.wgsl")
                )
                .into(),
            ),
        });
        let widths_layout = widths_layout(device);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fill"),
            bind_group_layouts: &[
                Some(view_layout),
                Some(textures.layout()),
                Some(&widths_layout),
            ],
            immediate_size: 0,
        });
        let pipeline = |label, stencil| {
            crate::canvas::canvas_pipeline(
                device,
                label,
                &layout,
                &shader,
                &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4, 2 => Uint32, 3 => Uint32, 4 => Uint32],
                })],
                samples,
                stencil,
            )
        };
        Self {
            plain: pipeline("fill", StencilUse::Ignore),
            clipped: pipeline("fill clipped", StencilUse::Clipped),
            once: pipeline("fill once", StencilUse::PaintOnce),
            reset: pipeline("fill reset", StencilUse::Reset),
            mask: pipeline("fill mask", StencilUse::Mask),
            mesh: None,
            resident: None,
            resident_pages: Vec::new(),
            drawing_resident: false,
            cache: TessellationCache::new(),
            textures: textures.bind_group().clone(),
            resident_widths: WidthTable::new(device, &widths_layout, 1),
            widths_layout,
        }
    }

    /// Draws fills with the textures in `bind_group`, which uses the layout this was made with.
    pub(crate) fn set_textures(&mut self, bind_group: &wgpu::BindGroup) {
        self.textures = bind_group.clone();
    }

    /// The per-Object tessellation cache that [`LyonRenderer::set_runs`] draws from.
    pub(crate) fn cache(&self) -> &TessellationCache {
        &self.cache
    }

    /// Draws from another cache, dropping what was built from the old one.
    pub(crate) fn set_cache(&mut self, cache: TessellationCache) {
        self.cache = cache;
        self.mesh = None;
        self.resident = None;
        self.resident_pages.clear();
        self.drawing_resident = false;
    }
}

impl LyonRenderer {
    /// Like [`LyonRenderer::set_groups`], but also splits the groups into runs that
    /// [`LyonRenderer::draw_run`] draws separately, so something else can draw between them.
    /// `cuts` lists, in increasing order, the group counts to split at: run `i` ends before
    /// group `cuts[i]`, and the last run takes the rest. There is one more run than cuts.
    pub(crate) fn set_runs(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        groups: &[VectorGroup],
        cuts: &[usize],
    ) {
        let built = build(groups, cuts, &self.cache);
        self.drawing_resident = false;
        let widths = WidthTable::with(device, queue, &self.widths_layout, &built.widths);
        let parts = upload_parts(device, built, "vector");
        self.mesh = (!parts.is_empty()).then_some(Mesh { parts, widths });
    }

    /// Like [`LyonRenderer::set_runs`], but keeps every mesh on the GPU between calls and writes
    /// only the meshes that are not there yet, so an edit uploads only what it changed
    /// (ADR 0019). The draw list is rebuilt in stacking order each time. With a `budget`, it
    /// stops writing once that is spent; the meshes left are drawn once a later call writes
    /// them. Returns whether every mesh is written.
    pub(crate) fn update_runs(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        groups: &[VectorGroup],
        cuts: &[usize],
        budget: Option<Duration>,
    ) -> bool {
        let origin = Instant::now();
        let elapsed = || origin.elapsed();
        let meshes = resolve(groups, &self.cache, &mut Tessellators::default());
        self.mesh = None;
        let resident = self
            .resident
            .get_or_insert_with(|| Resident::new(device.limits().max_buffer_size));
        let update = resident.update(
            &meshes,
            &DrawnWidths::of(groups),
            cuts,
            budget.map(|limit| Budget {
                limit,
                elapsed: &elapsed,
            }),
            &mut GpuPages {
                device,
                queue,
                pages: &mut self.resident_pages,
                widths_layout: &self.widths_layout,
                widths: &mut self.resident_widths,
            },
        );
        self.drawing_resident = true;
        update.done
    }

    /// Draws run `run` of the groups last given to [`LyonRenderer::set_runs`], only inside the
    /// active Clip if `clipped`, and only what `filter` lets through.
    pub(crate) fn draw_run(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        run: usize,
        clipped: bool,
        filter: &DrawFilter,
    ) {
        if let Some(resident) = self.drawn_resident() {
            let Some(range) = resident.runs.get(run) else {
                return;
            };
            for segment in &resident.segments[range.clone()] {
                let Some(page) = self.resident_pages.get(segment.page) else {
                    continue;
                };
                page.bind(pass);
                self.draw_draws(
                    pass,
                    &resident.draws[segment.draws.clone()],
                    &self.resident_widths,
                    clipped,
                    filter,
                );
            }
            return;
        }
        let Some(mesh) = &self.mesh else { return };
        for part in &mesh.parts {
            let Some(range) = part.runs.get(run) else {
                continue;
            };
            part.bind(pass);
            self.draw_draws(
                pass,
                &part.draws[range.clone()],
                &mesh.widths,
                clipped,
                filter,
            );
        }
    }

    fn drawn_resident(&self) -> Option<&Resident> {
        self.resident.as_ref().filter(|_| self.drawing_resident)
    }

    /// Draws what `filter` lets through of `draws`, from the buffers already set on `pass`,
    /// with strokes at the widths in `widths`.
    fn draw_draws(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        draws: &[Draw],
        widths: &WidthTable,
        clipped: bool,
        filter: &DrawFilter,
    ) {
        pass.set_stencil_reference(if clipped { CLIP_INSIDE } else { 0 });
        pass.set_bind_group(1, &self.textures, &[]);
        pass.set_bind_group(2, &widths.bind_group, &[]);
        let plain = if clipped { &self.clipped } else { &self.plain };
        let visible =
            |draw: &&Draw| (filter.effects || !draw.effect) && overlaps(draw.bounds, filter.bounds);
        for draw in draws.iter().filter(visible) {
            if draw.once {
                pass.set_pipeline(&self.once);
                pass.draw_indexed(draw.indices.clone(), 0, 0..1);
                pass.set_pipeline(&self.reset);
                pass.draw_indexed(draw.indices.clone(), 0, 0..1);
            } else {
                pass.set_pipeline(plain);
                pass.draw_indexed(draw.indices.clone(), 0, 0..1);
            }
        }
    }

    /// Sets the stencil to `value` under run `run` of the groups last given to
    /// [`LyonRenderer::set_runs`], without drawing colour.
    pub(crate) fn draw_mask(&self, pass: &mut wgpu::RenderPass<'_>, run: usize, value: u32) {
        self.draw_masks(pass, run..run + 1, value);
    }

    /// Like [`LyonRenderer::draw_mask`] for every run in `runs`, setting the pipeline and
    /// bindings once instead of once per run.
    pub(crate) fn draw_masks(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        runs: Range<usize>,
        value: u32,
    ) {
        if runs.is_empty() {
            return;
        }
        pass.set_stencil_reference(value);
        pass.set_bind_group(1, &self.textures, &[]);
        pass.set_pipeline(&self.mask);
        if let Some(resident) = self.drawn_resident() {
            pass.set_bind_group(2, &self.resident_widths.bind_group, &[]);
            for run in runs {
                let Some(range) = resident.runs.get(run) else {
                    continue;
                };
                for segment in &resident.segments[range.clone()] {
                    let Some(page) = self.resident_pages.get(segment.page) else {
                        continue;
                    };
                    page.bind(pass);
                    for draw in &resident.draws[segment.draws.clone()] {
                        pass.draw_indexed(draw.indices.clone(), 0, 0..1);
                    }
                }
            }
            return;
        }
        let Some(mesh) = &self.mesh else { return };
        pass.set_bind_group(2, &mesh.widths.bind_group, &[]);
        for part in &mesh.parts {
            part.bind(pass);
            for run in runs.clone() {
                let Some(range) = part.runs.get(run) else {
                    continue;
                };
                for draw in &part.draws[range.clone()] {
                    pass.draw_indexed(draw.indices.clone(), 0, 0..1);
                }
            }
        }
    }
}

impl LyonRenderer {
    /// Replaces what is drawn. Groups draw in order, first lowest.
    pub(crate) fn set_groups(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        groups: &[VectorGroup],
    ) {
        self.set_runs(device, queue, groups, &[]);
    }

    /// Draws everything into a Canvas render pass whose group 0 is the view uniform and which
    /// has a stencil attachment cleared to 0.
    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        self.draw_run(pass, 0, false, &DrawFilter::everything());
    }
}

/// One page of [`Resident`]: a vertex buffer and an index buffer that meshes are written into.
struct GpuPage {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
}

impl GpuPage {
    /// An empty page with room for `vertices` and `indices`, which writes fill.
    fn new(device: &wgpu::Device, (vertices, indices): (u32, u32)) -> Self {
        let buffer = |count: u32, size: usize, usage: wgpu::BufferUsages| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("vector page"),
                size: u64::from(count) * size as u64,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        Self {
            vertices: buffer(
                vertices,
                std::mem::size_of::<Vertex>(),
                wgpu::BufferUsages::VERTEX,
            ),
            indices: buffer(
                indices,
                std::mem::size_of::<u32>(),
                wgpu::BufferUsages::INDEX,
            ),
        }
    }

    fn bind(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
    }
}

const VERTEX_SIZE: usize = std::mem::size_of::<Vertex>();

/// How many vertices are rebased at a time while they are written.
const REBASE_CHUNK: usize = 4096;

/// [`Resident`]'s pages on the GPU. Writes go through `queue.write_buffer`, which stages only
/// the bytes written, so nothing else in the buffer is copied or cleared again.
struct GpuPages<'a> {
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    pages: &'a mut Vec<GpuPage>,
    widths_layout: &'a wgpu::BindGroupLayout,
    widths: &'a mut WidthTable,
}

impl Pages for GpuPages<'_> {
    fn reset(&mut self, sizes: &[(u32, u32)]) {
        *self.pages = sizes
            .iter()
            .map(|&size| GpuPage::new(self.device, size))
            .collect();
    }

    fn add(&mut self, size: (u32, u32)) {
        self.pages.push(GpuPage::new(self.device, size));
    }

    fn reset_widths(&mut self, capacity: u32) {
        *self.widths = WidthTable::new(self.device, self.widths_layout, capacity);
    }

    fn write_widths(&mut self, at: u32, widths: &[f32]) {
        self.widths.write(self.queue, at, widths);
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
        let Some(target) = self.pages.get(page) else {
            return;
        };
        let offset = u64::from(vertex_at) * VERTEX_SIZE as u64;
        if width_base == 0 {
            if !vertices.is_empty() {
                self.queue
                    .write_buffer(&target.vertices, offset, bytemuck::cast_slice(vertices));
            }
        } else if let Some(size) = wgpu::BufferSize::new((vertices.len() * VERTEX_SIZE) as u64)
            && let Some(mut view) = self.queue.write_buffer_with(&target.vertices, offset, size)
        {
            // Rebased a chunk at a time into the staging memory, so the mesh is copied once,
            // as `write_buffer` copies it.
            let mut chunk: Vec<Vertex> = Vec::with_capacity(REBASE_CHUNK);
            for (at, from) in vertices.chunks(REBASE_CHUNK).enumerate() {
                chunk.clear();
                Vertex::extend_rebased(&mut chunk, from, width_base);
                let start = at * REBASE_CHUNK * VERTEX_SIZE;
                view.slice(start..start + chunk.len() * VERTEX_SIZE)
                    .copy_from_slice(bytemuck::cast_slice(&chunk));
            }
        }
        if !indices.is_empty() {
            self.queue.write_buffer(
                &target.indices,
                u64::from(index_at) * std::mem::size_of::<u32>() as u64,
                bytemuck::cast_slice(indices),
            );
        }
    }
}
