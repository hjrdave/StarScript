# Agent metrics

How to measure what an agent run on an issue costs, so changes to the agent setup (#1015) can be
checked against numbers instead of impressions. Review the setup every 3 to 6 months and after a
model release, starting from these numbers.

## Per run: the "Agent run" section

Every agent PR for an issue ends its body with an "Agent run" section (`AGENTS.md`, "Workflow").
`scripts/agent-run-stats.sh` writes it from the session's transcript:

```
scripts/agent-run-stats.sh <transcript.jsonl> [<since>] [<fix rounds>]
```

- **Transcript:** Claude Code keeps one JSONL file per session in
  `~/.claude/projects/<project path with / as ->/<session id>.jsonl` (under `$CLAUDE_CONFIG_DIR`
  if that is set). `ls -t` on the project folder lists the current session first.
- **Since:** when one session works several issues, pass the time of the issue's "Claimed by"
  comment (`gh issue view <n> --json comments`) to count only that issue's part.
- **Reviews:** counted, not typed: the `Skill` calls of `code-review` (any plugin prefix) since
  `<since>`. 0 means no review ran, and `scripts/claim-issue.sh done` warns about it. A
  `/code-review` the user types is not a `Skill` call, so it isn't counted.
- **Fix rounds:** the number of `mattpocock-skills:code-review` runs that ended in a fix commit
  (`AGENTS.md`, "Workflow", step 2). The transcript can't tell those commits from others, so the
  agent gives the number.

It counts turns (model responses), tool calls, subagent calls, reviews, wall time and the main
session's tokens (input, cache and output). Subagents keep their own transcripts, so their tokens
are not in the total; the Agent tool's result reports each one's usage.

The cloud bot (Claude Implement) has no transcript to give the script. After the run, a workflow
step reads the action's result message and appends its own "Agent run" section to the PR: turns,
wall time, cost and tokens. It has no subagent, review or fix-round counts, and its tokens are the
result message's totals, so compare them with local runs loosely.

## Reading the numbers

`scripts/agent-run-report.sh [--limit N]` reads the "Agent run" sections of the last N merged PRs
(default 40) and prints one Markdown table: turns, subagent calls, reviews, fix rounds, wall
time and tokens per PR, with a median row. Bot runs are marked "(bot)" and show `-` for the counts
they don't have, as do PRs from before the Reviews row for that column. After the table it lists,
by number, the PRs with no section, with a section that holds no numbers (a subagent with no
transcript) and with a table it couldn't read. Run it before and after a change to the agent
setup and compare the medians; the first baseline is in the PR for #1107.

## Deeper numbers: OpenTelemetry

Claude Code can export metrics and events over OpenTelemetry. It is off by default, and nothing in
this repo turns it on or sends data anywhere. Claude Code ignores the exporter variables in a
project's `.claude/settings.json`, so set them in your shell or in your own
`~/.claude/settings.json` (`"env": { ... }`).

To try it locally, printing to the terminal:

```
export CLAUDE_CODE_ENABLE_TELEMETRY=1
export OTEL_METRICS_EXPORTER=console
export OTEL_LOGS_EXPORTER=console
export OTEL_METRIC_EXPORT_INTERVAL=10000   # ms; the default is 60000
```

To send to a collector (Grafana, Honeycomb, a local `otel-collector`...), use `otlp` instead of
`console` and set `OTEL_EXPORTER_OTLP_PROTOCOL` (`grpc`, `http/json` or `http/protobuf`) and
`OTEL_EXPORTER_OTLP_ENDPOINT` (e.g. `http://localhost:4317` for gRPC). Add
`OTEL_EXPORTER_OTLP_HEADERS` if the collector needs a token.

Useful for comparing runs:

| Metric | What it counts |
| --- | --- |
| `claude_code.token.usage` | Tokens, by `type` (`input`, `output`, `cacheRead`, `cacheCreation`) and `model` |
| `claude_code.cost.usage` | Cost in USD, by `model` |
| `claude_code.active_time.total` | Active seconds |
| `claude_code.lines_of_code.count` | Lines added and removed |
| `claude_code.commit.count`, `claude_code.pull_request.count` | Commits and PRs created |

The `claude_code.api_request` and `claude_code.tool_result` events (through the logs exporter)
give per-call tokens, cost and duration, and which tools ran.

Prompts, responses and tool inputs are not exported unless you opt in (`OTEL_LOG_USER_PROMPTS`,
`OTEL_LOG_ASSISTANT_RESPONSES`, `OTEL_LOG_TOOL_DETAILS`). Leave them off unless the collector is
your own.

The full reference is Anthropic's [monitoring docs](https://code.claude.com/docs/en/monitoring-usage).
