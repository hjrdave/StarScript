# shellcheck shell=bash
# Tests for .claude/hooks/learnings.sh, the Stop and SubagentStop hook (#1035, #1119). Run with
# scripts/tests/run.sh.
# shellcheck source-path=SCRIPTDIR source=lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

HOOK="$REPO/.claude/hooks/learnings.sh"

# A repo with a worktree on branch cc-7 at $TEST_TMP/work/wt. The hook finds the log through
# CLAUDE_PROJECT_DIR, the main checkout.
learnings_repo() {
  make_repo
  git worktree add -q -b cc-7 "$TEST_TMP/work/wt" 2>/dev/null
  export CLAUDE_PROJECT_DIR="$TEST_TMP/work"
  unset CLAUDE_CODE_REMOTE
}

# Writes a transcript to $1 with one assistant tool call per remaining argument, each
# `<tool>:<file path>`. Its first line holds the tool definitions, as some transcripts do.
transcript() {
  local file="$1" call
  shift
  printf '%s\n' '{"type":"api-request","tools":[{"name":"Edit"},{"name":"Write"}]}' >"$file"
  for call in "$@"; do
    jq -nc --arg name "${call%%:*}" --arg path "${call#*:}" '{type: "assistant",
      message: {content: [{type: "tool_use", name: $name, input: {file_path: $path}}]}}' >>"$file"
  done
}

# Runs the hook with the JSON input $1.
run_hook() {
  printf '%s' "$1" >"$TEST_TMP/input"
  run bash -c '"$1" <"$2"' _ "$HOOK" "$TEST_TMP/input"
}

# Runs the hook as SubagentStop with sub-agent transcript $1.
subagent_stop() {
  run_hook "$(jq -nc --arg t "$1" --arg cwd "$TEST_TMP/work" \
    '{hook_event_name: "SubagentStop", session_id: "s1", transcript_path: "/nonexistent",
      agent_transcript_path: $t, agent_id: "a1", agent_type: "general-purpose", cwd: $cwd,
      stop_hook_active: false}')"
}

# Runs the hook as Stop with session transcript $1 and cwd $2.
session_stop() {
  run_hook "$(jq -nc --arg t "$1" --arg cwd "$2" \
    '{hook_event_name: "Stop", session_id: "s1", transcript_path: $t, cwd: $cwd,
      stop_hook_active: false}')"
}

test_asks_a_subagent_that_edited_a_worktree_once() {
  learnings_repo
  transcript "$TEST_TMP/agent.jsonl" "Read:/x" "Edit:$TEST_TMP/work/wt/src/a.rs"
  subagent_stop "$TEST_TMP/agent.jsonl"
  assert_eq "$status" 0
  assert_contains "$out" '"decision": "block"'
  assert_contains "$out" "cd $(cd "$TEST_TMP/work/wt" && pwd -P) && $HOOK add none"
  subagent_stop "$TEST_TMP/agent.jsonl"
  assert_eq "$out" ""
}

test_does_not_ask_a_subagent_that_edited_nothing() {
  learnings_repo
  transcript "$TEST_TMP/agent.jsonl" "Read:$TEST_TMP/work/wt/a.rs" "Bash:"
  subagent_stop "$TEST_TMP/agent.jsonl"
  assert_eq "$status" 0
  assert_eq "$out" ""
}

test_does_not_ask_a_subagent_that_only_wrote_outside_the_repo() {
  learnings_repo
  mkdir -p "$TEST_TMP/scratch"
  transcript "$TEST_TMP/agent.jsonl" "Write:$TEST_TMP/scratch/notes.md"
  subagent_stop "$TEST_TMP/agent.jsonl"
  assert_eq "$out" ""
}

test_does_not_ask_a_subagent_already_continuing() {
  learnings_repo
  transcript "$TEST_TMP/agent.jsonl" "Edit:$TEST_TMP/work/wt/a.rs"
  run_hook "$(jq -nc --arg t "$TEST_TMP/agent.jsonl" \
    '{hook_event_name: "SubagentStop", session_id: "s1", agent_transcript_path: $t,
      stop_hook_active: true}')"
  assert_eq "$out" ""
}

test_a_subagent_answer_does_not_stop_the_parent_being_asked() {
  learnings_repo
  transcript "$TEST_TMP/agent.jsonl" "Edit:$TEST_TMP/work/wt/a.rs"
  subagent_stop "$TEST_TMP/agent.jsonl"
  assert_contains "$out" '"decision": "block"'
  transcript "$TEST_TMP/session.jsonl" "Edit:$TEST_TMP/work/wt/b.rs"
  session_stop "$TEST_TMP/session.jsonl" "$TEST_TMP/work/wt"
  assert_contains "$out" '"decision": "block"'
}

test_asks_a_session_that_edited_once_per_branch() {
  learnings_repo
  transcript "$TEST_TMP/session.jsonl" "Write:$TEST_TMP/work/a.md"
  session_stop "$TEST_TMP/session.jsonl" "$TEST_TMP/work"
  assert_contains "$out" '"decision": "block"'
  assert_contains "$out" "\`$HOOK add none\`"
  session_stop "$TEST_TMP/session.jsonl" "$TEST_TMP/work"
  assert_eq "$out" ""
  session_stop "$TEST_TMP/session.jsonl" "$TEST_TMP/work/wt"
  assert_contains "$out" '"decision": "block"'
}

test_does_not_ask_a_session_that_edited_nothing() {
  learnings_repo
  transcript "$TEST_TMP/session.jsonl" "Read:$TEST_TMP/work/a.md"
  session_stop "$TEST_TMP/session.jsonl" "$TEST_TMP/work"
  assert_eq "$out" ""
}

test_add_logs_the_note_under_the_branch() {
  learnings_repo
  cd "$TEST_TMP/work/wt"
  run "$HOOK" add "git stash is shared by every worktree; AGENTS.md"
  assert_eq "$status" 0
  log="$(cat "$TEST_TMP/work/.git/claude-learnings.md")"
  assert_contains "$log" "cc-7"
  assert_contains "$log" "git stash is shared"
  run "$HOOK" add none
  assert_eq "$(cat "$TEST_TMP/work/.git/claude-learnings.md")" "$log"
}
