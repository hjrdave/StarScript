#!/usr/bin/env bash
# Lists, and with --delete deletes, remote branches whose pull request has merged or closed
# (#1079). Merges usually delete their branch already; closed PRs never do.
#
#   scripts/prune-branches.sh            list what would be deleted, and branches with no PR
#   scripts/prune-branches.sh --delete   delete the listed branches
#
# It never touches `master`, `assets` (the screenshots branch, `docs/agents/issue-tracker.md`),
# a branch with an open PR, or a branch an open PR is based on. Branches with no PR at all are
# listed for a person to look at, never deleted: they may be work in progress.
set -euo pipefail

delete=false
case "${1:-}" in
  "") ;;
  --delete) delete=true ;;
  *) echo "usage: scripts/prune-branches.sh [--delete]" >&2; exit 2 ;;
esac

remote=origin
branches=$(git ls-remote --heads "$remote" | sed 's#.*refs/heads/##' | sort -u)
# One line per PR: head, base, state (OPEN, MERGED or CLOSED).
prs=$(gh pr list --state all --limit 5000 --json headRefName,baseRefName,state \
  --jq '.[] | "\(.headRefName) \(.baseRefName) \(.state)"')

keep=$(printf 'master\nassets\n'
  echo "$prs" | awk '$3 == "OPEN" { print $1; print $2 }')

stale=()
no_pr=()
while IFS= read -r branch; do
  [ -n "$branch" ] || continue
  if grep -qxF -- "$branch" <<<"$keep"; then continue; fi
  if echo "$prs" | awk -v b="$branch" '$1 == b && ($3 == "MERGED" || $3 == "CLOSED") { found = 1 } END { exit !found }'; then
    stale+=("$branch")
  else
    no_pr+=("$branch")
  fi
done <<<"$branches"

if [ ${#no_pr[@]} -gt 0 ]; then
  echo "Branches with no PR (not deleted; check them by hand):"
  printf '  %s\n' "${no_pr[@]}"
fi

if [ ${#stale[@]} -eq 0 ]; then
  echo "No branch whose PR merged or closed."
  exit 0
fi

echo "Branches whose PR merged or closed:"
for branch in "${stale[@]}"; do
  echo "  $(git ls-remote --heads "$remote" "refs/heads/$branch" | cut -c1-12) $branch"
done

if $delete; then
  git push "$remote" --delete "${stale[@]}"
  echo "Deleted ${#stale[@]} branches. Restore one with: git push $remote <sha>:refs/heads/<branch>"
else
  echo "Run with --delete to delete them."
fi
