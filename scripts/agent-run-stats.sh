#!/usr/bin/env bash
# Prints the "Agent run" section for a PR body (#1034), counted from a Claude Code session
# transcript, so the numbers are the session's own and not estimates.
#
#   scripts/agent-run-stats.sh <transcript.jsonl> [<since>] [<fix rounds>]
#
# <transcript.jsonl>  the session's transcript: ~/.claude/projects/<project>/<session id>.jsonl
#                     (or under $CLAUDE_CONFIG_DIR). A Stop or SessionStart hook gets the path as
#                     `transcript_path`; `ls -t` on the project folder shows the newest first.
# <since>             count only from this ISO time on, e.g. the issue's "Claimed by" comment
#                     time, when one session worked several issues. Default: the whole session.
# <fix rounds>        how many fix rounds (AGENTS.md, Workflow) the run had; the transcript
#                     can't tell a fix-round commit from any other. Default: "not counted".
#
# Turns are model responses (one per API call). Reviews are Skill tool calls of `code-review`, with
# any plugin prefix (AGENTS.md, "Workflow", step 2). Tokens are the main session's input, cache and
# output tokens; subagents run in their own transcripts, so their tokens are not included.
set -euo pipefail

if [ $# -lt 1 ] || [ ! -f "$1" ]; then
  sed -n '2,16p' "$0" >&2
  exit 2
fi
command -v jq > /dev/null || {
  echo "agent-run-stats.sh needs jq" >&2
  exit 2
}

transcript="$1"
since="${2:-}"
fix_rounds="${3:-not counted}"

jq -rs --arg since "$since" --arg fix "$fix_rounds" '
  [ .[] | select(.timestamp != null and ($since == "" or .timestamp >= $since)) ] as $records
  | [ $records[] | select(.type == "assistant" and .message.id != null) ] as $assistant
  | ($assistant | group_by(.message.id) | map(.[0].message.usage)) as $usage
  | [ $assistant[] | .message.content[]? | select(.type == "tool_use") ] as $tools
  | ($records | map(.timestamp) | sort) as $times
  | def secs: sub("\\.[0-9]+Z$"; "Z") | fromdateiso8601;
    def tokens: (.input_tokens // 0) + (.cache_creation_input_tokens // 0)
      + (.cache_read_input_tokens // 0) + (.output_tokens // 0);
    def thousands: tostring | until(test("^[0-9]{4}") | not; sub("(?<a>[0-9])(?<b>[0-9]{3})(?<c>,|$)"; "\(.a),\(.b)\(.c)"));
    (if ($times | length) > 1 then (($times[-1] | secs) - ($times[0] | secs)) else 0 end) as $wall
  | "## Agent run",
    "",
    "| | |",
    "| --- | --- |",
    "| Turns (model responses) | \($usage | length) |",
    "| Tool calls | \($tools | length) |",
    "| Subagent calls | \([ $tools[] | select(.name == "Agent" or .name == "Task") ] | length) |",
    "| Reviews (code-review runs) | \([ $tools[] | select(.name == "Skill" and ((.input.skill // "") | test("^([^:]+:)?code-review$"))) ] | length) |",
    "| Fix rounds | \($fix) |",
    "| Wall time | \(($wall / 3600 | floor)) h \((($wall % 3600) / 60 | floor)) min |",
    "| Tokens (main session) | \([ $usage[] | tokens ] | add // 0 | thousands) |",
    "| of which cache reads | \([ $usage[] | .cache_read_input_tokens // 0 ] | add // 0 | thousands) |",
    "| of which output | \([ $usage[] | .output_tokens // 0 ] | add // 0 | thousands) |",
    "",
    "_Counted by `scripts/agent-run-stats.sh` from the session transcript\(if $since == "" then "" else " since \($since)" end)._"
' "$transcript"
