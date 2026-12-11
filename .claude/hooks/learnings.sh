#!/bin/bash
# Keeps a log of what tripped agents up (#1035), so it can move into the right crate AGENTS.md
# while the gap is fresh.
#
#   learnings.sh             Stop hook: once per session and branch, after the session has edited
#                            files, asks the session for a short note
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

session="$(jq -r '.session_id // ""' <<< "$input")"
transcript="$(jq -r '.transcript_path // ""' <<< "$input")"
cwd="$(jq -r '.cwd // ""' <<< "$input")"
[ -n "$session" ] && [ -f "$transcript" ] || exit 0

# Only sessions that edited files. Edits made through Bash (sed, scripts) aren't seen.
grep -qE '"name":"(Edit|Write|MultiEdit|NotebookEdit)"' "$transcript" || exit 0

# Once per session and branch, so a session that moves on to another issue is asked again.
branch="$(git -C "${cwd:-.}" branch --show-current 2> /dev/null || true)"
mkdir -p "$asked"
marker="$asked/$session-$(printf '%s' "${branch:-none}" | tr '/' '_')"
[ -e "$marker" ] && exit 0
touch "$marker"

self="$(cd "$(dirname "$0")" && pwd)/$(basename "$0")"

reason="Before you stop: did you have to discover anything in this repo that a crate AGENTS.md \
(crates/core, crates/render, apps/desktop) or the root AGENTS.md should have told you? A rule, \
a trap, a command that wasted turns. If so, record it in one or two sentences with \
\`$self add \"<note>\"\`, naming the file it belongs in. \
If not, run \`$self add none\`. Then finish as you were."
jq -n --arg reason "$reason" '{decision: "block", reason: $reason}'
exit 0
