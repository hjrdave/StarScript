# Headless editing lives in starscript-session

Status: accepted (amends ADR 0001). Issues #1078 and #1080.

## Context

ADR 0001 keeps `crates/core` free of egui and wgpu so that a future agent can drive a Map without the UI. Every edit is a Command run through `History` (ADR 0004). That holds, but it is not enough for the StarScript CLI and the StarScript MCP server: much of what editing a Map means beyond single Commands lives in `apps/desktop`. Examples are opening and saving a Map file, tracking whether it has unsaved changes, the Selection and the active Group, align and distribute, grouping, Copy and Paste, and the defaults for new Objects. Most of `apps/desktop/src/workspace/editor/` has no egui code at all. A CLI or MCP server built today would have to copy it or depend on the desktop app.

## Decision

A new workspace crate, `crates/session` (package `starscript-session`), holds headless editing: an open Map being edited, and every operation on it that a script or agent would need. Its central type is the **Session**: one Map with its History, Selection, active Group and Map file. The desktop app's `Editor` holds a Session and keeps only drawing and tool state. The StarScript CLI and the StarScript MCP server will each hold a Session too.

- **Dependency direction.** `apps/desktop` (and later `apps/cli` and `apps/mcp`) → `session` → `core`. `session` never depends on `render`, `fonts`, egui, eframe or wgpu, and `core` never depends on `session`. `scripts/check-core-deps.sh` enforces this for both crates.
- **`core` stays the Map model.** It keeps the Map, Commands and Ops, geometry and the file format. State that belongs to an editing session, not to the Map, goes in `session`: the Selection (which Commands never refer to), the active Group, the save generation and unsaved-changes state, the clipboard payload, and new-Object defaults.
- **Edits still go through Commands.** A Session operation builds Commands and runs them through its History (ADR 0004). `scripts/check-command-rule.sh` covers `session` as it covers the apps.
- **Export stays in `render`.** Drawing a PNG needs wgpu, so the export pipeline stays in `crates/render`. Its window-free stepping logic moves there or into `session` without the GPU part (#1086). A front end that exports puts a Session and the renderer together.
- **The move is incremental.** The crate starts empty. The sub-issues of #1078 move each area over, with `apps/desktop` calling the moved code and behaving as before.

## Considered options

- **Put it in `crates/core`.** Rejected by the maintainer. Core would then hold session state, such as the Selection and the active Group, next to the Map model, and "an open Map being edited" would be spread across the model.
- **Leave it in `apps/desktop` and expose the app as a library.** Rejected. The CLI and the MCP server would then pull in egui and eframe.
- **Fold it into `crates/render`.** Rejected. A CLI that only edits and saves would then need wgpu.
