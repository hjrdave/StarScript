//! wgpu Canvas rendering and PNG export. Never depends on egui; the app hosts the result.
//!
//! The Canvas always renders into an offscreen, 4x-multisampled target ([`CanvasRenderer`]).
//! The editor then copies that target into its own frame ([`Presenter`]), and export and
//! golden tests read it back ([`render_to_image`]), so the screen and export share one path.
//!
//! Asset art is rasterised on the CPU ([`raster`]), given Silhouettes ([`silhouette`]) and
//! packed into paged textures ([`atlas`]). [`pack_silhouettes`] writes a pack's Silhouettes
//! to disk for the pack tools.

// Stays `pub`: the atlas packing test in `tests/golden/stamps.rs` is an integration test.
pub mod atlas;
mod background_thumbnail;
mod canvas;
mod color;
mod export_job;
mod export_run;
mod fill_texture;
mod fill_thumbnail;
mod gpu;
mod ocean;
mod offscreen;
pub mod pack_silhouettes;
mod png_writer;
mod present;
pub mod profile;
pub mod raster;
mod scene;
mod shore_rings;
mod shore_thumbnail;
pub mod silhouette;
pub mod sprite;
mod stamp;
pub mod text;
mod tiled;
mod vector;
mod view;

pub use background_thumbnail::{
    BACKGROUND_THUMBNAIL_PIXELS, BackgroundThumbnailError, BackgroundThumbnailer,
    background_sample_map, background_sample_size,
};
pub use canvas::{
    Backdrop, BoardArea, CANVAS_FORMAT, CanvasRenderer, CanvasScene, Content, Quality, Waves,
};
pub use color::Color;
pub use export_job::{ExportContext, ExportError, ExportJob, ExportStep};
pub use export_run::{CreditsFile, ExportOutcome, ExportRun, Stoppable, estimate_time_left};
pub use fill_thumbnail::{
    FILL_THUMBNAIL_PIXELS, FillThumbnailError, FillThumbnailer, fill_sample_map, fill_sample_size,
};
pub use gpu::{GpuCapabilities, Headless, HeadlessError, Suitability, device_limits};
pub use offscreen::{ReadbackError, RgbaImage, read_texture, render_to_image};
pub use png_writer::{PngMeta, PngWriteError, PngWriter};
pub use present::Presenter;
pub use scene::MapScene;
pub use shore_thumbnail::{
    SHORE_THUMBNAIL_SCALE, SHORE_THUMBNAIL_SIZE, ShoreSample, ShoreThumbnailError,
    ShoreThumbnailer, shore_sample_map,
};
pub use sprite::{PLACEHOLDER_SIZE, Sprite, SpriteError, SpriteState, SpriteStore, placeholder};
pub use stamp::{PlacedStamp, StampDraw};
pub use text::{Fonts, LabelLayout, MAX_EMBEDDED_FONT_BYTES};
pub use tiled::{ExportStatus, TiledExport, TiledExportError};
pub use vector::{FillRule, Paint, Placement, TessellationCache, TessellationRebuild, VectorGroup};
pub use view::View;

/// The wgpu version this crate is built against, for callers that share a device with it.
pub use wgpu;
