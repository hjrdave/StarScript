//! Desktop integration tests, in one test binary so they compile and link once.
//! `frame_time.rs` stays its own binary: it reads `STARSCRIPT_BENCH_*` env vars.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

mod art_boards_tool;
mod art_boards_view;
mod asset_picker;
mod boards_section;
mod brush_settings;
mod brush_size;
mod canvas_tool;
mod common;
mod dialogs;
mod history_section;
mod home;
mod label_arch_edit;
mod label_properties_layout;
mod label_text_on_canvas;
mod landmass_selects_land_brush;
mod landmass_wizard;
mod menu;
mod mixed_state;
mod move_between_boards;
mod new_map_layout;
mod nudge;
mod open_tabs;
mod outline_rebuild;
mod pack_add;
mod pack_delete;
mod pack_details;
mod pack_reload;
mod prop_widgets;
mod recovery;
mod removed_paint;
mod reveal;
mod revert;
mod selection;
mod shell;
mod slider_settings;
mod smoke;
mod stamp_reset;
mod tab_drag;
mod tabs;
mod tool_dock;
