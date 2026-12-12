//! The bind group layout, stencil use and pipeline shared by every Canvas draw.

use super::{CANVAS_FORMAT, STENCIL_FORMAT};

pub(crate) fn uniform_layout(device: &wgpu::Device, label: &str) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    })
}

/// The stencil value of samples inside the active Clip. Paint-once marks count up from it.
pub(crate) const CLIP_INSIDE: u32 = 0x80;

/// How a Canvas pipeline uses the stencil, which starts each frame at 0. Samples inside the
/// active Clip hold [`CLIP_INSIDE`] and the rest 0; draws that respect a Clip run with that
/// value as their stencil reference, and with 0 when nothing is clipped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StencilUse {
    Ignore,
    /// Draws only where the stencil equals the reference, which is the Clip's inside.
    Clipped,
    /// Draws only where the stencil equals the reference and marks what it draws, so
    /// overlapping triangles in one draw paint each sample once.
    PaintOnce,
    /// Draws no color and puts the reference back where `PaintOnce` marked, ready for the
    /// next `PaintOnce` draw.
    Reset,
    /// Draws no color and sets the stencil to the reference everywhere it covers: the Clip's
    /// inside with [`CLIP_INSIDE`], or its removal with 0.
    Mask,
}

impl StencilUse {
    fn state(self) -> wgpu::DepthStencilState {
        let face = |compare, pass_op| wgpu::StencilFaceState {
            compare,
            fail_op: wgpu::StencilOperation::Keep,
            depth_fail_op: wgpu::StencilOperation::Keep,
            pass_op,
        };
        let (face, write_mask) = match self {
            StencilUse::Ignore => (wgpu::StencilFaceState::IGNORE, 0),
            StencilUse::Clipped => (
                face(wgpu::CompareFunction::Equal, wgpu::StencilOperation::Keep),
                0,
            ),
            StencilUse::PaintOnce => (
                face(
                    wgpu::CompareFunction::Equal,
                    wgpu::StencilOperation::IncrementClamp,
                ),
                0xff,
            ),
            // Passes where the stencil is above the reference, that is, marked.
            StencilUse::Reset => (
                face(wgpu::CompareFunction::Less, wgpu::StencilOperation::Replace),
                0xff,
            ),
            StencilUse::Mask => (
                face(
                    wgpu::CompareFunction::Always,
                    wgpu::StencilOperation::Replace,
                ),
                0xff,
            ),
        };
        wgpu::DepthStencilState {
            format: STENCIL_FORMAT,
            depth_write_enabled: None,
            depth_compare: None,
            stencil: wgpu::StencilState {
                front: face,
                back: face,
                read_mask: 0xff,
                write_mask,
            },
            bias: Default::default(),
        }
    }
}

/// A pipeline drawing premultiplied color into the Canvas target.
pub(crate) fn canvas_pipeline(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
    samples: u32,
    stencil: StencilUse,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            buffers,
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format: CANVAS_FORMAT,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: if matches!(stencil, StencilUse::Reset | StencilUse::Mask) {
                    wgpu::ColorWrites::empty()
                } else {
                    wgpu::ColorWrites::ALL
                },
            })],
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: Some(stencil.state()),
        multisample: wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        },
        multiview_mask: None,
        cache: None,
    })
}
