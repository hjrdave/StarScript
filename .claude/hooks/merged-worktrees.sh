#!/bin/bash
# SessionStart hook: lists worktrees in .claude/worktrees/ whose branch has a merged or closed PR,
# so they get removed before their target/ dirs fill the disk (#1024). Prints one line per worktree
# and nothing when there are none, because a SessionStart hook's stdout is added to the context.
#
# It never removes anything: AGENTS.md says to remove only your own worktrees, and to ask before
# removing one with uncommitted changes. It prints nothing if gh is missing, not logged in, or
# slow: each gh and du call is stopped after a few seconds. Runs on macOS's bash 3.2, which has no
# `timeout`, so perl's alarm bounds the calls.
set -uo pipefail

if [ "${CLAUDE_CODE_REMOTE:-}" = "true" ]; then
  exit 0
fi
command -v gh > /dev/null 2>&1 || exit 0
command -v perl > /dev/null 2>&1 || exit 0

gh_seconds=4
du_seconds=3

# Runs a command, killed after $1 seconds.
bounded() {
  local seconds="$1"
  shift
  perl -e 'alarm shift; exec @ARGV or exit 127' "$seconds" "$@"
}

project_dir="${CLAUDE_PROJECT_DIR:-$(cd "$(dirname "$0")/../.." && pwd)}"
common_dir="$(git -C "$project_dir" rev-parse --path-format=absolute --git-common-dir 2> /dev/null)" || exit 0
# Worktrees live in the main checkout, which holds the common dir, whichever worktree this session is in.
main_dir="$(cd "$common_dir/.." && pwd -P)" || exit 0
worktrees_dir="$main_dir/.claude/worktrees"
[ -d "$worktrees_dir" ] || exit 0

tmp="$(mktemp -d "${TMPDIR:-/tmp}/starscript-worktrees.XXXXXX")" || exit 0
trap 'rm -rf "$tmp"' EXIT

# "<path>\t<branch>" for each worktree under .claude/worktrees/ that is on a branch.
git -C "$project_dir" worktree list --porcelain 2> /dev/null | awk -v root="$worktrees_dir/" '
  /^worktree / { path = substr($0, 10) }
  /^branch refs\/heads\// {
    if (index(path, root) == 1) print path "\t" substr($0, 19)
  }
' > "$tmp/worktrees"
[ -s "$tmp/worktrees" ] || exit 0

# One gh call per branch, all at once, each bounded, so the whole check takes about one call.
i=0
while IFS="$(printf '\t')" read -r path branch; do
  i=$((i + 1))
  (
    GH_PROMPT_DISABLED=1 bounded "$gh_seconds" gh pr list --state all --head "$branch" \
      --json number,state --jq '.[] | "\(.state) \(.number)"' > "$tmp/pr.$i" 2> /dev/null \
      || rm -f "$tmp/pr.$i"
  ) < /dev/null &
done < "$tmp/worktrees"
wait

i=0
while IFS="$(printf '\t')" read -r path branch; do
  i=$((i + 1))
  # No answer (gh failed or was too slow), no PR, or a PR still open: say nothing.
  [ -s "$tmp/pr.$i" ] || continue
  grep -q '^OPEN ' "$tmp/pr.$i" && continue
  # gh lists the newest PR first.
  read -r state number < "$tmp/pr.$i"
  case "$state" in
    MERGED) what="merged" ;;
    CLOSED) what="closed" ;;
    *) continue ;;
  esac
  size="$(bounded "$du_seconds" du -sh "$path" 2> /dev/null | cut -f1)"
  echo "Worktree with ${what} PR: .claude/worktrees/${path#"$worktrees_dir/"} (${size:-size unknown}, PR #${number}). If your session made it, remove it with the worktree-cleanup skill."
done < "$tmp/worktrees"
exit 0
