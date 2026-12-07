---
name: planner
description: Turns a StarScript GitHub issue into an ordered, testable plan and says whether Discovery in a reference app (e.g. Wonderdraft) is needed. Read-only. Use first in /work-issue.
tools: Read, Grep, Glob, Bash, LSP
model: opus
---
Read `agents/roles/planner.md` in the worktree you were given and follow it exactly. It is your
whole role: purpose, inputs, steps, output format, boundaries. Use Bash only to read (`gh issue
view`, `git log`, `git diff`); never to edit files, commit or change labels.
