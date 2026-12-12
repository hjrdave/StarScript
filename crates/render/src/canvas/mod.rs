//! The Canvas renderer: an offscreen, multisampled target holding the backdrop and the Map's
//! Objects.

mod pipeline;
mod renderer;
mod scene;
mod scissor;

pub(crate) use pipeline::{CLIP_INSIDE, StencilUse, canvas_pipeline, uniform_layout};
pub use renderer::CanvasRenderer;
pub(crate) use scene::ClipScope;
pub use scene::{Backdrop, BoardArea, CanvasScene, Content, Quality, Waves};

/// The resolved Canvas target's format. Blending happens in linear space, and readback bytes
/// are already sRGB-encoded for PNG.
pub const CANVAS_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// The Canvas pass's stencil, which lets a [`VectorGroup`](crate::vector::VectorGroup) paint each sample once.
const STENCIL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Stencil8;
