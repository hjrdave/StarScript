---
name: claim-issue
description: Claiming a GitHub issue, taking the next issue from the queue, releasing or giving up an issue, marking its PR open, or making and removing a worktree for an issue. Covers the issue labels (ready-for-agent, agent:in-progress, agent:pr-open, needs-info, ready-for-human), priorities, the cloud bot, and scripts/claim-issue.sh.
---

Read `agents/claiming.md` at the repo root and follow it. It is the full procedure: the label
states and priorities, the claiming rules, the cloud bot, and how to make, name and remove a
worktree. It is plain Markdown so agents other than Claude Code read the same text.

Claude Code specifics are in that file's "In Claude Code" section: the SessionStart and SessionEnd
hooks release the claims of sessions that have ended, so run `scripts/claim-issue.sh done` as
soon as your PR is open.
