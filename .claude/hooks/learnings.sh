#!/bin/bash
# Keeps a log of what tripped agents up (#1035), so it can move into the right crate AGENTS.md
# while the gap is fresh.
#
#   learnings.sh             Stop hook: once per session and branch, after the session has edited
#                            files, asks the session for a short note. Also the SubagentStop hook
#                            (#1119): asks a sub-agent that edited files in this repo, keyed on
#                            the branch of the files it edited
#   learnings.sh add <note>  appends the note to the log; `add none` records that there was nothing
#
# The log is claude-learnings.md in the git common dir, which every worktree shares (like the
# claims ledger) and git never commits. The hook makes no model calls itself: it only blocks the
# stop once with a request, and the session answers by running `add`. Sessions that edited
# nothing are never asked. Cloud sessions skip it: their checkout is thrown away.
set -euo pipefail

if [ "${CLAUDE_CODE_REMOTE:-}" = "true" ]; then
  exit 0
fi

common="$(git -C "${CLAUDE_PROJECT_DIR:-.}" rev-parse --path-format=absolute --git-common-dir 2> /dev/null)" || exit 0
log="$common/claude-learnings.md"
asked="$common/claude-learnings-asked"

if [ "${1:-}" = "add" ]; then
  shift
  note="$*"
  if [ -z "$note" ]; then
    echo "usage: learnings.sh add <note> (or: add none)" >&2
    exit 2
  fi
  [ "$note" = "none" ] && exit 0
  branch="$(git branch --show-current 2> /dev/null || true)"
  {
    printf '## %s %s\n\n' "$(date +%Y-%m-%d)" "${branch:-no branch}"
    printf '%s\n\n' "$note"
  } >> "$log"
  echo "Added to $log"
  exit 0
fi

command -v jq > /dev/null || exit 0
input="$(cat)"

# The session is already carrying on because of a Stop hook: don't ask again.
[ "$(jq -r '.stop_hook_active // false' <<< "$input")" = "true" ] && exit 0

event="$(jq -r '.hook_event_name // "Stop"' <<< "$input")"
session="$(jq -r '.session_id // ""' <<< "$input")"
cwd="$(jq -r '.cwd // ""' <<< "$input")"
if [ "$event" = "SubagentStop" ]; then
  # transcript_path is the parent session's; the sub-agent's own is agent_transcript_path.
  transcript="$(jq -r '.agent_transcript_path // ""' <<< "$input")"
else
  transcript="$(jq -r '.transcript_path // ""' <<< "$input")"
fi
[ -n "$session" ] && [ -f "$transcript" ] || exit 0

# Only sessions that edited files: the paths of their Edit/Write/NotebookEdit calls, oldest
# first. Read from the tool calls, not a text search, since a transcript can also hold the tool
# definitions. Edits made through Bash (sed, scripts) aren't seen.
edited="$(jq -rR 'fromjson? | select(.type == "assistant") | .message.content[]?
  | select(.type == "tool_use" and (.name | test("^(Edit|Write|MultiEdit|NotebookEdit)$")))
  | .input.file_path // .input.notebook_path // empty' "$transcript" 2> /dev/null || true)"
[ -n "$edited" ] || exit 0

# The branch to ask about. A session stays where it is, so use its cwd. A sub-agent's Bash cwd
# resets to the main checkout between calls, so use the directory of the last file it edited in
# this repo; a sub-agent that only wrote outside it (a scratchpad) is not asked.
dir="${cwd:-.}"
if [ "$event" = "SubagentStop" ]; then
  dir=""
  while IFS= read -r path; do
    parent="$(dirname "$path")"
    while [ ! -d "$parent" ] && [ "$parent" != "/" ]; do parent="$(dirname "$parent")"; done
    path_common="$(git -C "$parent" rev-parse --path-format=absolute --git-common-dir 2> /dev/null)" \
      || continue
    [ "$path_common" = "$common" ] || continue
    dir="$(git -C "$parent" rev-parse --show-toplevel 2> /dev/null || echo "$parent")"
  done <<< "$edited"
  [ -n "$dir" ] || exit 0
fi

# Once per session and branch, so a session that moves on to another issue is asked again. A
# sub-agent carries its parent's session_id, so its marker adds agent_id: answering for the
# sub-agent doesn't stop the parent's own question.
branch="$(git -C "$dir" branch --show-current 2> /dev/null || true)"
key="$session"
[ "$event" = "SubagentStop" ] && key="$session-$(jq -r '.agent_id // "agent"' <<< "$input")"
mkdir -p "$asked"
marker="$asked/$key-$(printf '%s' "${branch:-none}" | tr '/' '_')"
[ -e "$marker" ] && exit 0
touch "$marker"

self="$(cd "$(dirname "$0")" && pwd)/$(basename "$0")"
# `add` records the branch of its cwd, and a sub-agent's Bash starts in the main checkout.
[ "$event" = "SubagentStop" ] && self="cd $(printf '%q' "$dir") && $self"

reason="Before you stop: did you have to discover anything in this repo that a crate AGENTS.md \
(crates/core, crates/render, apps/desktop) or the root AGENTS.md should have told you? A rule, \
a trap, a command that wasted turns. If so, record it in one or two sentences with \
\`$self add \"<note>\"\`, naming the file it belongs in. \
If not, run \`$self add none\`. Then finish as you were."
jq -n --arg reason "$reason" '{decision: "block", reason: $reason}'
exit 0
