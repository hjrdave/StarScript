//! Headless editing: an open Map being edited, with its History, Selection, active Group and
//! Map file, and the operations a script or agent needs (ADR 0029).
//!
//! StarScript Desktop, the StarScript CLI and the StarScript MCP server all edit through this
//! crate. It must never depend on egui, eframe, wgpu or `starscript-render`; CI enforces it.
//! Every edit is a Command run through History (ADR 0004).
#![warn(missing_docs)]

mod align;
mod arrange;
mod boards;
mod clipboard;
mod error;
pub mod export;
pub mod handle;
mod landmass_wizard;
mod new_object;
mod nudge;
mod paste;
mod placement;
mod rivers;
mod save_state;
mod session;
mod shapes;
mod step;
mod structure;
mod template;

pub use align::{Aligned, Alignment, Distribute, Measure};
pub use arrange::Arrange;
pub use boards::BOARD_GAP;
pub use clipboard::Clipboard;
pub use error::EditError;
pub use export::export_path;
pub use handle::Handle;
pub use landmass_wizard::{GENERATE_LANDMASSES, GENERATED_LAND, ReplacedLand};
pub use new_object::{DraftKind, NewObject};
pub use nudge::NUDGE;
pub use paste::{Cut, PasteError};
pub use placement::Placing;
pub use save_state::{EXTENSION, SaveState, with_extension};
pub use session::Session;
pub use template::save_as_template;
