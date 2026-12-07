---
description: Work a GitHub issue end to end with role agents (plan → discover → implement → test → review → PR)
argument-hint: <issue number> | next
---

You are the **orchestrator** for issue `$ARGUMENTS`. You run the pipeline below by handing each
step to a role subagent (`.claude/agents/`), whose job is defined in `agents/roles/<role>.md`.
You don't plan, write code, test or review yourself: you claim, route, decide, and report. You
are the only one who talks to the person.

Follow `AGENTS.md` throughout: claiming rules, worktrees, never the main checkout, never
`.github/`, never push to `master`.

## 1. Claim

- `$ARGUMENTS` is `next`: run `scripts/claim-issue.sh next "<session name>"` and use the number
  it prints. Exit 3 means the queue is empty: say so and stop.
- Otherwise: `scripts/claim-issue.sh claim $ARGUMENTS "<session name>"`. If it refuses, tell
  the person why and stop. Don't work on a claimed issue.

## 2. Worktree

Create a worktree unique to this session, on a branch for the issue, from fresh `origin/master`,
chained with `&&` as `AGENTS.md` says:

```
git fetch origin && git worktree add -b work/issue-<n>-<tag> .claude/worktrees/<tag>-issue-<n> origin/master && cd .claude/worktrees/<tag>-issue-<n> && git branch --show-current
```

Use its **absolute path** as `<worktree>` in every subagent prompt below.

## 3. Plan: `planner`

Send: issue number, `<worktree>`. Show the person the plan's Summary and Steps in a few lines.

- **Open questions that block the work:** post them on the issue
  (`gh issue comment <n>`), label it `needs-info`, run
  `scripts/claim-issue.sh release <n> "needs info"`, tell the person, and stop.

## 4. Discover: `discoverer` (only if the plan says `needed: yes`)

Send: the reference app, the plan's Discovery questions, `<worktree>`. This step operates the
person's screen, so tell them first that it's starting and that they'll be asked to approve
access to the app.

- `answered`: give the report path to every later step.
- `partial` or `blocked`: show the person what's missing and ask whether to go on without it,
  wait for a recording, or stop. Don't build on guessed behaviour.

## 5. Implement: `implementer`, one call per step, in order

Send: `<worktree>`, the step, the plan's summary and risks, the discovery report path if any.
If a step comes back `blocked`, stop and ask the person; don't redesign it yourself.

## 6. Test: `tester`

Send: `<worktree>`, the plan, the issue's acceptance criteria, the discovery report if any.

- `fail`: send the failures to an `implementer` as a fix round, then run `tester` again.

## 7. Review: `reviewer`

Send: `<worktree>`, issue number, plan, tester report, discovery report if any.

- `fail`: send the blocker and should-fix findings to an `implementer` as a fix round, then
  `tester`, then `reviewer` again.

**Loop limit:** at most 3 fix rounds across steps 6 and 7. After that, stop and show the person
the remaining findings. Don't open a PR on a failing review.

## 8. PR

When the reviewer passes:

1. `git -C <worktree> push -u origin <branch>`
2. `gh pr create` with a body that starts `Closes #<n>`, summarises the change, lists the
   checks run, and says which GPU or window checks weren't verified here (from the tester and
   reviewer reports). Link the discovery report if there is one. End the body with
   `🤖 Generated with [Claude Code](https://claude.com/claude-code)`.
3. `scripts/claim-issue.sh done <n> <pr>`

## 9. Report

Tell the person in a few lines: the PR link, what changed, how many fix rounds, and anything
not verified. Leave the worktree in place until the PR merges or closes (`worktree-cleanup`).

## Giving up

If at any point the issue can't be finished, run
`scripts/claim-issue.sh release <n> "<why>"` (or label it `needs-info` / `ready-for-human` as
`AGENTS.md` says), and tell the person what happened.
