# shellcheck shell=bash
# Tests for scripts/prune-branches.sh, against a local bare repo. Run with scripts/tests/run.sh.
# shellcheck source-path=SCRIPTDIR source=lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

# Origin has one branch per case; the stub `gh pr list` gives each its PR (head base state).
prune_repo() {
  make_repo
  local b
  for b in assets open-head stacked open-base merged-br closed-br wip; do
    git push -q origin "HEAD:refs/heads/$b"
  done
  stub gh 'pr list --state all *' "$(
    cat <<'EOF'
assets master CLOSED
open-head master OPEN
stacked open-base OPEN
open-base master MERGED
merged-br master MERGED
closed-br master CLOSED
EOF
  )"
}

remote_branches() {
  git ls-remote --heads origin | sed 's#.*refs/heads/##' | sort | tr '\n' ' '
}

# The branch names listed under heading $1 in $out, space-separated.
section() {
  awk -v h="$1" '/^[^ ]/ { on = ($0 == h) } on && /^  / { print $NF }' <<<"$out" | tr '\n' ' '
}

test_lists_without_deleting() {
  prune_repo
  run "$REPO/scripts/prune-branches.sh"
  assert_eq "$status" 0
  assert_eq "$(section "Branches whose PR merged or closed:")" "closed-br merged-br "
  assert_eq "$(section "Branches with no PR (not deleted; check them by hand):")" "wip "
  assert_contains "$out" "Run with --delete"
  assert_eq "$(remote_branches)" \
    "assets closed-br master merged-br open-base open-head stacked wip "
}

test_delete_removes_only_merged_and_closed() {
  prune_repo
  run "$REPO/scripts/prune-branches.sh" --delete
  assert_eq "$status" 0
  assert_contains "$out" "Deleted 2 branches."
  assert_eq "$(remote_branches)" "assets master open-base open-head stacked wip "
}

test_nothing_to_delete() {
  make_repo
  stub gh 'pr list --state all *' ''
  run "$REPO/scripts/prune-branches.sh" --delete
  assert_eq "$status" 0
  assert_contains "$out" "No branch whose PR merged or closed."
  assert_eq "$(remote_branches)" "master "
}
