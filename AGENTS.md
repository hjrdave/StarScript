# StarScript Map Maker

Native desktop app for drawing fantasy maps, written in Rust. Start with `CONTEXT.md`.

This file is the source of truth for every coding agent working in this repo. Agent-specific
setup lives in that agent's own file (`CLAUDE.md` for Claude Code).

## Where a change goes

| Change | Crate |
| --- | --- |
| Map model, Commands/Ops, geometry, file format (SQLite, ADR 0005) | `crates/core` (`ssmap-core`) |
| wgpu drawing, golden-image tests, render benches | `crates/render` |
| Bundled fonts (ADR 0006) | `crates/fonts` |
| egui UI, tools, panels, packaging, app-level tests | `apps/starscript` |

- `crates/core` must never depend on egui or wgpu (ADR 0001). `scripts/check-core-deps.sh` enforces it.
- `apps/cli` and `apps/website` are placeholders (README only), not workspace members.
- Built-in Asset packs live in `assets/`. Packaging notes are in `docs/packaging.md`.

### Inside `apps/starscript/src`

Modules are grouped by feature. `lib.rs` declares the groups and re-exports each module at the
crate root (`pub use chrome::theme;`), so `crate::theme` and `ssmap_app::theme` stay the same
wherever the file lives. A new module goes in its group's `mod.rs` and gets a re-export in `lib.rs`.

- `app/`: `MapMakerApp`, the eframe app that ties the groups together
- `workspace/`: Map documents and app state: `document`, `editor`, `shell`, `home`, `tools`,
  `clipboard`, `credits`, `recent`, `file_actions`, `update`
- `canvas/`: the Map view: `canvas_view`, `canvas_controls`, `canvas_resize`, `overlay`, `handles`,
  `zoom`, `tessellation`, `frame_time`
- `panels/`: side panels: `layer_tree`, `properties`, `prop_widgets`, `asset_browser`, `label_styles`
- `chrome/`: window chrome: `menu`, `native_menu`, `tab`, `tab_strip`, `tool_dock`,
  `tool_section`, `toast`, `theme`, `icons`
- `dialogs/`: `dialog`, `native_dialog`, `paste_dialog`, `new_map`, `recovery`
- `export/`: `export_dialog`, `export_region`, `export_run`
- `packs/`: `pack_install`, `pack_page`

## Claiming an issue

Several agent sessions and the cloud bot (`claude-implement.yml`) take issues from the same list.
An issue with an assignee is taken: leave it alone.

1. **Claim it before any work:** `scripts/claim-issue.sh claim <n> "<session name>"`. It refuses an issue that has an assignee, an open PR or a `claude/issue-<n>` branch. Otherwise it assigns @me and comments "Claimed by <session name>." Every session runs as the same GitHub user, so the comment says which one took it.
2. **Giving it up:** `scripts/claim-issue.sh release <n> "<why>"`.

The script records each claim, with the session's id and process, in the git common dir, which
every worktree shares. `scripts/claim-issue.sh sweep` releases the claims of sessions that have
exited. A released issue may still have an open PR, and the release comment lists it.

The bot assigns the repo owner and comments "Claimed by claude[bot]" when it starts an issue.

## Worktrees

Several sessions put worktrees in `.claude/worktrees/` at once, so a plain name like `adr-0021`
may already be taken. Give each worktree a name unique to your session (prefix it with a session
tag). Chain the `git worktree add`, the `cd` into it and the git commands that follow with `&&`,
and check the current branch before you commit: if `git worktree add` fails, a `;`-chained
command carries on in the main checkout and commits on `master`.

As soon as your PR merges or closes, remove its worktree and its local branch
(`git worktree remove <path>`, then `git branch -D <branch>`), before you start the next issue.
Each worktree's `target/` grows to about 12 GB, and many sessions share this machine, so
leftover worktrees fill the disk and every command fails with ENOSPC. Remove only worktrees your
own session created, and ask before deleting one that has uncommitted changes.

## Before you call work done

Run, in this order:

```
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -D warnings
./scripts/check-core-deps.sh
./scripts/check-command-rule.sh
cargo test --workspace --locked
```

CI (`.github/workflows/ci.yml`) runs the same checks. Do not edit `.github/`.

- Golden images are `crates/render/tests/golden/*.png`. They are compared only on a software GPU (lavapipe, WARP); with a hardware adapter only, the tests are smoke tests. Rewrite them with `SSMAP_GOLDEN_UPDATE=1 cargo test -p ssmap-render --test golden`. Update them only for an intended visual change, and look at the changed PNGs first.
- Golden images depend on the Mesa version (`crates/render/tests/golden/README.md`). On a mismatch, check the version before suspecting the change, and don't rewrite goldens for a different Mesa.
- `insta` snapshots are in `crates/core/tests/snapshots/`. After an intended change, run `cargo insta review` (needs `cargo-insta`), or run the tests with `INSTA_UPDATE=always` and check the `.snap` diff.
- Benches and the frame-time check read `SSMAP_BENCH_*` env vars; see `crates/*/benches/` and `apps/starscript/tests/frame_time.rs`.

### Without a GPU

On a machine with no GPU and no software Vulkan driver (lavapipe, `mesa-vulkan-drivers`), the
tests in `crates/render` that need an adapter return early and pass without checking anything:
`crates/render/tests/golden.rs` (it prints `skipping render test`), `tiled_export.rs`,
`membership.rs` and others. `apps/starscript/tests/frame_time.rs` prints `skipping:` and passes.
To be sure golden images were compared, run
`SSMAP_REQUIRE_SOFTWARE_GPU=1 cargo test -p ssmap-render --test golden`, which fails instead of
skipping. macOS packaging and anything that opens a window can't be checked there either.

Say which of these a change touches, so they get checked on a machine with a GPU.

## Code navigation

`rust-analyzer` is in `rust-toolchain.toml`, so rustup installs it with the toolchain. Prefer its
go-to-definition, find-references and diagnostics over text search for Rust symbols. It needs a
few GB of memory and about 15 to 60 seconds to index this workspace.

## Language and design

- Use the terms in `CONTEXT.md` (Map, Object, Layer, Landmass, Stamp...) in code, docs, UI text and commit messages. Do not use the `_Avoid_` alternatives listed there.
- Read the relevant entry in `docs/adr/` before changing architecture. Record a new architectural decision as a new ADR instead of quietly departing from an old one.

## Rules

- Edits to a Map go through a `Command`, which compiles to `Op`s (ADR 0004). Never mutate a Map directly from UI or render code. `Map::apply`, `execute` and `revert` exist only with core's `test-support` feature, which tests and benches enable; production code edits through `History`. `scripts/check-command-rule.sh` builds without the feature to prove it.
- Every change to `crates/core` comes with tests.
- Avoid `unwrap()` and `expect()` outside tests; return or handle the error.
- Keep changes focused: no unrelated refactors or dependency changes.
- Match the surrounding code's style, naming and comment density.

## Lint policy

`[workspace.lints.clippy]` in `Cargo.toml` warns on `unwrap_used`, `expect_used`, `too_many_lines` and `cognitive_complexity`, and `[workspace.lints.rust]` on `unreachable_pub`; CI's `-D warnings` makes them errors. Thresholds and the test exemptions are in `clippy.toml`. `apps/starscript` has its own lint table (it needs `unsafe_code = "deny"`), so keep it in step with the workspace one.

- Source files have no blanket allows. A function that must `expect` carries `#[allow(clippy::expect_used, reason = "...")]` saying why it can't fail; don't add one to new code if a `Result` or `Option` will do. Lock guards recover from poisoning with `unwrap_or_else(PoisonError::into_inner)`.
- A `pub` item that no other crate uses is `pub(crate)`; `unreachable_pub` flags the rest.
- `crates/core` also warns on `missing_docs`: every public item gets a one-line `///` comment.
- Integration tests and benches may panic, so their files allow the two lints at the top.

## Conventions

These apply to new and touched code. Do not rewrite existing code only to fit them.

- **Modules:** a module with submodules is `foo/mod.rs`, never `foo.rs` next to `foo/`. A module without submodules is a single `foo.rs`.
- **Visibility:** private by default, then `pub(crate)`. Use `pub` only when another crate needs it.
- **Errors:** library crates (`core`, `render`, `fonts`) return `thiserror` error types. No `unwrap()`/`expect()` outside tests unless a comment explains why it can't fail.
- **Tests:** unit tests go in `#[cfg(test)] mod tests` at the bottom of the file. Tests through the public API go in the crate's `tests/` folder.
- **Dependency direction:** `apps/starscript` → `render` → `core` (and `fonts`). Never the reverse. `core` never depends on egui or wgpu (ADR 0001).
- **Naming:** follow the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/naming.html) (`as_`/`to_`/`into_` conversions, no `get_` prefix on plain getters), and use the domain terms in `CONTEXT.md`.

For anything not covered, see the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/) and matklad's [Large Rust Workspaces](https://matklad.github.io/2021/08/22/large-rust-workspaces.html).
