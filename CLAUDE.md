@AGENTS.md

`AGENTS.md` (imported above) is the source of truth for this repo. This file holds only what is
specific to Claude Code; put everything else in `AGENTS.md`.

## Claiming an issue

Claim and release issues as `agents/claiming.md` describes; the `claim-issue` skill loads it. Claude Code's hooks clean up claims for you:
when a local session quits, the SessionEnd hook releases its claims, and when a session starts,
the SessionStart hook releases the claims of sessions that crashed or were killed. So an assignee
with `agent:in-progress` means a session is still on the issue. Run `scripts/claim-issue.sh done`
once your PR is open, so quitting the session doesn't release an issue whose PR is waiting.

The SessionStart hook also lists worktrees in `.claude/worktrees/` whose PR has merged or closed,
with their size. It never removes them: remove one with the worktree-cleanup skill only if your
session made it.

## Worktree commands

The Bash tool's working directory can reset to the main checkout between calls, so a relative
command meant for your worktree runs on `master`. Start each worktree command with
`cd <worktree> &&`.

## Learnings log

When a local session that edited files stops, the Stop hook (`.claude/hooks/learnings.sh`) asks
it once per branch whether it had to discover something an `AGENTS.md` should have said. Answer
with the command it gives: a one- or two-sentence note naming the file the rule belongs in, or
`add none`. Notes go to `claude-learnings.md` in the git common dir, which every worktree shares.
The SubagentStop hook asks a sub-agent the same question when it edited files in this repo.

## In a local session

Install [sccache](https://github.com/mozilla/sccache) (`brew install sccache`). Each worktree has
its own `target/`, so without it every new worktree compiles all dependencies from scratch. When
`sccache` is on the `PATH`, `.claude/hooks/session-start.sh` sets `RUSTC_WRAPPER=sccache` for the
session's commands, so worktrees share compiled dependencies. `sccache --show-stats` shows the
hits. Without sccache nothing changes.

## In a cloud session

`.claude/hooks/session-start.sh` installs the pinned toolchain and fetches crates. All six
commands in "Before you call work done" run there. The container has no GPU. The hook also tries
to install lavapipe (`mesa-vulkan-drivers`) and prints `lavapipe not installed (...)` if it can't.
Check with `dpkg -s mesa-vulkan-drivers`.

- If lavapipe is installed, the render tests run on it and the `golden` test binary compares golden images.
- If it is not, see "Without a GPU" in `crates/render/AGENTS.md`.

## Code navigation

`.claude/settings.json` enables the `rust-analyzer-lsp` plugin from `claude-plugins-official`, so
the LSP tool gives you rust-analyzer's go-to-definition, find-references and diagnostics.
