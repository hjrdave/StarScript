//! Tests through `starscript-session`'s public API: the calls a CLI or MCP server would make.
//! One test binary, so they compile and link once.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests may panic on failure"
)]

mod align;
mod arrange;
mod boards;
mod clipboard;
mod common;
mod export_path;
mod export_region;
mod handle;
mod headless;
mod landmass_wizard;
mod new_object;
mod nudge;
mod placement;
mod save_state;
mod session;
mod structure;
mod template;
