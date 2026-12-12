# Claiming an issue

The issue queue and worktree procedure for every coding agent in this repo, moved out of
`AGENTS.md` (#1029) so sessions that only implement don't load it. `AGENTS.md` keeps a short
summary and the safety rules; this file has the full text. In Claude Code, the `claim-issue`
skill (`.claude/skills/claim-issue/`) points here.

GitHub Issues are the work queue. Several local agent sessions and the cloud bot
(`claude-implement.yml`, fed by `agent-dispatcher.yml`) take issues from it, so every agent
follows these rules.

## States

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
`ready-for-agent`. `claude-skip` keeps the bot off an issue. `needs-human` is never put on an
issue: it is the pull-request label the review workflows add when they stop
(`docs/agents/triage-labels.md`).

## Priority

The owner sets these to order the queue. They don't change an issue's state.

| Label | Meaning |
| --- | --- |
| `blocker` | Blocks other work; the dispatcher takes it first |
| `priority:high` | Taken first, with `blocker` |
| `priority:low` | Taken last, with `post-v1` |
| `post-v1` | Not needed for v1; taken last |

## Rules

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
   When the owner asks you to pair on a `ready-for-human` or `claude-skip` issue, the script
   refuses it: claim it by hand as an agent without the script does, including
   `gh pr list --search <n>` for a PR already on it, so no second session builds it in parallel.
3. **If the claim fails or the issue is already claimed, pick another issue.** Don't wait for it.
4. **Work only on your own branch** (a worktree, see below) and open a PR. Never push to
   `master`. The PR body starts with `Closes #<n>`.
5. **When the PR is open:** `scripts/claim-issue.sh done <n> <pr>`. It swaps
   `agent:in-progress` for `agent:pr-open` and comments a link to the PR. It warns if the PR body
   has no "Agent run" section (`AGENTS.md`, "Workflow"); add one and edit the PR.
6. **Giving it up:** `scripts/claim-issue.sh release <n> "<why>"`. It unassigns, removes
   `agent:in-progress` and puts the issue back in the queue if it came from there. If the issue
   can't be done by an agent, label it `needs-info` (with questions) or `ready-for-human` instead.
7. **Stay busy.** When you finish a task, run `scripts/claim-issue.sh next "<session name>"` at
   once and start on what it gives you. Stop only when it says the queue is empty (exit 3).

The script records each claim, with the session's id and process, in the git common dir, which
every worktree shares. `scripts/claim-issue.sh sweep` releases the claims of sessions that have
exited. A released issue may still have an open PR, and the release comment lists it.

## The cloud bot

Every 20 minutes `agent-dispatcher.yml` takes the oldest free `ready-for-agent` issue
(`blocker` / `priority:high` first, `post-v1` / `priority:low` last), adds `agent:claude` and
starts Claude Implement for it, unless `AGENT_MAX_ACTIVE` runs (repo variable, default 1) are
already going. Claude Implement only takes issues authored by `ISSUE_OWNER`. It assigns the
repo owner (a GitHub App can't be an assignee), adds `agent:in-progress`, comments
"Claimed by claude[bot]", works on `claude/issue-<n>` following `AGENTS.md`, "Workflow"
(steps 2 and 3), and at the end sets `agent:pr-open`, `needs-info` or `ready-for-human`. Every agent workflow shares the concurrency group
`agent-<issue or PR number>`, so only one bot run touches an issue or PR at a time.

## Worktrees

Several sessions put worktrees in `.claude/worktrees/` at once, so a plain name like `adr-0021`
may already be taken. Give each worktree a name unique to your session (prefix it with a session
tag). Chain the `git worktree add`, the `cd` into it and the git commands that follow with `&&`,
and check the current branch before you commit: if `git worktree add` fails, a `;`-chained
command carries on in the main checkout and commits on `master`.

As soon as your PR merges or closes, remove its worktree, its local branch and its remote branch
(`git worktree remove <path>`, then `git branch -D <branch>`, then
`git push origin --delete <branch>`), before you start the next issue. Confirm with
`gh pr view <n> --json state` first: a PR someone calls merged may still be blocked. Merging
usually deletes the remote branch already, so "remote ref does not exist" is fine; a closed PR's
branch is never deleted for you. If you abandon work without opening a PR, delete the remote
branch you pushed.
Never push a branch that has no PR and isn't meant to get one: screenshots go on the `assets`
branch (`docs/agents/issue-tracker.md`).

Before deleting a remote branch, check that no open PR uses it as its base
(`gh pr list --state open --base <branch>`): deleting it closes those PRs.

`scripts/prune-branches.sh` lists, and with `--delete` deletes, every remote branch whose PR
merged or closed. It skips `master`, `assets`, open PRs and the branches they are based on, and
only lists branches with no PR. Run it to catch what agents missed.
Each worktree's `target/` grows to about 12 GB, and many sessions share this machine, so
leftover worktrees fill the disk and every command fails with ENOSPC. Remove only worktrees your
own session created, and ask before deleting one that has uncommitted changes.

Never work in the main checkout: another session may be using it. The cloud bot always works on
its own `claude/issue-<n>` branch.

## In Claude Code

Claude Code's hooks clean up claims for you: when a local session quits, the SessionEnd hook
releases its claims, and when a session starts, the SessionStart hook releases the claims of
sessions that crashed or were killed. So an assignee with `agent:in-progress` means a session is
still on the issue. Run `scripts/claim-issue.sh done` once your PR is open, so quitting the
session doesn't release an issue whose PR is waiting.

The SessionStart hook also lists worktrees in `.claude/worktrees/` whose PR has merged or closed,
with their size. It never removes them: remove one with the worktree-cleanup skill only if your
session made it.

In a local session, install [sccache](https://github.com/mozilla/sccache) (`brew install sccache`).
Each worktree has its own `target/`, so without it every new worktree compiles all dependencies
from scratch. When `sccache` is on the `PATH`, `.claude/hooks/session-start.sh` sets
`RUSTC_WRAPPER=sccache` for the session's commands, so worktrees share compiled dependencies.
`sccache --show-stats` shows the hits. Without sccache nothing changes.

## Merging

`master` is protected by the "Require CI on master" ruleset. With several agent PRs open at
once, each merge can leave the others stale; a merge queue on `master` (Settings → Rules) would
rebase and re-test them in order instead of making each agent catch up by hand.

A branch built on another agent's PR needs care once that PR is squash-merged. A plain
`git rebase origin/master` replays the parent's commits, which `master` now holds as one new
commit. Rebase only your own commits: `git rebase --onto origin/master <old parent tip>`, where
`<old parent tip>` is the last commit of the parent branch your work started from.
If you already pushed the stacked branch, merge instead. First merge the parent's final head
into your branch if it isn't there yet. Then, when `git diff --quiet origin/master <parent head>`
holds (master's tree matches that final head), `git merge -s ours origin/master` keeps your tree,
where a plain merge reports false conflicts in every file the parent touched.

## Owner: the learnings log

Claude Code sessions note what tripped them up in `claude-learnings.md` in the git common dir
(`git rev-parse --git-common-dir`; see `CLAUDE.md`, "Learnings log"). Review it weekly: move each
recurring entry into the `AGENTS.md` it names (root, `crates/core`, `crates/render` or
`apps/desktop`), then delete the entries you've handled.
