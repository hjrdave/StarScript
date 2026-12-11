# StarScript

StarScript: an app for drawing fantasy maps, written in Rust. This repo holds StarScript Desktop
(the native app) and, later, the StarScript CLI, MCP server and docs site. Start with `CONTEXT.md`.

This file is the source of truth for every coding agent working in this repo. Agent-specific
setup lives in that agent's own file (`CLAUDE.md` for Claude Code).

## Where a change goes

| Change | Crate |
| --- | --- |
| Map model, Commands/Ops, geometry, file format (SQLite, ADR 0005) | `crates/core` (`starscript-core`) |
| wgpu drawing, golden-image tests, render benches | `crates/render` |
| Bundled fonts (ADR 0006) | `crates/fonts` |
| egui UI, tools, panels, packaging, app-level tests | `apps/desktop` (`starscript-desktop`) |

- `crates/core` must never depend on egui or wgpu (ADR 0001). `scripts/check-core-deps.sh` enforces it.
- `apps/cli`, `apps/mcp` and `apps/docs` are placeholders (README only), not workspace members.
- Built-in Asset packs live in `assets/`. Packaging notes are in `docs/packaging.md`.

### Inside `apps/desktop/src`

Modules are grouped by feature. `lib.rs` declares the groups and re-exports each module at the
crate root (`pub use chrome::theme;`), so `crate::theme` and `starscript_desktop::theme` stay the same
wherever the file lives. A new module goes in its group's `mod.rs` and gets a re-export in `lib.rs`.

- `app/`: `DesktopApp`, the eframe app that ties the groups together
- `workspace/`: Map documents and app state: `document`, `editor`, `shell`, `home`, `tools`,
  `clipboard`, `credits`, `recent`, `folders`, `file_actions`, `update`
- `canvas/`: the Map view: `canvas_view`, `canvas_controls`, `canvas_resize`, `overlay`, `handles`,
  `zoom`, `tessellation`, `frame_time`
- `panels/`: side panels: `layer_tree`, `properties`, `prop_widgets`, `asset_browser`, `label_styles`
- `chrome/`: window chrome: `menu`, `native_menu`, `tab`, `tab_strip`, `tool_dock`,
  `tool_section`, `toast`, `theme`, `icons`
- `dialogs/`: `dialog`, `native_dialog`, `paste_dialog`, `new_map`, `recovery`
- `export/`: `export_dialog`, `export_region`, `export_run`
- `packs/`: `pack_install`, `pack_page`

## Claiming an issue

GitHub Issues are the work queue. Several local agent sessions and the cloud bot
(`claude-implement.yml`, fed by `agent-dispatcher.yml`) take issues from it, so every agent
follows these rules.

### States

| Label | Meaning | Set by |
| --- | --- | --- |
| `ready-for-agent` | Queued: specified well enough to implement, nobody on it | the owner |
| `agent:claude` | Reserved for the cloud bot. Adding it by hand starts Claude Implement at once | dispatcher, owner |
| `agent:in-progress` | Claimed: an agent is working on it | the claiming agent |
| `agent:pr-open` | The agent's PR is open, waiting on review and merge | the claiming agent |
| `needs-info` | Questions asked on the issue; waiting on the author | any agent |
| `ready-for-human` | Not suitable for an agent, or an agent gave up | any agent, dispatcher |

`ready-for-agent` → `agent:in-progress` → `agent:pr-open` → closed by the PR. To put an issue
back in the queue after `needs-info` or `ready-for-human`, remove that label, unassign it and add
`ready-for-agent`. `claude-skip` keeps the bot off an issue; `needs-human` is the PR-level stop
label used by the review workflows.

### Priority

The owner sets these to order the queue. They don't change an issue's state.

| Label | Meaning |
| --- | --- |
| `blocker` | Blocks other work; the dispatcher takes it first |
| `priority:high` | Taken first, with `blocker` |
| `priority:low` | Taken last, with `post-v1` |
| `post-v1` | Not needed for v1; taken last |

### Rules

1. **One owner per issue.** Never start work on an issue that has an assignee, or any of
   `agent:in-progress`, `agent:pr-open` or `agent:claude`. Leave it alone.
2. **Claim before any work:** `scripts/claim-issue.sh claim <n> "<session name>"`, or
   `scripts/claim-issue.sh next "<session name>"` to take the next queued issue (it prints the
   number). The script refuses a taken issue (assignee, state label, open PR or a
   `claude/issue-<n>` branch); otherwise it runs the claim
   `gh issue edit <n> --add-assignee @me --add-label agent:in-progress --remove-label ready-for-agent`,
   comments "Claimed by <session name>." and records the claim. Every session runs as the same
   GitHub user, so the comment says which one took it. An agent without the script checks the
   same things, then runs that `gh issue edit` itself.
3. **If the claim fails or the issue is already claimed, pick another issue.** Don't wait for it.
4. **Work only on your own branch** (a worktree, see below) and open a PR. Never push to
   `master`. The PR body starts with `Closes #<n>`.
5. **When the PR is open:** `scripts/claim-issue.sh done <n> <pr>`. It swaps
   `agent:in-progress` for `agent:pr-open` and comments a link to the PR.
6. **Giving it up:** `scripts/claim-issue.sh release <n> "<why>"`. It unassigns, removes
   `agent:in-progress` and puts the issue back in the queue if it came from there. If the issue
   can't be done by an agent, label it `needs-info` (with questions) or `ready-for-human` instead.
7. **Stay busy.** When you finish a task, run `scripts/claim-issue.sh next "<session name>"` at
   once and start on what it gives you. Stop only when it says the queue is empty (exit 3).

The script records each claim, with the session's id and process, in the git common dir, which
every worktree shares. `scripts/claim-issue.sh sweep` releases the claims of sessions that have
exited. A released issue may still have an open PR, and the release comment lists it.

### The cloud bot

Every 20 minutes `agent-dispatcher.yml` takes the oldest free `ready-for-agent` issue
(`blocker` / `priority:high` first, `post-v1` / `priority:low` last), adds `agent:claude` and
starts Claude Implement for it, unless `AGENT_MAX_ACTIVE` runs (repo variable, default 1) are
already going. Claude Implement only takes issues authored by `ISSUE_OWNER`. It assigns the
repo owner (a GitHub App can't be an assignee), adds `agent:in-progress`, comments
"Claimed by claude[bot]", works on `claude/issue-<n>`, and at the end sets `agent:pr-open`,
`needs-info` or `ready-for-human`. Every agent workflow shares the concurrency group
`agent-<issue or PR number>`, so only one bot run touches an issue or PR at a time.

## Workflow

Process skills come from the `mattpocock-skills` plugin, which `.claude/settings.json` enables.
To work an issue:

1. Claim it and make a worktree (above and below).
2. `/implement <n>`: it reads the issue, works test-first with `tdd`, commits, then runs
   `code-review` and commits the fixes.
3. Run the checks in "Before you call work done", open the PR, then `scripts/claim-issue.sh done`.

When an issue needs to know how a reference app (usually Wonderdraft) does something, the
discoverer agent finds out: `agents/discoverer.md` is the tool-neutral role, and
`.claude/agents/discoverer.md` wraps it for Claude Code.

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

Never work in the main checkout: another session may be using it. The cloud bot always works on
its own `claude/issue-<n>` branch.

## Merging

`master` is protected by the "Require CI on master" ruleset. With several agent PRs open at
once, each merge can leave the others stale; a merge queue on `master` (Settings → Rules) would
rebase and re-test them in order instead of making each agent catch up by hand.

## Before you call work done

While you work, run `scripts/check-fast.sh`. It runs `cargo fmt`, then clippy and the tests for
only the crates your branch changed and the crates that depend on them, and prints only failures.
Use `--all` for every crate.

Once, before the PR, run the full checks in this order:

```
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -D warnings
./scripts/check-core-deps.sh
./scripts/check-command-rule.sh
cargo test --workspace --locked
```

CI (`.github/workflows/ci.yml`) runs the same checks. Do not edit `.github/`.

- Golden images are `crates/render/tests/golden/*.png`. They are compared only on a software GPU (lavapipe, WARP); with a hardware adapter only, the tests are smoke tests. Rewrite them with `STARSCRIPT_GOLDEN_UPDATE=1 cargo test -p starscript-render --test golden`. Update them only for an intended visual change, and look at the changed PNGs first.
- Golden images depend on the Mesa version (`crates/render/tests/golden/README.md`). On a mismatch, check the version before suspecting the change, and don't rewrite goldens for a different Mesa.
- `insta` snapshots are in `crates/core/tests/it/snapshots/`. After an intended change, run `cargo insta review` (needs `cargo-insta`), or run the tests with `INSTA_UPDATE=always` and check the `.snap` diff.
- Benches and the frame-time check read `STARSCRIPT_BENCH_*` env vars; see `crates/*/benches/` and `apps/desktop/tests/frame_time.rs`.

### Without a GPU

On a machine with no GPU and no software Vulkan driver (lavapipe, `mesa-vulkan-drivers`), the
tests in `crates/render` that need an adapter return early and pass without checking anything:
`crates/render/tests/golden.rs` (it prints `skipping render test`), `it/tiled_export.rs`,
`it/membership.rs` and others. `apps/desktop/tests/frame_time.rs` prints `skipping:` and passes.
To be sure golden images were compared, run
`STARSCRIPT_REQUIRE_SOFTWARE_GPU=1 cargo test -p starscript-render --test golden`, which fails instead of
skipping. macOS packaging and anything that opens a window can't be checked there either.

Say which of these a change touches, so they get checked on a machine with a GPU.

## Code navigation

`rust-analyzer` is in `rust-toolchain.toml`, so rustup installs it with the toolchain. Prefer its
go-to-definition, find-references and diagnostics over text search for Rust symbols. It needs a
few GB of memory and about 15 to 60 seconds to index this workspace.

## Language and design

- Use the terms in `CONTEXT.md` (Map, Object, Layer, Landmass, Stamp...) in code, docs, UI text and commit messages. Do not use the `_Avoid_` alternatives listed there.
- Read the relevant entry in `docs/adr/` before changing architecture. Find it in the index, `docs/adr/README.md`. Record a new architectural decision as a new ADR instead of quietly departing from an old one.
- A new preset row follows `docs/design/presets.md` and uses its shared widgets in `prop_widgets` (`preset_pencil`, `customize_row`, `section_heading`).
- UI work follows the design standard, `docs/design/design-system.md`: an index of topic files in `docs/design/system/`. Read the index, then the topic files your change touches, and build with the tokens and shared widgets they name. When an issue settles a new UI rule, add it, with the issue number, to the topic file that covers it (a color or spacing token in `foundations.md`, the Panel spec in `layout.md`, a widget in `components.md`, UI text in `copy.md`...).

## Rules

- Edits to a Map go through a `Command`, which compiles to `Op`s (ADR 0004). Never mutate a Map directly from UI or render code. `Map::apply`, `execute` and `revert` exist only with core's `test-support` feature, which tests and benches enable; production code edits through `History`. `scripts/check-command-rule.sh` builds without the feature to prove it.
- Every change to `crates/core` comes with tests.
- Avoid `unwrap()` and `expect()` outside tests; return or handle the error.
- Keep changes focused: no unrelated refactors or dependency changes.
- Match the surrounding code's style, naming and comment density.

## Lint policy

`[workspace.lints.clippy]` in `Cargo.toml` warns on `unwrap_used`, `expect_used`, `too_many_lines` and `cognitive_complexity`, and `[workspace.lints.rust]` on `unreachable_pub`; CI's `-D warnings` makes them errors. Thresholds and the test exemptions are in `clippy.toml`. `apps/desktop` has its own lint table (it needs `unsafe_code = "deny"`), so keep it in step with the workspace one.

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
- **Dependency direction:** `apps/desktop` → `render` → `core` (and `fonts`). Never the reverse. `core` never depends on egui or wgpu (ADR 0001).
- **Naming:** follow the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/naming.html) (`as_`/`to_`/`into_` conversions, no `get_` prefix on plain getters), and use the domain terms in `CONTEXT.md`.

For anything not covered, see the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/) and matklad's [Large Rust Workspaces](https://matklad.github.io/2021/08/22/large-rust-workspaces.html).
