# shellcheck shell=bash
# Tests for the "Reviews" row (#1120): scripts/agent-run-stats.sh counts it, claim-issue.sh done
# warns on 0 and scripts/agent-run-report.sh shows it. Run with scripts/tests/run.sh.
# shellcheck source-path=SCRIPTDIR source=lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

# One assistant record at time $1 calling tool $2 with input $3 (JSON), as message id $4.
record() {
  printf '{"type":"assistant","timestamp":"%s","message":{"id":"%s","usage":{"output_tokens":1},"content":[{"type":"tool_use","name":"%s","input":%s}]}}\n' \
    "$1" "$4" "$2" "$3"
}

test_stats_counts_code_review_skill_calls_since_the_start_time() {
  local transcript="$TEST_TMP/t.jsonl"
  {
    record 2026-12-01T09:00:00Z Skill '{"skill":"mattpocock-skills:code-review"}' m1
    record 2026-12-01T10:00:00Z Skill '{"skill":"mattpocock-skills:code-review","args":"origin/master"}' m2
    record 2026-12-01T10:05:00Z Skill '{"skill":"code-review"}' m3
    record 2026-12-01T10:06:00Z Skill '{"skill":"claim-issue"}' m4
    record 2026-12-01T10:07:00Z Skill '{"skill":"code-review-extra"}' m5
    record 2026-12-01T10:08:00Z Bash '{"command":"echo code-review"}' m6
  } >"$transcript"
  run "$REPO/scripts/agent-run-stats.sh" "$transcript" 2026-12-01T09:30:00Z 1
  assert_eq "$status" 0
  assert_contains "$out" "| Reviews (code-review runs) | 2 |"
}

test_stats_reports_zero_reviews_when_none_ran() {
  local transcript="$TEST_TMP/t.jsonl"
  record 2026-12-01T10:00:00Z Bash '{"command":"ls"}' m1 >"$transcript"
  run "$REPO/scripts/agent-run-stats.sh" "$transcript"
  assert_eq "$status" 0
  assert_contains "$out" "| Reviews (code-review runs) | 0 |"
}

# A PR body whose "Agent run" section has a Reviews row of $1.
agent_run_body() {
  printf 'Closes #5\n\n## Agent run\n\n| | |\n| --- | --- |\n| Reviews (code-review runs) | %s |\n| Fix rounds | 0 |' "$1"
}

test_done_warns_when_the_agent_run_section_has_no_reviews() {
  make_repo
  stub gh 'pr view 7 --json body --jq .body' "$(agent_run_body 0)"
  run "$REPO/scripts/claim-issue.sh" "done" 5 7
  assert_eq "$status" 0
  assert_contains "$out" "#5 is now agent:pr-open (#7)."
  assert_contains "$err" "PR #7's \"Agent run\" section counts 0 code-review runs"
}

test_done_ignores_a_reviews_row_outside_the_agent_run_section() {
  make_repo
  stub gh 'pr view 7 --json body --jq .body' \
    "$(printf '## Summary\n\n| Reviews | 0 |\n\n%s\n\n## Notes\n\n| Reviews (code-review runs) | 0 |' "$(agent_run_body 1)")"
  run "$REPO/scripts/claim-issue.sh" "done" 5 7
  assert_eq "$status" 0
  assert_eq "$err" ""
}

test_done_is_quiet_when_the_agent_run_section_has_reviews() {
  make_repo
  stub gh 'pr view 7 --json body --jq .body' "$(agent_run_body 2)"
  run "$REPO/scripts/claim-issue.sh" "done" 5 7
  assert_eq "$status" 0
  assert_eq "$err" ""
}

test_report_shows_reviews_and_a_dash_for_prs_without_the_row() {
  local new old
  new=$'## Agent run\n\n| | |\n| --- | --- |\n| Turns (model responses) | 10 |\n| Subagent calls | 2 |\n| Reviews (code-review runs) | 3 |\n| Fix rounds | 1 |\n| Wall time | 0 h 30 min |\n| Tokens (main session) | 1,000 |'
  old=$'## Agent run\n\n| | |\n| --- | --- |\n| Turns (model responses) | 20 |\n| Subagent calls | 2 |\n| Fix rounds | 1 |\n| Wall time | 1 h 0 min |\n| Tokens (main session) | 2,000 |'
  stub gh 'pr list --state merged *' "$(jq -n --arg new "$new" --arg old "$old" '[
    {number: 2, title: "new", mergedAt: "2026-12-02T00:00:00Z", body: $new},
    {number: 1, title: "old", mergedAt: "2026-12-01T00:00:00Z", body: $old}]')"
  run "$REPO/scripts/agent-run-report.sh" --limit 2
  assert_eq "$status" 0
  assert_contains "$out" "| PR | Merged | Turns | Subagent calls | Reviews | Fix rounds | Wall time | Tokens |"
  assert_contains "$out" "| #2 | 2026-12-02 | 10 | 2 | 3 | 1 | 0 h 30 min | 1,000 |"
  assert_contains "$out" "| #1 | 2026-12-01 | 20 | 2 | - | 1 | 1 h 0 min | 2,000 |"
  assert_contains "$out" "| **Median** | | 15 | 2 | 3 | 1 |"
}
