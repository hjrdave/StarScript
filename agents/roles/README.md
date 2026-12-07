# Agent roles

Tool-neutral role definitions for agents working on StarScript issues. Any coding agent (Claude,
Grok, Codex...) can follow them: they are plain instructions with no tool-specific syntax.
`AGENTS.md` is the shared project context every role reads first; these files add only what is
specific to the role.

| Role | Job | Edits code? |
| --- | --- | --- |
| [planner](planner.md) | Turns an issue into a step-by-step plan, and flags when Discovery is needed | No |
| [discoverer](discoverer.md) | Drives a reference app (e.g. Wonderdraft) to find out how a feature behaves | No |
| [implementer](implementer.md) | Carries out one step of the plan | Yes |
| [tester](tester.md) | Writes and runs tests for the change, runs the pre-done checks | Tests only |
| [reviewer](reviewer.md) | Checks the diff against the issue and `AGENTS.md`, gives a verdict | No |

## How they fit together

One orchestrator (a single agent session per issue) runs the pipeline and is the only one that
talks to the person:

```
claim issue → worktree → planner → [discoverer, if the plan asks] → implementer (per step)
  → tester → reviewer → (fail: implementer fixes, reviewer again) → PR → claim-issue.sh done
```

Each role gets only the inputs its file lists, does its one job, and hands back the output its
file describes. Roles never hand work to each other directly; everything goes through the
orchestrator.

## Adapters

Each agent tool wraps these files in its own format and sets what the role may touch:

- Claude Code: `.claude/agents/<role>.md`, started by `/work-issue <n>`
  (`.claude/commands/work-issue.md`).
- Other tools: point them at the role file and pass the inputs it lists.

Change a role here, not in an adapter.
