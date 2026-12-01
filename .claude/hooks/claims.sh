#!/bin/bash
# Releases issue claims whose session has gone, so an assignee means a session is still on it.
#
#   claims.sh end     SessionEnd hook: releases this session's claims
#   claims.sh sweep   SessionStart hook: releases claims of sessions that crashed or were killed
#
# Both run in the background so they never hold up starting or quitting, and log to a file
# because a SessionStart hook's stdout is added to the context. Cloud sessions skip this: they
# have their own checkout, so there is nothing recorded to release.
set -euo pipefail

if [ "${CLAUDE_CODE_REMOTE:-}" = "true" ]; then
  exit 0
fi

input="$(cat)"
cd "$CLAUDE_PROJECT_DIR"
script="$CLAUDE_PROJECT_DIR/scripts/claim-issue.sh"
[ -x "$script" ] || exit 0
log="$(git rev-parse --path-format=absolute --git-common-dir)/claude-claims.log"

case "${1:-}" in
  end)
    # `/clear` ends the session id but the same process carries on with the work.
    reason="$(jq -r '.reason // ""' <<<"$input")"
    [ "$reason" = "clear" ] && exit 0
    session="$(jq -r '.session_id // ""' <<<"$input")"
    nohup "$script" end "$session" >>"$log" 2>&1 </dev/null &
    ;;
  sweep)
    nohup "$script" sweep >>"$log" 2>&1 </dev/null &
    ;;
esac
exit 0
