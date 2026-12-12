# starscript-session

Rules for `crates/session` only. The root `AGENTS.md` has everything that applies to every crate.

- This crate holds headless editing (ADR 0029): an open Map being edited, as a Session with its
  History, Selection, active Group and Map file, and every operation on it that StarScript
  Desktop, the StarScript CLI and the StarScript MCP server share. Code that needs a window,
  egui, wgpu or the renderer stays in the app or in `crates/render`.
- It depends on `starscript-core` and never on `starscript-render`, `starscript-fonts`, egui,
  eframe or wgpu. `scripts/check-core-deps.sh` enforces it. Tests may use `starscript-render`
  as a dev-dependency, to export a PNG as the CLI would (`tests/it/headless.rs`), but never egui,
  eframe or `starscript-desktop`; the same script checks that too.
- What belongs to the Map itself (model, Commands and Ops, geometry, file format) stays in
  `crates/core`. State about editing, such as the Selection, unsaved changes or the clipboard
  payload, goes here.
- Edits go through Commands run by the Session's History, never by mutating the Map.
- Every change comes with tests. Tests through the public API go in `tests/`. They are the
  calls a CLI or MCP server would make.
- Keep the `mod` and `pub use` lists in `src/lib.rs` one item per line and sorted. A PR that adds a
  module edits both, so parallel PRs then merge as a plain union.
- `crates/session` warns on `missing_docs`: every public item gets a one-line `///` comment.
