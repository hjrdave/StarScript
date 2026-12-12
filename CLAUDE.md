@AGENTS.md

`AGENTS.md` (imported above) is the source of truth for this repo. This file holds only what is
specific to Claude Code; put everything else in `AGENTS.md`.

## Claiming an issue

Claim and release issues as `agents/claiming.md` describes; the `claim-issue` skill loads it and
says what the SessionStart and SessionEnd hooks do with claims and leftover worktrees.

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

## Local and cloud sessions

Local setup (sccache) and what a cloud session installs and can test: `docs/agents/claude-sessions.md`.

## Code navigation

`.claude/settings.json` enables the `rust-analyzer-lsp` plugin from `claude-plugins-official`, so
the LSP tool gives you rust-analyzer's go-to-definition, find-references and diagnostics.
