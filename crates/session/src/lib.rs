//! Headless editing: an open Map being edited, with its History, Selection, active Group and
//! Map file, and the operations a script or agent needs (ADR 0029).
//!
//! StarScript Desktop, the StarScript CLI and the StarScript MCP server all edit through this
//! crate. It must never depend on egui, eframe, wgpu or `starscript-render`; CI enforces it.
//! Every edit is a Command run through History (ADR 0004).
#![warn(missing_docs)]

mod clipboard;
pub mod export;
pub mod handle;
mod paste;
mod save_state;
mod session;

pub use clipboard::Clipboard;
pub use export::export_path;
pub use handle::Handle;
pub use paste::{Cut, PasteError};
pub use save_state::{EXTENSION, SaveState, with_extension};
pub use session::Session;
