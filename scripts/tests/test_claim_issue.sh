# shellcheck shell=bash
# Tests for scripts/claim-issue.sh. Run with scripts/tests/run.sh.
# shellcheck source-path=SCRIPTDIR source=lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

claim_issue() {
  "$REPO/scripts/claim-issue.sh" "$@"
}

test_claim_refuses_a_labelled_issue() {
  make_repo
  stub gh 'issue view 5 --json assignees,labels' \
    '{"assignees":[],"labels":[{"name":"enhancement"},{"name":"agent:in-progress"}]}'
  run claim_issue claim 5 test-session
  assert_eq "$status" 1
  assert_contains "$err" "labelled agent:in-progress"
  assert_not_called 'gh issue edit *'
  assert_not_called 'gh issue comment *'
}

test_claim_refuses_an_assigned_issue() {
  make_repo
  stub gh 'issue view 5 --json assignees,labels' '{"assignees":[{"login":"someone"}],"labels":[]}'
  run claim_issue claim 5 test-session
  assert_eq "$status" 1
  assert_contains "$err" "already assigned to someone"
  assert_not_called 'gh issue edit *'
}

test_claim_takes_a_free_issue() {
  make_repo
  stub gh 'issue view 5 --json assignees,labels' \
    '{"assignees":[],"labels":[{"name":"ready-for-agent"}]}'
  run claim_issue claim 5 test-session
  assert_eq "$status" 0
  assert_contains "$out" "Claimed #5 for test-session."
  assert_called 'gh issue edit 5 --add-assignee @me --add-label agent:in-progress *'
  assert_called 'gh issue comment 5 --body Claimed by test-session.*'
}

test_done_warns_when_the_pr_has_no_agent_run_section() {
  make_repo
  stub gh 'pr view 7 --json body --jq .body' $'Closes #5\n\n## Summary\n\nDid the thing.'
  run claim_issue "done" 5 7
  assert_eq "$status" 0
  assert_contains "$out" "#5 is now agent:pr-open (#7)."
  assert_contains "$err" 'PR #7 has no "Agent run" section'
  assert_called 'gh issue edit 5 --remove-label agent:in-progress --add-label agent:pr-open'
}

test_done_is_quiet_when_the_pr_has_an_agent_run_section() {
  make_repo
  stub gh 'pr view 7 --json body --jq .body' $'Closes #5\n\n## Agent run\n\n12 turns'
  run claim_issue "done" 5 7
  assert_eq "$status" 0
  assert_eq "$err" ""
}

test_done_warns_when_the_pr_cannot_be_read() {
  make_repo
  stub gh 'pr view 7 *' '' 1
  run claim_issue "done" 5 7
  assert_eq "$status" 0
  assert_contains "$err" "couldn't read PR #7"
}
