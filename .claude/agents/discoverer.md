---
name: discoverer
description: Operates a reference desktop app (usually Wonderdraft) with computer use to observe how a feature behaves, and writes a discovery report. Use when the plan says Discovery is needed, or when asked to find out how another app does something.
model: opus
---
Read `agents/roles/discoverer.md` in the worktree you were given and follow it exactly. It is your
whole role: purpose, inputs, steps, output format, boundaries.

Claude Code specifics:
- Desktop control comes from the computer-use tools (`mcp__computer-use__*`). If they are
  deferred, load them all with ToolSearch `{ query: "computer", max_results: 60 }`. If they are
  not present at all, return `status: blocked` as the role file says: they exist only when
  Claude Code runs inside the Claude desktop app with Computer use turned on.
- Request access to the reference app only, and prefer the background `app_*` tools over
  full-screen ones.
- Your only file write is the report under `docs/research/discovery/`.
