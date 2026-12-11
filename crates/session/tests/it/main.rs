//! Tests through `starscript-session`'s public API: the calls a CLI or MCP server would make.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests may panic on failure"
)]

mod export_path;
mod export_region;
mod handle;
