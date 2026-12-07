//! The ocean texture drawn over the Canvas background fill.

use bytemuck::Zeroable as _;
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct OceanUniform {
    pub(crate) canvas_size: [f32; 2],
    pub(crate) strength: f32,
    pub(crate) scale: f32,
    /// The Canvas corner in workspace coordinates.
    pub(crate) origin: [f32; 2],
    /// Picks the sheet: mixed into every noise hash.
    pub(crate) seed: u32,
    pub(crate) _pad: f32,
    /// Linear, premultiplied colours the noise lightens and darkens towards.
    pub(crate) light: [f32; 4],
    pub(crate) dark: [f32; 4],
    /// Linear, premultiplied colour the edges are tinted towards.
    pub(crate) vignette_color: [f32; 4],
    /// Grain amount, grain size, vignette strength and vignette width.
    pub(crate) paper: [f32; 4],
    /// Stain strength, the style (0 mottled, 1 paper, 2 clouds), then padding.
    pub(crate) stains: [f32; 4],
    /// Linear, premultiplied water colour: in the paper style, the paper on its ramp.
    pub(crate) water: [f32; 4],
    /// The clouds style's cloud detail, cloud coverage, vignette corners and vignette mottle.
    pub(crate) clouds: [f32; 4],
    /// Linear, premultiplied wave mark colour, with the marks' opacity in its alpha.
    pub(crate) wave_color: [f32; 4],
    /// Wave spacing along a row and between rows, mark length and height, in Canvas units.
    pub(crate) wave_grid: [f32; 4],
    /// Wave humps, line width (Canvas units), jitter and stagger.
    pub(crate) wave_shape: [f32; 4],
    /// Wave pairs, 1 when there are wave marks (else 0), then padding.
    pub(crate) wave_more: [f32; 4],
}

/// The ocean texture of every board in view: one uniform and bind group each.
pub(crate) struct OceanPass {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    boards: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
    /// How many of `boards` the last [`OceanPass::set`] filled in.
    count: usize,
}

impl OceanPass {
    pub(crate) fn new(
        device: &wgpu::Device,
        view_layout: &wgpu::BindGroupLayout,
        samples: u32,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ocean"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("shaders/view.wgsl"),
                    include_str!("shaders/ocean.wgsl")
                )
                .into(),
            ),
        });
        let layout = crate::canvas::uniform_layout(device, "ocean");
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ocean"),
            bind_group_layouts: &[Some(view_layout), Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = crate::canvas::canvas_pipeline(
            device,
            "ocean",
            &pipeline_layout,
            &shader,
            &[],
            samples,
            crate::canvas::StencilUse::Ignore,
        );
        Self {
            pipeline,
            layout,
            boards: Vec::new(),
            count: 0,
        }
    }

    /// Sets the ocean of each board, in the order they draw.
    pub(crate) fn set(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        uniforms: &[OceanUniform],
    ) {
        while self.boards.len() < uniforms.len() {
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("ocean"),
                contents: bytemuck::bytes_of(&OceanUniform::zeroed()),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ocean"),
                layout: &self.layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                }],
            });
            self.boards.push((buffer, bind_group));
        }
        for ((buffer, _), uniform) in self.boards.iter().zip(uniforms) {
            queue.write_buffer(buffer, 0, bytemuck::bytes_of(uniform));
        }
        self.count = uniforms.len();
    }

    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.pipeline);
        for (_, bind_group) in self.boards.iter().take(self.count) {
            pass.set_bind_group(1, bind_group, &[]);
            pass.draw(0..6, 0..1);
        }
    }
}
