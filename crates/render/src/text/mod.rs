//! Label shaping and glyph outlines (ADR 0006). This is CPU work only, so it is tested without
//! a GPU, and the editor uses the same layout for picking and handles.
//!
//! Text is shaped with cosmic-text against the bundled fonts only, never system fonts.
//! Characters a Label's family lacks fall back to Noto Serif, and to nothing else, so a Map
//! looks the same on every machine. Glyphs are drawn as vector outlines, not bitmaps, so a
//! Label stays sharp at any zoom and in export.

mod fonts;
mod glyph;
mod layout;

pub use fonts::{Fonts, MAX_EMBEDDED_FONT_BYTES};
pub(crate) use layout::transform;
pub use layout::{LabelLayout, LayoutKey, to_canvas, to_local};

#[cfg(test)]
mod tests;
