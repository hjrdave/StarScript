//! The Canvas renderer: per-frame upload of the scene and the Canvas pass that draws it.

use std::time::Duration;

use lyon::math::Box2D;
use lyon::path::{Path, Winding};
use wgpu::util::DeviceExt;

use super::scissor::Scissor;
use super::{
    Backdrop, BoardArea, CANVAS_FORMAT, CLIP_INSIDE, CanvasScene, Content, Quality, STENCIL_FORMAT,
    uniform_layout,
};
use crate::color::ColorExt as _;
use crate::fill_texture::FillTextures;
use crate::gpu::GpuCapabilities;
use crate::ocean::{OceanPass, OceanUniform};
use crate::profile::{self, Stage};
use crate::sprite::SpriteStore;
use crate::stamp::StampRenderer;
use crate::vector::{
    APPLY_BUDGET, DrawFilter, FillRule, LyonRenderer, Placement, TessellationCache,
    TessellationRebuild, VectorGroup,
};
use crate::view::View;

/// The parts of a scene that change the backdrop.
#[derive(Clone, PartialEq, Debug)]
struct BackdropKey {
    canvas_size: [f64; 2],
    canvas_origin: [f64; 2],
    backdrop: Backdrop,
    art_boards: Vec<BoardArea>,
}

pub struct CanvasRenderer {
    capabilities: GpuCapabilities,
    view_uniform: wgpu::Buffer,
    view_bind_group: wgpu::BindGroup,
    /// The water under the ocean texture.
    backdrop: LyonRenderer,
    ocean: OceanPass,
    /// The Map's Objects, over the ocean.
    content: LyonRenderer,
    stamps: StampRenderer,
    /// The images Fill styles draw (ADR 0015), shared by every fill pipeline.
    fill_textures: FillTextures,
    /// The shapes of the content's Clips: for each scope, its land then its Lakes.
    masks: LyonRenderer,
    drawn_backdrop: Option<BackdropKey>,
    drawn_content: Option<Content>,
    /// The generation of the content's tessellation cache when it was last drawn from.
    drawn_tessellation: u64,
    /// Where the content's vector groups are split to draw Stamps between them.
    content_cuts: Vec<usize>,
    /// What a frame may spend applying finished results; `None` is no limit.
    apply_budget: Option<Duration>,
    /// Results were left over by the last frame's budget.
    carry: bool,
    target: Option<Target>,
}

struct Target {
    size: [u32; 2],
    /// Multisampled color, absent when MSAA is unsupported.
    msaa: Option<wgpu::TextureView>,
    resolved: wgpu::Texture,
    resolved_view: wgpu::TextureView,
    /// At the multisampled size; its contents are never kept between frames.
    stencil: wgpu::TextureView,
}

impl CanvasRenderer {
    /// How many times the Stamps were brought up to date by changing only some instances.
    #[cfg(test)]
    pub(crate) fn stamp_patches(&self) -> u64 {
        self.stamps.patches
    }

    /// How many times preparing the Stamps kept the unchanged ones at the start.
    #[cfg(test)]
    pub(crate) fn stamps_kept(&self) -> u64 {
        self.stamps.kept
    }

    pub fn new(device: &wgpu::Device, capabilities: GpuCapabilities) -> Self {
        let samples = capabilities.msaa_samples;
        let view_layout = uniform_layout(device, "view");
        let view_uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("view"),
            contents: bytemuck::bytes_of(&View::fit([1.0, 1.0], [1, 1], 0.0).uniform()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let view_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("view"),
            layout: &view_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: view_uniform.as_entire_binding(),
            }],
        });
        let fill_textures = FillTextures::new(device);
        Self {
            backdrop: LyonRenderer::new(device, &view_layout, &fill_textures, samples),
            ocean: OceanPass::new(device, &view_layout, samples),
            content: LyonRenderer::new(device, &view_layout, &fill_textures, samples),
            masks: LyonRenderer::new(device, &view_layout, &fill_textures, samples),
            fill_textures,
            stamps: StampRenderer::new(
                device,
                &view_layout,
                samples,
                crate::atlas::page_size_for(&capabilities.limits),
            ),
            capabilities,
            view_uniform,
            view_bind_group,
            drawn_backdrop: None,
            drawn_content: None,
            drawn_tessellation: 0,
            content_cuts: Vec::new(),
            apply_budget: Some(APPLY_BUDGET),
            carry: false,
            target: None,
        }
    }

    /// The per-Object tessellation cache behind the content. A background thread can fill it
    /// (see [`CanvasRenderer::start_tessellation`]); each frame draws what is ready.
    pub fn tessellation_cache(&self) -> TessellationCache {
        self.content.cache().clone()
    }

    /// Draws the content from `cache` instead of the one it has been using, as when the editor
    /// shows another Map: each Map keeps its own cache, so coming back to one that is fully
    /// tessellated only merges its meshes again. Does nothing if `cache` is already in use.
    pub fn use_tessellation_cache(&mut self, cache: &TessellationCache) {
        if self.content.cache().same_as(cache) {
            return;
        }
        self.content.set_cache(cache.clone());
        self.drawn_content = None;
        self.drawn_tessellation = 0;
        self.content_cuts.clear();
        self.carry = false;
    }

    /// Starts tessellating the Objects of `content` that are not ready, so a Map that has just
    /// opened can show Objects as they complete. Run the result on a thread of its own, with a
    /// `ready` that requests a repaint; frames drawn meanwhile leave out Objects that are not
    /// ready yet, and the next frame after each completion draws it.
    pub fn start_tessellation(&self, content: &Content) -> TessellationRebuild {
        self.content.cache().rebuild(content.groups())
    }

    /// Blocks until the derived data behind a frame of `content` is complete: the Stamp art
    /// it draws is rasterised and no tessellation rebuild is running. A frame drawn afterwards
    /// has no placeholders and leaves out no Object. (Roughened outlines are part of
    /// `content`; wait on the [`RoughnessCache`](starscript_core::RoughnessCache) before building it.)
    pub fn wait_until_ready(&self, content: &Content) {
        if let Some(store) = self.stamps.store() {
            store.prefetch(content.stamps().iter().map(|placed| &placed.draw.asset));
            store.wait_until_ready();
        }
        self.content.cache().wait_until_ready();
    }

    /// Whether [`CanvasRenderer::wait_until_ready`] would return at once: the Stamp art of
    /// `content` is rasterised and no tessellation rebuild is running. Starts the Stamp art
    /// loading, but never blocks, so it can be asked every frame.
    pub fn is_ready(&self, content: &Content) -> bool {
        if let Some(store) = self.stamps.store() {
            store.prefetch(content.stamps().iter().map(|placed| &placed.draw.asset));
            if store.pending() > 0 {
                return false;
            }
        }
        !self.content.cache().is_building()
    }

    /// How long a frame may spend applying finished background results before carrying the
    /// rest to the next frame ([`APPLY_BUDGET`] by default); `None` applies them all.
    /// Returns the previous budget.
    pub fn set_apply_budget(&mut self, budget: Option<Duration>) -> Option<Duration> {
        std::mem::replace(&mut self.apply_budget, budget)
    }

    /// Whether the last frame left results to apply, so another frame should follow.
    pub fn apply_pending(&self) -> bool {
        self.carry
    }

    pub fn capabilities(&self) -> &GpuCapabilities {
        &self.capabilities
    }

    /// Where Stamp art comes from. Without it, Stamps draw nothing.
    pub fn set_sprites(&mut self, sprites: SpriteStore) {
        self.fill_textures.set_store(sprites.clone());
        self.stamps.set_store(sprites);
        // Force the content to be prepared again with the new art.
        self.drawn_content = None;
    }

    /// Records the Canvas render into `encoder` and returns the resolved target, which holds
    /// the result once the encoder is submitted.
    #[allow(clippy::expect_used, reason = "ensured above")]
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        scene: &CanvasScene,
        view: &View,
    ) -> &wgpu::Texture {
        let upload = profile::stage(Stage::Upload);
        let backdrop = BackdropKey {
            canvas_size: scene.canvas_size,
            canvas_origin: scene.canvas_origin,
            backdrop: scene.backdrop,
            art_boards: scene.art_boards.clone(),
        };
        if self.drawn_backdrop.as_ref() != Some(&backdrop) {
            self.set_backdrop(device, queue, backdrop);
        }
        // Art embedded in the Map changed (Update from pack, Undo, another Map): redraw even
        // if the Stamps are the same.
        let new_art = self.stamps.refresh_store();
        // Read first, so an Object that lands during the build draws in the next frame.
        let tessellation = self.content.cache().generation();
        let building = self.content.cache().is_building();
        let content_changed = new_art || self.drawn_content.as_ref() != Some(&scene.content);
        // The groups or their cuts changed, so the meshes were written above.
        let mut rewritten = false;
        if content_changed {
            self.stamps
                .prepare(device, queue, scene.content.shared_stamps());
            let clips = scene.content.clips();
            let cuts = self.cuts(&scene.content);
            // Only the Stamps changed: the very same groups, cut in the same places.
            let same_layout = self.drawn_content.as_ref().is_some_and(|drawn| {
                std::ptr::eq(drawn.groups(), scene.content.groups())
                    && std::ptr::eq(drawn.clips(), clips)
            }) && cuts == self.content_cuts;
            // ...and with nothing new tessellated, so they are already merged.
            let same_groups = same_layout && tessellation == self.drawn_tessellation;
            // Only the meshes that changed are written (ADR 0019). An edit writes them all
            // at once, so it shows in this frame. While a Map opens (a rebuild runs, or the
            // last frame left results), the content also changes as outlines and Shore rings
            // land, so it is written within the frame budget, as landed results are.
            if !same_layout {
                let budget = (building || self.carry)
                    .then_some(self.apply_budget)
                    .flatten();
                self.carry =
                    !self
                        .content
                        .update_runs(device, queue, scene.content.groups(), &cuts, budget);
                rewritten = true;
            }
            // Run 2n of the masks is scope n's land and run 2n + 1 its Lakes.
            let mut mask_groups = Vec::new();
            let mut mask_cuts = Vec::new();
            for clip in clips {
                mask_groups.extend_from_slice(&clip.land);
                mask_cuts.push(mask_groups.len());
                mask_groups.extend_from_slice(&clip.holes);
                mask_cuts.push(mask_groups.len());
            }
            // The masks keep their meshes on the GPU too, cached per Landmass and Lake in a
            // cache of their own that never builds in the background, so no mask is ever left
            // out (that would show clipped content unclipped) and a moved one writes only its
            // own meshes.
            if !same_groups {
                debug_assert!(!self.masks.cache().is_building());
                self.masks
                    .update_runs(device, queue, &mask_groups, &mask_cuts, None);
            }
            self.content_cuts = cuts;
            self.drawn_content = Some(scene.content.clone());
        }
        // Background results landed (or the last frame's budget left some): write them within
        // the frame budget, carrying the rest to the next frame.
        if !rewritten && (tessellation != self.drawn_tessellation || self.carry) {
            self.carry = !self.content.update_runs(
                device,
                queue,
                scene.content.groups(),
                &self.content_cuts,
                self.apply_budget,
            );
        }
        self.drawn_tessellation = tessellation;
        // After the meshes above are written, so every texture a vertex names is loaded.
        if self.fill_textures.refresh(device, queue) {
            let textures = self.fill_textures.bind_group();
            self.backdrop.set_textures(textures);
            self.content.set_textures(textures);
            self.masks.set_textures(textures);
        }
        self.ensure_target(device, view.size);
        queue.write_buffer(&self.view_uniform, 0, bytemuck::bytes_of(&view.uniform()));
        drop(upload);
        let _draw = profile::stage(Stage::Draw);

        let target = self.target.as_ref().expect("ensured above");
        let (attachment, resolve_target) = match &target.msaa {
            Some(msaa) => (msaa, Some(&target.resolved_view)),
            None => (&target.resolved_view, None),
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("canvas"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: attachment,
                depth_slice: None,
                resolve_target,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(scene.off_canvas.to_wgpu()),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &target.stencil,
                depth_ops: None,
                stencil_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0),
                    store: wgpu::StoreOp::Discard,
                }),
            }),
            ..Default::default()
        });
        pass.set_bind_group(0, &self.view_bind_group, &[]);
        self.backdrop.draw(&mut pass);
        self.ocean.draw(&mut pass);
        let clips = scene.content.clips();
        let filter = DrawFilter {
            bounds: view.visible(),
            effects: scene.quality == Quality::Full,
        };
        let mut scissor = Scissor::new(scene, view);
        let mut active = None;
        let mut start = 0;
        for run in 0..=self.content_cuts.len() {
            // A run lies inside one Clip scope or outside them all, as scope edges are cuts.
            let scope = clips.iter().position(|clip| clip.groups.contains(&start));
            let placement = scene
                .content
                .groups()
                .get(start)
                .map_or(Placement::Canvas, |group| group.placement);
            self.enter(&mut pass, &mut scissor, &mut active, scope);
            if scissor.set(&mut pass, placement) {
                self.content
                    .draw_run(&mut pass, run, scope.is_some(), &filter);
            }
            let Some(&cut) = self.content_cuts.get(run) else {
                break;
            };
            for (clip, placement, batches) in self.stamps.runs_after(cut) {
                self.enter(&mut pass, &mut scissor, &mut active, clip);
                if scissor.set(&mut pass, placement) {
                    self.stamps
                        .draw(&mut pass, batches, clip.is_some(), filter.bounds);
                }
            }
            start = cut;
        }
        drop(pass);
        &target.resolved
    }

    /// Where the groups of `content` are split into runs: around Stamps and Clips,
    /// and wherever the placement changes.
    fn cuts(&self, content: &Content) -> Vec<usize> {
        let mut cuts: Vec<usize> = self
            .stamps
            .cuts()
            .chain(
                content
                    .clips()
                    .iter()
                    .flat_map(|c| [c.groups.start, c.groups.end]),
            )
            .collect();
        // Each board scissors its members, and Objects off the boards draw unscissored, so a
        // run never mixes placements.
        let groups = content.groups();
        cuts.extend((1..groups.len()).filter(|&i| groups[i].placement != groups[i - 1].placement));
        cuts.sort_unstable();
        cuts.dedup();
        cuts
    }

    /// Makes `scope` the active Clip: removes the previous one's shape from the stencil and
    /// writes the new one's. The shapes are written across the whole target, so a run on the
    /// off-Canvas in the same scope still finds them outside the Canvas.
    fn enter(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        scissor: &mut Scissor,
        active: &mut Option<usize>,
        scope: Option<usize>,
    ) {
        if *active == scope {
            return;
        }
        scissor.set(pass, Placement::OffCanvas);
        if let Some(old) = *active {
            self.masks.draw_mask(pass, 2 * old, 0);
        }
        if let Some(new) = scope {
            self.masks.draw_mask(pass, 2 * new, CLIP_INSIDE);
            self.masks.draw_mask(pass, 2 * new + 1, 0);
        }
        *active = scope;
    }

    fn set_backdrop(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, scene: BackdropKey) {
        // The Canvas first, then the Artboards. Where boards overlap, the later one's water
        // and ocean show.
        let boards: Vec<BoardArea> = std::iter::once(BoardArea {
            size: scene.canvas_size,
            origin: scene.canvas_origin,
            backdrop: scene.backdrop,
        })
        .chain(scene.art_boards.iter().cloned())
        .collect();
        let fills: Vec<VectorGroup> = boards
            .iter()
            .map(|board| {
                let [w, h] = board.size.map(|v| v as f32);
                let [x, y] = board.origin.map(|v| v as f32);
                let mut builder = Path::builder();
                builder.add_rectangle(
                    &Box2D::new((x, y).into(), (x + w, y + h).into()),
                    Winding::Positive,
                );
                VectorGroup::fill(builder.build(), board.backdrop.water, FillRule::NonZero)
            })
            .collect();
        self.backdrop.set_groups(device, queue, &fills);
        let oceans: Vec<OceanUniform> = boards.iter().map(ocean_uniform).collect();
        self.ocean.set(device, queue, &oceans);
        self.drawn_backdrop = Some(scene);
    }

    fn ensure_target(&mut self, device: &wgpu::Device, size: [u32; 2]) {
        let size = size.map(|v| v.max(1));
        if self.target.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        let extent = wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        };
        let samples = self.capabilities.msaa_samples;
        let msaa = (samples > 1).then(|| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("canvas msaa"),
                    size: extent,
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: wgpu::TextureDimension::D2,
                    format: CANVAS_FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        });
        let resolved = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("canvas"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: CANVAS_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            // Hosts with a non-sRGB frame read the encoded bytes through this view.
            view_formats: &[CANVAS_FORMAT.remove_srgb_suffix()],
        });
        let resolved_view = resolved.create_view(&Default::default());
        let stencil = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("canvas stencil"),
                size: extent,
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format: STENCIL_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default());
        self.target = Some(Target {
            size,
            msaa,
            resolved,
            resolved_view,
            stencil,
        });
    }
}

/// The ocean uniform that draws `board`'s background texture and wave marks.
fn ocean_uniform(board: &BoardArea) -> OceanUniform {
    let backdrop = &board.backdrop;
    // The marks' opacity goes into their color's alpha, which the shader reads as strength.
    let (wave_color, wave_grid, wave_shape, wave_more) = match &backdrop.waves {
        Some(waves) => {
            let mut color = waves.color.to_linear_premultiplied();
            let opacity = waves.opacity.clamp(0.0, 1.0);
            for channel in &mut color {
                *channel *= opacity;
            }
            (
                color,
                [
                    // Keeps the shader's divisions finite.
                    waves.spacing[0].max(1.0),
                    waves.spacing[1].max(1.0),
                    waves.length.max(1.0),
                    waves.height.max(0.0),
                ],
                [
                    waves.humps.clamp(0.5, 8.0),
                    waves.line_width.max(0.01),
                    waves.jitter.clamp(0.0, 1.0),
                    waves.stagger.clamp(0.0, 1.0),
                ],
                [waves.pairs.clamp(0.0, 1.0), 1.0, 0.0, 0.0],
            )
        }
        None => ([0.0; 4], [1.0; 4], [1.0, 1.0, 0.0, 0.0], [0.0; 4]),
    };
    OceanUniform {
        canvas_size: board.size.map(|v| v as f32),
        origin: board.origin.map(|v| v as f32),
        seed: backdrop.seed,
        _pad: 0.0,
        strength: backdrop.texture_strength.clamp(0.0, 1.0),
        // Keeps the shader's division finite.
        scale: backdrop.texture_scale.max(0.01),
        light: backdrop.texture_light.to_linear_premultiplied(),
        dark: backdrop.texture_dark.to_linear_premultiplied(),
        vignette_color: backdrop.vignette_color.to_linear_premultiplied(),
        paper: [
            backdrop.grain.clamp(0.0, 1.0),
            // Keeps the shader's division finite.
            backdrop.grain_size.max(0.01),
            backdrop.vignette.clamp(0.0, 1.0),
            backdrop.vignette_width.clamp(0.001, 1.0),
        ],
        stains: [
            backdrop.stains.clamp(0.0, 1.0),
            match backdrop.style {
                starscript_core::BackgroundStyle::Mottled => 0.0,
                starscript_core::BackgroundStyle::Paper => 1.0,
                starscript_core::BackgroundStyle::Clouds => 2.0,
            },
            0.0,
            0.0,
        ],
        water: backdrop.water.to_linear_premultiplied(),
        clouds: [
            backdrop.cloud_detail.clamp(0.0, 1.0),
            backdrop.cloud_coverage.clamp(0.01, 10.0),
            backdrop.vignette_corners.clamp(0.0, 1.0),
            backdrop.vignette_mottle.clamp(0.0, 1.0),
        ],
        wave_color,
        wave_grid,
        wave_shape,
        wave_more,
    }
}
