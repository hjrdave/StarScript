#!/usr/bin/env bash
# Soft file-size limit (#1031): fails when a `.rs` file under `crates/` or `apps/` is over 1,000
# lines. Large files are expensive for agents to read and cause conflicts when agents work in
# parallel, so a change that would push a file past the limit splits it first.
#
# Files that were already over the limit are listed in scripts/file-size-allowlist.txt with
# their line count. They may shrink but not grow past that count. A PR that shrinks or splits one
# leaves the allowlist alone (the check only prints a note), so parallel splits don't conflict
# on it; the owner or a cleanup PR runs `--prune` now and then.
#
#   scripts/check-file-size.sh           check every .rs file against the limit and the allowlist
#   scripts/check-file-size.sh --prune   rewrite the allowlist: drop files that are gone or at or
#                                        under the limit, lower the rest to their current size
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

limit=1000
allowlist=scripts/file-size-allowlist.txt

# Rewrites the allowlist in place, keeping its comments and order. A count is never raised: a
# file that grew keeps its old count, so the check still fails on it.
prune() {
  local line n path size
  tmp="$(mktemp)" # global: the EXIT trap runs after prune returns
  trap 'rm -f "$tmp"' EXIT
  while IFS= read -r line || [ -n "$line" ]; do
    if [[ "$line" =~ ^[[:space:]]*(#|$) ]]; then
      printf '%s\n' "$line" >>"$tmp"
      continue
    fi
    read -r n path <<<"$line"
    # Gone the same way the check sees it: not on disk, or ignored by git.
    if [ ! -f "$path" ] || [ -z "$(git ls-files --cached --others --exclude-standard -- "$path")" ]; then
      echo "removed $path: no longer exists"
      continue
    fi
    size="$(wc -l <"$path" | tr -d ' ')"
    if [ "$size" -le "$limit" ]; then
      echo "removed $path: $size lines, at or under the limit"
      continue
    fi
    if [ "$size" -lt "$n" ]; then
      echo "lowered $path: $n to $size lines"
      n="$size"
    elif [ "$size" -gt "$n" ]; then
      echo "kept $path at $n: it grew to $size lines; split it instead"
    fi
    printf '%s %s\n' "$n" "$path" >>"$tmp"
  done <"$allowlist"
  cat "$tmp" >"$allowlist"
}

case "${1:-}" in
  "") ;;
  --prune)
    prune
    exit 0
    ;;
  *)
    echo "usage: scripts/check-file-size.sh [--prune]" >&2
    exit 2
    ;;
esac

# "<lines>\t<path>" for every tracked or new (untracked, not ignored) .rs file.
sizes() {
  {
    git ls-files -- 'crates/*.rs' 'apps/*.rs'
    git ls-files --others --exclude-standard -- 'crates/*.rs' 'apps/*.rs'
  } | sort -u | while IFS= read -r f; do
    [ -f "$f" ] && printf '%s\t%s\n' "$(wc -l < "$f" | tr -d ' ')" "$f"
  done
}

# Allowlist lines are "<lines> <path>"; blank lines and `#` comments are skipped.
sizes | awk -v limit="$limit" -v allowlist="$allowlist" '
  BEGIN {
    FS = "\t"
    while ((getline line < allowlist) > 0) {
      if (line ~ /^[[:space:]]*(#|$)/) continue
      split(line, a, " ")
      allowed[a[2]] = a[1] + 0
    }
  }
  {
    n = $1 + 0; f = $2; seen[f] = 1
    if (f in allowed) {
      if (n > allowed[f]) {
        printf "%s: %d lines, over its allowlisted %d. Split it instead of growing it (limit %d).\n", f, n, allowed[f], limit
        bad = 1
      } else if (n < allowed[f]) {
        printf "note: %s shrank to %d lines; --prune will lower its count.\n", f, n
      }
    } else if (n > limit) {
      printf "%s: %d lines, over the %d-line limit. Split it into smaller files first.\n", f, n, limit
      bad = 1
    }
  }
  END {
    for (f in allowed) if (!(f in seen)) printf "note: %s is in %s but no longer exists; --prune will remove it.\n", f, allowlist
    if (bad) exit 1
    print "ok: no .rs file over " limit " lines or past its allowlisted count"
  }
'
