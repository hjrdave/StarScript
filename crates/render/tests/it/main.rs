//! Render integration tests, in one test binary so they compile and link against wgpu once.
//! `golden/` stays its own binary: it is run as `cargo test -p starscript-render --test golden`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

mod art_boards;
mod background_sprites;
mod background_thumbnail;
mod edits;
mod embedded;
mod export_run;
mod fill_texture;
mod fill_thumbnail;
mod frame;
mod grid;
mod import_wonderdraft;
mod library_swap;
mod membership;
mod shore_thumbnail;
mod templates;
mod tiled_export;
