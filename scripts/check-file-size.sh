#!/usr/bin/env bash
# Soft file-size limit (#1031): fails when a `.rs` file under `crates/` or `apps/` is over 1,000
# lines. Large files are expensive for agents to read and cause conflicts when agents work in
# parallel, so a change that would push a file past the limit splits it first.
#
# Files that were already over the limit are listed in scripts/file-size-allowlist.txt with
# their line count. They may shrink but not grow past that count. When one shrinks, lower its
# count (or remove the line once it's under the limit) so it can't grow back.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

limit=1000
allowlist=scripts/file-size-allowlist.txt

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
        printf "note: %s shrank to %d lines; lower its count in %s.\n", f, n, allowlist
      }
    } else if (n > limit) {
      printf "%s: %d lines, over the %d-line limit. Split it into smaller files first.\n", f, n, limit
      bad = 1
    }
  }
  END {
    for (f in allowed) if (!(f in seen)) printf "note: %s is in %s but no longer exists; remove the line.\n", f, allowlist
    if (bad) exit 1
    print "ok: no .rs file over " limit " lines or past its allowlisted count"
  }
'
