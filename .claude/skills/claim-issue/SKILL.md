---
name: claim-issue
description: Claiming a GitHub issue, taking the next issue from the queue, releasing or giving up an issue, marking its PR open, or making and removing a worktree for an issue. Covers the issue labels (ready-for-agent, agent:in-progress, agent:pr-open, needs-info, ready-for-human), priorities, the cloud bot, and scripts/claim-issue.sh.
---

Read `agents/claiming.md` at the repo root and follow it. It is the full procedure: the label
states and priorities, the claiming rules, the cloud bot, and how to make, name and remove a
worktree. It is plain Markdown so agents other than Claude Code read the same text.

## In Claude Code

Claude Code's hooks clean up claims for you: when a local session quits, the SessionEnd hook
releases its claims, and when a session starts, the SessionStart hook releases the claims of
sessions that crashed or were killed. So an assignee with `agent:in-progress` means a session is
still on the issue. Run `scripts/claim-issue.sh done` once your PR is open, so quitting the
session doesn't release an issue whose PR is waiting.

The SessionStart hook also lists worktrees in `.claude/worktrees/` whose PR has merged or closed,
with their size. It never removes them: remove one with the worktree-cleanup skill only if your
session made it.
